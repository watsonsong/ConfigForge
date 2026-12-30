// Copyright (c) 2026 ConfigForge contributors
// SPDX-License-Identifier: Apache-2.0

use std::{
    collections::{BTreeMap, BTreeSet},
    fs::File,
    io::BufReader,
    path::{Path, PathBuf},
    sync::{Arc, Mutex},
};

use calamine::{Data, Reader, Xlsx};

use crate::{
    ConfigForgeError, Diagnostic, DiagnosticLocation, DiagnosticSeverity, Result,
    diagnostic::code::{
        CF_DATA_DUPLICATE_HEADER, CF_DATA_SOURCE_READ_FAILED, CF_DATA_SOURCE_SCHEMA_INVALID,
    },
};

use super::{DataSourceLayout, DataSourcePlan, DataTable, RowSourceMetadata};

mod fragment;
mod numeric;

type Workbook = Xlsx<BufReader<File>>;
type SharedWorkbook = Arc<Mutex<Option<Workbook>>>;
type LocatedCell = ((usize, usize), SheetCell);

// Scoped to one source-read operation so subsequent builds observe saved workbooks.
#[derive(Default)]
pub(super) struct WorkbookCache {
    workbooks: Mutex<BTreeMap<PathBuf, SharedWorkbook>>,
}

struct SheetCell {
    value: Data,
    formula: bool,
}

impl WorkbookCache {
    pub(super) fn read(&self, source: &DataSourcePlan, path: &Path) -> Result<DataTable> {
        let cache_key = std::fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf());
        let workbook = {
            let mut workbooks = self.workbooks.lock().expect("workbook cache lock poisoned");
            Arc::clone(workbooks.entry(cache_key).or_default())
        };
        {
            let mut workbook = workbook.lock().expect("workbook lock poisoned");
            if workbook.is_none() {
                *workbook =
                    Some(calamine::open_workbook(path).map_err(|error| {
                        read_error(source, path, source.sheet.as_deref(), error)
                    })?);
            }
            let workbook = workbook.as_mut().expect("workbook opened");
            read_sheet(workbook, source, path)
        }
    }
}

// Each immutable package is opened lazily at most once. Keep the error so
// concurrent sheet reads report it at their own planned source location.
enum SnapshotState {
    Bytes(Vec<u8>),
    Opened(Box<std::result::Result<Xlsx<std::io::Cursor<Vec<u8>>>, calamine::XlsxError>>),
}

pub(crate) struct WorkbookSnapshot {
    path: PathBuf,
    state: Mutex<SnapshotState>,
}

impl WorkbookSnapshot {
    pub(crate) fn new(path: PathBuf, bytes: Vec<u8>) -> Self {
        Self {
            path,
            state: Mutex::new(SnapshotState::Bytes(bytes)),
        }
    }

    pub(crate) fn read(&self, source: &DataSourcePlan) -> Result<DataTable> {
        let mut state = self.state.lock().expect("snapshot lock poisoned");
        if let SnapshotState::Bytes(bytes) = &mut *state {
            *state = SnapshotState::Opened(Box::new(Xlsx::new(std::io::Cursor::new(
                std::mem::take(bytes),
            ))));
        }
        let SnapshotState::Opened(result) = &mut *state else {
            unreachable!()
        };
        let book = result
            .as_mut()
            .as_mut()
            .map_err(|err| read_error(source, &self.path, source.sheet.as_deref(), err))?;
        read_sheet(book, source, &self.path)
    }
}

pub(super) fn workbook_reader<'a>(
    first: &DataSourcePlan,
    path: &'a Path,
    bytes: &'a [u8],
) -> Result<impl FnMut(&DataSourcePlan) -> Result<DataTable> + use<'a>> {
    let mut workbook = Xlsx::new(std::io::Cursor::new(bytes))
        .map_err(|error| read_error(first, path, first.sheet.as_deref(), error))?;
    Ok(move |source: &DataSourcePlan| read_sheet(&mut workbook, source, path))
}

pub(super) fn snapshot(source: &DataSourcePlan, path: &Path, bytes: &[u8]) -> Result<DataTable> {
    let mut workbook = Xlsx::new(std::io::Cursor::new(bytes))
        .map_err(|error| read_error(source, path, source.sheet.as_deref(), error))?;
    if let Some(table) = numeric::try_read(&mut workbook, source, path, bytes) {
        return Ok(table);
    }
    read_sheet(&mut workbook, source, path)
}

fn read_sheet<R: std::io::Read + std::io::Seek>(
    workbook: &mut Xlsx<R>,
    source: &DataSourcePlan,
    path: &Path,
) -> Result<DataTable> {
    let names = workbook.sheet_names();
    let sheet = match source.sheet.as_deref() {
        Some(sheet) if names.iter().any(|name| name == sheet) => sheet.to_owned(),
        None if names.len() == 1 => names[0].clone(),
        _ => {
            return Err(schema_error(
                source,
                path,
                source.sheet.as_deref(),
                None,
                None,
                format!(
                    "select an existing sheet explicitly when the workbook has multiple sheets; available sheets: {}",
                    names.join(", ")
                ),
            ));
        }
    };
    // Normal sheets are already in physical order. Only a backwards
    // or repeated coordinate needs sorting and last-write-wins handling.
    let mut needs_sort = false;
    loop {
        let mut reader = workbook
            .worksheet_cells_reader(&sheet)
            .map_err(|error| read_error(source, path, Some(&sheet), error))?;
        let mut failure = None;
        let mut input = std::iter::from_fn(|| {
            loop {
                let cell = match reader.next_cell_with_formula_metadata() {
                    Ok(Some(cell)) => cell,
                    Ok(None) => return None,
                    Err(error) => {
                        failure = Some(read_error(source, path, Some(&sheet), error));
                        return None;
                    }
                };
                let row = cell.pos.0 as usize + 1;
                if row == source.header_row || row >= source.data_start_row {
                    return Some((
                        (row, cell.pos.1 as usize),
                        SheetCell {
                            value: cell.value.into(),
                            formula: cell.formula.is_some(),
                        },
                    ));
                }
            }
        })
        .fuse();
        if needs_sort {
            let cells = input.collect::<BTreeMap<_, _>>();
            if let Some(error) = failure {
                return Err(error);
            }
            return read_table(source, path, &sheet, cells.into_iter());
        }
        let mut previous = None;
        let mut ordered = input
            .by_ref()
            .take_while(|(coord, _)| {
                if previous.replace(*coord).is_some_and(|old| old >= *coord) {
                    needs_sort = true;
                    return false;
                }
                true
            })
            .fuse();
        let result = read_table(source, path, &sheet, &mut ordered);
        // A malformed XML tail still takes precedence over schema errors.
        ordered.for_each(drop);
        if let Some(error) = failure {
            return Err(error);
        }
        if !needs_sort {
            return result;
        }
    }
}

fn read_table(
    source: &DataSourcePlan,
    path: &Path,
    sheet: &str,
    cells: impl Iterator<Item = LocatedCell>,
) -> Result<DataTable> {
    if source.header_row == 0 || source.data_start_row <= source.header_row {
        return Err(schema_error(
            source,
            path,
            Some(sheet),
            None,
            None,
            "header_row must be 1-based and data_start_row must follow it",
        ));
    }
    let mut headers = Vec::new();
    let mut seen = BTreeSet::new();
    let mut cells = cells.peekable();
    while let Some(((_, column), cell)) = cells.next_if(|((row, _), _)| *row == source.header_row) {
        let name = cell_text(source, path, sheet, source.header_row, column, cell)?;
        if name.trim().is_empty() {
            continue;
        }
        if !seen.insert(name.clone()) {
            let mut diagnostic = xlsx_diagnostic(
                source,
                path,
                Some(sheet),
                Some(source.header_row),
                Some(column),
                format!("duplicate XLSX header `{name}`"),
            );
            diagnostic.code = CF_DATA_DUPLICATE_HEADER.to_owned();
            return Err(ConfigForgeError::from_diagnostic(diagnostic));
        }
        headers.push((column, name));
    }
    if headers.is_empty() {
        return Err(schema_error(
            source,
            path,
            Some(sheet),
            Some(source.header_row),
            None,
            "missing non-empty XLSX header row",
        ));
    }
    let object = source.layout == DataSourceLayout::ObjectKeyValueRows;
    if object {
        let names = headers
            .iter()
            .map(|(_, name)| name.as_str())
            .collect::<Vec<_>>();
        if names != ["key", "value"] && names != ["key", "title", "value"] {
            return Err(schema_error(
                source,
                path,
                Some(sheet),
                Some(source.header_row),
                None,
                "ObjectTable headers must be key,value or key,title,value",
            ));
        }
    }
    if object {
        headers.retain(|(_, name)| name != "title");
    }
    let mut rows = Vec::new();
    let mut row_sources = Vec::new();
    let metadata = RowSourceMetadata::base(path, Some(sheet));
    let layout = super::cell_sources::Header::new(
        path,
        Some(sheet),
        headers.iter().map(|(i, name)| (*i, name)),
    );
    let mut row_layout = super::row::RowLayout::new(headers.iter().map(|(_, name)| name.clone()));
    let mut cell_sources = Vec::new();
    let mut object_row = BTreeMap::new();
    let mut object_cells = BTreeMap::new();
    let mut first_data_row = source.header_row;
    while let Some(&((row_number, _), _)) = cells.peek() {
        let mut values = Vec::with_capacity(headers.len());
        let mut present = false;
        while let Some(((_, column), cell)) = cells.next_if(|((row, _), _)| *row == row_number) {
            // Merge the ordered header and the sparse row. Unnamed columns
            // and ObjectTable titles must not contribute errors or presence.
            while values.len() < headers.len() && headers[values.len()].0 < column {
                values.push(String::new());
            }
            if values.len() < headers.len() && headers[values.len()].0 == column {
                let formula = cell.formula;
                let value = cell_text(source, path, sheet, row_number, column, cell)?;
                present |= formula || !value.is_empty();
                values.push(value);
            }
        }
        if !present {
            continue;
        }
        values.resize_with(headers.len(), String::new);
        if object {
            let key = values[0].trim().to_owned();
            if key.is_empty() || object_row.contains_key(&key) {
                return Err(schema_error(
                    source,
                    path,
                    Some(sheet),
                    Some(row_number),
                    Some(headers[0].0),
                    format!("ObjectTable key `{key}` must be non-empty and unique"),
                ));
            }
            if object_row.is_empty() {
                first_data_row = row_number;
            }
            object_row.insert(
                key.to_owned(),
                values.pop().expect("value header validated"),
            );
            object_cells.insert(
                key.to_owned(),
                layout.cell(row_number, "value", headers[1].0),
            );
        } else {
            let bytes = values.iter().map(String::len).sum();
            row_layout.push(&mut rows, values.into_iter(), bytes);
            row_sources.push(metadata.row(row_number));
            cell_sources.push(layout.row(row_number));
        }
    }
    row_layout.flush(&mut rows);
    if object {
        rows.push(object_row.into());
        row_sources.push(metadata.row(first_data_row));
        cell_sources.push(object_cells.into());
    }
    DataTable::from_source_rows(&source.table_name, rows, row_sources, cell_sources)
}

fn cell_text(
    source: &DataSourcePlan,
    path: &Path,
    sheet: &str,
    row: usize,
    column: usize,
    cell: SheetCell,
) -> Result<String> {
    let value = match cell.value {
        Data::Empty if cell.formula => {
            return Err(schema_error(
                source,
                path,
                Some(sheet),
                Some(row),
                Some(column),
                "formula has no cached value; recalculate and save the workbook before exporting",
            ));
        }
        Data::Empty => String::new(),
        Data::String(value) => value,
        Data::Bool(value) => value.to_string(),
        Data::Int(value) => value.to_string(),
        Data::Float(value) if value.is_finite() => {
            // Numeric XLSX cells arrive as floats even for small IDs. Only
            // use integer formatting for an exact round-trip, including sign.
            let integer = value as i32;
            if f64::from(integer).to_bits() == value.to_bits() {
                integer.to_string()
            } else {
                value.to_string()
            }
        }
        value => {
            return Err(schema_error(
                source,
                path,
                Some(sheet),
                Some(row),
                Some(column),
                format!(
                    "unsupported XLSX cell value `{value}`; use text for dates/durations and fix Excel errors"
                ),
            ));
        }
    };
    Ok(value)
}

fn xlsx_diagnostic(
    source: &DataSourcePlan,
    path: &Path,
    sheet: Option<&str>,
    row: Option<usize>,
    column: Option<usize>,
    message: impl Into<String>,
) -> Diagnostic {
    let location = DiagnosticLocation {
        source_path: Some(path.to_path_buf()),
        source_sheet: sheet.map(str::to_owned),
        table: Some(source.table_name.clone()),
        source_row_number: row,
        source_column_number: column.map(|column| column + 1),
        column_index: column,
        ..DiagnosticLocation::default()
    };
    Diagnostic::new(CF_DATA_SOURCE_SCHEMA_INVALID, DiagnosticSeverity::Error, message, location)
        .with_source("data.xlsx")
        .with_domain("data")
        .with_expected("valid XLSX source with an unambiguous sheet and supported cell values")
        .with_hint("Check sheet/header/data row settings; recalculate and save formulas in a spreadsheet editor.")
}

fn schema_error(
    source: &DataSourcePlan,
    path: &Path,
    sheet: Option<&str>,
    row: Option<usize>,
    column: Option<usize>,
    message: impl Into<String>,
) -> ConfigForgeError {
    ConfigForgeError::from_diagnostic(xlsx_diagnostic(source, path, sheet, row, column, message))
}

fn read_error(
    source: &DataSourcePlan,
    path: &Path,
    sheet: Option<&str>,
    error: impl std::fmt::Display,
) -> ConfigForgeError {
    let mut diagnostic = xlsx_diagnostic(
        source,
        path,
        sheet,
        None,
        None,
        format!("failed to read XLSX: {error}"),
    );
    diagnostic.code = CF_DATA_SOURCE_READ_FAILED.to_owned();
    ConfigForgeError::from_diagnostic(diagnostic)
}

#[cfg(test)]
mod tests;
