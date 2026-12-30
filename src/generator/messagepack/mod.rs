// Copyright (c) 2026 ConfigForge contributors
// SPDX-License-Identifier: Apache-2.0

use crate::{
    ConfigForgeError, Result,
    artifact::{ArtifactSink, ArtifactWriteStream},
    data::ExportTableView,
    data_artifact::{
        RuntimeTableFormat, export_runtime_data_to_sink, runtime_table_artifacts, write_named_table,
    },
    meta::TargetTags,
};

use super::{ArtifactGenerator, GeneratorCommonInput, GeneratorRequirements};

pub const FORMAT: &str = "messagepack";

pub(crate) struct MessagePackDataExporter;

impl RuntimeTableFormat for MessagePackDataExporter {
    fn name(&self) -> &'static str {
        FORMAT
    }

    fn extension(&self) -> &'static str {
        "msgpack"
    }

    fn serialize_table_to_stream(
        &self,
        table: &ExportTableView<'_, '_>,
        _target_tags: &TargetTags,
        stream: &mut ArtifactWriteStream,
        workers: usize,
    ) -> Result<()> {
        if workers > 1
            && table.meta.meta.kind == crate::TableKind::Collection
            && table.resolved_table().is_some()
            && table.visible_rows.len() >= 4096
            && let Ok(count) = u32::try_from(table.visible_rows.len())
        {
            return write_blocks(table, stream, count, workers);
        }
        write_named_table(table, |payload| {
            rmp_serde::encode::write_named(stream, payload)
                .map_err(|source| ConfigForgeError::SerializeMessagePack { source })
        })
    }
}

fn encode_error(source: rmp_serde::encode::Error) -> ConfigForgeError {
    ConfigForgeError::SerializeMessagePack { source }
}

// MessagePack sequences have a length prefix and no element separators.
// Only the owner writes the envelope and commits blocks, in visible order.
fn write_blocks(
    table: &ExportTableView<'_, '_>,
    out: &mut impl std::io::Write,
    count: u32,
    workers: usize,
) -> Result<()> {
    use rayon::prelude::*;
    use rmp::encode::{ValueWriteError, write_array_len, write_map_len, write_str};
    let rows = table.resolved_row_slice()?;
    let header = (|| -> std::result::Result<(), ValueWriteError> {
        write_map_len(out, 2)?;
        write_str(out, "meta")?;
        write_map_len(out, 1)?;
        write_str(out, "name")?;
        write_str(out, &table.meta.meta.name)?;
        write_str(out, "rows")?;
        write_array_len(out, count)?;
        Ok(())
    })();
    header.map_err(|e| encode_error(e.into()))?;

    const ROWS: usize = 1024;
    const BYTES: usize = 256 * 1024;
    let width = workers.min(8).min(rows.len().div_ceil(ROWS));
    let mut buffers = (0..width).map(|_| vec![0; BYTES]).collect::<Vec<_>>();
    for window in rows.chunks(width * ROWS) {
        let results = buffers
            .par_iter_mut()
            .zip(window.par_chunks(ROWS))
            .map(|(buf, chunk)| {
                let mut dst = buf.as_mut_slice();
                write_rows(table, chunk, &mut dst).map(|()| BYTES - dst.len())
            })
            .collect::<Vec<_>>();
        for ((chunk, buf), result) in window.chunks(ROWS).zip(&buffers).zip(results) {
            match result {
                Ok(len) => out
                    .write_all(&buf[..len])
                    .map_err(|e| encode_error(ValueWriteError::InvalidDataWrite(e).into()))?,
                // A fixed slice can fill up. Never publish a partial block.
                Err(ConfigForgeError::SerializeMessagePack {
                    source:
                        rmp_serde::encode::Error::InvalidValueWrite(
                            ValueWriteError::InvalidDataWrite(e)
                            | ValueWriteError::InvalidMarkerWrite(e),
                        ),
                }) if e.kind() == std::io::ErrorKind::WriteZero => write_rows(table, chunk, out)?,
                Err(e) => return Err(e),
            }
        }
    }
    Ok(())
}

fn write_rows(
    table: &ExportTableView<'_, '_>,
    rows: &[crate::data::ResolvedRow],
    out: &mut impl std::io::Write,
) -> Result<()> {
    for row in rows {
        if crate::data_artifact::can_borrow_row(table.meta, row) {
            write_fields(row.iter(), out).map_err(|e| encode_error(e.into()))?;
            continue;
        }
        rmp_serde::encode::write_named(
            out,
            &crate::data_artifact::collection_row(table.meta, row)?,
        )
        .map_err(encode_error)?;
    }
    Ok(())
}

// The named writer has checked the full shape before any bytes are sent.
// Write string tokens directly, retaining the normal conversion for builtins.
fn write_fields<'a>(
    fields: impl ExactSizeIterator<Item = (&'a str, &'a crate::data::ResolvedValue)>,
    out: &mut impl std::io::Write,
) -> std::result::Result<(), rmp::encode::ValueWriteError> {
    use crate::data::DataValue;
    use rmp::encode::{write_map_len, write_str};
    write_map_len(out, count(fields.len())?)?;
    for (key, field) in fields {
        write_str(out, key)?;
        match &field.value {
            DataValue::Struct(children) => write_fields(children.iter(), out)?,
            DataValue::Array(values) => write_elements(values, out)?,
            DataValue::Scalar(_) => write_str(out, &field.scalar_export_text().expect("scalar"))?,
            _ => unreachable!("validated named row"),
        }
    }
    Ok(())
}

fn count(len: usize) -> std::result::Result<u32, rmp::encode::ValueWriteError> {
    u32::try_from(len).map_err(|_| {
        rmp::encode::ValueWriteError::InvalidDataWrite(std::io::Error::new(
            std::io::ErrorKind::InvalidData,
            "MessagePack collection exceeds u32 length",
        ))
    })
}

fn write_elements(
    values: &[crate::data::ArrayElementValue],
    out: &mut impl std::io::Write,
) -> std::result::Result<(), rmp::encode::ValueWriteError> {
    use crate::data::DataValue;
    use rmp::encode::{write_array_len, write_str};
    write_array_len(out, count(values.len())?)?;
    for item in values {
        match &item.value {
            DataValue::Struct(children) => write_fields(children.iter(), out)?,
            DataValue::Array(children) => write_elements(children, out)?,
            DataValue::Scalar(_) => match &item.raw_value {
                Some(raw) => write_str(out, raw)?,
                None => write_str(out, &item.scalar_export_string().expect("scalar element"))?,
            },
            _ => unreachable!("validated named element"),
        }
    }
    Ok(())
}

impl ArtifactGenerator for MessagePackDataExporter {
    fn type_id(&self) -> &'static str {
        FORMAT
    }

    fn requirements(&self) -> GeneratorRequirements {
        GeneratorRequirements::batched_data()
    }

    fn plan_artifacts(&self, input: &GeneratorCommonInput<'_>) -> Result<Vec<std::path::PathBuf>> {
        input.reject_options("generator.messagepack")?;
        runtime_table_artifacts(&input.output, input.meta, &input.target_tags, self)
    }

    fn generate(
        &self,
        input: &crate::generator::GeneratorTaskInput<'_, '_>,
        sink: &ArtifactSink,
    ) -> Result<()> {
        input.common.reject_options("generator.messagepack")?;
        let input = input.data_input(self.type_id())?;
        export_runtime_data_to_sink(
            &input.common.output,
            input.common.meta,
            &input.common.target_tags,
            input.view,
            self,
            input.pool,
            sink,
        )
        .map(|_| ())
    }
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;

    use crate::{
        data::DataTable,
        data_artifact::RuntimeTableFormat,
        meta::{MetaModel, TargetTags},
    };

    use super::MessagePackDataExporter;

    #[test]
    fn parallel_nested_messages_match_serial_with_large_strings_and_short_writes() {
        let model=MetaModel::from_toml_str(r#"
            [[structs]]
            name="Child"
            fields=[{name="id",type="int"},{name="text",type="string"},{name="hidden",type="string",export=false},{name="costs",type="int[]"}]
            [[tables]]
            name="items"
            sources=[{path="items.csv"}]
            fields=[{name="id",type="int"},{name="list",type="Child[]"}]
        "#).unwrap();
        let linked = model.link().unwrap();
        let tags = TargetTags::empty();
        let rows = (0..4101)
            .map(|i| {
                let text = if i == 2081 {
                    "z".repeat(300_000)
                } else {
                    format!("row-{i}")
                };
                let mut row = crate::DataRow::from([("id".into(), format!("{i:06}"))]);
                if i % 3 != 0 {
                    row.insert(
                        "list".into(),
                        serde_json::json!([{"id":i,"text":text,"hidden":"no","costs":["007",i,-1]}]).to_string(),
                    );
                }
                row
            })
            .collect();
        let data = crate::DataSet::new(vec![DataTable::new("items", rows)]);
        let view = crate::TypedExportView::for_target(&linked, &data, &tags).unwrap();
        let table = view.table("items").unwrap();
        let expected = MessagePackDataExporter.test_bytes(table, &tags).unwrap();
        let mut bytes = Vec::new();
        let pool = rayon::ThreadPoolBuilder::new()
            .num_threads(3)
            .build()
            .unwrap();
        pool.install(|| super::write_blocks(table, &mut bytes, 4101, 3))
            .unwrap();
        assert_eq!(bytes.len(), expected.len());
        assert!(bytes == expected);
        let mut short = [0u8; 100];
        let error = pool
            .install(|| super::write_blocks(table, &mut short.as_mut_slice(), 4101, 3))
            .unwrap_err();
        assert!(matches!(
            error,
            crate::ConfigForgeError::SerializeMessagePack { .. }
        ));
    }

    #[test]
    fn preserves_expanded_struct_nested_map() {
        let meta = MetaModel::from_toml_str(
            r#"
                [[structs]]
                name = "Attributes"

                [[structs.fields]]
                name = "attack"
                type = "int"

                [[tables]]
                name = "characters"
                sources = [{ path = "characters.csv" }]

                [[tables.fields]]
                name = "attributes"
                type = "Attributes"
            "#,
        )
        .expect("meta should load");
        let linked = meta.link().expect("meta should link");
        let table_meta = linked.table("characters").expect("linked table");
        let table = DataTable::new(
            "characters",
            vec![BTreeMap::from([(
                "attributes.attack".to_owned(),
                "10".to_owned(),
            )])],
        );

        let value = serialize_and_decode(table_meta, &table);

        assert_eq!(value["rows"][0]["attributes"]["attack"], "10");
    }

    #[test]
    fn preserves_struct_nested_map() {
        let meta = MetaModel::from_toml_str(
            r#"
                [[structs]]
                name = "Reward"

                [[structs.fields]]
                name = "item_id"
                type = "string"

                [[structs.fields]]
                name = "count"
                type = "int"

                [[tables]]
                name = "items"
                sources = [{ path = "items.csv" }]

                [[tables.fields]]
                name = "reward"
                type = "Reward"
            "#,
        )
        .expect("meta should load");
        let linked = meta.link().expect("meta should link");
        let table_meta = linked.table("items").expect("linked table");
        let table = DataTable::new(
            "items",
            vec![BTreeMap::from([(
                "reward".to_owned(),
                r#"{"item_id":"coin","count":100}"#.to_owned(),
            )])],
        );

        let value = serialize_and_decode(table_meta, &table);

        assert_eq!(value["rows"][0]["reward"]["item_id"], "coin");
        assert_eq!(value["rows"][0]["reward"]["count"], "100");
    }

    #[test]
    fn preserves_object_table_shape_without_collection_envelope() {
        let meta = MetaModel::from_toml_str(
            r#"
                [[tables]]
                name = "game_config"
                kind = "object"
                sources = [{ path = "game_config.csv" }]

                [[tables.fields]]
                name = "max_level"
                type = "int"

                [[tables.fields]]
                name = "pvp_enabled"
                type = "bool"
            "#,
        )
        .expect("meta should load");
        let linked = meta.link().expect("meta should link");
        let table_meta = linked.table("game_config").expect("linked table");
        let table = DataTable::new(
            "game_config",
            vec![BTreeMap::from([
                ("max_level".to_owned(), "60".to_owned()),
                ("pvp_enabled".to_owned(), "true".to_owned()),
            ])],
        );

        let value = serialize_and_decode(table_meta, &table);

        assert_eq!(value["max_level"], "60");
        assert_eq!(value["pvp_enabled"], "true");
        assert!(value.get("rows").is_none());
        assert!(value.get("meta").is_none());
    }

    fn serialize_and_decode(
        table_meta: &crate::meta::LinkedTableMeta<'_>,
        table: &DataTable,
    ) -> serde_json::Value {
        let bytes = MessagePackDataExporter
            .test_bytes(
                &crate::data::ExportTableView::for_target(table_meta, table, &TargetTags::empty()),
                &TargetTags::empty(),
            )
            .expect("messagepack should serialize");
        rmp_serde::from_slice(&bytes).expect("messagepack should decode")
    }
}
