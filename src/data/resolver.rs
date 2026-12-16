// Copyright (c) 2026 ConfigForge contributors
// SPDX-License-Identifier: Apache-2.0

mod cells;
mod schema;
mod structure;

#[cfg(test)]
use super::{DataSet, ResolvedDataSet};

use self::schema::validate_source_schema;
use self::structure::resolve_field_value;
use self::structure::resolve_struct_occurrence_value;
use crate::data::typed_value::{
    parse_color_field_value, parse_list_cell_value, parse_scalar_field_value,
    parse_vector_field_value,
};
use crate::data::value_conversion::{json_value_to_scalar_cell_for_field, non_empty_row_value};
use crate::data::{
    DataRow, DataTable, DataValue, ResolvedRow, ResolvedTable, ResolvedValue, RowSourceInfo,
    ValueSourceKind,
};
use crate::diagnostic::code::CF_DATA_SOURCE_SCHEMA_INVALID;
use crate::meta::{
    LinkedField, LinkedFieldMeta, LinkedMetaModel, LinkedTableMeta, TableKind, TargetTags,
};
use crate::{ConfigForgeError, Diagnostic, DiagnosticLocation, DiagnosticSeverity, Result};
use std::{collections::BTreeMap, sync::Arc};

#[cfg_attr(not(test), allow(dead_code))]
pub struct DataResolver<'meta> {
    meta: &'meta LinkedMetaModel<'meta>,
    target_tags: Option<TargetTags>,
}

impl<'meta> DataResolver<'meta> {
    #[cfg(test)]
    pub fn new(meta: &'meta LinkedMetaModel<'meta>) -> Self {
        Self {
            meta,
            target_tags: None,
        }
    }

    #[cfg(test)]
    pub fn for_target(meta: &'meta LinkedMetaModel<'meta>, target_tags: &TargetTags) -> Self {
        Self {
            meta,
            target_tags: Some(target_tags.clone()),
        }
    }

    #[cfg(test)]
    pub fn resolve_required_tables(&self, data_set: &DataSet) -> Result<ResolvedDataSet> {
        let mut tables = Vec::with_capacity(self.meta.tables.len());
        for table_meta in &self.meta.tables {
            let table = data_set.table(&table_meta.meta.name).ok_or_else(|| {
                resolver_table_error(
                    table_meta.meta.name.as_str(),
                    format!("data set is missing table `{}`", table_meta.meta.name),
                    "missing table",
                    "data set table declared by Meta",
                    "Add source data for the table or remove the table from Meta.",
                )
            })?;
            tables.push(Self::resolve_table(
                table_meta,
                table,
                self.target_tags.as_ref(),
            )?);
        }
        ResolvedDataSet::try_new(tables)
    }

    // Recover independent cell errors when another cell prevented table resolution.
    pub(crate) fn check_field(
        table: &DataTable,
        index: usize,
        field: &LinkedFieldMeta<'_>,
        target_tags: Option<&TargetTags>,
    ) -> Result<()> {
        let row_source = table.row_source(index);
        let context = ResolveContext {
            table_name: &table.name,
            row: &table.rows[index],
            row_source,
            row_number: row_source.map_or(index + 1, |s| s.source_row_number),
            target_tags,
        };
        resolve_field_value(context.value(&field.meta.name), field).map(|_| ())
    }

    #[cfg(test)]
    pub fn resolve_table(
        table_meta: &LinkedTableMeta<'meta>,
        table: &DataTable,
        target_tags: Option<&TargetTags>,
    ) -> Result<ResolvedTable> {
        let row_indices = (0..table.rows.len()).collect::<Vec<_>>();
        Self::resolve_table_rows(
            table_meta,
            table,
            target_tags,
            row_indices,
            |_, _, error| Err(error),
        )
    }

    pub fn resolve_table_rows(
        table_meta: &LinkedTableMeta<'meta>,
        table: &DataTable,
        target_tags: Option<&TargetTags>,
        row_indices: impl IntoIterator<Item = usize>,
        mut field_error: impl FnMut(usize, &str, ConfigForgeError) -> Result<()>,
    ) -> Result<ResolvedTable> {
        // Resolve in lookup order once per schema. Diagnostics retain declaration order.
        let mut fields = table_meta
            .fields
            .iter()
            .enumerate()
            .filter(|(_, field)| field_is_visible(field, target_tags))
            .map(|(index, field)| (index, field, Arc::<str>::from(field.meta.name.as_str())))
            .collect::<Vec<_>>();
        fields.sort_unstable_by_key(|(_, field, _)| &field.meta.name);
        let row_indices = row_indices.into_iter();
        let mut rows = Vec::with_capacity(row_indices.size_hint().0);
        for row_index in row_indices {
            rows.push(
                resolve_row(
                    table_meta,
                    table,
                    target_tags,
                    &fields,
                    row_index,
                    &mut field_error,
                )
                .map_err(|error| table.enrich_error_location(row_index, error))?,
            );
            table.row_source(row_index).ok_or_else(|| {
                resolver_row_error(
                    table.name.as_str(),
                    row_index + 1,
                    format!(
                        "table `{}` is missing row source for row {}",
                        table.name,
                        row_index + 1
                    ),
                    "missing row source",
                    "row source metadata",
                    "Load the table through a DataLoader so each row retains source trace.",
                )
            })?;
        }

        Ok(ResolvedTable {
            name: table.name.clone(),
            rows,
        })
    }
}

fn resolve_row(
    table_meta: &LinkedTableMeta<'_>,
    table: &DataTable,
    target_tags: Option<&TargetTags>,
    fields: &[(usize, &LinkedFieldMeta<'_>, Arc<str>)],
    row_index: usize,
    field_error: &mut impl FnMut(usize, &str, ConfigForgeError) -> Result<()>,
) -> Result<ResolvedRow> {
    let row = table.rows.get(row_index).ok_or_else(|| {
        resolver_row_error(
            table.name.as_str(),
            row_index + 1,
            format!("table `{}` is missing row {}", table.name, row_index + 1),
            "missing row",
            "data row",
            "Ensure requested row indices are within the table row range.",
        )
    })?;
    let row_source = table.row_source(row_index);
    let row_number = row_source
        .map(|source| source.source_row_number)
        .unwrap_or(row_index + 1);
    let active_fragments = row_source
        .map(|source| source.fragments.as_slice())
        .unwrap_or(&[]);
    let context = ResolveContext {
        table_name: table_meta.meta.name.as_str(),
        row,
        row_source,
        row_number,
        target_tags,
    };
    validate_source_schema(table_meta, &context, active_fragments)?;

    let mut resolved_row = Vec::with_capacity(fields.len().min(row.len()));
    let mut errors = Vec::new();
    for &(index, field, ref path) in fields {
        let mut cell = context.value(path);
        cell.shared_path = Some(path);
        match resolve_field_value(cell, field) {
            Ok(Some(value)) => resolved_row.push(value),
            Ok(None) => {}
            Err(error) => errors.push((index, error)),
        }
    }
    errors.sort_unstable_by_key(|(index, _)| *index);
    for (index, error) in errors {
        field_error(row_index, &table_meta.fields[index].meta.name, error)?;
    }

    if table_meta.meta.kind == TableKind::Collection {
        resolve_active_fragments(table_meta, &context, active_fragments, &mut resolved_row)?;
    }

    Ok(ResolvedRow::from_sorted_fields(
        resolved_row,
        !active_fragments.is_empty(),
    ))
}

#[derive(Clone, Copy)]
struct ResolveContext<'a> {
    table_name: &'a str,
    row: &'a DataRow,
    row_source: Option<&'a RowSourceInfo>,
    row_number: usize,
    target_tags: Option<&'a TargetTags>,
}

impl<'a> ResolveContext<'a> {
    fn value<'path>(&self, field_path: &'path str) -> ValueContext<'a, 'path> {
        ValueContext {
            table_name: self.table_name,
            row: self.row,
            row_source: self.row_source,
            row_number: self.row_number,
            target_tags: self.target_tags,
            field_path,
            shared_path: None,
        }
    }

    fn field_is_visible(&self, field: &LinkedFieldMeta<'_>) -> bool {
        field_is_visible(field, self.target_tags)
    }
}

#[derive(Clone, Copy)]
struct ValueContext<'a, 'path> {
    table_name: &'a str,
    row: &'a DataRow,
    row_source: Option<&'a RowSourceInfo>,
    row_number: usize,
    target_tags: Option<&'a TargetTags>,
    field_path: &'path str,
    shared_path: Option<&'path Arc<str>>,
}

impl<'a, 'path> ValueContext<'a, 'path> {
    fn at<'child>(&self, field_path: &'child str) -> ValueContext<'a, 'child> {
        ValueContext {
            table_name: self.table_name,
            row: self.row,
            row_source: self.row_source,
            row_number: self.row_number,
            target_tags: self.target_tags,
            field_path,
            shared_path: None,
        }
    }

    fn parse_scalar_field(
        &self,
        field: &LinkedFieldMeta<'_>,
        raw: &str,
    ) -> Result<super::ScalarValue> {
        parse_scalar_field_value(
            self.table_name,
            self.row_number,
            self.field_path,
            field,
            raw,
        )
    }

    fn parse_color_field(
        &self,
        field: &LinkedFieldMeta<'_>,
        raw: &str,
    ) -> Result<crate::data::ColorValue> {
        parse_color_field_value(
            self.table_name,
            self.row_number,
            self.field_path,
            field,
            raw,
        )
    }

    fn parse_vector_field(
        &self,
        field: &LinkedFieldMeta<'_>,
        raw: &str,
    ) -> Result<crate::data::VectorValue> {
        parse_vector_field_value(
            self.table_name,
            self.row_number,
            self.field_path,
            field,
            raw,
        )
    }

    fn parse_list_cell(
        &self,
        element_type: &LinkedField<'_>,
        raw: &str,
        source_kind: ValueSourceKind,
    ) -> Result<Vec<super::ArrayElementValue>> {
        parse_list_cell_value(
            self.table_name,
            self.row_number,
            self.field_path,
            element_type,
            raw,
            self.row_source,
            source_kind,
        )
    }

    fn json_value_to_scalar_cell(&self, value: &serde_json::Value) -> Result<String> {
        json_value_to_scalar_cell_for_field(
            value,
            self.table_name,
            self.row_number,
            self.field_path,
        )
    }

    fn resolved(
        &self,
        value: DataValue,
        kind: ValueSourceKind,
        raw_value: Option<super::RawText>,
    ) -> ResolvedValue {
        ResolvedValue {
            value,
            source: super::ValueSourceTrace {
                raw_field_path: self
                    .shared_path
                    .cloned()
                    .unwrap_or_else(|| Arc::from(self.field_path)),
                kind,
                raw_value,
            },
        }
    }

    fn explicit(&self, value: DataValue, raw: impl Into<super::RawText>) -> ResolvedValue {
        self.resolved(value, ValueSourceKind::ExplicitCell, Some(raw.into()))
    }

    fn defaulted(&self, value: DataValue, raw: String) -> ResolvedValue {
        self.resolved(value, ValueSourceKind::DefaultValue, Some(raw.into()))
    }

    fn computed_empty_object(&self, value: DataValue) -> ResolvedValue {
        self.resolved(value, ValueSourceKind::ComputedEmptyObject, None)
    }
}

fn resolve_active_fragments(
    table_meta: &LinkedTableMeta<'_>,
    context: &ResolveContext<'_>,
    active_fragments: &[String],
    resolved_row: &mut Vec<ResolvedValue>,
) -> Result<()> {
    for fragment_name in active_fragments {
        let Some(fragment) = table_meta.fragment(fragment_name) else {
            continue;
        };
        if context
            .target_tags
            .is_some_and(|target_tags| !fragment.meta.is_exported_for(target_tags))
        {
            continue;
        }
        if let Some(struct_type) = fragment.struct_type() {
            let fragment_context = context.value(fragment.meta.name.as_str());
            let value = resolve_struct_occurrence_value(fragment_context, struct_type)?
                .unwrap_or_else(|| {
                    fragment_context.computed_empty_object(DataValue::Struct(BTreeMap::new()))
                });
            resolved_row.push(value);
            continue;
        }

        let mut fragment_object = BTreeMap::new();
        for field in fragment
            .fields
            .iter()
            .filter(|field| context.field_is_visible(field))
        {
            let field_path =
                fragment_field_key(fragment.meta.name.as_str(), field.meta.name.as_str());
            if let Some(value) = resolve_field_value(context.value(&field_path), field)? {
                fragment_object.insert(field.meta.name.clone(), value);
            }
        }
        resolved_row.push(
            context
                .value(fragment.meta.name.as_str())
                .computed_empty_object(DataValue::Struct(fragment_object)),
        );
    }
    Ok(())
}

#[cfg(test)]
fn resolver_table_error(
    table_name: &str,
    message: String,
    current_value: impl Into<String>,
    expected: impl Into<String>,
    hint: impl Into<String>,
) -> ConfigForgeError {
    resolver_diagnostic_error(
        CF_DATA_SOURCE_SCHEMA_INVALID,
        message,
        resolver_location(table_name, None, None, None),
        current_value,
        expected,
        hint,
    )
}

fn resolver_row_error(
    table_name: &str,
    row_number: usize,
    message: String,
    current_value: impl Into<String>,
    expected: impl Into<String>,
    hint: impl Into<String>,
) -> ConfigForgeError {
    resolver_diagnostic_error(
        CF_DATA_SOURCE_SCHEMA_INVALID,
        message,
        resolver_location(table_name, Some(row_number), None, None),
        current_value,
        expected,
        hint,
    )
}

fn resolver_value_error(
    context: ValueContext<'_, '_>,
    code: &'static str,
    message: String,
    current_value: impl Into<String>,
    expected: impl Into<String>,
    hint: impl Into<String>,
) -> ConfigForgeError {
    resolver_diagnostic_error(
        code,
        message,
        resolver_location(
            context.table_name,
            Some(context.row_number),
            Some(context.field_path),
            context.row_source,
        ),
        current_value,
        expected,
        hint,
    )
}

#[allow(clippy::too_many_arguments)]
fn resolver_schema_error(
    table_name: &str,
    row_number: usize,
    field_path: Option<&str>,
    row_source: Option<&RowSourceInfo>,
    message: String,
    current_value: impl Into<String>,
    expected: impl Into<String>,
    hint: impl Into<String>,
) -> ConfigForgeError {
    resolver_diagnostic_error(
        CF_DATA_SOURCE_SCHEMA_INVALID,
        message,
        resolver_location(table_name, Some(row_number), field_path, row_source),
        current_value,
        expected,
        hint,
    )
}

fn resolver_diagnostic_error(
    code: &'static str,
    message: String,
    location: DiagnosticLocation,
    current_value: impl Into<String>,
    expected: impl Into<String>,
    hint: impl Into<String>,
) -> ConfigForgeError {
    ConfigForgeError::from_diagnostic(
        Diagnostic::new(code, DiagnosticSeverity::Error, message, location)
            .with_source("data.resolver")
            .with_domain("data")
            .with_current_value(current_value)
            .with_expected(expected)
            .with_hint(hint),
    )
}

fn resolver_location(
    table_name: &str,
    row_number: Option<usize>,
    field_path: Option<&str>,
    row_source: Option<&RowSourceInfo>,
) -> DiagnosticLocation {
    DiagnosticLocation {
        source_path: row_source.map(|source| source.source_path.clone()),
        source_sheet: row_source.and_then(|source| source.source_sheet.clone()),
        table: Some(table_name.to_owned()),
        field: field_path.map(str::to_owned),
        source_row_number: row_source
            .map(|source| source.source_row_number)
            .or(row_number),
        ..DiagnosticLocation::default()
    }
}

fn field_is_visible(field: &LinkedFieldMeta<'_>, target_tags: Option<&TargetTags>) -> bool {
    target_tags
        .map(|target_tags| field.meta.is_exported_for(target_tags))
        .unwrap_or(true)
}

fn fragment_field_key(fragment_name: &str, field_name: &str) -> String {
    format!("{fragment_name}.{field_name}")
}
