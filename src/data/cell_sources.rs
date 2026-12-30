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
pub(super) struct Header {
    path: Arc<PathBuf>,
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
        Self {
            path: Arc::new(path.to_owned()),
            columns: Arc::new(Columns {
                sheet: sheet.map(str::to_owned),
                indices: columns.map(|(i, name)| (name.clone(), i)).collect(),
            }),
        }
    }

    pub(super) fn row(&self, number: usize) -> CellSourceRow {
        CellSourceRow {
            shared: Some((self.clone(), number)),
            cells: OnceLock::new(),
        }
    }

    pub(super) fn cell(&self, number: usize, name: &str, index: usize) -> CellSourceInfo {
        CellSourceInfo {
            source_path: (*self.path).clone(),
            source_sheet: self.columns.sheet.clone(),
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
    pub(super) fn retag(&mut self, path: &Arc<PathBuf>) {
        if let Some((header, _)) = &mut self.shared {
            header.path = path.clone();
            self.cells.take();
        } else {
            for cell in self.values_mut() {
                cell.source_path.clone_from(path);
            }
        }
    }

    // Diagnostics only need one column, even on wide tables.
    pub(super) fn location(&self, name: &str) -> Option<CellSourceInfo> {
        if let Some((header, number)) = &self.shared {
            let index = *header.columns.indices.get(name)?;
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
        copy.retag(&Arc::new("other.csv".into()));
        assert_eq!(edited["item"].source_path, Path::new("items.csv"));
        assert_eq!(copy["item"].source_path, Path::new("other.csv"));
    }

    #[test]
    fn retag_invalidates_cached_paths_and_mutation_detaches_one_row() {
        let names = ["id".to_owned()];
        let header = Header::new(Path::new("abs.csv"), None, names.iter().enumerate());
        let mut row = header.row(4);
        let original = row.clone();
        assert_eq!(row["id"].source_path, Path::new("abs.csv"));
        assert_eq!(row, original);
        row.retag(&Arc::new("relative.csv".into()));
        assert_eq!(row["id"].source_path, Path::new("relative.csv"));
        assert_eq!(original["id"].source_path, Path::new("abs.csv"));
        let mut explicit = CellSourceRow::from(original.deref().clone());
        explicit.retag(&Arc::new("relative.csv".into()));
        assert_eq!(row, explicit);
        row.remove("id");
        assert!(row.location("id").is_none());
        assert!(original.location("id").is_some());
    }
}
