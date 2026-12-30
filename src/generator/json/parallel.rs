// Copyright (c) 2026 ConfigForge contributors
// SPDX-License-Identifier: Apache-2.0

use std::io::{self, Write};

use rayon::prelude::*;
use serde::Serializer;
use serde_json::ser::{Formatter, PrettyFormatter};

use crate::{
    Result,
    data::{DataTable, ExportTableView, VisibleRow},
};

const BLOCK_BYTES: usize = 512 * 1024;

// Only the owning task writes to the stream. A fixed window bounds scratch
// memory independently of the number of rows, string length and thread count.
pub(super) fn write_scalars(
    view: &ExportTableView<'_, '_>,
    out: &mut impl Write,
    workers: usize,
) -> Result<()> {
    let block_rows = (16384 / view.visible_fields.len().max(1)).max(1);
    let width = workers
        .min(8)
        .min(view.visible_rows.len().div_ceil(block_rows));
    let mut buffers = (0..width)
        .map(|_| vec![0u8; BLOCK_BYTES])
        .collect::<Vec<_>>();
    out.write_all(b"{\n  \"meta\": {\n    \"name\": ")
        .map_err(serde_json::Error::io)?;
    serde_json::to_writer(&mut *out, &view.meta.meta.name)?;
    out.write_all(b"\n  },\n  \"rows\": [")
        .map_err(serde_json::Error::io)?;

    let mut first = true;
    for window in view.visible_rows.chunks(width * block_rows) {
        let sizes = buffers
            .par_iter_mut()
            .zip(window.par_chunks(block_rows))
            .map(|(buffer, rows)| {
                let mut dest = buffer.as_mut_slice();
                encode(view.table, rows, &mut dest).map(|()| BLOCK_BYTES - dest.len())
            })
            .collect::<Vec<_>>();
        for ((rows, buffer), size) in window.chunks(block_rows).zip(&buffers).zip(sizes) {
            if !first {
                out.write_all(b",").map_err(serde_json::Error::io)?;
            }
            first = false;
            match size {
                Ok(len) => out
                    .write_all(&buffer[..len])
                    .map_err(serde_json::Error::io)?,
                // The slice filled up. No bytes from this block have been written.
                Err(e) if e.io_error_kind() == Some(io::ErrorKind::WriteZero) => {
                    encode(view.table, rows, out)?;
                }
                Err(e) => return Err(e.into()),
            }
        }
    }
    out.write_all(b"\n  ]\n}").map_err(serde_json::Error::io)?;
    Ok(())
}

fn encode(table: &DataTable, rows: &[VisibleRow], out: &mut impl Write) -> serde_json::Result<()> {
    // Match the surrounding object and array depth. Serde handles all keys,
    // values, escaping and the layout of sparse or empty row objects.
    let mut format = PrettyFormatter::new();
    format
        .begin_object(&mut io::sink())
        .map_err(serde_json::Error::io)?;
    format
        .begin_array(&mut io::sink())
        .map_err(serde_json::Error::io)?;
    for (index, row) in rows.iter().enumerate() {
        format
            .begin_array_value(out, index == 0)
            .map_err(serde_json::Error::io)?;
        let mut serializer = serde_json::Serializer::with_formatter(&mut *out, format.clone());
        serializer.collect_map(table.rows[row.row_index].iter())?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        DataRow, DataSet, MetaModel, TargetTags,
        data_artifact::write_named_table,
        validation::{TargetValidation, validate_batched_export},
    };

    #[test]
    fn windows_match_pretty_json_including_overflow_sparse_and_escaped_rows() {
        let model = MetaModel::from_toml_str(
            r#"
            [[tables]]
            name = "items"
            sources = [{path = "items.csv"}]
            fields = [
                {name = "z", type = "string"},
                {name = "id", type = "int"},
                {name = "a", type = "bool"}
            ]
        "#,
        )
        .unwrap();
        let linked = model.link().unwrap();
        let tags = TargetTags::empty();
        let pool = rayon::ThreadPoolBuilder::new()
            .num_threads(3)
            .build()
            .unwrap();
        let rows = (0..22001)
            .map(|i| {
                if i == 17 {
                    return DataRow::new();
                }
                let mut row = DataRow::from([("id".into(), format!("{i:06}"))]);
                if i == 7000 {
                    row.insert("z".into(), "道具".repeat(BLOCK_BYTES / 4));
                } else if i % 5 == 0 {
                    row.insert("z".into(), "雪\n\t\"\\\u{0001}".into());
                }
                if i % 3 == 0 {
                    row.insert("a".into(), "1".into());
                }
                row
            })
            .collect::<Vec<_>>();
        let data = DataSet::new(vec![DataTable::new("items", rows)]);
        let assets = Default::default();
        let TargetValidation::Valid(valid) =
            validate_batched_export(&linked, &assets, &tags, &data, &pool).unwrap()
        else {
            panic!("unexpected diagnostics")
        };
        let view = &valid.view().tables[0];
        assert!(view.has_verified_scalars());
        let expected =
            write_named_table(view, |payload| Ok(serde_json::to_vec_pretty(payload)?)).unwrap();
        pool.install(|| {
            let mut bytes = Vec::new();
            write_scalars(view, &mut bytes, 3).unwrap();
            assert_eq!(bytes.len(), expected.len());
            assert!(bytes == expected);
            let mut small = [0u8; 100];
            let error = write_scalars(view, &mut small.as_mut_slice(), 3).unwrap_err();
            assert!(matches!(error, crate::ConfigForgeError::Serialize(_)));
        });
    }
}
