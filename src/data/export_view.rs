// Copyright (c) 2026 ConfigForge contributors
// SPDX-License-Identifier: Apache-2.0

use std::collections::{BTreeMap, BTreeSet};

use crate::{
    ConfigForgeError, Result,
    data::{
        CellSourceInfo, DataResolver, DataSet, DataTable, DataValue, ResolvedRow, ResolvedTable,
        ResolvedValue, ScalarValue, ValueSourceTrace, source_path::parse_list_element_path,
    },
    diagnostic::{DiagnosticLocation, code::CF_DATA_SOURCE_SCHEMA_INVALID},
    meta::{LinkedMetaModel, LinkedTableMeta, TargetTags},
};

use rayon::prelude::*;

/// One resolution per selected table. A failed table retains its diagnostic so
/// validation can still inspect unrelated fields before the export gate.
pub struct TypedExportView<'meta, 'data> {
    pub tables: Vec<ExportTableView<'meta, 'data>>,
}

impl<'meta, 'data> TypedExportView<'meta, 'data> {
    pub fn full(meta: &'meta LinkedMetaModel<'meta>, data_set: &'data DataSet) -> Self {
        Self::full_with_pool(meta, data_set, None)
    }

    pub(crate) fn full_with_pool(
        meta: &'meta LinkedMetaModel<'meta>,
        data_set: &'data DataSet,
        pool: Option<&rayon::ThreadPool>,
    ) -> Self {
        let prepare = |table_meta: &'meta LinkedTableMeta<'meta>| {
            data_set.table(&table_meta.meta.name).map(|table| {
                ExportTableView::full(table_meta, table).with_default_sources(data_set)
            })
        };
        let tables = match pool {
            Some(pool) => pool.install(|| meta.tables.par_iter().filter_map(prepare).collect()),
            None => meta.tables.iter().filter_map(prepare).collect(),
        };
        Self { tables }
    }

    pub fn for_target(
        meta: &'meta LinkedMetaModel<'meta>,
        data_set: &'data DataSet,
        target_tags: &TargetTags,
    ) -> Result<Self> {
        let mut tables = Vec::new();
        for table_meta in &meta.tables {
            if let Some(table_view) =
                target_table_view(table_meta, data_set, target_tags, None, false)?
            {
                tables.push(table_view);
            }
        }

        Ok(Self { tables })
    }

    pub fn for_target_with_pool(
        meta: &'meta LinkedMetaModel<'meta>,
        data_set: &'data DataSet,
        target_tags: &TargetTags,
        pool: &rayon::ThreadPool,
    ) -> Result<Self> {
        Self::prepare_target(meta, data_set, target_tags, pool, None)
    }

    pub(crate) fn prepare_target(
        meta: &'meta LinkedMetaModel<'meta>,
        data_set: &'data DataSet,
        target_tags: &TargetTags,
        pool: &rayon::ThreadPool,
        check_batch: Option<&BatchCheck>,
    ) -> Result<Self> {
        // Use spare workers within large tables only when table-level
        // parallelism alone cannot occupy the configured build pool.
        let split_rows = pool.current_num_threads() > meta.tables.len();
        let table_views = pool.install(|| {
            meta.tables
                .par_iter()
                .map(|table_meta| {
                    target_table_view(table_meta, data_set, target_tags, check_batch, split_rows)
                })
                .collect::<Vec<_>>()
        });

        let mut tables = Vec::new();
        for table_view in table_views {
            if let Some(table_view) = table_view? {
                tables.push(table_view);
            }
        }

        Ok(Self { tables })
    }

    pub fn table(&self, name: &str) -> Option<&ExportTableView<'meta, 'data>> {
        self.tables
            .iter()
            .find(|table| table.meta.meta.name == name)
    }
}

pub(crate) struct BatchCheck {
    pub(crate) resolved: fn(&ExportTableView<'_, '_>, &TargetTags) -> bool,
    pub(crate) plain: fn(&[&crate::meta::LinkedFieldMeta<'_>], &super::DataRow) -> bool,
}

fn target_table_view<'meta, 'data>(
    table_meta: &'meta LinkedTableMeta<'meta>,
    data_set: &'data DataSet,
    target_tags: &TargetTags,
    check_batch: Option<&BatchCheck>,
    split_rows: bool,
) -> Result<Option<ExportTableView<'meta, 'data>>> {
    if !table_meta.meta.is_exported_for(target_tags) {
        return Ok(None);
    }

    let table = data_set
        .table(&table_meta.meta.name)
        .ok_or_else(|| missing_export_table_error(table_meta))?;
    Ok(Some(
        ExportTableView::prepare(table_meta, table, target_tags, check_batch, split_rows)
            .with_default_sources(data_set),
    ))
}

impl<'meta, 'data> ExportTableView<'meta, 'data> {
    fn with_default_sources(mut self, data_set: &DataSet) -> Self {
        if let Some(defaults) = data_set.default_rows.get(&self.table.name)
            && let TableResolution::Resolved(resolved)
            | TableResolution::Partial {
                table: resolved, ..
            } = &mut self.resolution
        {
            for (path, indices) in defaults {
                for index in indices {
                    if let Ok(visible) = self
                        .visible_rows
                        .binary_search_by_key(index, |row| row.row_index)
                        && let Some(value) =
                            resolved_path_value_mut(&mut resolved.rows[visible], path)
                    {
                        value.source.kind = super::ValueSourceKind::DefaultValue;
                    }
                }
            }
        }
        self
    }

    #[cfg(test)]
    pub(crate) fn for_target(
        table_meta: &'meta LinkedTableMeta<'meta>,
        table: &'data DataTable,
        target_tags: &TargetTags,
    ) -> Self {
        Self::prepare(table_meta, table, target_tags, None, false)
    }

    fn prepare(
        table_meta: &'meta LinkedTableMeta<'meta>,
        table: &'data DataTable,
        target_tags: &TargetTags,
        check_batch: Option<&BatchCheck>,
        split_rows: bool,
    ) -> Self {
        let visible_fields = table_meta
            .fields
            .iter()
            .filter(|field| field.meta.is_exported_for(target_tags))
            .map(|field| field.meta.name.as_str())
            .collect();
        let visible_rows: Vec<VisibleRow> = table
            .rows
            .iter()
            .enumerate()
            .filter(|(_, row)| {
                table_meta
                    .meta
                    .is_row_exported_for(target_tags, |field| row.get(field).map(String::as_str))
            })
            .map(|(row_index, _)| visible_row_for(table, row_index))
            .collect();
        if let Some(check) = check_batch
            && Self::verify_scalar_rows(
                table_meta,
                table,
                &visible_fields,
                &visible_rows,
                target_tags,
                check,
                split_rows,
            )
        {
            return Self {
                meta: table_meta,
                table,
                visible_fields,
                visible_rows,
                resolution: TableResolution::VerifiedScalars,
            };
        }
        Self::resolve(
            table_meta,
            table,
            visible_fields,
            visible_rows,
            Some(target_tags),
            split_rows,
        )
    }
}

fn missing_export_table_error(table_meta: &LinkedTableMeta<'_>) -> crate::ConfigForgeError {
    ConfigForgeError::from_diagnostic(
        crate::Diagnostic::new(
            CF_DATA_SOURCE_SCHEMA_INVALID,
            crate::DiagnosticSeverity::Error,
            format!("data set is missing table `{}`", table_meta.meta.name),
            DiagnosticLocation {
                table: Some(table_meta.meta.name.clone()),
                ..DiagnosticLocation::default()
            },
        )
        .with_source("validation.export_view")
        .with_domain("validation")
        .with_current_value("missing table")
        .with_expected(format!("data table `{}`", table_meta.meta.name))
        .with_hint("Ensure data loading prepares every table exported for the current target."),
    )
}

pub struct ExportTableView<'meta, 'data> {
    pub meta: &'meta LinkedTableMeta<'meta>,
    pub table: &'data DataTable,
    pub visible_fields: BTreeSet<&'meta str>,
    pub visible_rows: Vec<VisibleRow>,
    resolution: TableResolution,
}

enum TableResolution {
    Unprepared,
    VerifiedScalars,
    Resolved(ResolvedTable),
    Partial {
        table: ResolvedTable,
        errors: BTreeMap<usize, Vec<(String, ConfigForgeError)>>,
    },
    Failed(ConfigForgeError),
}

impl<'meta, 'data> ExportTableView<'meta, 'data> {
    pub fn new(
        meta: &'meta LinkedTableMeta<'meta>,
        table: &'data DataTable,
        visible_fields: BTreeSet<&'meta str>,
        visible_rows: Vec<VisibleRow>,
        resolved_table: Option<ResolvedTable>,
    ) -> Self {
        Self {
            meta,
            table,
            visible_fields,
            visible_rows,
            resolution: match resolved_table {
                Some(table) => TableResolution::Resolved(table),
                None => TableResolution::Unprepared,
            },
        }
    }

    pub(crate) fn full(meta: &'meta LinkedTableMeta<'meta>, table: &'data DataTable) -> Self {
        let fields = meta
            .fields
            .iter()
            .map(|field| field.meta.name.as_str())
            .collect();
        let rows = (0..table.rows.len())
            .map(|i| visible_row_for(table, i))
            .collect();
        Self::resolve(meta, table, fields, rows, None, false)
    }

    fn resolve(
        meta: &'meta LinkedTableMeta<'meta>,
        table: &'data DataTable,
        visible_fields: BTreeSet<&'meta str>,
        visible_rows: Vec<VisibleRow>,
        target_tags: Option<&TargetTags>,
        split_rows: bool,
    ) -> Self {
        let resolve = |rows: &[VisibleRow]| {
            let mut errors = BTreeMap::<usize, Vec<_>>::new();
            let resolved = DataResolver::resolve_table_rows(
                meta,
                table,
                target_tags,
                rows.iter().map(|row| row.row_index),
                |row, field, error| {
                    errors
                        .entry(row)
                        .or_default()
                        .push((field.to_owned(), table.enrich_error_location(row, error)));
                    Ok(())
                },
            );
            (resolved, errors)
        };
        const CHUNK: usize = 2048;
        let (resolved, errors) = if split_rows && visible_rows.len() >= 2 * CHUNK {
            // Indexed collection preserves source order even on failure. Row
            // indices are disjoint and partial tables retain every field error.
            let parts = visible_rows
                .par_chunks(CHUNK)
                .map(resolve)
                .collect::<Vec<_>>();
            let mut rows = Vec::with_capacity(visible_rows.len());
            let mut errors = BTreeMap::new();
            let result = parts.into_iter().try_for_each(|(part, issues)| {
                rows.append(&mut part?.rows);
                errors.extend(issues);
                Ok(())
            });
            (
                result.map(|()| ResolvedTable {
                    name: table.name.clone(),
                    rows,
                }),
                errors,
            )
        } else {
            resolve(&visible_rows)
        };
        let resolution = match resolved {
            Ok(table) if !errors.is_empty() => TableResolution::Partial { table, errors },
            Ok(table) => TableResolution::Resolved(table),
            Err(error) => TableResolution::Failed(error),
        };
        Self {
            meta,
            table,
            visible_fields,
            visible_rows,
            resolution,
        }
    }

    // Batches are disposable. Any mismatch or diagnostic goes through normal full
    // resolution so error grouping, source locations and order stay unchanged.
    fn verify_scalar_rows(
        meta: &'meta LinkedTableMeta<'meta>,
        table: &'data DataTable,
        fields: &BTreeSet<&'meta str>,
        rows: &[VisibleRow],
        tags: &TargetTags,
        check: &BatchCheck,
        split_rows: bool,
    ) -> bool {
        use crate::meta::{PrimitiveFieldType, TableKind};

        const BATCH: usize = 2048;
        if rows.len() < BATCH * 2
            || meta.meta.kind != TableKind::Collection
            || meta.indexes.iter().any(|index| {
                index.meta.interval() || index.meta.storage.as_deref() == Some("dense")
            })
            || !meta.fragments.is_empty()
            || !meta.fields.iter().all(|f| {
                f.meta.default.is_none()
                    && f.meta.asset_kind.is_none()
                    && f.primitive_type().is_some_and(|ty| {
                        ty != PrimitiveFieldType::Asset && !ty.is_builtin_value_type()
                    })
            })
        {
            return false;
        }
        // Raw rows use lexical key order. A complete, nonempty primitive
        // projection can prove the same spelling without owning resolved cells.
        let mut plain = meta
            .fields
            .iter()
            .filter(|f| fields.contains(f.meta.name.as_str()))
            .collect::<Vec<_>>();
        plain.sort_unstable_by_key(|f| f.meta.name.as_str());
        let direct = !plain.is_empty()
            && plain.iter().all(|f| {
                f.meta.layout.is_none()
                    && !f.meta.name.contains(['.', '[', ']'])
                    && matches!(
                        f.primitive_type(),
                        Some(
                            PrimitiveFieldType::Int
                                | PrimitiveFieldType::Int32
                                | PrimitiveFieldType::Int64
                                | PrimitiveFieldType::UInt
                                | PrimitiveFieldType::UInt32
                                | PrimitiveFieldType::UInt64
                                | PrimitiveFieldType::Float
                                | PrimitiveFieldType::Bool
                        )
                    )
            });
        let verify = |chunk: &[VisibleRow]| {
            if direct
                && chunk
                    .iter()
                    .all(|visible| (check.plain)(&plain, &table.rows[visible.row_index]))
            {
                return true;
            }
            let batch = Self::resolve(
                meta,
                table,
                fields.clone(),
                chunk.to_vec(),
                Some(tags),
                false,
            );
            let Ok(resolved) = batch.resolved_row_slice() else {
                return false;
            };
            resolved.iter().zip(chunk).all(|(values, visible)| {
                let raw = &table.rows[visible.row_index];
                values.len() == raw.len()
                    && values.iter().zip(raw).all(|((key, value), (name, text))| {
                        key == name
                            && matches!(value.value, DataValue::Scalar(_))
                            && value.scalar_export_text().as_deref() == Some(text.as_str())
                    })
            }) && (check.resolved)(&batch, tags)
        };
        if split_rows {
            // Share the original 2,048-row budget across workers. A failed
            // proof always re-enters full resolution for ordered diagnostics.
            let rows_per_worker = BATCH.div_ceil(rayon::current_num_threads());
            rows.par_chunks(rows_per_worker).all(verify)
        } else {
            rows.chunks(BATCH).all(verify)
        }
    }

    pub(crate) fn has_verified_scalars(&self) -> bool {
        matches!(self.resolution, TableResolution::VerifiedScalars)
    }

    pub(crate) fn check_resolution(&self, target_tags: Option<&TargetTags>) -> Result<()> {
        if matches!(&self.resolution, TableResolution::Unprepared) {
            return DataResolver::resolve_table_rows(
                self.meta,
                self.table,
                target_tags,
                self.visible_rows.iter().map(|row| row.row_index),
                |_, _, error| Err(error),
            )
            .map(|_| ());
        }
        self.resolved_rows().map(|_| ())
    }

    pub(crate) fn field_error(&self, row: usize, field: &str) -> Option<ConfigForgeError> {
        let TableResolution::Partial { errors, .. } = &self.resolution else {
            return None;
        };
        errors
            .get(&row)?
            .iter()
            .find(|(name, _)| name == field)
            .map(|(_, error)| ConfigForgeError::from_diagnostics(error.diagnostics()))
    }

    pub fn is_field_visible(&self, field_name: &str) -> bool {
        self.visible_fields.contains(field_name)
    }

    pub(crate) fn resolved_table_mut(&mut self) -> Option<&mut ResolvedTable> {
        match &mut self.resolution {
            TableResolution::Resolved(table) | TableResolution::Partial { table, .. } => {
                Some(table)
            }
            _ => None,
        }
    }

    pub(crate) fn resolved_rows(
        &self,
    ) -> Result<impl ExactSizeIterator<Item = (&VisibleRow, &ResolvedRow)>> {
        Ok(self.visible_rows.iter().zip(self.resolved_row_slice()?))
    }

    pub(crate) fn resolved_row_slice(&self) -> Result<&[ResolvedRow]> {
        let resolved = match &self.resolution {
            TableResolution::Resolved(table) => table,
            TableResolution::Failed(error) => {
                return Err(ConfigForgeError::from_diagnostics(error.diagnostics()));
            }
            TableResolution::Partial { errors, .. } => {
                return Err(ConfigForgeError::from_diagnostics(
                    errors
                        .values()
                        .flatten()
                        .flat_map(|(_, error)| error.diagnostics())
                        .collect(),
                ));
            }
            TableResolution::Unprepared | TableResolution::VerifiedScalars => {
                return Err(super::data_diagnostic_error(
                    CF_DATA_SOURCE_SCHEMA_INVALID,
                    "data.export_view",
                    "table resolution was not prepared",
                    &self.table.name,
                    "resolved table",
                    "Prepare the target view before exporting.",
                ));
            }
        };
        if self.visible_rows.len() != resolved.rows.len() {
            return Err(super::data_diagnostic_error(
                CF_DATA_SOURCE_SCHEMA_INVALID,
                "data.export_view",
                format!(
                    "table `{}` has inconsistent visible and resolved row counts",
                    self.table.name
                ),
                resolved.rows.len().to_string(),
                self.visible_rows.len().to_string(),
                "Prepare resolved rows in visible row order.",
            ));
        }
        Ok(&resolved.rows)
    }

    pub fn resolved_table(&self) -> Option<&ResolvedTable> {
        match &self.resolution {
            TableResolution::Resolved(table) => Some(table),
            TableResolution::Unprepared
            | TableResolution::VerifiedScalars
            | TableResolution::Failed(_)
            | TableResolution::Partial { .. } => None,
        }
    }

    pub fn visible_raw_row(&self, visible_row_index: usize) -> Option<&'data crate::data::DataRow> {
        self.visible_rows
            .get(visible_row_index)
            .and_then(|visible_row| self.table.rows.get(visible_row.row_index))
    }

    /// On field failures, independent values remain available for diagnostics.
    /// Only a complete table may be consumed through `resolved_rows`.
    pub fn visible_resolved_row(&self, visible_row_index: usize) -> Option<&ResolvedRow> {
        match &self.resolution {
            TableResolution::Resolved(table) | TableResolution::Partial { table, .. } => {
                table.rows.get(visible_row_index)
            }
            _ => None,
        }
    }

    pub fn resolved_value(
        &self,
        visible_row_index: usize,
        field_name: &str,
    ) -> Option<&ResolvedValue> {
        self.visible_resolved_row(visible_row_index)
            .and_then(|row| row.get(field_name))
    }

    pub fn resolved_path_value(
        &self,
        visible_row_index: usize,
        field_path: &str,
    ) -> Option<&ResolvedValue> {
        resolved_path_value(self.visible_resolved_row(visible_row_index), field_path)
    }

    pub fn raw_cell(&self, visible_row_index: usize, field_path: &str) -> Option<&'data str> {
        self.visible_raw_row(visible_row_index)
            .and_then(|row| row.get(field_path).map(String::as_str))
    }

    pub fn field_source(
        &self,
        visible_row_index: usize,
        field_path: &str,
    ) -> Option<ResolvedFieldSource<'_>> {
        let visible_row = self.visible_rows.get(visible_row_index)?;
        let cell_source = self.table.cell_source(visible_row.row_index, field_path);
        let resolved_trace = self
            .resolved_path_value(visible_row_index, field_path)
            .map(|value| &value.source);
        if cell_source.is_none() && resolved_trace.is_none() {
            return None;
        }
        Some(ResolvedFieldSource {
            row_source: self.table.row_source(visible_row.row_index),
            resolved_trace,
            cell_source,
        })
    }
}

pub struct ResolvedFieldSource<'data> {
    pub row_source: Option<&'data super::RowSource>,
    pub resolved_trace: Option<&'data ValueSourceTrace>,
    pub cell_source: Option<&'data CellSourceInfo>,
}

pub fn visible_row_for(table: &DataTable, row_index: usize) -> VisibleRow {
    VisibleRow {
        row_index,
        source_row_number: Some(
            table
                .row_source(row_index)
                .map(|source| source.source_row_number)
                .unwrap_or(row_index + 1),
        ),
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct VisibleRow {
    pub row_index: usize,
    pub source_row_number: Option<usize>,
}

pub(crate) fn resolved_path_value<'a>(
    resolved_row: Option<&'a ResolvedRow>,
    field_path: &str,
) -> Option<&'a ResolvedValue> {
    let row = resolved_row?;
    if let Some(value) = row.get(field_path) {
        return Some(value);
    }

    let mut segments = field_path.split('.');
    let mut name = segments.next()?;
    let mut value = row.get(segment_name(name))?;
    for next in segments {
        let children = match &value.value {
            DataValue::Struct(children) if !name.contains('[') => children,
            DataValue::Array(elements) => {
                let (_, i) = super::source_path::parse_list_element_path(name)?;
                let DataValue::Struct(children) = &elements.get(i)?.value else {
                    return None;
                };
                children
            }
            _ => return None,
        };
        value = children.get(segment_name(next))?;
        name = next;
    }
    (!name.contains('[')).then_some(value)
}

fn segment_name(name: &str) -> &str {
    name.split_once('[').map_or(name, |(head, _)| head)
}
// A field declaration is compiled once. Only iterate indices present in this row.
pub(crate) fn element_paths<'a>(
    row: Option<&ResolvedRow>,
    path: &'a str,
) -> impl Iterator<Item = std::borrow::Cow<'a, str>> + use<'a> {
    use std::borrow::Cow;
    fn expand(row: Option<&ResolvedRow>, path: &str, out: &mut Vec<String>) {
        if let Some((list, tail)) = path.split_once("[]")
            && let Some(DataValue::Array(values)) = resolved_path_value(row, list).map(|v| &v.value)
        {
            for i in 0..values.len() {
                let concrete = format!("{list}[{i}]{tail}");
                if tail.contains("[]") {
                    expand(row, &concrete, out);
                } else {
                    out.push(concrete);
                }
            }
        }
    }
    let mut paths = Vec::new();
    let single = if path.contains("[]") {
        expand(row, path, &mut paths);
        None
    } else {
        Some(Cow::Borrowed(path))
    };
    single.into_iter().chain(paths.into_iter().map(Cow::Owned))
}

pub(crate) fn resolved_path_value_mut<'a>(
    row: &'a mut ResolvedRow,
    field_path: &str,
) -> Option<&'a mut ResolvedValue> {
    let mut segments = field_path.split('.');
    let mut name = segments.next()?;
    let mut value = row.get_mut(segment_name(name))?;
    for next in segments {
        let children = match &mut value.value {
            DataValue::Struct(children) if !name.contains('[') => children,
            DataValue::Array(elements) => {
                let (_, i) = super::source_path::parse_list_element_path(name)?;
                let DataValue::Struct(children) = &mut elements.get_mut(i)?.value else {
                    return None;
                };
                children
            }
            _ => return None,
        };
        value = children.get_mut(segment_name(next))?;
        name = next;
    }
    (!name.contains('[')).then_some(value)
}

// Array elements have their own raw spelling but no ResolvedValue wrapper.
// Always use the resolved string, including after canonicalization.
pub(crate) fn resolved_string<'a>(row: &'a ResolvedRow, path: &str) -> Option<&'a str> {
    let value = if let Some((parent, index)) = parse_list_element_path(path) {
        let DataValue::Array(items) = &resolved_path_value(Some(row), parent)?.value else {
            return None;
        };
        &items.get(index)?.value
    } else {
        &resolved_path_value(Some(row), path)?.value
    };
    match value {
        DataValue::Scalar(ScalarValue::String(text)) => Some(text),
        _ => None,
    }
}

pub(crate) fn resolved_string_mut<'a>(
    row: &'a mut ResolvedRow,
    path: &str,
) -> Option<&'a mut String> {
    let value = if let Some((parent, index)) = parse_list_element_path(path) {
        let DataValue::Array(items) = &mut resolved_path_value_mut(row, parent)?.value else {
            return None;
        };
        &mut items.get_mut(index)?.value
    } else {
        &mut resolved_path_value_mut(row, path)?.value
    };
    match value {
        DataValue::Scalar(ScalarValue::String(text)) => Some(text),
        _ => None,
    }
}
