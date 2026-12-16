// Copyright (c) 2026 ConfigForge contributors
// SPDX-License-Identifier: Apache-2.0

use super::cells::first_vector_component_cell;
use super::cells::{
    resolve_color_cell_value, resolve_list_cell_value, resolve_scalar_cell_value,
    resolve_vector_cell_value,
};
use super::{
    ValueContext, field_is_visible, non_empty_row_value, resolver_value_error, struct_child,
};
use crate::Result;
use crate::data::source_path::indexed_list_cells;
use crate::data::value_conversion::{
    json_value_is_empty, json_value_to_cell, toml_default_to_json_value,
};
use crate::data::{DataValue, ResolvedValue, ValueSourceKind};
use crate::diagnostic::code::{CF_DATA_INVALID_TYPE, CF_DATA_SOURCE_SCHEMA_INVALID};
use crate::meta::{LinkedField, LinkedFieldMeta, LinkedStructType, PrimitiveFieldType};
use std::collections::BTreeMap;

pub(super) fn resolve_field_value(
    context: ValueContext<'_, '_>,
    field: &LinkedFieldMeta<'_>,
) -> Result<Option<ResolvedValue>> {
    match &field.linked_field {
        LinkedField::Struct(struct_type) => resolve_struct_occurrence_value(context, struct_type),
        LinkedField::List(element_type) => resolve_list_cell_value(context, element_type, field),
        LinkedField::Primitive(PrimitiveFieldType::Color) => {
            resolve_color_cell_value(context, field)
        }
        LinkedField::Primitive(
            PrimitiveFieldType::Vector2
            | PrimitiveFieldType::Vector3
            | PrimitiveFieldType::Vector4
            | PrimitiveFieldType::Vector2Int
            | PrimitiveFieldType::Vector3Int
            | PrimitiveFieldType::Vector4Int,
        ) => resolve_vector_cell_value(context, field),
        _ => resolve_scalar_cell_value(context, field),
    }
}

pub(super) fn resolve_struct_occurrence_value(
    context: ValueContext<'_, '_>,
    struct_type: &LinkedStructType<'_>,
) -> Result<Option<ResolvedValue>> {
    if let Some(raw) = non_empty_row_value(context.row, context.field_path) {
        let value: serde_json::Value = serde_json::from_str(raw).map_err(|source| {
            resolver_value_error(
                context,
                CF_DATA_INVALID_TYPE,
                format!(
                    "table `{}` row {} field `{}` has invalid struct JSON: {}",
                    context.table_name, context.row_number, context.field_path, source
                ),
                raw,
                format!("JSON object for struct `{}`", struct_type.meta.name),
                "Use JSON object syntax or expanded struct child columns, not malformed JSON.",
            )
        })?;
        let children = resolve_struct_json_value(context, struct_type, &value, Some(raw))?;
        return Ok(Some(context.explicit(DataValue::Struct(children), raw)));
    }

    if !struct_occurrence_has_effective_value(context, struct_type)? {
        return Ok(None);
    }

    let mut children = BTreeMap::new();
    for child in struct_type
        .fields
        .iter()
        .filter(|child| field_is_visible(child, context.target_tags))
    {
        let child_path = format!("{}.{}", context.field_path, child.meta.name);
        if let Some(value) = resolve_field_value(context.at(&child_path), child)? {
            children.insert(child.meta.name.clone(), value);
        }
    }

    Ok(Some(
        context.computed_empty_object(DataValue::Struct(children)),
    ))
}

fn resolve_struct_json_value(
    context: ValueContext<'_, '_>,
    struct_type: &LinkedStructType<'_>,
    value: &serde_json::Value,
    raw: Option<&str>,
) -> Result<BTreeMap<String, ResolvedValue>> {
    let object = value.as_object().ok_or_else(|| {
        resolver_value_error(
            context,
            CF_DATA_INVALID_TYPE,
            format!(
                "table `{}` row {} field `{}` must be a JSON object for struct `{}`",
                context.table_name, context.row_number, context.field_path, struct_type.meta.name
            ),
            value.to_string(),
            format!("JSON object for struct `{}`", struct_type.meta.name),
            "Use JSON object syntax for struct field values.",
        )
    })?;
    for key in object.keys() {
        if struct_child(struct_type, key).is_none() {
            return Err(resolver_value_error(
                context,
                CF_DATA_SOURCE_SCHEMA_INVALID,
                format!(
                    "table `{}` row {} field `{}` contains unknown struct key `{}`",
                    context.table_name, context.row_number, context.field_path, key
                ),
                key.as_str(),
                format!("known child of struct `{}`", struct_type.meta.name),
                "Remove the unknown key or declare it as a struct field in Meta.",
            ));
        }
    }

    // Preserve number tokens through nested JSON objects without changing
    // serde_json number serialization for unrelated runtime formats.
    let raw_children = std::cell::OnceCell::new();
    let raw_child = |name: &str| {
        let text = raw?;
        let fields: &BTreeMap<String, &serde_json::value::RawValue> =
            raw_children.get_or_init(|| serde_json::from_str(text).expect("validated JSON object"));
        fields.get(name).map(|v| v.get())
    };
    let mut children = BTreeMap::new();
    for child in struct_type
        .fields
        .iter()
        .filter(|child| field_is_visible(child, context.target_tags))
    {
        let child_path = format!("{}.{}", context.field_path, child.meta.name);
        let child_context = context.at(&child_path);
        let default_value = child.meta.default.as_ref().map(toml_default_to_json_value);
        let Some(child_value) = object.get(&child.meta.name).or(default_value.as_ref()) else {
            continue;
        };
        if json_value_is_empty(child_value) {
            continue;
        }
        let source_is_default = !object.contains_key(&child.meta.name) && default_value.is_some();
        let resolved_value = match &child.linked_field {
            LinkedField::Struct(nested_struct) => {
                let children = resolve_struct_json_value(
                    child_context,
                    nested_struct,
                    child_value,
                    raw_child(&child.meta.name),
                )?;
                let value = DataValue::Struct(children);
                if source_is_default {
                    child_context.defaulted(value, child_value.to_string())
                } else {
                    child_context.explicit(value, child_value.to_string())
                }
            }
            LinkedField::List(element_type) => {
                let raw = json_value_to_cell(child_value).map_err(|_| {
                    resolver_value_error(
                        child_context,
                        CF_DATA_INVALID_TYPE,
                        format!(
                            "table `{}` row {} field `{}` must be a JSON array",
                            context.table_name, context.row_number, child_path
                        ),
                        child_value.to_string(),
                        "JSON array",
                        "Use JSON array syntax for list field values.",
                    )
                })?;
                let array = child_context.parse_list_cell(
                    element_type,
                    &raw,
                    if source_is_default {
                        ValueSourceKind::DefaultValue
                    } else {
                        ValueSourceKind::ExplicitCell
                    },
                )?;
                if source_is_default {
                    child_context.defaulted(DataValue::Array(array), raw)
                } else {
                    child_context.explicit(DataValue::Array(array), raw)
                }
            }
            LinkedField::Primitive(PrimitiveFieldType::Color) => {
                let raw = json_value_to_cell(child_value)?;
                let color = child_context.parse_color_field(child, &raw)?;
                if source_is_default {
                    child_context.defaulted(DataValue::Color(color), raw)
                } else {
                    child_context.explicit(DataValue::Color(color), raw)
                }
            }
            LinkedField::Primitive(
                PrimitiveFieldType::Vector2
                | PrimitiveFieldType::Vector3
                | PrimitiveFieldType::Vector4
                | PrimitiveFieldType::Vector2Int
                | PrimitiveFieldType::Vector3Int
                | PrimitiveFieldType::Vector4Int,
            ) => {
                let raw = if child.primitive_type().is_some_and(|p| p.is_int_vector())
                    && !child_value.is_string()
                    && let Some(text) = raw_child(&child.meta.name)
                {
                    text.to_owned()
                } else {
                    json_value_to_cell(child_value)?
                };
                let vector = child_context.parse_vector_field(child, &raw)?;
                if source_is_default {
                    child_context.defaulted(DataValue::Vector(vector), raw)
                } else {
                    child_context.explicit(DataValue::Vector(vector), raw)
                }
            }
            _ => {
                let raw = child_context.json_value_to_scalar_cell(child_value)?;
                let scalar = child_context.parse_scalar_field(child, &raw)?;
                if source_is_default {
                    child_context.defaulted(DataValue::Scalar(scalar), raw)
                } else {
                    child_context.explicit(DataValue::Scalar(scalar), raw)
                }
            }
        };
        children.insert(child.meta.name.clone(), resolved_value);
    }
    Ok(children)
}

fn struct_occurrence_has_effective_value(
    context: ValueContext<'_, '_>,
    struct_type: &LinkedStructType<'_>,
) -> Result<bool> {
    if non_empty_row_value(context.row, context.field_path).is_some() {
        return Ok(true);
    }

    for child in struct_type
        .fields
        .iter()
        .filter(|child| field_is_visible(child, context.target_tags))
    {
        let child_path = format!("{}.{}", context.field_path, child.meta.name);
        let child_context = context.at(&child_path);
        match &child.linked_field {
            LinkedField::Struct(nested_struct) => {
                if struct_occurrence_has_effective_value(child_context, nested_struct)? {
                    return Ok(true);
                }
            }
            LinkedField::List(element_type) => {
                if non_empty_row_value(context.row, &child_path).is_some()
                    || !indexed_list_cells(context.row, &child_path).is_empty()
                {
                    return Ok(true);
                }
                let Some(default) = child.meta.default.as_ref() else {
                    continue;
                };
                let default_value = toml_default_to_json_value(default);
                if json_value_is_empty(&default_value) {
                    continue;
                }
                let raw = json_value_to_cell(&default_value).map_err(|_| {
                    resolver_value_error(
                        child_context,
                        CF_DATA_INVALID_TYPE,
                        format!(
                            "table `{}` row {} field `{}` must be a JSON array",
                            context.table_name, context.row_number, child_path
                        ),
                        default_value.to_string(),
                        "JSON array",
                        "Use JSON array syntax for list default values.",
                    )
                })?;
                child_context.parse_list_cell(element_type, &raw, ValueSourceKind::DefaultValue)?;
                return Ok(true);
            }
            _ => {
                if non_empty_row_value(context.row, &child_path).is_some()
                    || first_vector_component_cell(child_context, child).is_some()
                {
                    return Ok(true);
                }
                let Some(default) = child.meta.default.as_ref() else {
                    continue;
                };
                let default_value = toml_default_to_json_value(default);
                if json_value_is_empty(&default_value) {
                    continue;
                }
                let raw = match child.primitive_type() {
                    Some(PrimitiveFieldType::Color)
                    | Some(PrimitiveFieldType::Vector2)
                    | Some(PrimitiveFieldType::Vector3)
                    | Some(PrimitiveFieldType::Vector4)
                    | Some(PrimitiveFieldType::Vector2Int)
                    | Some(PrimitiveFieldType::Vector3Int)
                    | Some(PrimitiveFieldType::Vector4Int) => json_value_to_cell(&default_value)?,
                    _ => child_context.json_value_to_scalar_cell(&default_value)?,
                };
                match child.primitive_type() {
                    Some(PrimitiveFieldType::Color) => {
                        child_context.parse_color_field(child, &raw)?;
                    }
                    Some(
                        PrimitiveFieldType::Vector2
                        | PrimitiveFieldType::Vector3
                        | PrimitiveFieldType::Vector4
                        | PrimitiveFieldType::Vector2Int
                        | PrimitiveFieldType::Vector3Int
                        | PrimitiveFieldType::Vector4Int,
                    ) => {
                        child_context.parse_vector_field(child, &raw)?;
                    }
                    _ => {
                        child_context.parse_scalar_field(child, &raw)?;
                    }
                }
                return Ok(true);
            }
        }
    }

    Ok(false)
}
