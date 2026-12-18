// Copyright (c) 2026 ConfigForge contributors
// SPDX-License-Identifier: Apache-2.0

use super::diagnostic::ValidationErrors;
use crate::{
    ConfigForgeError, Result,
    data::{
        DataRow, DataValue, ResolvedValue, ValueSourceKind,
        source_path::{
            has_indexed_list_cells, indexed_list_cells, is_expanded_vector_component,
            list_element_path, parse_list_element_path,
        },
        typed_value::{
            parse_list_cell_value, parse_list_json_value, parse_scalar_field_value,
            parse_scalar_for_type,
        },
        value_conversion::{
            json_value_is_empty, json_value_to_cell, json_value_to_scalar_cell_for_field,
            non_empty_default, non_empty_row_value, toml_default_to_json_value,
        },
    },
    diagnostic::{
        DiagnosticLocation,
        code::{
            CF_DATA_INVALID_TYPE, CF_DATA_MISSING_REQUIRED_FIELD, CF_VALIDATION_INVALID_CONFIG,
        },
    },
    meta::{
        LinkedField, LinkedFieldMeta, LinkedStructType, LinkedTableMeta, TargetTags, ValueLayout,
    },
};

#[allow(clippy::too_many_arguments)]
fn struct_value_error(
    code: &'static str,
    source: &'static str,
    table_name: &str,
    row_number: usize,
    field_path: &str,
    message: String,
    current: impl Into<String>,
    expected: impl Into<String>,
) -> ConfigForgeError {
    super::validation_diagnostic_error(
        code,
        source,
        message,
        DiagnosticLocation {
            table: Some(table_name.to_owned()),
            field: Some(field_path.to_owned()),
            source_row_number: Some(row_number),
            ..DiagnosticLocation::default()
        },
        current,
        expected,
        "Check struct/list value layout, expanded paths, and field defaults.",
    )
}

fn struct_required_error(
    table_name: &str,
    row_number: usize,
    field_path: &str,
    message: String,
) -> ConfigForgeError {
    struct_value_error(
        CF_DATA_MISSING_REQUIRED_FIELD,
        "validation.struct.required",
        table_name,
        row_number,
        field_path,
        message,
        "missing or empty struct field value",
        "non-empty required struct child value or configured default",
    )
}

fn struct_type_error(
    table_name: &str,
    row_number: usize,
    field_path: &str,
    message: String,
    current: impl Into<String>,
    expected: impl Into<String>,
) -> ConfigForgeError {
    struct_value_error(
        CF_DATA_INVALID_TYPE,
        "validation.struct.type",
        table_name,
        row_number,
        field_path,
        message,
        current,
        expected,
    )
}

fn struct_config_error(
    table_name: &str,
    field_path: &str,
    message: String,
    current: impl Into<String>,
    expected: impl Into<String>,
) -> ConfigForgeError {
    super::validation_diagnostic_error(
        CF_VALIDATION_INVALID_CONFIG,
        "validation.struct.config",
        message,
        DiagnosticLocation {
            table: Some(table_name.to_owned()),
            field: Some(field_path.to_owned()),
            ..DiagnosticLocation::default()
        },
        current,
        expected,
        "Check field type layout configuration for struct/list/scalar fields.",
    )
}

pub(super) fn validate_struct_field_value_for_row(
    meta: &LinkedTableMeta<'_>,
    row: &DataRow,
    row_number: usize,
    field: &LinkedFieldMeta<'_>,
    target_tags: Option<&TargetTags>,
) -> Result<()> {
    let LinkedField::Struct(struct_type) = &field.linked_field else {
        return Ok(());
    };
    let has_effective_value = validate_struct_occurrence_value(
        meta.meta.name.as_str(),
        row,
        row_number,
        field.meta.name.as_str(),
        struct_type,
        target_tags,
    )?;
    if field.meta.required
        && !has_effective_value
        && struct_type.visible_fields(target_tags).next().is_some()
    {
        return Err(struct_required_error(
            meta.meta.name.as_str(),
            row_number,
            field.meta.name.as_str(),
            format!(
                "table `{}` row {} field `{}` is required",
                meta.meta.name, row_number, field.meta.name
            ),
        ));
    }
    Ok(())
}

pub(super) fn validate_struct_field_value_for_resolved_row(
    meta: &LinkedTableMeta<'_>,
    row_number: usize,
    field: &LinkedFieldMeta<'_>,
    resolved_value: Option<&ResolvedValue>,
    target_tags: Option<&TargetTags>,
) -> Result<()> {
    let LinkedField::Struct(struct_type) = &field.linked_field else {
        return Ok(());
    };

    if let Some(resolved_value) = resolved_value {
        validate_resolved_struct_value(
            meta.meta.name.as_str(),
            row_number,
            field.meta.name.as_str(),
            struct_type,
            resolved_value,
            target_tags,
        )?;
        return Ok(());
    }

    if field.meta.required && struct_type.visible_fields(target_tags).next().is_some() {
        return Err(struct_required_error(
            meta.meta.name.as_str(),
            row_number,
            field.meta.name.as_str(),
            format!(
                "table `{}` row {} field `{}` is required",
                meta.meta.name, row_number, field.meta.name
            ),
        ));
    }
    Ok(())
}

pub(super) fn validate_resolved_struct_value(
    table_name: &str,
    row_number: usize,
    field_path: &str,
    struct_type: &LinkedStructType<'_>,
    resolved_value: &ResolvedValue,
    target_tags: Option<&TargetTags>,
) -> Result<()> {
    let DataValue::Struct(children) = &resolved_value.value else {
        return Err(struct_type_error(
            table_name,
            row_number,
            field_path,
            format!(
                "table `{}` row {} field `{}` must be a JSON object for struct `{}`",
                table_name, row_number, field_path, struct_type.meta.name
            ),
            resolved_value
                .source
                .raw_value
                .as_deref()
                .map(str::to_owned)
                .unwrap_or_else(|| resolved_value.source.raw_field_path.to_string()),
            format!("JSON object for struct `{}`", struct_type.meta.name),
        ));
    };

    let mut errors = ValidationErrors::default();
    errors.check_each(struct_type.visible_fields(target_tags), |child| {
        let child_path = format!("{field_path}.{}", child.meta.name);
        let child_value = children.get(&child.meta.name);
        match &child.linked_field {
            LinkedField::Struct(nested_struct) => {
                if let Some(child_value) = child_value {
                    validate_resolved_struct_value(
                        table_name,
                        row_number,
                        &child_path,
                        nested_struct,
                        child_value,
                        target_tags,
                    )?;
                } else if child.meta.required
                    && nested_struct.visible_fields(target_tags).next().is_some()
                {
                    return Err(struct_required_error(
                        table_name,
                        row_number,
                        &child_path,
                        format!(
                            "table `{}` row {} field `{}` is required",
                            table_name, row_number, child_path
                        ),
                    ));
                }
            }
            _ => {
                if child.meta.required && child_value.is_none() {
                    return Err(struct_required_error(
                        table_name,
                        row_number,
                        &child_path,
                        format!(
                            "table `{}` row {} field `{}` is required",
                            table_name, row_number, child_path
                        ),
                    ));
                }
            }
        }
        Ok(())
    });
    errors.finish()
}

pub(super) fn validate_struct_occurrence_value(
    table_name: &str,
    row: &DataRow,
    row_number: usize,
    field_path: &str,
    struct_type: &LinkedStructType<'_>,
    target_tags: Option<&TargetTags>,
) -> Result<bool> {
    if let Some(raw) = non_empty_row_value(row, field_path) {
        validate_struct_json_cell(
            table_name,
            row_number,
            field_path,
            struct_type,
            raw,
            target_tags,
        )?;
        return Ok(true);
    }

    let occurrence_effective = struct_occurrence_has_effective_value(
        row,
        field_path,
        struct_type,
        target_tags,
        table_name,
        row_number,
    )?;
    if !occurrence_effective {
        return Ok(false);
    }

    let mut has_effective_value = false;
    let mut errors = ValidationErrors::default();
    let children = struct_type.visible_fields(target_tags);
    errors.check_each(children, |child| {
        has_effective_value |=
            validate_expanded_child(table_name, row, row_number, field_path, child, target_tags)?;
        Ok(())
    });
    errors.finish()?;
    Ok(has_effective_value)
}

fn validate_expanded_child(
    table_name: &str,
    row: &DataRow,
    row_number: usize,
    field_path: &str,
    child: &LinkedFieldMeta<'_>,
    target_tags: Option<&TargetTags>,
) -> Result<bool> {
    let child_path = format!("{field_path}.{}", child.meta.name);
    match &child.linked_field {
        LinkedField::Struct(nested_struct) => {
            let child_effective = validate_struct_occurrence_value(
                table_name,
                row,
                row_number,
                &child_path,
                nested_struct,
                target_tags,
            )?;
            if child.meta.required
                && !child_effective
                && nested_struct.visible_fields(target_tags).next().is_some()
            {
                return Err(struct_required_error(
                    table_name,
                    row_number,
                    &child_path,
                    format!(
                        "table `{}` row {} field `{}` is required",
                        table_name, row_number, child_path
                    ),
                ));
            }
            return Ok(child_effective);
        }
        LinkedField::List(element_type)
            if matches!(element_type.as_ref(), LinkedField::Struct(_)) =>
        {
            let present = crate::data::DataResolver::check_member(
                table_name,
                row,
                row_number,
                &child_path,
                child,
                target_tags,
            )?;
            if !present && child.meta.required {
                return Err(struct_required_error(
                    table_name,
                    row_number,
                    &child_path,
                    format!("field `{child_path}` is required"),
                ));
            }
            return Ok(present);
        }
        LinkedField::List(element_type) => {
            let indexed_cells = indexed_list_cells(row, &child_path);
            if let Some(raw) = non_empty_row_value(row, &child_path) {
                if let Some((_, _, first_indexed_path)) = indexed_cells.first() {
                    return Err(struct_type_error(
                        table_name,
                        row_number,
                        &child_path,
                        format!(
                            "table `{}` row {} field `{}` mixes list JSON cell with expanded list element path `{}`",
                            table_name, row_number, child_path, first_indexed_path
                        ),
                        format!("{child_path} and {first_indexed_path}"),
                        "either list JSON cell or expanded list element paths, not both",
                    ));
                }
                parse_list_cell_value(
                    table_name,
                    row_number,
                    &child_path,
                    element_type,
                    raw,
                    None,
                    ValueSourceKind::ExplicitCell,
                )?;
                return Ok(true);
            }
            if !indexed_cells.is_empty() {
                validate_indexed_list_cells(
                    table_name,
                    row_number,
                    &child_path,
                    element_type,
                    &indexed_cells,
                )?;
                return Ok(true);
            }

            let effective_value =
                effective_list_cell_value(table_name, row_number, &child_path, child, row)?;
            if child.meta.required && effective_value.is_none() {
                return Err(struct_required_error(
                    table_name,
                    row_number,
                    &child_path,
                    format!(
                        "table `{}` row {} field `{}` is required",
                        table_name, row_number, child_path
                    ),
                ));
            }
            if let Some(value) = effective_value {
                parse_list_cell_value(
                    table_name,
                    row_number,
                    &child_path,
                    element_type,
                    &value,
                    None,
                    ValueSourceKind::ExplicitCell,
                )?;
                return Ok(true);
            }
        }
        _ => {
            let effective_value =
                effective_scalar_cell_value(table_name, row_number, &child_path, child, row)?;
            if child.meta.required && effective_value.is_none() {
                return Err(struct_required_error(
                    table_name,
                    row_number,
                    &child_path,
                    format!(
                        "table `{}` row {} field `{}` is required",
                        table_name, row_number, child_path
                    ),
                ));
            }
            if let Some(value) = effective_value {
                parse_scalar_field_value(table_name, row_number, &child_path, child, &value)?;
                return Ok(true);
            }
        }
    }
    Ok(false)
}

// Only the raw validation fallback needs a preflight. A missing optional
// parent suppresses required-child diagnostics, even for nested children.
fn struct_occurrence_has_effective_value(
    row: &DataRow,
    field_path: &str,
    struct_type: &LinkedStructType<'_>,
    target_tags: Option<&TargetTags>,
    table_name: &str,
    row_number: usize,
) -> Result<bool> {
    if non_empty_row_value(row, field_path).is_some() {
        return Ok(true);
    }

    for child in struct_type.visible_fields(target_tags) {
        let child_path = format!("{field_path}.{}", child.meta.name);
        match &child.linked_field {
            LinkedField::Struct(nested_struct) => {
                if struct_occurrence_has_effective_value(
                    row,
                    &child_path,
                    nested_struct,
                    target_tags,
                    table_name,
                    row_number,
                )? {
                    return Ok(true);
                }
            }
            LinkedField::List(_) => {
                if effective_list_cell_value(table_name, row_number, &child_path, child, row)?
                    .is_some()
                    || has_indexed_list_cells(row, &child_path)
                {
                    return Ok(true);
                }
            }
            _ => {
                if effective_scalar_cell_value(table_name, row_number, &child_path, child, row)?
                    .is_some()
                {
                    return Ok(true);
                }
            }
        }
    }

    Ok(false)
}

pub(super) fn visible_required_struct_child_count(
    struct_type: &LinkedStructType<'_>,
    target_tags: Option<&TargetTags>,
) -> usize {
    struct_type
        .visible_fields(target_tags)
        .filter(|field| field.meta.required)
        .count()
}

pub(super) fn validate_struct_child_path(
    table_name: &str,
    row_number: usize,
    full_path: &str,
    struct_type: &LinkedStructType<'_>,
    path: &str,
) -> Result<()> {
    let Some((segment, rest)) = path.split_once('.') else {
        if struct_type.field(path).is_some() {
            return Ok(());
        }
        if let Some((list_field_name, _)) = parse_list_element_path(path)
            && struct_type
                .field(list_field_name)
                .is_some_and(|field| matches!(field.linked_field, LinkedField::List(_)))
        {
            return Ok(());
        }
        return Err(struct_type_error(
            table_name,
            row_number,
            full_path,
            format!(
                "table `{}` row {} field `{}` references unknown struct child `{}`",
                table_name, row_number, full_path, path
            ),
            path,
            "declared struct child field",
        ));
    };

    if let Some((root, _)) = parse_list_element_path(segment)
        && let Some(field) = struct_type.field(root)
        && let LinkedField::List(element) = &field.linked_field
        && let LinkedField::Struct(ty) = element.as_ref()
    {
        return validate_struct_child_path(table_name, row_number, full_path, ty, rest);
    }
    let Some(child) = struct_type.field(segment) else {
        return Err(struct_type_error(
            table_name,
            row_number,
            full_path,
            format!(
                "table `{}` row {} field `{}` references unknown struct child `{}`",
                table_name, row_number, full_path, segment
            ),
            segment,
            "declared struct child field",
        ));
    };
    if is_expanded_vector_component(child, rest) {
        return Ok(());
    }
    let LinkedField::Struct(nested_struct) = &child.linked_field else {
        return Err(struct_type_error(
            table_name,
            row_number,
            full_path,
            format!(
                "table `{}` row {} field `{}` uses child path but `{}` is not a struct field",
                table_name, row_number, full_path, segment
            ),
            segment,
            "struct field before nested child path",
        ));
    };
    validate_struct_child_path(table_name, row_number, full_path, nested_struct, rest)
}

pub(super) fn validate_supported_field_type(
    meta: &LinkedTableMeta<'_>,
    field: &LinkedFieldMeta<'_>,
) -> Result<()> {
    match (&field.linked_field, field.meta.layout) {
        (LinkedField::Struct(_), None) => Ok(()),
        (LinkedField::Struct(_), Some(layout)) => Err(struct_config_error(
            meta.meta.name.as_str(),
            field.meta.name.as_str(),
            format!(
                "table `{}` field `{}` uses struct type `{}` with unsupported layout; struct source layout is decided by source headers or keys",
                meta.meta.name, field.meta.name, field.meta.field_type
            ),
            format!("struct layout {layout:?}"),
            "struct field without explicit source layout",
        )),
        (LinkedField::List(_), None | Some(ValueLayout::JsonCell)) => Ok(()),
        (LinkedField::List(_), Some(ValueLayout::ScalarCell | ValueLayout::ExpandedValue)) => {
            Err(struct_config_error(
                meta.meta.name.as_str(),
                field.meta.name.as_str(),
                format!(
                    "table `{}` field `{}` uses unsupported layout; list fields must use JSON cell values in this phase",
                    meta.meta.name, field.meta.name
                ),
                format!("list layout {:?}", field.meta.layout),
                "JSON cell layout for list fields",
            ))
        }
        (_, None | Some(ValueLayout::ScalarCell)) => Ok(()),
        (_, Some(ValueLayout::JsonCell | ValueLayout::ExpandedValue)) => Err(struct_config_error(
            meta.meta.name.as_str(),
            field.meta.name.as_str(),
            format!(
                "table `{}` field `{}` uses unsupported layout; non-struct fields only support scalar_cell in this phase",
                meta.meta.name, field.meta.name
            ),
            format!("scalar layout {:?}", field.meta.layout),
            "scalar_cell layout for non-struct fields",
        )),
    }
}

pub(super) fn validate_value_type_at_row_number(
    meta: &LinkedTableMeta<'_>,
    field: &LinkedFieldMeta<'_>,
    value: &str,
    row_number: usize,
    target_tags: Option<&TargetTags>,
) -> Result<()> {
    match &field.linked_field {
        LinkedField::Struct(struct_type) => {
            return validate_struct_json_cell(
                meta.meta.name.as_str(),
                row_number,
                field.meta.name.as_str(),
                struct_type,
                value,
                target_tags,
            );
        }
        LinkedField::List(element_type) => {
            return parse_list_cell_value(
                meta.meta.name.as_str(),
                row_number,
                field.meta.name.as_str(),
                element_type,
                value,
                None,
                ValueSourceKind::ExplicitCell,
            )
            .map(|_| ());
        }
        _ => {}
    }

    parse_scalar_field_value(
        meta.meta.name.as_str(),
        row_number,
        field.meta.name.as_str(),
        field,
        value,
    )
    .map(|_| ())
}

fn validate_struct_json_cell(
    table_name: &str,
    row_number: usize,
    field_path: &str,
    struct_type: &LinkedStructType<'_>,
    raw: &str,
    target_tags: Option<&TargetTags>,
) -> Result<()> {
    let value: serde_json::Value = serde_json::from_str(raw).map_err(|source| {
        struct_type_error(
            table_name,
            row_number,
            field_path,
            format!(
                "table `{}` row {} field `{}` has invalid struct JSON: {}",
                table_name, row_number, field_path, source
            ),
            raw,
            "valid JSON object for struct field",
        )
    })?;
    let object = value.as_object().ok_or_else(|| {
        struct_type_error(
            table_name,
            row_number,
            field_path,
            format!(
                "table `{}` row {} field `{}` must be a JSON object for struct `{}`",
                table_name, row_number, field_path, struct_type.meta.name
            ),
            value.to_string(),
            format!("JSON object for struct `{}`", struct_type.meta.name),
        )
    })?;

    let mut errors = ValidationErrors::default();
    errors.check_each(object.keys(), |key| {
        if struct_type.field(key).is_none() {
            return Err(struct_type_error(
                table_name,
                row_number,
                field_path,
                format!(
                    "table `{}` row {} field `{}` contains unknown struct key `{}`",
                    table_name, row_number, field_path, key
                ),
                key,
                format!("declared key in struct `{}`", struct_type.meta.name),
            ));
        }
        Ok(())
    });
    errors.check_each(struct_type.visible_fields(target_tags), |child| {
        let child_path = format!("{field_path}.{}", child.meta.name);
        let child_value = object.get(&child.meta.name);
        let default_value = child.meta.default.as_ref().map(toml_default_to_json_value);
        let effective_value = child_value.or(default_value.as_ref());
        let is_empty = effective_value.map(json_value_is_empty).unwrap_or(true);

        if child.meta.required && is_empty {
            return Err(struct_required_error(
                table_name,
                row_number,
                &child_path,
                format!(
                    "table `{}` row {} field `{}` is required",
                    table_name, row_number, child_path
                ),
            ));
        }
        if is_empty {
            return Ok(());
        }

        match &child.linked_field {
            LinkedField::Struct(nested_struct) => {
                let raw = effective_value.expect("checked non-empty").to_string();
                validate_struct_json_cell(
                    table_name,
                    row_number,
                    &child_path,
                    nested_struct,
                    &raw,
                    target_tags,
                )?;
            }
            LinkedField::List(element_type)
                if matches!(element_type.as_ref(), LinkedField::Struct(_)) =>
            {
                let row = [(
                    child_path.clone(),
                    effective_value.expect("checked non-empty").to_string(),
                )]
                .into_iter()
                .collect::<DataRow>();
                crate::data::DataResolver::check_member(
                    table_name,
                    &row,
                    row_number,
                    &child_path,
                    child,
                    target_tags,
                )?;
            }
            LinkedField::List(element_type) => {
                parse_list_json_value(
                    table_name,
                    row_number,
                    &child_path,
                    element_type,
                    effective_value.expect("checked non-empty"),
                    None,
                    ValueSourceKind::ExplicitCell,
                )?;
            }
            _ => {
                let scalar = json_value_to_scalar_cell_for_field(
                    effective_value.expect("checked non-empty"),
                    table_name,
                    row_number,
                    &child_path,
                )?;
                parse_scalar_field_value(table_name, row_number, &child_path, child, &scalar)?;
            }
        }
        Ok(())
    });
    errors.finish()
}

fn effective_scalar_cell_value(
    table_name: &str,
    row_number: usize,
    field_path: &str,
    field: &LinkedFieldMeta<'_>,
    row: &DataRow,
) -> Result<Option<String>> {
    if let Some(raw) = non_empty_row_value(row, field_path) {
        return Ok(Some(raw.to_owned()));
    }
    let Some(default_value) = non_empty_default(field.meta.default.as_ref()) else {
        return Ok(None);
    };
    json_value_to_scalar_cell_for_field(&default_value, table_name, row_number, field_path)
        .map(Some)
}

fn effective_list_cell_value(
    table_name: &str,
    row_number: usize,
    field_path: &str,
    field: &LinkedFieldMeta<'_>,
    row: &DataRow,
) -> Result<Option<String>> {
    if let Some(raw) = non_empty_row_value(row, field_path) {
        return Ok(Some(raw.to_owned()));
    }
    let Some(default_value) = non_empty_default(field.meta.default.as_ref()) else {
        return Ok(None);
    };
    json_value_to_cell(&default_value).map(Some).map_err(|_| {
        struct_type_error(
            table_name,
            row_number,
            field_path,
            format!(
                "table `{}` row {} field `{}` must be a JSON array",
                table_name, row_number, field_path
            ),
            default_value.to_string(),
            "JSON array for list field default",
        )
    })
}

fn validate_indexed_list_cells(
    table_name: &str,
    row_number: usize,
    field_path: &str,
    element_type: &LinkedField<'_>,
    indexed_cells: &[(usize, &str, &str)],
) -> Result<()> {
    for (expected_index, &(index, raw, element_path)) in indexed_cells.iter().enumerate() {
        if index != expected_index {
            return Err(struct_type_error(
                table_name,
                row_number,
                field_path,
                format!(
                    "table `{}` row {} field `{}` has non-contiguous expanded list element path `{}`; expected `{}`",
                    table_name,
                    row_number,
                    field_path,
                    element_path,
                    list_element_path(field_path, expected_index)
                ),
                element_path,
                list_element_path(field_path, expected_index),
            ));
        }
        parse_scalar_for_type(table_name, row_number, element_path, element_type, raw).map_err(
            |_| {
                struct_type_error(
                    table_name,
                    row_number,
                    element_path,
                    format!(
                        "table `{}` row {} field `{}` value `{}` does not match list element type",
                        table_name, row_number, element_path, raw
                    ),
                    raw,
                    "value matching list element type",
                )
            },
        )?;
    }
    Ok(())
}
