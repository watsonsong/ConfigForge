// Copyright (c) 2026 ConfigForge contributors
// SPDX-License-Identifier: Apache-2.0

use super::{ValueContext, non_empty_row_value, resolver_value_error};
use crate::Result;
use crate::data::source_path::{indexed_list_cells, list_element_path};
use crate::data::typed_value::parse_scalar_for_type;
use crate::data::value_conversion::{
    json_value_is_empty, json_value_to_cell, toml_default_to_json_value,
};
use crate::data::{ArrayElementValue, DataValue, ResolvedValue, ValueSourceKind};
use crate::diagnostic::code::{CF_DATA_INVALID_TYPE, CF_DATA_SOURCE_SCHEMA_INVALID};
use crate::meta::{LinkedField, LinkedFieldMeta, VectorFormat};

pub(super) fn resolve_color_cell_value(
    context: ValueContext<'_, '_>,
    field: &LinkedFieldMeta<'_>,
) -> Result<Option<ResolvedValue>> {
    if let Some(raw) = non_empty_row_value(context.row, context.field_path) {
        let color = context.parse_color_field(field, raw)?;
        return Ok(Some(context.explicit(DataValue::Color(color), raw)));
    }

    let Some(default) = field.meta.default.as_ref() else {
        return Ok(None);
    };
    let default_value = toml_default_to_json_value(default);
    if json_value_is_empty(&default_value) {
        return Ok(None);
    }
    let raw = json_value_to_cell(&default_value).map_err(|_| {
        resolver_value_error(
            context,
            CF_DATA_INVALID_TYPE,
            format!(
                "table `{}` row {} field `{}` must be a color cell value",
                context.table_name, context.row_number, context.field_path
            ),
            default_value.to_string(),
            "string, numeric array, or object color value",
            "Use a default value that matches the field color_format.",
        )
    })?;
    let color = context.parse_color_field(field, &raw)?;
    Ok(Some(context.defaulted(DataValue::Color(color), raw)))
}

pub(super) fn resolve_vector_cell_value(
    context: ValueContext<'_, '_>,
    field: &LinkedFieldMeta<'_>,
) -> Result<Option<ResolvedValue>> {
    if let Some(raw) = non_empty_row_value(context.row, context.field_path) {
        if let Some(expanded_path) = first_vector_component_cell(context, field) {
            return Err(resolver_value_error(
                context,
                CF_DATA_SOURCE_SCHEMA_INVALID,
                format!(
                    "table `{}` row {} field `{}` mixes vector cell with expanded vector component path `{}`",
                    context.table_name, context.row_number, context.field_path, expanded_path
                ),
                format!("{} and {}", context.field_path, expanded_path),
                "either one vector cell or expanded vector component cells",
                "Use only one vector source layout for the field in the same row.",
            ));
        }
        let vector = context.parse_vector_field(field, raw)?;
        return Ok(Some(context.explicit(DataValue::Vector(vector), raw)));
    }

    if field.meta.vector_format == Some(VectorFormat::Expanded)
        && let Some((raw, paths)) = expanded_vector_raw_value(context, field)?
    {
        let vector = context.parse_vector_field(field, &raw)?;
        return Ok(Some(
            context.explicit(DataValue::Vector(vector), paths.join(",")),
        ));
    }

    let Some(default) = field.meta.default.as_ref() else {
        return Ok(None);
    };
    let default_value = toml_default_to_json_value(default);
    if json_value_is_empty(&default_value) {
        return Ok(None);
    }
    let raw = json_value_to_cell(&default_value).map_err(|_| {
        resolver_value_error(
            context,
            CF_DATA_INVALID_TYPE,
            format!(
                "table `{}` row {} field `{}` must be a vector cell value",
                context.table_name, context.row_number, context.field_path
            ),
            default_value.to_string(),
            "string, numeric array, or object vector value",
            "Use a default value that matches the field vector_format.",
        )
    })?;
    let vector = context.parse_vector_field(field, &raw)?;
    Ok(Some(context.defaulted(DataValue::Vector(vector), raw)))
}

pub(super) fn resolve_list_cell_value(
    context: ValueContext<'_, '_>,
    element_type: &LinkedField<'_>,
    field: &LinkedFieldMeta<'_>,
) -> Result<Option<ResolvedValue>> {
    let indexed_cells = indexed_list_cells(context.row, context.field_path);
    if let Some(raw) = non_empty_row_value(context.row, context.field_path) {
        if let Some((_, _, first_indexed_path)) = indexed_cells.first() {
            return Err(resolver_value_error(
                context,
                CF_DATA_SOURCE_SCHEMA_INVALID,
                format!(
                    "table `{}` row {} field `{}` mixes list JSON cell with expanded list element path `{}`",
                    context.table_name, context.row_number, context.field_path, first_indexed_path
                ),
                format!("{} and {}", context.field_path, first_indexed_path),
                "either one list JSON cell or expanded list element cells",
                "Use only one list source layout for the field in the same row.",
            ));
        }
        let array = context.parse_list_cell(element_type, raw, ValueSourceKind::ExplicitCell)?;
        return Ok(Some(context.explicit(DataValue::Array(array), raw)));
    }

    if !indexed_cells.is_empty() {
        let array = parse_indexed_list_cells(context, element_type, &indexed_cells)?;
        let raw = indexed_cells
            .iter()
            .map(|(_, _, path)| path.as_str())
            .collect::<Vec<_>>()
            .join(",");
        return Ok(Some(context.explicit(DataValue::Array(array), raw)));
    }

    let Some(default) = field.meta.default.as_ref() else {
        return Ok(None);
    };
    let default_value = toml_default_to_json_value(default);
    if json_value_is_empty(&default_value) {
        return Ok(None);
    }
    let raw = json_value_to_cell(&default_value).map_err(|_| {
        resolver_value_error(
            context,
            CF_DATA_INVALID_TYPE,
            format!(
                "table `{}` row {} field `{}` must be a JSON array",
                context.table_name, context.row_number, context.field_path
            ),
            default_value.to_string(),
            "JSON array",
            "Use JSON array syntax for list default values.",
        )
    })?;
    let array = context.parse_list_cell(element_type, &raw, ValueSourceKind::DefaultValue)?;
    Ok(Some(context.defaulted(DataValue::Array(array), raw)))
}

fn parse_indexed_list_cells(
    context: ValueContext<'_, '_>,
    element_type: &LinkedField<'_>,
    indexed_cells: &[(usize, String, String)],
) -> Result<Vec<ArrayElementValue>> {
    indexed_cells
        .iter()
        .enumerate()
        .map(|(expected_index, (index, raw, element_path))| {
            if *index != expected_index {
                let expected_path = list_element_path(context.field_path, expected_index);
                return Err(resolver_value_error(
                    context,
                    CF_DATA_SOURCE_SCHEMA_INVALID,
                    format!(
                        "table `{}` row {} field `{}` has non-contiguous expanded list element path `{}`; expected `{}`",
                        context.table_name,
                        context.row_number,
                        context.field_path,
                        element_path,
                        expected_path
                    ),
                    element_path.as_str(),
                    expected_path,
                    "Expanded list element paths must start at 0 and be contiguous.",
                ));
            }
            let scalar = parse_scalar_for_type(
                context.table_name,
                context.row_number,
                element_path,
                element_type,
                raw,
            )?;
            Ok(ArrayElementValue::scalar(scalar, Some(raw.clone())))
        })
        .collect()
}

pub(super) fn resolve_scalar_cell_value(
    context: ValueContext<'_, '_>,
    field: &LinkedFieldMeta<'_>,
) -> Result<Option<ResolvedValue>> {
    if let Some(raw) = non_empty_row_value(context.row, context.field_path) {
        let scalar = context.parse_scalar_field(field, raw)?;
        return Ok(Some(context.explicit(DataValue::Scalar(scalar), raw)));
    }

    let Some(default) = field.meta.default.as_ref() else {
        return Ok(None);
    };
    let default_value = toml_default_to_json_value(default);
    if json_value_is_empty(&default_value) {
        return Ok(None);
    }
    let raw = context.json_value_to_scalar_cell(&default_value)?;
    let scalar = context.parse_scalar_field(field, &raw)?;
    Ok(Some(context.defaulted(DataValue::Scalar(scalar), raw)))
}

fn expanded_vector_raw_value(
    context: ValueContext<'_, '_>,
    field: &LinkedFieldMeta<'_>,
) -> Result<Option<(String, Vec<String>)>> {
    let components = field.meta.vector_component_names();
    let mut raw_values = Vec::with_capacity(components.len());
    let mut paths = Vec::with_capacity(components.len());
    let mut has_component = false;
    for component in &components {
        let path = format!("{}.{}", context.field_path, component);
        paths.push(path.clone());
        if let Some(raw) = non_empty_row_value(context.row, &path) {
            has_component = true;
            raw_values.push(raw.to_owned());
        } else {
            raw_values.push(String::new());
        }
    }
    if !has_component {
        return Ok(None);
    }
    if let Some((missing_index, missing_path)) = raw_values
        .iter()
        .zip(paths.iter())
        .enumerate()
        .find_map(|(index, (raw, path))| raw.is_empty().then_some((index, path)))
    {
        return Err(resolver_value_error(
            context,
            CF_DATA_INVALID_TYPE,
            format!(
                "table `{}` row {} field `{}` has incomplete expanded vector; missing component `{}`",
                context.table_name,
                context.row_number,
                context.field_path,
                components[missing_index]
            ),
            missing_path.as_str(),
            format!("non-empty expanded vector component `{missing_path}`"),
            "Provide all vector component columns or leave the vector field empty.",
        ));
    }
    Ok(Some((raw_values.join(","), paths)))
}

pub(super) fn first_vector_component_cell(
    context: ValueContext<'_, '_>,
    field: &LinkedFieldMeta<'_>,
) -> Option<String> {
    if field.meta.vector_format != Some(VectorFormat::Expanded) {
        return None;
    }
    field
        .meta
        .vector_component_names()
        .into_iter()
        .find_map(|component| {
            let path = format!("{}.{}", context.field_path, component);
            non_empty_row_value(context.row, &path).map(|_| path)
        })
}
