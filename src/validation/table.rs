// Copyright (c) 2026 ConfigForge contributors
// SPDX-License-Identifier: Apache-2.0

use crate::{
    ConfigForgeError, Diagnostic, DiagnosticSeverity, Result,
    data::{
        DataResolver, DataRow, DataTable, DataValue, ResolvedRow,
        source_path::is_expanded_vector_component,
    },
    diagnostic::{
        DiagnosticLocation,
        code::{
            CF_DATA_DUPLICATE_KEY, CF_DATA_INVALID_TYPE, CF_DATA_MISSING_REQUIRED_FIELD,
            CF_DATA_SOURCE_SCHEMA_INVALID,
        },
    },
    meta::{
        LinkedField, LinkedFieldMeta, LinkedIndexMeta, LinkedTableMeta, TableKind, TargetTags,
        VectorFormat,
    },
};

use super::diagnostic::{
    ValidationErrors, ValidationReport, error_issues_from_result, validation_error_message,
};
use super::key_policy::{resolved_path_value, scalar_export_value, unique_key};
use super::struct_value::{
    validate_resolved_struct_value, validate_struct_child_path,
    validate_struct_field_value_for_resolved_row, validate_struct_field_value_for_row,
    validate_struct_occurrence_value, validate_supported_field_type,
    validate_value_type_at_row_number, visible_required_struct_child_count,
};
use super::{ExportTableView, fragment_field_key};

#[cfg(test)]
pub(crate) fn validate_normalized_table(
    meta: &LinkedTableMeta<'_>,
    table: &DataTable,
) -> Result<()> {
    validate_normalized_table_with_report(meta, table).into_result()
}

#[cfg(test)]
pub fn validate_normalized_table_with_report(
    meta: &LinkedTableMeta<'_>,
    table: &DataTable,
) -> ValidationReport {
    validate_normalized_table_view_with_report(&ExportTableView::full(meta, table), None)
}

// The caller only offers visible, non-asset numeric and boolean fields
// without defaults or fragments. Parsing a nonempty cell proves presence
// and retains the authored spelling used by the scalar exporters. Any
// mismatch reruns normal resolution, including its precise diagnostics.
pub(super) fn plain_row_is_valid(fields: &[&LinkedFieldMeta<'_>], row: &DataRow) -> bool {
    fields.len() == row.len()
        && fields.iter().zip(row).all(|(field, (key, value))| {
            key == &field.meta.name
                && !value.is_empty()
                && crate::data::typed_value::parse_scalar_field_value("", 0, key, field, value)
                    .is_ok()
        })
}

// Only row-local checks may run on disposable batches. The resolver has
// already succeeded. On failure a full view supplies the actual diagnostics.
pub(super) fn scalar_batch_is_valid(view: &ExportTableView<'_, '_>, tags: &TargetTags) -> bool {
    view.meta
        .fields
        .iter()
        .filter(|field| view.is_field_visible(&field.meta.name))
        .all(|field| validate_field_values_view(view.meta, view, field, Some(tags)).is_ok())
        && validate_fragment_values_view(view.meta, view, Some(tags)).is_ok()
}

pub(super) fn validate_normalized_table_view_with_report(
    table_view: &ExportTableView<'_, '_>,
    target_tags: Option<&TargetTags>,
) -> ValidationReport {
    let mut report = ValidationReport::new();
    let meta = table_view.meta;
    for field in meta
        .fields
        .iter()
        .filter(|field| table_view.is_field_visible(field.meta.name.as_str()))
    {
        let location = field_location(meta, field, None);
        collect_table_check(
            &mut report,
            crate::diagnostic::code::CF_META_UNKNOWN_FIELD_TYPE,
            "type",
            validate_supported_field_type(meta, field),
            location.clone(),
        );
        if !table_view.has_verified_scalars() {
            collect_table_check(
                &mut report,
                crate::diagnostic::code::CF_DATA_INVALID_TYPE,
                "type",
                validate_field_values_view(meta, table_view, field, target_tags),
                location.clone(),
            );
        }
        // Uniqueness must see the entire visible table, including earlier batches.
        collect_table_check(
            &mut report,
            crate::diagnostic::code::CF_VALIDATION_FIELD_UNIQUE,
            "unique",
            validate_field_uniqueness_view(table_view, field),
            location,
        );
    }

    if !table_view.has_verified_scalars() && !report.has_error() {
        collect_table_check(
            &mut report,
            "table.resolve",
            "type",
            table_view.check_resolution(target_tags),
            DiagnosticLocation {
                table: Some(meta.meta.name.clone()),
                ..DiagnosticLocation::default()
            },
        );
    }

    if meta.meta.kind == TableKind::Object {
        collect_table_check(
            &mut report,
            "object_table.row_count",
            "object_table",
            validate_object_table_view_row_count(meta, table_view),
            DiagnosticLocation {
                table: Some(meta.meta.name.clone()),
                ..DiagnosticLocation::default()
            },
        );
        report.sort_by_stable_key();
        return report;
    }

    if !table_view.has_verified_scalars() {
        collect_table_check(
            &mut report,
            "fragment.value",
            "fragment",
            validate_fragment_values_view(meta, table_view, target_tags),
            DiagnosticLocation {
                table: Some(meta.meta.name.clone()),
                ..DiagnosticLocation::default()
            },
        );
    }

    let primary_index_name = meta.primary_index().map(|index| index.meta.name.as_str());
    for index in &meta.indexes {
        let is_primary_index =
            index.meta.primary || primary_index_name == Some(index.meta.name.as_str());
        if let Some(target_tags) = target_tags
            && !index.meta.is_exported_for(target_tags)
        {
            if is_primary_index {
                let location = DiagnosticLocation {
                    table: Some(meta.meta.name.clone()),
                    ..Default::default()
                };
                collect_table_check(
                    &mut report,
                    crate::diagnostic::code::CF_VALIDATION_INDEX_VISIBILITY,
                    "unique",
                    Err(table_schema_error(
                        format!(
                            "table `{}` primary index `{}` is hidden for current target",
                            meta.meta.name, index.meta.name
                        ),
                        location.clone(),
                        &index.meta.name,
                        "primary index exported for current target",
                    )),
                    location,
                );
            }
            continue;
        }
        if let Some(field_name) = index
            .fields
            .iter()
            .find(|field| !table_view.is_field_visible(field.meta.name.as_str()))
            .map(|field| field.meta.name.as_str())
        {
            if is_primary_index {
                collect_table_check(
                    &mut report,
                    crate::diagnostic::code::CF_VALIDATION_INDEX_VISIBILITY,
                    "unique",
                    Err(table_schema_error(
                        format!(
                            "table `{}` primary index `{}` references non-exported field `{}` for current target",
                            meta.meta.name, index.meta.name, field_name
                        ),
                        DiagnosticLocation {
                            table: Some(meta.meta.name.clone()),
                            field: Some(field_name.to_owned()),
                            ..DiagnosticLocation::default()
                        },
                        format!("{}.{}", index.meta.name, field_name),
                        "primary index fields exported for current target",
                    )),
                    DiagnosticLocation {
                        table: Some(meta.meta.name.clone()),
                        field: Some(field_name.to_owned()),
                        ..DiagnosticLocation::default()
                    },
                );
            }
            continue;
        }
        if index.meta.storage.as_deref() == Some("dense") {
            collect_table_check(
                &mut report,
                crate::diagnostic::code::CF_VALIDATION_INDEX_DENSE,
                "dense",
                validate_dense_span(table_view, index),
                DiagnosticLocation {
                    table: Some(meta.meta.name.clone()),
                    ..Default::default()
                },
            );
        }
        if index.meta.interval() {
            if index
                .meta
                .extra_fields()
                .all(|field| table_view.is_field_visible(field))
            {
                collect_table_check(
                    &mut report,
                    crate::diagnostic::code::CF_VALIDATION_INVALID_INTERVAL,
                    "interval",
                    validate_intervals(table_view, index),
                    DiagnosticLocation {
                        table: Some(meta.meta.name.clone()),
                        ..Default::default()
                    },
                );
            }
            continue;
        }
        collect_table_check(
            &mut report,
            crate::diagnostic::code::CF_VALIDATION_INDEX_UNIQUE,
            "unique",
            validate_index_uniqueness_view(meta, table_view, index),
            DiagnosticLocation {
                table: Some(meta.meta.name.clone()),
                ..DiagnosticLocation::default()
            },
        );
    }

    report.sort_by_stable_key();
    report
}

fn collect_table_check(
    report: &mut ValidationReport,
    code: &'static str,
    validator: &'static str,
    result: Result<()>,
    location: DiagnosticLocation,
) {
    report.extend(error_issues_from_result(code, validator, result, location));
}

fn field_location(
    meta: &LinkedTableMeta<'_>,
    field: &LinkedFieldMeta<'_>,
    row: Option<(&DataTable, usize)>,
) -> DiagnosticLocation {
    let mut location = DiagnosticLocation {
        table: Some(meta.meta.name.clone()),
        field: Some(field.meta.name.clone()),
        ..DiagnosticLocation::default()
    };
    if let Some((table, row_index)) = row {
        location.row_index = Some(row_index);
        table.enrich_location(row_index, &mut location);
    }
    location
}

fn data_validation_error(
    code: &'static str,
    source: &'static str,
    message: String,
    location: DiagnosticLocation,
    current_value: Option<String>,
    expected: impl Into<String>,
) -> ConfigForgeError {
    let mut diagnostic = Diagnostic::new(code, DiagnosticSeverity::Error, message, location)
        .with_source(source)
        .with_expected(expected);
    if let Some(current_value) = current_value {
        diagnostic = diagnostic.with_current_value(current_value);
    }
    ConfigForgeError::from_diagnostic(diagnostic)
}

fn table_schema_error(
    message: String,
    location: DiagnosticLocation,
    current_value: impl Into<String>,
    expected: impl Into<String>,
) -> ConfigForgeError {
    super::validation_diagnostic_error(
        CF_DATA_INVALID_TYPE,
        "validation.table.schema",
        message,
        location,
        current_value,
        expected,
        "Check table kind, fragment layout, target visibility, and schema/data alignment.",
    )
}

fn fragment_value_error(
    message: String,
    location: DiagnosticLocation,
    current_value: impl Into<String>,
    expected: impl Into<String>,
) -> ConfigForgeError {
    super::validation_diagnostic_error(
        CF_DATA_INVALID_TYPE,
        "validation.fragment",
        message,
        location,
        current_value,
        expected,
        "Check active fragment metadata and row payload values.",
    )
}

fn missing_required_field_error(
    message: String,
    location: DiagnosticLocation,
    current_value: Option<String>,
) -> ConfigForgeError {
    data_validation_error(
        CF_DATA_MISSING_REQUIRED_FIELD,
        "validation.required",
        message,
        location,
        current_value,
        "non-empty required field value or configured default",
    )
}

fn invalid_field_type_error(
    message: String,
    location: DiagnosticLocation,
    current_value: String,
    field: &LinkedFieldMeta<'_>,
) -> ConfigForgeError {
    data_validation_error(
        CF_DATA_INVALID_TYPE,
        "validation.type",
        message,
        location,
        Some(current_value),
        expected_field_value(field),
    )
}

fn duplicate_key_error(
    message: String,
    location: DiagnosticLocation,
    current_value: String,
    related: DiagnosticLocation,
) -> ConfigForgeError {
    let error = data_validation_error(
        CF_DATA_DUPLICATE_KEY,
        "validation.unique",
        message,
        location,
        Some(current_value),
        "unique field/index key value",
    );
    let mut diagnostics = error.diagnostics();
    for diagnostic in &mut diagnostics {
        diagnostic.related_locations.push(related.clone());
    }
    ConfigForgeError::from_diagnostics(diagnostics)
}

fn expected_field_value(field: &LinkedFieldMeta<'_>) -> String {
    expected_linked_field_value(&field.linked_field)
}

fn expected_linked_field_value(field: &LinkedField<'_>) -> String {
    match field {
        LinkedField::Primitive(primitive) => primitive.as_str().to_owned(),
        LinkedField::Enum(enum_meta) => {
            let values = enum_meta
                .values
                .iter()
                .map(|value| value.name.as_str())
                .collect::<Vec<_>>()
                .join(", ");
            format!("one of enum `{}` values: {values}", enum_meta.name)
        }
        LinkedField::Struct(struct_type) => {
            format!("JSON object for struct `{}`", struct_type.meta.name)
        }
        LinkedField::List(element_type) => {
            format!(
                "JSON array of {}",
                expected_linked_field_value(element_type)
            )
        }
    }
}

fn validate_object_table_view_row_count(
    meta: &LinkedTableMeta<'_>,
    table_view: &ExportTableView<'_, '_>,
) -> Result<()> {
    if table_view.table.rows.len() != 1 {
        return Err(table_schema_error(
            format!(
                "object table `{}` must normalize to exactly one logical row, got {}",
                meta.meta.name,
                table_view.table.rows.len()
            ),
            DiagnosticLocation {
                table: Some(meta.meta.name.clone()),
                ..DiagnosticLocation::default()
            },
            table_view.table.rows.len().to_string(),
            "exactly one logical row for object table",
        ));
    }
    if table_view.visible_rows.len() > 1 {
        return Err(table_schema_error(
            format!(
                "object table `{}` export view must contain at most one logical row, got {}",
                meta.meta.name,
                table_view.visible_rows.len()
            ),
            DiagnosticLocation {
                table: Some(meta.meta.name.clone()),
                ..DiagnosticLocation::default()
            },
            table_view.visible_rows.len().to_string(),
            "at most one visible logical row for object table export view",
        ));
    }
    Ok(())
}

fn validate_dense_span(view: &ExportTableView<'_, '_>, index: &LinkedIndexMeta<'_>) -> Result<()> {
    use crate::meta::IndexMeta;
    let mut low = i128::MAX;
    let mut high = i128::MIN;
    let limit = view
        .visible_rows
        .len()
        .saturating_mul(IndexMeta::DENSE_MAX_RATIO)
        .min(IndexMeta::DENSE_MAX_SLOTS);
    for (i, visible) in view.visible_rows.iter().enumerate() {
        let Some(row) = view.visible_raw_row(i) else {
            continue;
        };
        let Some(key) = unique_key(view, i, row, &index.fields)
            .first()
            .and_then(|value| value.parse::<i128>().ok())
        else {
            continue;
        };
        low = low.min(key);
        high = high.max(key);
        let span = high.abs_diff(low).saturating_add(1);
        if span > limit as u128 {
            return Err(table_schema_error(
                format!(
                    "dense index `{}` spans too many slots: {low}..={high}",
                    index.meta.name
                ),
                related_row_location(
                    view.table,
                    visible.row_index,
                    Some(&index.fields[0].meta.name),
                ),
                span.to_string(),
                format!("at most {limit} slots; omit storage for sparse keys"),
            ));
        }
    }
    Ok(())
}

fn validate_intervals(view: &ExportTableView<'_, '_>, index: &LinkedIndexMeta<'_>) -> Result<()> {
    use crate::meta::IndexValue;
    let spec = index.meta;
    let (Some(start), Some(end)) = (&spec.start, &spec.end) else {
        return Ok(());
    };
    let mut groups = std::collections::BTreeMap::new();
    let mut errors = ValidationErrors::default();
    let error = |row, reason: &str| {
        table_schema_error(
            format!(
                "table `{}` interval index `{}`: {reason}",
                view.table.name, spec.name
            ),
            related_row_location(view.table, row, Some(start)),
            &spec.name,
            "valid interval bounds and overlap policy",
        )
    };
    for (i, visible) in view.visible_rows.iter().enumerate() {
        let Some(row) = view.visible_raw_row(i) else {
            continue;
        };
        let value = |name: &str| {
            view.meta
                .field(name)
                .and_then(|field| unique_key(view, i, row, std::slice::from_ref(field)).pop())
        };
        if !spec.filter.iter().all(|(field, want)| {
            value(field).is_some_and(|v| match want {
                IndexValue::Bool(b) => v == b.to_string(),
                IndexValue::Int(n) => v == n.to_string(),
                IndexValue::String(s) => &v == s,
            })
        }) {
            continue;
        }
        let number = |name: &str| value(name)?.parse::<i128>().ok();
        let (Some(lo), Some(hi)) = (number(start), number(end)) else {
            continue;
        };
        if lo > hi || (!spec.closed() && lo == hi) {
            errors.push(error(visible.row_index, "empty or reversed interval"));
        } else if !spec.allow_overlap() {
            groups
                .entry(unique_key(view, i, row, &index.fields))
                .or_insert_with(Vec::new)
                .push((lo, hi, visible.row_index));
        }
    }
    for group in groups.values_mut() {
        group.sort_by_key(|entry| entry.0);
        let mut maximum = None;
        for &(lo, hi, row) in group.iter() {
            if maximum.is_some_and(|end| lo < end || (spec.closed() && lo == end)) {
                errors.push(error(row, "overlapping intervals"));
            }
            maximum = Some(maximum.unwrap_or(hi).max(hi));
        }
    }
    errors.finish()
}

fn validate_index_uniqueness_view(
    meta: &LinkedTableMeta<'_>,
    view: &ExportTableView<'_, '_>,
    index: &LinkedIndexMeta<'_>,
) -> Result<()> {
    if !index.meta.unique {
        return Ok(());
    }
    validate_index_key_fields(meta, index)?;
    validate_uniqueness(view, &index.fields, Some(&index.meta.name))
}

fn validate_uniqueness(
    view: &ExportTableView<'_, '_>,
    fields: &[LinkedFieldMeta<'_>],
    index: Option<&str>,
) -> Result<()> {
    if let [field] = fields
        && super::key_policy::distinct_integer_keys(view, field)
    {
        return Ok(());
    }
    let mut seen = std::collections::HashMap::new();
    let mut errors = ValidationErrors::default();
    for (i, visible) in view.visible_rows.iter().enumerate() {
        let Some(row) = view.visible_raw_row(i) else {
            continue;
        };
        let key = unique_key(view, i, row, fields);
        let first = *seen.entry(key).or_insert(visible.row_index);
        if first == visible.row_index {
            continue;
        }
        let number = visible.source_row_number.unwrap_or(visible.row_index + 1);
        let table = &view.meta.meta.name;
        let (message, current) = if let Some(name) = index {
            let raw = super::key_policy::raw_cell_key(row, fields);
            (
                format!(
                    "table `{table}` row {number} index `{name}` duplicates unique key `{raw:?}`"
                ),
                format!("{name}={raw:?}"),
            )
        } else {
            let name = &fields[0].meta.name;
            let value = super::key_policy::raw_cell_value(row, name);
            (
                format!(
                    "table `{table}` row {number} field `{name}` duplicates unique value `{value}`"
                ),
                value,
            )
        };
        let first_raw = super::key_policy::raw_cell_key(&view.table.rows[first], fields);
        let message = if first_raw == super::key_policy::raw_cell_key(row, fields) {
            message
        } else {
            format!("{message} after type conversion (first key {first_raw:?})")
        };
        let field = fields.first().map(|f| f.meta.name.as_str());
        errors.push(duplicate_key_error(
            message,
            related_row_location(view.table, visible.row_index, field),
            current,
            related_row_location(view.table, first, field),
        ));
    }
    errors.finish()
}

fn validate_index_key_fields(
    meta: &LinkedTableMeta<'_>,
    index: &LinkedIndexMeta<'_>,
) -> Result<()> {
    for field in &index.fields {
        if field
            .primitive_type()
            .is_some_and(|primitive| primitive.is_builtin_value_type())
        {
            return Err(table_schema_error(
                format!(
                    "table `{}` index `{}` field `{}` uses unsupported builtin value key type `{}`",
                    meta.meta.name, index.meta.name, field.meta.name, field.meta.field_type
                ),
                DiagnosticLocation {
                    table: Some(meta.meta.name.clone()),
                    field: Some(field.meta.name.clone()),
                    ..DiagnosticLocation::default()
                },
                field.meta.field_type.clone(),
                "scalar field key type with stable equality semantics",
            ));
        }
    }
    Ok(())
}

fn validate_field_values_view(
    meta: &LinkedTableMeta<'_>,
    table_view: &ExportTableView<'_, '_>,
    field: &LinkedFieldMeta<'_>,
    target_tags: Option<&TargetTags>,
) -> Result<()> {
    let mut errors = ValidationErrors::default();
    // Resolved non-struct values already passed parsing and satisfy presence.
    // A sparse row or an active fragment can shift the slot, so verify the key.
    let slot = table_view
        .resolved_table()
        .filter(|_| !matches!(field.linked_field, LinkedField::Struct(_)))
        .and_then(|table| table.rows.first()?.position(&field.meta.name));
    for (i, visible) in table_view.visible_rows.iter().enumerate() {
        if let Some(index) = slot
            && table_view
                .visible_resolved_row(i)
                .is_some_and(|row| row.has_field_at(index, &field.meta.name))
        {
            continue;
        }
        if let Err(error) = validate_cell(meta, table_view, field, target_tags, i) {
            errors.push(
                table_view
                    .table
                    .enrich_error_location(visible.row_index, error),
            );
        }
    }
    errors.finish()
}

fn validate_cell(
    meta: &LinkedTableMeta<'_>,
    table_view: &ExportTableView<'_, '_>,
    field: &LinkedFieldMeta<'_>,
    target_tags: Option<&TargetTags>,
    visible_row_index: usize,
) -> Result<()> {
    let visible_row = &table_view.visible_rows[visible_row_index];
    let Some(row) = table_view.visible_raw_row(visible_row_index) else {
        return Ok(());
    };
    let row_number = visible_row
        .source_row_number
        .unwrap_or(visible_row.row_index + 1);
    if matches!(&field.linked_field, LinkedField::Struct(_)) {
        let resolved_value = table_view.resolved_value(visible_row_index, &field.meta.name);
        if resolved_value.is_some() || table_view.resolved_table().is_some() {
            validate_struct_field_value_for_resolved_row(
                meta,
                row_number,
                field,
                resolved_value,
                target_tags,
            )?;
        } else {
            validate_struct_field_value_for_row(meta, row, row_number, field, target_tags)?;
        }
        return Ok(());
    }
    let value = table_view
        .raw_cell(visible_row_index, &field.meta.name)
        .unwrap_or_default();
    let resolved_value = table_view.resolved_value(visible_row_index, &field.meta.name);
    if let Some(error) = table_view.field_error(visible_row.row_index, &field.meta.name) {
        // Preserve the resolver's indexed path and scalar value. Wrapping this
        // error as the entire JSON cell loses the failing element.
        if let ConfigForgeError::ValidationReport(report) = &error
            && report.diagnostics.iter().any(|d| {
                d.location
                    .field
                    .as_deref()
                    .and_then(|path| path.strip_prefix(&field.meta.name))
                    .is_some_and(|tail| tail.starts_with('['))
            })
        {
            return Err(error);
        }
        if matches!(&field.linked_field,LinkedField::List(t) if matches!(t.as_ref(),LinkedField::Struct(_)))
            || value.trim().is_empty()
            || matches!(&error, ConfigForgeError::ValidationReport(report)
                if report.diagnostics.iter().any(|diagnostic| diagnostic.code == CF_DATA_SOURCE_SCHEMA_INVALID))
            || field
                .primitive_type()
                .is_some_and(|primitive| primitive.is_builtin_value_type())
        {
            return Err(error);
        }
        return Err(invalid_field_type_error(
            validation_error_message(error),
            field_location(meta, field, Some((table_view.table, visible_row.row_index))),
            value.to_owned(),
            field,
        ));
    }
    let has_value = field_has_effective_value(row, resolved_value, field);
    if field.meta.required && value.trim().is_empty() {
        if has_value {
            return Ok(());
        }
        let message = if field_has_source(row, resolved_value, field) {
            format!(
                "table `{}` row {} field `{}` is required",
                meta.meta.name, row_number, field.meta.name
            )
        } else {
            format!(
                "table `{}` row {} is missing field `{}`",
                meta.meta.name, row_number, field.meta.name
            )
        };
        return Err(missing_required_field_error(
            message,
            field_location(meta, field, Some((table_view.table, visible_row.row_index))),
            Some(value.to_owned()),
        ));
    }

    if value.trim().is_empty() && !has_value {
        return Ok(());
    }

    if field
        .primitive_type()
        .is_some_and(|primitive| primitive.is_builtin_value_type())
    {
        if resolved_value.is_none() && table_view.resolved_table().is_none() {
            return DataResolver::check_field(
                table_view.table,
                visible_row.row_index,
                field,
                target_tags,
            );
        }
        return Ok(());
    }

    if resolved_value.is_some() {
        return Ok(());
    }

    validate_value_type_at_row_number(meta, field, value, row_number, target_tags).map_err(
        |error| {
            invalid_field_type_error(
                validation_error_message(error),
                field_location(meta, field, Some((table_view.table, visible_row.row_index))),
                value.to_owned(),
                field,
            )
        },
    )
}

fn field_has_source(
    row: &DataRow,
    resolved_value: Option<&crate::data::ResolvedValue>,
    field: &LinkedFieldMeta<'_>,
) -> bool {
    resolved_value.is_some()
        || row.contains_key(&field.meta.name)
        || field.meta.default.is_some()
        || expanded_vector_component_paths(field)
            .iter()
            .any(|path| row.contains_key(path))
}

fn field_has_effective_value(
    row: &DataRow,
    resolved_value: Option<&crate::data::ResolvedValue>,
    field: &LinkedFieldMeta<'_>,
) -> bool {
    resolved_value.is_some()
        || row
            .get(&field.meta.name)
            .is_some_and(|value| !value.trim().is_empty())
        || field.meta.default.is_some()
        || expanded_vector_component_paths(field)
            .iter()
            .any(|path| row.get(path).is_some_and(|value| !value.trim().is_empty()))
}

fn expanded_vector_component_paths(field: &LinkedFieldMeta<'_>) -> Vec<String> {
    if field.meta.vector_format != Some(VectorFormat::Expanded)
        || field
            .primitive_type()
            .is_none_or(|primitive| primitive.vector_dimension().is_none())
    {
        return Vec::new();
    }
    field
        .meta
        .vector_component_names()
        .into_iter()
        .map(|component| format!("{}.{}", field.meta.name, component))
        .collect()
}

fn validate_fragment_values_view(
    meta: &LinkedTableMeta<'_>,
    table_view: &ExportTableView<'_, '_>,
    target_tags: Option<&TargetTags>,
) -> Result<()> {
    let mut errors = ValidationErrors::default();
    for (visible_row_index, visible_row) in table_view.visible_rows.iter().enumerate() {
        let Some(row) = table_view.table.rows.get(visible_row.row_index) else {
            continue;
        };
        let row_number = visible_row
            .source_row_number
            .unwrap_or(visible_row.row_index + 1);
        let active_fragments = table_view
            .table
            .row_source(visible_row.row_index)
            .map(|source| source.fragments.as_slice())
            .unwrap_or(&[]);

        if let Err(error) = validate_fragment_values_for_row(
            meta,
            row,
            table_view.visible_resolved_row(visible_row_index),
            row_number,
            active_fragments,
            target_tags,
        ) {
            errors.push(
                table_view
                    .table
                    .enrich_error_location(visible_row.row_index, error),
            );
        }
    }
    errors.finish()
}

fn validate_fragment_values_for_row(
    meta: &LinkedTableMeta<'_>,
    row: &DataRow,
    resolved_row: Option<&ResolvedRow>,
    row_number: usize,
    active_fragments: &[String],
    target_tags: Option<&TargetTags>,
) -> Result<()> {
    let mut errors = ValidationErrors::default();
    errors.check_each(row.keys().filter(|key| key.contains('.')), |key| {
        let Some((fragment_name, field_name)) = key.split_once('.') else {
            return Ok(());
        };
        if let Some((root,_))=crate::data::source_path::parse_list_element_path(fragment_name)
            && let Some(field)=meta.field(root)
            && matches!(&field.linked_field,LinkedField::List(t) if matches!(t.as_ref(),LinkedField::Struct(_))){return Ok(());}
        if matches!(
            meta.field(fragment_name).map(|field| &field.linked_field),
            Some(LinkedField::Struct(_))
        ) || meta
            .field(fragment_name)
            .is_some_and(|field| is_expanded_vector_component(field, field_name))
        {
            return Ok(());
        }
        let Some(fragment) = meta.fragment(fragment_name) else {
            return Err(fragment_value_error(
                format!(
                    "table `{}` row {} field `{}` references unknown fragment `{}`",
                    meta.meta.name, row_number, key, fragment_name
                ),
                DiagnosticLocation {
                    table: Some(meta.meta.name.clone()),
                    field: Some(key.clone()),
                    source_row_number: Some(row_number),
                    ..DiagnosticLocation::default()
                },
                fragment_name,
                "declared fragment on this table",
            ));
        };
        if !active_fragments
            .iter()
            .any(|active| active == fragment_name)
        {
            return Err(fragment_value_error(
                format!(
                    "table `{}` row {} field `{}` belongs to inactive fragment `{}`",
                    meta.meta.name, row_number, key, fragment_name
                ),
                DiagnosticLocation {
                    table: Some(meta.meta.name.clone()),
                    field: Some(key.clone()),
                    source_row_number: Some(row_number),
                    ..DiagnosticLocation::default()
                },
                fragment_name,
                "active fragment for this row",
            ));
        }
        if let Some(struct_type) = fragment.struct_type() {
            validate_struct_child_path(
                meta.meta.name.as_str(),
                row_number,
                key,
                struct_type,
                field_name,
            )?;
        } else if fragment.field(field_name).is_none() {
            return Err(fragment_value_error(
                format!(
                    "table `{}` row {} field `{}` references unknown fragment field `{}`",
                    meta.meta.name, row_number, key, field_name
                ),
                DiagnosticLocation {
                    table: Some(meta.meta.name.clone()),
                    field: Some(key.clone()),
                    source_row_number: Some(row_number),
                    ..DiagnosticLocation::default()
                },
                key,
                format!("declared field on fragment `{fragment_name}`"),
            ));
        }
        Ok(())
    });
    errors.check_each(active_fragments, |fragment_name| {
        let Some(fragment) = meta.fragment(fragment_name) else {
            return Ok(());
        };
        if let Some(target_tags) = target_tags
            && !fragment.meta.is_exported_for(target_tags)
        {
            return Ok(());
        }
        if let Some(struct_type) = fragment.struct_type() {
            let has_effective_value = if let Some(value) =
                resolved_row.and_then(|values| values.get(fragment_name))
            {
                // Active fragments without input have a synthetic empty object.
                // An explicitly authored {} still needs per-child diagnostics.
                if value.source.raw_value.is_some()
                    || matches!(&value.value, DataValue::Struct(children) if !children.is_empty())
                {
                    return validate_resolved_struct_value(
                        &meta.meta.name,
                        row_number,
                        fragment_name,
                        struct_type,
                        value,
                        target_tags,
                    );
                }
                false
            } else {
                validate_struct_occurrence_value(
                    &meta.meta.name,
                    row,
                    row_number,
                    fragment_name,
                    struct_type,
                    target_tags,
                )?
            };
            if !has_effective_value
                && visible_required_struct_child_count(struct_type, target_tags) > 0
            {
                return Err(missing_required_field_error(
                    format!(
                        "table `{}` row {} fragment `{}` is missing required struct payload values",
                        meta.meta.name, row_number, fragment.meta.name
                    ),
                    DiagnosticLocation {
                        table: Some(meta.meta.name.clone()),
                        field: Some(fragment.meta.name.clone()),
                        source_row_number: Some(row_number),
                        ..DiagnosticLocation::default()
                    },
                    None,
                ));
            }
            return Ok(());
        }
        let mut errors = ValidationErrors::default();
        errors.check_each(&fragment.fields, |field| {
            if let Some(target_tags) = target_tags
                && !field.meta.is_exported_for(target_tags)
            {
                return Ok(());
            }
            validate_supported_field_type(meta, field)?;
            let field_path =
                fragment_field_key(fragment.meta.name.as_str(), field.meta.name.as_str());
            let resolved = resolved_path_value(resolved_row, &field_path);
            if let (Some(value), LinkedField::Struct(struct_type)) = (resolved, &field.linked_field)
            {
                return validate_resolved_struct_value(
                    &meta.meta.name,
                    row_number,
                    &field_path,
                    struct_type,
                    value,
                    target_tags,
                );
            }
            let value = scalar_export_value(resolved, row.get(&field_path).map(String::as_str));
            if field.meta.required && value.trim().is_empty() {
                return Err(missing_required_field_error(
                    format!(
                        "table `{}` row {} field `{}` is required",
                        meta.meta.name, row_number, field_path
                    ),
                    DiagnosticLocation {
                        table: Some(meta.meta.name.clone()),
                        field: Some(field_path),
                        source_row_number: Some(row_number),
                        ..DiagnosticLocation::default()
                    },
                    Some(value.clone()),
                ));
            }
            if value.trim().is_empty() || resolved.is_some() {
                return Ok(());
            }
            if field
                .primitive_type()
                .is_some_and(|primitive| primitive.is_builtin_value_type())
            {
                return Ok(());
            }
            validate_value_type_at_row_number(meta, field, &value, row_number, target_tags)
        });
        errors.finish()
    });
    errors.finish()
}

fn validate_field_uniqueness_view(
    view: &ExportTableView<'_, '_>,
    field: &LinkedFieldMeta<'_>,
) -> Result<()> {
    if !field.meta.unique {
        return Ok(());
    }
    validate_uniqueness(view, std::slice::from_ref(field), None)
}

fn related_row_location(
    table: &DataTable,
    index: usize,
    field: Option<&str>,
) -> DiagnosticLocation {
    let mut location = DiagnosticLocation {
        table: Some(table.name.clone()),
        row_index: Some(index),
        field: field.map(str::to_owned),
        ..Default::default()
    };
    table.enrich_location(index, &mut location);
    location
}
