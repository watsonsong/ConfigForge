// Copyright (c) 2026 ConfigForge contributors
// SPDX-License-Identifier: Apache-2.0

mod cells;
mod schema;
mod struct_list;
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
    DataRow, DataTable, DataValue, ResolvedRow, ResolvedStruct, ResolvedTable, ResolvedValue,
    RowSource, ValueSourceKind,
};
use crate::diagnostic::code::CF_DATA_SOURCE_SCHEMA_INVALID;
use crate::meta::{
    LinkedField, LinkedFieldMeta, LinkedFragmentMeta, LinkedMetaModel, LinkedTableMeta, TableKind,
    TargetTags,
};
use crate::{ConfigForgeError, Diagnostic, DiagnosticLocation, DiagnosticSeverity, Result};
use std::{cell::OnceCell, collections::BTreeMap, sync::Arc};

// Each table resolution uses one schema and one target. Cache paths by
// visible child position, so two occurrences of a struct keep distinct prefixes.
struct FieldPath {
    text: Arc<String>,
    slot: Option<usize>,
    children: OnceCell<Vec<(usize, FieldPath)>>,
    elements: OnceCell<Box<[OnceCell<FieldPath>; 16]>>,
}

impl FieldPath {
    fn new(text: String) -> Self {
        Self {
            text: Arc::new(text),
            slot: None,
            children: OnceCell::new(),
            elements: OnceCell::new(),
        }
    }

    // Reuse the most common indices across rows without retaining a path
    // for every element of an exceptionally long list.
    fn element<'a>(&'a self, index: usize, fallback: &'a OnceCell<Self>) -> &'a Self {
        self.elements
            .get_or_init(Default::default)
            .get(index)
            .unwrap_or(fallback)
            .get_or_init(|| Self::new(format!("{}[{index}]", self.text)))
    }

    fn children<'a, 'meta>(
        &'a self,
        fields: &'a [LinkedFieldMeta<'meta>],
        tags: Option<&TargetTags>,
    ) -> impl Iterator<Item = (&'a LinkedFieldMeta<'meta>, &'a Self)> {
        self.children
            .get_or_init(|| {
                fields
                    .iter()
                    .enumerate()
                    .filter(|(_, field)| field_is_visible(field, tags))
                    .map(|(index, field)| {
                        (
                            index,
                            Self::new(format!("{}.{}", self.text, field.meta.name)),
                        )
                    })
                    .collect()
            })
            .iter()
            .map(|(index, path)| (&fields[*index], path))
    }
}

type FragmentPaths<'a, 'meta> = BTreeMap<&'a str, (&'a LinkedFragmentMeta<'meta>, FieldPath)>;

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
    // Called by the diagnostic pass when a sibling failed and the parent
    // could not be materialized. Retain the full logical path for errors.
    pub(crate) fn check_member(
        table_name: &str,
        row: &DataRow,
        row_number: usize,
        path: &str,
        field: &LinkedFieldMeta<'_>,
        target_tags: Option<&TargetTags>,
    ) -> Result<bool> {
        let ctx = ResolveContext {
            table_name,
            row,
            row_number,
            row_source: None,
            target_tags,
        };
        Ok(resolve_field_value(ctx.value(&FieldPath::new(path.into())), field)?.is_some())
    }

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
        let path = FieldPath::new(field.meta.name.clone());
        resolve_field_value(context.value(&path), field).map(|_| ())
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
            .map(|(index, field)| (index, field, FieldPath::new(field.meta.name.clone())))
            .collect::<Vec<_>>();
        fields.sort_unstable_by_key(|(_, field, _)| &field.meta.name);
        for (slot, (_, _, path)) in fields.iter_mut().enumerate() {
            path.slot = Some(slot);
        }
        let fragments = table_meta
            .fragments
            .iter()
            .filter(|fragment| target_tags.is_none_or(|tags| fragment.meta.is_exported_for(tags)))
            .map(|fragment| {
                (
                    fragment.meta.name.as_str(),
                    (fragment, FieldPath::new(fragment.meta.name.clone())),
                )
            })
            .collect();
        let row_indices = row_indices.into_iter();
        let mut rows = Vec::with_capacity(row_indices.size_hint().0);
        for row_index in row_indices {
            rows.push(
                resolve_row(
                    (table_meta, table),
                    target_tags,
                    &fields,
                    &fragments,
                    rows.last(),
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
    (table_meta, table): (&LinkedTableMeta<'_>, &DataTable),
    target_tags: Option<&TargetTags>,
    fields: &[(usize, &LinkedFieldMeta<'_>, FieldPath)],
    fragments: &FragmentPaths<'_, '_>,
    previous: Option<&ResolvedRow>,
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
        let cell = context.value(path);
        let result = match &field.linked_field {
            LinkedField::Struct(ty) if table_meta.fragments.is_empty() => {
                structure::resolve_struct_cell(cell, ty, previous)
            }
            _ => resolve_field_value(cell, field),
        };
        match result {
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
        resolve_active_fragments(fragments, &context, active_fragments, &mut resolved_row)?;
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
    row_source: Option<&'a RowSource>,
    row_number: usize,
    target_tags: Option<&'a TargetTags>,
}

impl<'a> ResolveContext<'a> {
    fn value<'path>(&self, path: &'path FieldPath) -> ValueContext<'a, 'path> {
        ValueContext {
            table_name: self.table_name,
            row: self.row,
            row_source: self.row_source,
            row_number: self.row_number,
            target_tags: self.target_tags,
            field_path: &path.text,
            path,
        }
    }
}

#[derive(Clone, Copy)]
struct ValueContext<'a, 'path> {
    table_name: &'a str,
    row: &'a DataRow,
    row_source: Option<&'a RowSource>,
    row_number: usize,
    target_tags: Option<&'a TargetTags>,
    field_path: &'path str,
    path: &'path FieldPath,
}

impl<'a, 'path> ValueContext<'a, 'path> {
    fn at<'child>(&self, path: &'child FieldPath) -> ValueContext<'a, 'child> {
        ValueContext {
            table_name: self.table_name,
            row: self.row,
            row_source: self.row_source,
            row_number: self.row_number,
            target_tags: self.target_tags,
            field_path: &path.text,
            path,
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
        if let LinkedField::Struct(ty) = element_type {
            return struct_list::parse(*self, ty, raw);
        }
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
                raw_field_path: self.path.text.clone(),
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
    fragments: &FragmentPaths<'_, '_>,
    context: &ResolveContext<'_>,
    active_fragments: &[String],
    resolved_row: &mut Vec<ResolvedValue>,
) -> Result<()> {
    for fragment_name in active_fragments {
        let Some((fragment, path)) = fragments.get(fragment_name.as_str()) else {
            continue;
        };
        let fragment_context = context.value(path);
        if let Some(struct_type) = fragment.struct_type() {
            let value = resolve_struct_occurrence_value(fragment_context, struct_type)?
                .unwrap_or_else(|| {
                    fragment_context
                        .computed_empty_object(DataValue::Struct(ResolvedStruct::default()))
                });
            resolved_row.push(value);
            continue;
        }

        let mut fragment_object = Vec::new();
        for (field, child) in path.children(&fragment.fields, context.target_tags) {
            if let Some(value) = resolve_field_value(context.value(child), field)? {
                fragment_object.push(value);
            }
        }
        resolved_row.push(fragment_context.computed_empty_object(DataValue::Struct(
            ResolvedStruct::new(&path.text, fragment_object),
        )));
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
    row_source: Option<&RowSource>,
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
    row_source: Option<&RowSource>,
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
