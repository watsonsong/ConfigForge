// Copyright (c) 2026 ConfigForge contributors
// SPDX-License-Identifier: Apache-2.0

use std::{
    collections::BTreeMap,
    ops::{Deref, DerefMut},
    path::{Path, PathBuf},
    sync::{Arc, OnceLock},
};

use super::CellSourceInfo;

type Cells = BTreeMap<String, CellSourceInfo>;

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Header(Arc<SourceColumns>);

#[derive(Debug, PartialEq, Eq)]
struct SourceColumns {
    path: PathBuf,
    columns: Arc<Columns>,
}

#[derive(Debug, PartialEq, Eq)]
struct Columns {
    sheet: Option<String>,
    indices: BTreeMap<String, usize>,
}

impl Header {
    pub(super) fn new<'a>(
        path: &Path,
        sheet: Option<&str>,
        columns: impl Iterator<Item = (usize, &'a String)>,
    ) -> Self {
        Self(Arc::new(SourceColumns {
            path: path.to_owned(),
            columns: Arc::new(Columns {
                sheet: sheet.map(str::to_owned),
                indices: columns.map(|(i, name)| (name.clone(), i)).collect(),
            }),
        }))
    }

    pub(super) fn row(&self, number: usize) -> CellSourceRow {
        CellSourceRow {
            shared: Some((self.clone(), number)),
            cells: OnceLock::new(),
        }
    }

    pub(super) fn cell(&self, number: usize, name: &str, index: usize) -> CellSourceInfo {
        CellSourceInfo {
            source_path: self.0.path.clone(),
            source_sheet: self.0.columns.sheet.clone(),
            source_row_number: number,
            source_column_number: index + 1,
            source_column_name: name.to_owned(),
            column_index: index,
        }
    }
}

/// Collection rows share physical columns. Explicit maps retain per-key ObjectTable locations.
#[derive(Clone, Debug)]
pub struct CellSourceRow {
    shared: Option<(Header, usize)>,
    // Most collection rows never materialize a map. Keep only one pointer
    // in that slot and detach a cached map only when a caller edits it.
    cells: OnceLock<Arc<Cells>>,
}

impl CellSourceRow {
    pub(super) fn retag(&mut self, path: &Path, last: &mut Option<Header>) {
        if let Some((header, _)) = &mut self.shared {
            // One cache per physical input. A reader can also supply rows
            // with differing headers or explicit maps.
            if last
                .as_ref()
                .is_none_or(|h| !Arc::ptr_eq(&h.0.columns, &header.0.columns))
            {
                *last = Some(Header(Arc::new(SourceColumns {
                    path: path.to_owned(),
                    columns: header.0.columns.clone(),
                })));
            }
            header.clone_from(last.as_ref().unwrap());
            self.cells.take();
        } else {
            for cell in self.values_mut() {
                cell.source_path = path.to_owned();
            }
        }
    }

    // Diagnostics only need one column, even on wide tables.
    pub(super) fn location(&self, name: &str) -> Option<CellSourceInfo> {
        if let Some((header, number)) = &self.shared {
            let index = *header.0.columns.indices.get(name)?;
            Some(header.cell(*number, name, index))
        } else {
            self.get(name).cloned()
        }
    }
}

impl From<Cells> for CellSourceRow {
    fn from(cells: Cells) -> Self {
        Self {
            shared: None,
            cells: OnceLock::from(Arc::new(cells)),
        }
    }
}

impl Default for CellSourceRow {
    fn default() -> Self {
        Cells::new().into()
    }
}

// Preserve borrowed map access for callers of DataTable::cell_source.
impl Deref for CellSourceRow {
    type Target = Cells;
    fn deref(&self) -> &Cells {
        self.cells.get_or_init(|| {
            let (header, number) = self
                .shared
                .as_ref()
                .expect("explicit cells are initialized");
            Arc::new(
                header
                    .0
                    .columns
                    .indices
                    .iter()
                    .map(|(name, index)| (name.clone(), header.cell(*number, name, *index)))
                    .collect(),
            )
        })
    }
}

impl DerefMut for CellSourceRow {
    fn deref_mut(&mut self) -> &mut Cells {
        let _ = self.deref();
        self.shared = None;
        Arc::make_mut(self.cells.get_mut().expect("cell map initialized"))
    }
}

impl PartialEq for CellSourceRow {
    fn eq(&self, other: &Self) -> bool {
        match (&self.shared, &other.shared) {
            (Some(a), Some(b)) => a == b,
            _ => self.deref() == other.deref(),
        }
    }
}
impl Eq for CellSourceRow {}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        DiagnosticLocation,
        data::{DataRow, DataTable},
    };

    #[test]
    fn nested_diagnostic_uses_physical_column_without_expanding_the_row() {
        let names = ["id".to_owned(), "items".to_owned()];
        let header = Header::new(
            Path::new("input.xlsx"),
            Some("Shop"),
            [(1, &names[0]), (7, &names[1])].into_iter(),
        );
        let mut table = DataTable::new("Shop", vec![DataRow::new(); 2]);
        table.cell_sources = vec![header.row(5), header.row(18)];
        let mut location = DiagnosticLocation {
            field: Some("items[2].price".into()),
            ..Default::default()
        };
        table.enrich_location(1, &mut location);
        assert_eq!(location.source_sheet.as_deref(), Some("Shop"));
        assert_eq!(location.source_column_number, Some(8));
        assert_eq!(location.column_index, Some(7));
        assert_eq!(location.source_row_number, Some(18));
        assert_eq!(location.source_column_name.as_deref(), Some("items"));
        assert!(
            table
                .cell_sources
                .iter()
                .all(|row| row.cells.get().is_none())
        );
        assert_eq!(table.cell_source(1, "items").unwrap().source_row_number, 18);
        assert!(table.cell_sources[0].cells.get().is_none());
    }

    #[test]
    fn editing_a_cloned_map_preserves_cached_and_explicit_locations() {
        let names = ["item".to_owned()];
        let header = Header::new(Path::new("items.csv"), None, names.iter().enumerate());
        let original = header.row(4);
        let _ = original["item"].source_row_number;
        let mut edited = original.clone();
        edited.get_mut("item").unwrap().source_row_number = 7;
        assert_eq!(original["item"].source_row_number, 4);
        assert_eq!(edited["item"].source_row_number, 7);
        let mut copy = edited.clone();
        copy.retag(Path::new("other.csv"), &mut None);
        assert_eq!(edited["item"].source_path, Path::new("items.csv"));
        assert_eq!(copy["item"].source_path, Path::new("other.csv"));
    }

    #[test]
    fn retag_shares_only_matching_column_layouts() {
        let field = String::from("id");
        let absolute = Path::new("physical");
        let relative = Path::new("planned");
        let first = Header::new(absolute, None, [(0, &field)].into_iter());
        let second = Header::new(absolute, None, [(5, &field)].into_iter());
        let mut rows = [first.row(1), first.row(2), second.row(3)];
        let mut cache = None;
        for row in &mut rows {
            row.retag(relative, &mut cache);
        }
        assert!(Arc::ptr_eq(
            &rows[0].shared.as_ref().unwrap().0.0,
            &rows[1].shared.as_ref().unwrap().0.0
        ));
        assert_eq!(rows[1]["id"].source_column_number, 1);
        assert_eq!(rows[2]["id"].source_column_number, 6);
        assert_eq!(rows[2]["id"].source_path, relative);
    }

    #[test]
    fn retag_invalidates_cached_paths_and_mutation_detaches_one_row() {
        let names = ["id".to_owned()];
        let header = Header::new(Path::new("abs.csv"), None, names.iter().enumerate());
        let mut row = header.row(4);
        let original = row.clone();
        assert_eq!(row["id"].source_path, Path::new("abs.csv"));
        assert_eq!(row, original);
        row.retag(Path::new("relative.csv"), &mut None);
        assert_eq!(row["id"].source_path, Path::new("relative.csv"));
        assert_eq!(original["id"].source_path, Path::new("abs.csv"));
        let mut explicit = CellSourceRow::from(original.deref().clone());
        explicit.retag(Path::new("relative.csv"), &mut None);
        assert_eq!(row, explicit);
        row.remove("id");
        assert!(row.location("id").is_none());
        assert!(original.location("id").is_some());
    }
}
