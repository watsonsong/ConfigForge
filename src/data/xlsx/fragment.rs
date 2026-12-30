// Copyright (c) 2026 ConfigForge contributors
// SPDX-License-Identifier: Apache-2.0

//! An index into the current worksheet bytes, never a copy of the cell text.
//! The build layer binds it to the package, reader version and read plan.
use super::{DataSourcePlan, DataTable, RowSourceMetadata, SnapshotState, WorkbookSnapshot};
use crate::data::{cell_sources::Header, row::RowLayout};
use std::{
    collections::BTreeSet,
    io::{Cursor, Read},
};

const LIMIT: usize = 256 * 1024;
const CELLS: usize = 4096;

#[derive(serde::Serialize, serde::Deserialize)]
struct Index {
    columns: Vec<usize>,
    rows: Vec<usize>,
    spans: Vec<(usize, usize)>,
}

impl WorkbookSnapshot {
    // Only use the conventional first sheet as a byte dictionary. Even if a
    // workbook maps the requested sheet elsewhere, encode must find *all*
    // validated strings verbatim in order, or discard the entire index.
    pub(crate) fn fragment_xml(&self) -> Option<String> {
        let state = self.state.lock().expect("snapshot lock poisoned");
        let SnapshotState::Bytes(bytes) = &*state else {
            return None;
        };
        let mut archive = zip::ZipArchive::new(Cursor::new(bytes)).ok()?;
        let file = archive.by_name("xl/worksheets/sheet1.xml").ok()?;
        if file.size() > LIMIT as u64 {
            return None;
        }
        let mut xml = String::new();
        file.take(LIMIT as u64 + 1).read_to_string(&mut xml).ok()?;
        (xml.len() <= LIMIT).then_some(xml)
    }

    pub(crate) fn index_fragment(xml: &str, table: &DataTable) -> Option<String> {
        let first = table.rows.first()?;
        if first.is_empty() || first.len().checked_mul(table.rows.len() + 1)? > CELLS {
            return None;
        }
        let mut header = table
            .cell_sources
            .first()?
            .values()
            .map(|cell| (cell.column_index, &cell.source_column_name))
            .collect::<Vec<_>>();
        header.sort_unstable();
        let mut spans = Vec::new();
        let mut pos = 0;
        let mut record = |text: &str| -> Option<()> {
            pos += xml[pos..].find(text)?;
            spans.push((pos, text.len()));
            pos += text.len();
            Some(())
        };
        for (_, name) in &header {
            record(name)?;
        }
        for row in &table.rows {
            for (_, name) in &header {
                record(row.get(name)?)?;
            }
        }
        let index = Index {
            columns: header.into_iter().map(|(i, _)| i).collect(),
            rows: table
                .row_sources
                .iter()
                .map(|r| r.source_row_number)
                .collect(),
            spans,
        };
        serde_json::to_string(&index).ok()
    }

    pub(crate) fn read_fragment(
        &self,
        source: &DataSourcePlan,
        xml: &str,
        text: &str,
    ) -> Option<DataTable> {
        let index: Index = serde_json::from_str(text).ok()?;
        let width = index.columns.len();
        if width == 0
            || index.rows.is_empty()
            || index.spans.len() > CELLS
            || width.checked_mul(index.rows.len() + 1)? != index.spans.len()
            || !index.columns.windows(2).all(|w| w[0] < w[1])
            || *index.columns.last()? >= 16384
            || !index.rows.windows(2).all(|w| w[0] < w[1])
            || index.rows[0] < source.data_start_row
            || *index.rows.last()? > 1048576
        {
            return None;
        }
        let mut cursor = 0;
        let mut spans = index.spans.into_iter();
        let mut value = || {
            let (start, len) = spans.next()?;
            if start < cursor {
                return None;
            }
            cursor = start.checked_add(len)?;
            Some(xml.get(start..cursor)?.to_owned())
        };
        let names = (0..width).map(|_| value()).collect::<Option<Vec<_>>>()?;
        if names.iter().any(|n| n.trim().is_empty())
            || names.iter().collect::<BTreeSet<_>>().len() != width
        {
            return None;
        }
        let sheet = Some(source.sheet.as_deref()?);
        let metadata = RowSourceMetadata::base(&self.path, sheet);
        let header = Header::new(&self.path, sheet, index.columns.into_iter().zip(&names));
        let mut layout = RowLayout::new(names.into_iter());
        let mut rows = Vec::new();
        for _ in &index.rows {
            let values = (0..width).map(|_| value()).collect::<Option<Vec<_>>>()?;
            let bytes = values.iter().map(String::len).sum();
            layout.push(&mut rows, values.into_iter(), bytes);
        }
        layout.flush(&mut rows);
        DataTable::from_source_rows(
            &source.table_name,
            rows,
            index.rows.iter().map(|&r| metadata.row(r)).collect(),
            index.rows.iter().map(|&r| header.row(r)).collect(),
        )
        .ok()
    }
}
