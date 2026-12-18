// Copyright (c) 2026 ConfigForge contributors
// SPDX-License-Identifier: Apache-2.0

use std::{
    collections::{BTreeMap, HashMap},
    path::PathBuf,
};

use crate::{ConfigForgeError, Result, diagnostic::code::CF_DATA_SOURCE_SCHEMA_INVALID};

use super::{CellSourceRow, DataRow, RowSource, RowSourceMetadata, data_diagnostic_error};

// Sorted source row indices per path, only for defaults materialized by normalization.
pub(crate) type DefaultRows = BTreeMap<String, Vec<usize>>;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DataSet {
    pub tables: Vec<DataTable>,
    table_index: HashMap<String, usize>,
    pub(crate) default_rows: HashMap<String, DefaultRows>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DataTable {
    pub name: String,
    pub rows: Vec<DataRow>,
    pub row_sources: Vec<RowSource>,
    pub cell_sources: Vec<CellSourceRow>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RawSourceData {
    data_set: DataSet,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RowSourceInfo {
    pub source_index: usize,
    pub source_sheet: Option<String>,
    pub source_path: PathBuf,
    pub source_row_number: usize,
    pub fragments: Vec<String>,
    pub source_role: SourceRole,
    pub replaces: Option<RowSourceTrace>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CellSourceInfo {
    pub source_sheet: Option<String>,
    pub source_path: PathBuf,
    pub source_row_number: usize,
    pub source_column_number: usize,
    pub source_column_name: String,
    pub column_index: usize,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum SourceRole {
    Base,
    Override,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RowSourceTrace {
    pub source_index: usize,
    pub source_sheet: Option<String>,
    pub source_path: PathBuf,
    pub source_row_number: usize,
}

impl RowSourceInfo {
    pub fn trace(&self) -> RowSourceTrace {
        RowSourceTrace {
            source_sheet: self.source_sheet.clone(),
            source_index: self.source_index,
            source_path: self.source_path.clone(),
            source_row_number: self.source_row_number,
        }
    }
}

impl DataSet {
    pub fn new(tables: Vec<DataTable>) -> Self {
        Self::try_new(tables).expect("data set should not contain duplicate table names")
    }

    pub fn try_new(tables: Vec<DataTable>) -> Result<Self> {
        let mut table_index = HashMap::new();
        for (index, table) in tables.iter().enumerate() {
            if table_index.insert(table.name.clone(), index).is_some() {
                return Err(data_model_error(
                    format!("data set declares duplicate table `{}`", table.name),
                    &table.name,
                    "unique table names in data set",
                    "Check source read planning and merged source table names.",
                ));
            }
        }

        Ok(Self {
            tables,
            table_index,
            default_rows: HashMap::new(),
        })
    }

    pub fn has_duplicate_table_names(tables: &[DataTable]) -> bool {
        let table_index = tables
            .iter()
            .map(|table| table.name.as_str())
            .collect::<std::collections::HashSet<_>>();
        table_index.len() != tables.len()
    }

    pub fn table(&self, name: &str) -> Option<&DataTable> {
        self.table_index
            .get(name)
            .and_then(|index| self.tables.get(*index))
    }

    pub fn tables(&self) -> &[DataTable] {
        &self.tables
    }
}

impl RawSourceData {
    pub fn new(data_set: DataSet) -> Self {
        Self { data_set }
    }

    pub fn as_data_set(&self) -> &DataSet {
        &self.data_set
    }

    pub fn into_data_set(self) -> DataSet {
        self.data_set
    }
}

impl DataTable {
    pub fn new(name: impl Into<String>, rows: Vec<impl Into<DataRow>>) -> Self {
        let rows = rows.into_iter().map(Into::into).collect::<Vec<_>>();
        let row_sources = default_row_sources(rows.len());
        let cell_sources = default_cell_sources(rows.len());
        Self {
            name: name.into(),
            rows,
            row_sources,
            cell_sources,
        }
    }

    pub fn new_with_sources(
        name: impl Into<String>,
        rows: Vec<impl Into<DataRow>>,
        row_sources: Vec<RowSourceInfo>,
    ) -> Result<Self> {
        let name = name.into();
        if rows.len() != row_sources.len() {
            return Err(row_source_count_error(&name, rows.len(), row_sources.len()));
        }
        Self::new_with_sources_and_cells(name, rows, row_sources, Vec::new())
    }

    pub fn new_with_sources_and_cells(
        name: impl Into<String>,
        rows: Vec<impl Into<DataRow>>,
        row_sources: Vec<RowSourceInfo>,
        cell_sources: Vec<BTreeMap<String, CellSourceInfo>>,
    ) -> Result<Self> {
        Self::from_source_rows(
            name,
            rows.into_iter().map(Into::into).collect(),
            RowSource::from_infos(row_sources),
            cell_sources.into_iter().map(Into::into).collect(),
        )
    }

    pub(super) fn from_source_rows(
        name: impl Into<String>,
        rows: Vec<DataRow>,
        row_sources: Vec<RowSource>,
        cell_sources: Vec<CellSourceRow>,
    ) -> Result<Self> {
        let name = name.into();
        if rows.len() != row_sources.len() {
            return Err(row_source_count_error(&name, rows.len(), row_sources.len()));
        }
        if !cell_sources.is_empty() && rows.len() != cell_sources.len() {
            return Err(data_model_error(
                format!(
                    "table `{}` has {} rows but {} cell source records",
                    name,
                    rows.len(),
                    cell_sources.len()
                ),
                format!("{} rows / {} cell sources", rows.len(), cell_sources.len()),
                "one cell source record per data row",
                "Fix source reader cell source tracking to match loaded rows.",
            ));
        }
        let cell_sources = if cell_sources.is_empty() {
            default_cell_sources(rows.len())
        } else {
            cell_sources
        };
        Ok(Self {
            name,
            rows,
            row_sources,
            cell_sources,
        })
    }

    pub fn row_source(&self, row_index: usize) -> Option<&RowSource> {
        self.row_sources.get(row_index)
    }

    pub fn cell_source(&self, row_index: usize, field: &str) -> Option<&CellSourceInfo> {
        self.cell_sources
            .get(row_index)
            .and_then(|sources| sources.get(field))
    }

    pub(crate) fn enrich_location(
        &self,
        row_index: usize,
        location: &mut crate::DiagnosticLocation,
    ) {
        if let Some(source) = self.row_source(row_index) {
            location.source_path = Some(source.source_path.clone());
            location.source_sheet = source.source_sheet.clone();
            location.source_row_number = Some(source.source_row_number);
        }
        let cell = location.field.as_deref().and_then(|field| {
            let sources = self.cell_sources.get(row_index)?;
            // Mixed-layout files can have empty expanded columns next to a populated JSON cell.
            if field.contains('[')
                && let Some(row) = self.rows.get(row_index)
                && let Some(source) = field.rmatch_indices(['.', '[']).find_map(|(end, _)| {
                    let parent = &field[..end];
                    row.get(parent)
                        .filter(|s| !s.trim().is_empty())
                        .and_then(|_| sources.location(parent))
                })
            {
                return Some(source);
            }
            sources.location(field).or_else(|| {
                field
                    .rmatch_indices(['.', '['])
                    .find_map(|(end, _)| sources.location(&field[..end]))
            })
        });
        if let Some(source) = cell {
            location.source_path = Some(source.source_path);
            location.source_sheet = source.source_sheet;
            location.source_row_number = Some(source.source_row_number);
            location.source_column_number = Some(source.source_column_number);
            location.source_column_name = Some(source.source_column_name);
            location.column_index = Some(source.column_index);
        }
    }

    pub(crate) fn enrich_error_location(
        &self,
        row_index: usize,
        mut error: ConfigForgeError,
    ) -> ConfigForgeError {
        if let ConfigForgeError::ValidationReport(report) = &mut error {
            for diagnostic in &mut report.diagnostics {
                diagnostic.location.row_index = Some(row_index);
                self.enrich_location(row_index, &mut diagnostic.location);
            }
        }
        error
    }

    pub fn row_count(&self) -> usize {
        self.rows.len()
    }

    pub fn is_empty(&self) -> bool {
        self.rows.is_empty()
    }
}

fn default_row_sources(row_count: usize) -> Vec<RowSource> {
    let metadata = RowSourceMetadata::base(std::path::Path::new("<memory>"), None);
    (1..=row_count).map(|number| metadata.row(number)).collect()
}

fn default_cell_sources(row_count: usize) -> Vec<CellSourceRow> {
    vec![CellSourceRow::default(); row_count]
}

fn row_source_count_error(
    table_name: &str,
    row_count: usize,
    source_count: usize,
) -> ConfigForgeError {
    data_model_error(
        format!("table `{table_name}` has {row_count} rows but {source_count} row source records"),
        format!("{row_count} rows / {source_count} row sources"),
        "one row source record per data row",
        "Fix source reader row source tracking to match loaded rows.",
    )
}

fn data_model_error(
    message: String,
    current: impl Into<String>,
    expected: impl Into<String>,
    hint: impl Into<String>,
) -> ConfigForgeError {
    data_diagnostic_error(
        CF_DATA_SOURCE_SCHEMA_INVALID,
        "data.model",
        message,
        current,
        expected,
        hint,
    )
}
