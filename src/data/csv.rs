// Copyright (c) 2026 ConfigForge contributors
// SPDX-License-Identifier: Apache-2.0

use std::{
    collections::{BTreeMap, BTreeSet},
    path::Path,
};

use crate::{
    ConfigForgeError, Diagnostic, DiagnosticLocation, DiagnosticSeverity, Result,
    diagnostic::code::{
        CF_DATA_DUPLICATE_HEADER, CF_DATA_SOURCE_READ_FAILED, CF_DATA_SOURCE_SCHEMA_INVALID,
    },
};

use super::{CellSourceInfo, DataTable, RowSourceInfo, RowSourceMetadata, SourceRole};

pub struct CsvDataReader;

impl CsvDataReader {
    pub fn read_table(name: impl Into<String>, path: &Path) -> Result<DataTable> {
        Self::read_table_with_layout(name, path, 1, 3)
    }

    pub fn read_table_with_layout(
        name: impl Into<String>,
        path: &Path,
        header_row: usize,
        data_start_row: usize,
    ) -> Result<DataTable> {
        Self::read_file(name.into(), path, path, header_row, data_start_row)
    }

    pub(super) fn planned(source: &super::DataSourcePlan, path: &Path) -> Result<DataTable> {
        Self::read_file(
            source.table_name.clone(),
            path,
            &source.path,
            source.header_row,
            source.data_start_row,
        )
    }

    fn read_file(
        name: String,
        path: &Path,
        location: &Path,
        header_row: usize,
        data_start_row: usize,
    ) -> Result<DataTable> {
        validate_csv_row_layout(path, header_row, data_start_row)?;
        let reader = csv::ReaderBuilder::new()
            .has_headers(false)
            .from_path(path)
            .map_err(|source| csv_read_error(path, source))?;
        Self::read_records(name, path, location, header_row, data_start_row, reader)
    }

    // Match read_records' CSV settings, logical record numbering and BOM
    // handling. Only a successfully validated full source can seed reuse.
    pub(crate) fn key_digests(
        source: &super::DataSourcePlan,
        bytes: &[u8],
        groups: &[BTreeSet<String>],
    ) -> Option<Vec<[u8; 32]>> {
        use sha2::{Digest, Sha256};
        if groups.is_empty() || source.header_row == 0 || source.data_start_row <= source.header_row
        {
            return None;
        }
        let mut reader = csv::ReaderBuilder::new()
            .has_headers(false)
            .from_reader(bytes);
        let mut row = csv::ByteRecord::new();
        for _ in 0..source.header_row {
            if !reader.read_byte_record(&mut row).ok()? {
                return None;
            }
        }
        let mut states = groups
            .iter()
            .map(|names| {
                let columns = names
                    .iter()
                    .map(|name| {
                        let mut matches = row
                            .iter()
                            .enumerate()
                            .filter(|(_, v)| *v == name.as_bytes());
                        let (index, _) = matches.next()?;
                        matches.next().is_none().then_some(index)
                    })
                    .collect::<Option<Vec<_>>>()?;
                Some((columns, Sha256::new()))
            })
            .collect::<Option<Vec<_>>>()?;
        let mut number = source.header_row;
        while reader.read_byte_record(&mut row).ok()? {
            number += 1;
            if number >= source.data_start_row {
                for (columns, hash) in &mut states {
                    for &col in columns.iter() {
                        let value = row.get(col)?;
                        hash.update((value.len() as u64).to_le_bytes());
                        hash.update(value);
                    }
                }
            }
        }
        Some(
            states
                .into_iter()
                .map(|(_, hash)| hash.finalize().into())
                .collect(),
        )
    }

    pub(super) fn snapshot(
        source: &super::DataSourcePlan,
        path: &Path,
        bytes: &[u8],
    ) -> Result<DataTable> {
        validate_csv_row_layout(path, source.header_row, source.data_start_row)?;
        let reader = csv::ReaderBuilder::new()
            .has_headers(false)
            .from_reader(bytes);
        Self::read_records(
            source.table_name.clone(),
            path,
            &source.path,
            source.header_row,
            source.data_start_row,
            reader,
        )
    }

    fn read_records(
        name: String,
        path: &Path,
        location: &Path,
        header_row: usize,
        data_start_row: usize,
        mut reader: csv::Reader<impl std::io::Read>,
    ) -> Result<DataTable> {
        let mut headers = None;
        let mut rows = Vec::new();
        let mut cell_sources = Vec::new();
        // Keep csv's field offsets and text buffer across records. Only
        // the values retained by the table need their own storage.
        let mut record = csv::StringRecord::new();
        let mut source_row_number = 0;
        while reader
            .read_record(&mut record)
            .map_err(|source| csv_read_error(path, source))?
        {
            source_row_number += 1;

            if source_row_number == header_row {
                let parsed_headers = record.iter().map(str::to_owned).collect::<Vec<_>>();
                if parsed_headers.is_empty() {
                    return Err(csv_schema_error(
                        path,
                        Some(header_row),
                        None,
                        format!("csv `{}` has no header row", path.display()),
                        "<empty>",
                        "non-empty CSV header row",
                    ));
                }
                validate_unique_headers(path, &parsed_headers)?;
                let layout = super::cell_sources::Header::new(
                    location,
                    None,
                    parsed_headers.iter().enumerate(),
                );
                headers = Some((
                    super::row::RowLayout::new(parsed_headers.into_iter()),
                    layout,
                ));
                continue;
            }

            if source_row_number < data_start_row {
                continue;
            }

            let (headers, layout) = headers.as_mut().ok_or_else(|| {
                csv_schema_error(
                    path,
                    Some(header_row),
                    None,
                    format!(
                        "csv `{}` has no header row at 1-based row {}",
                        path.display(),
                        header_row
                    ),
                    "<missing>",
                    "CSV header row before data rows",
                )
            })?;
            headers.push(
                &mut rows,
                record.iter().map(str::to_owned),
                record.as_slice().len(),
            );
            cell_sources.push(layout.row(source_row_number));
        }

        if headers.is_none() {
            return Err(csv_schema_error(
                path,
                Some(header_row),
                None,
                format!(
                    "csv `{}` has no header row at 1-based row {}",
                    path.display(),
                    header_row
                ),
                "<missing>",
                "CSV header row before data rows",
            ));
        }

        headers.unwrap().0.flush(&mut rows);
        // Every CSV record from data_start_row contributes one collection row.
        // Allocate the full source array once, after its exact length is known.
        let metadata = RowSourceMetadata::base(location, None);
        let row_sources = (0..rows.len())
            .map(|index| metadata.row(data_start_row + index))
            .collect();
        DataTable::from_source_rows(name, rows, row_sources, cell_sources)
    }

    pub fn read_object_table(
        name: impl Into<String>,
        path: &Path,
        fields: &[String],
    ) -> Result<DataTable> {
        Self::read_object_table_with_layout(name, path, fields, 1, 2)
    }

    pub fn read_object_table_with_layout(
        name: impl Into<String>,
        path: &Path,
        _fields: &[String],
        header_row: usize,
        data_start_row: usize,
    ) -> Result<DataTable> {
        validate_csv_row_layout(path, header_row, data_start_row)?;
        let table_name = name.into();
        let mut reader = csv::ReaderBuilder::new()
            .has_headers(false)
            .from_path(path)
            .map_err(|source| csv_read_error(path, source))?;

        let mut value_column_index = None;
        let mut row = BTreeMap::new();
        let mut row_cell_sources = BTreeMap::new();
        for (record_index, record) in reader.records().enumerate() {
            let row_number = record_index + 1;
            let record = record.map_err(|source| csv_read_error(path, source))?;

            if row_number == header_row {
                let headers = record.iter().map(str::to_owned).collect::<Vec<_>>();
                value_column_index = Some(validate_object_headers(path, &headers)?);
                continue;
            }

            if row_number < data_start_row {
                continue;
            }

            let value_column_index = value_column_index.ok_or_else(|| {
                csv_schema_error(
                    path,
                    Some(header_row),
                    None,
                    format!(
                        "csv `{}` has no header row at 1-based row {}",
                        path.display(),
                        header_row
                    ),
                    "<missing>",
                    "ObjectTable key/value CSV header row",
                )
            })?;

            if record.len() <= value_column_index {
                return Err(csv_schema_error(
                    path,
                    Some(row_number),
                    Some((value_column_index, "value")),
                    format!(
                        "csv `{}` object table `{}` row {} has no value column `{}`",
                        path.display(),
                        table_name,
                        row_number,
                        value_column_index + 1
                    ),
                    format!("{} columns", record.len()),
                    "ObjectTable value column",
                ));
            }
            let key = record.get(0).unwrap_or_default().trim();
            if key.is_empty() {
                return Err(csv_schema_error(
                    path,
                    Some(row_number),
                    Some((0, "key")),
                    format!(
                        "csv `{}` object table `{}` row {} has empty key",
                        path.display(),
                        table_name,
                        row_number
                    ),
                    "<empty>",
                    "non-empty ObjectTable key",
                ));
            }
            if row.contains_key(key) {
                return Err(csv_schema_error(
                    path,
                    Some(row_number),
                    Some((0, "key")),
                    format!(
                        "csv `{}` object table `{}` row {} duplicates key `{}`",
                        path.display(),
                        table_name,
                        row_number,
                        key
                    ),
                    key,
                    "unique ObjectTable key",
                ));
            }
            row.insert(
                key.to_owned(),
                record
                    .get(value_column_index)
                    .unwrap_or_default()
                    .to_owned(),
            );
            row_cell_sources.insert(
                key.to_owned(),
                CellSourceInfo {
                    source_sheet: None,
                    source_path: path.to_path_buf(),
                    source_row_number: row_number,
                    source_column_number: value_column_index + 1,
                    source_column_name: "value".to_owned(),
                    column_index: value_column_index,
                },
            );
        }

        if value_column_index.is_none() {
            return Err(csv_schema_error(
                path,
                Some(header_row),
                None,
                format!(
                    "csv `{}` has no header row at 1-based row {}",
                    path.display(),
                    header_row
                ),
                "<missing>",
                "ObjectTable key/value CSV header row",
            ));
        }

        let source_row_number = if row.is_empty() {
            header_row
        } else {
            data_start_row
        };
        DataTable::new_with_sources_and_cells(
            table_name,
            vec![row],
            vec![default_csv_row_source(path, source_row_number)],
            vec![row_cell_sources],
        )
    }
}

fn validate_csv_row_layout(path: &Path, header_row: usize, data_start_row: usize) -> Result<()> {
    if header_row == 0 {
        return Err(csv_schema_error(
            path,
            None,
            None,
            format!(
                "csv `{}` declares `header_row = 0`, but source row positions are 1-based",
                path.display()
            ),
            "header_row = 0",
            "1-based header_row",
        ));
    }
    if data_start_row == 0 {
        return Err(csv_schema_error(
            path,
            None,
            None,
            format!(
                "csv `{}` declares `data_start_row = 0`, but source row positions are 1-based",
                path.display()
            ),
            "data_start_row = 0",
            "1-based data_start_row",
        ));
    }
    if data_start_row <= header_row {
        return Err(csv_schema_error(
            path,
            Some(data_start_row),
            None,
            format!(
                "csv `{}` declares `data_start_row = {data_start_row}` before or at `header_row = {header_row}`; data rows must start after the header row",
                path.display()
            ),
            format!("data_start_row = {data_start_row}, header_row = {header_row}"),
            "data_start_row greater than header_row",
        ));
    }
    Ok(())
}

fn default_csv_row_source(path: &Path, source_row_number: usize) -> RowSourceInfo {
    RowSourceInfo {
        source_sheet: None,
        source_index: 0,
        source_path: path.to_path_buf(),
        source_row_number,
        fragments: Vec::new(),
        source_role: SourceRole::Base,
        replaces: None,
    }
}

fn validate_unique_headers(path: &Path, headers: &[String]) -> Result<()> {
    let mut seen = BTreeSet::new();
    for (column_index, header) in headers.iter().enumerate() {
        if !seen.insert(header.as_str()) {
            return Err(csv_duplicate_header_error(path, column_index, header));
        }
    }

    Ok(())
}

fn validate_object_headers(path: &Path, headers: &[String]) -> Result<usize> {
    if headers.len() != 2 && headers.len() != 3 {
        return Err(csv_schema_error(
            path,
            Some(1),
            None,
            format!(
                "csv `{}` object table header must contain either `key,value` or `key,title,value` columns",
                path.display()
            ),
            headers.join(","),
            "`key,value` or `key,title,value` header",
        ));
    }
    let key = headers[0].trim();
    let value_index = headers.len() - 1;
    let value = headers[value_index].trim();
    if key != "key" || value != "value" {
        return Err(csv_schema_error(
            path,
            Some(1),
            None,
            format!(
                "csv `{}` object table header must contain either `key,value` or `key,title,value` columns, got `{}`",
                path.display(),
                headers.join(",")
            ),
            headers.join(","),
            "`key,value` or `key,title,value` header",
        ));
    }
    Ok(value_index)
}

fn csv_read_error(path: &Path, source: csv::Error) -> ConfigForgeError {
    let source_row_number = source.position().map(|position| position.line() as usize);
    ConfigForgeError::from_diagnostic(
        Diagnostic::new(
            CF_DATA_SOURCE_READ_FAILED,
            DiagnosticSeverity::Error,
            format!("failed to read csv `{}`: {source}", path.display()),
            DiagnosticLocation {
                source_path: Some(path.to_path_buf()),
                source_row_number,
                ..DiagnosticLocation::default()
            },
        )
        .with_source("data.csv")
        .with_domain("data")
        .with_current_value(source.to_string())
        .with_expected("valid CSV source"),
    )
}

fn csv_schema_error(
    path: &Path,
    source_row_number: Option<usize>,
    column: Option<(usize, &str)>,
    message: String,
    current_value: impl Into<String>,
    expected: impl Into<String>,
) -> ConfigForgeError {
    let mut location = DiagnosticLocation {
        source_path: Some(path.to_path_buf()),
        source_row_number,
        ..DiagnosticLocation::default()
    };
    if let Some((column_index, column_name)) = column {
        location.column_index = Some(column_index);
        location.source_column_number = Some(column_index + 1);
        location.source_column_name = Some(column_name.to_owned());
    }
    ConfigForgeError::from_diagnostic(
        Diagnostic::new(
            CF_DATA_SOURCE_SCHEMA_INVALID,
            DiagnosticSeverity::Error,
            message,
            location,
        )
        .with_source("data.csv")
        .with_domain("data")
        .with_current_value(current_value)
        .with_expected(expected)
        .with_hint("Check source row layout and CSV header conventions."),
    )
}

fn csv_duplicate_header_error(path: &Path, column_index: usize, header: &str) -> ConfigForgeError {
    ConfigForgeError::from_diagnostic(
        Diagnostic::new(
            CF_DATA_DUPLICATE_HEADER,
            DiagnosticSeverity::Error,
            format!("csv `{}` has duplicate header `{header}`", path.display()),
            DiagnosticLocation {
                source_path: Some(path.to_path_buf()),
                source_row_number: Some(1),
                source_column_number: Some(column_index + 1),
                source_column_name: Some(header.to_owned()),
                column_index: Some(column_index),
                ..DiagnosticLocation::default()
            },
        )
        .with_source("data.csv")
        .with_domain("data")
        .with_current_value(header)
        .with_expected("unique CSV header name")
        .with_hint("Rename or remove duplicate CSV columns."),
    )
}
