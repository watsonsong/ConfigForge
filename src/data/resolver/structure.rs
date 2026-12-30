// Copyright (c) 2026 ConfigForge contributors
// SPDX-License-Identifier: Apache-2.0

use super::cells::{
    resolve_color_cell_value, resolve_list_cell_value, resolve_scalar_cell_value,
    resolve_vector_cell_value,
};
use super::{ValueContext, resolver_value_error};
use crate::Result;
use crate::data::value_conversion::{
    json_value_is_empty, json_value_to_cell, toml_default_to_json_value,
};
use crate::data::{DataValue, ResolvedStruct, ResolvedValue, ValueSourceKind};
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
    resolve_struct_cell(context, struct_type, None)
}

pub(super) fn resolve_struct_cell(
    context: ValueContext<'_, '_>,
    struct_type: &LinkedStructType<'_>,
    previous: Option<&super::ResolvedRow>,
) -> Result<Option<ResolvedValue>> {
    if let Some(raw) = context
        .row
        .non_empty_cell_at(context.field_path, context.path.slot)
    {
        // Only successful, explicit JSON cells within one schema and target
        // are self-contained. Keep the current row's own source block.
        let previous = previous
            .and_then(|row| row.get(context.field_path))
            .filter(|v| v.source.kind == ValueSourceKind::ExplicitCell);
        if let Some(last) = previous
            && last.source.raw_value.as_deref() == Some(&raw)
        {
            return Ok(Some(context.explicit(last.value.clone(), raw)));
        }
        let value: serde_json::Value = serde_json::from_str(&raw).map_err(|source| {
            resolver_value_error(
                context,
                CF_DATA_INVALID_TYPE,
                format!(
                    "table `{}` row {} field `{}` has invalid struct JSON: {}",
                    context.table_name, context.row_number, context.field_path, source
                ),
                &*raw,
                format!("JSON object for struct `{}`", struct_type.meta.name),
                "Use JSON object syntax or expanded struct child columns, not malformed JSON.",
            )
        })?;
        let prior = previous.and_then(|v| match &v.value {
            DataValue::Struct(fields) => Some(fields),
            _ => None,
        });
        let children = resolve_object(context, struct_type, &value, Some(&raw), prior)?;
        return Ok(Some(context.explicit(DataValue::Struct(children), raw)));
    }

    let mut children = Vec::new();
    for (child, child_path) in context
        .path
        .children(&struct_type.fields, context.target_tags)
    {
        if let Some(value) = resolve_field_value(context.at(child_path), child)? {
            children.push(value);
        }
    }

    // Expanded parents exist only when a visible child resolves. An explicit
    // JSON object (including {}) is handled above and always has a source.
    Ok((!children.is_empty()).then(|| {
        context.computed_empty_object(DataValue::Struct(ResolvedStruct::new(
            context.field_path,
            children,
        )))
    }))
}

pub(super) fn resolve_struct_json_value(
    context: ValueContext<'_, '_>,
    struct_type: &LinkedStructType<'_>,
    value: &serde_json::Value,
    raw: Option<&str>,
) -> Result<ResolvedStruct> {
    resolve_object(context, struct_type, value, raw, None)
}

fn resolve_object(
    context: ValueContext<'_, '_>,
    struct_type: &LinkedStructType<'_>,
    value: &serde_json::Value,
    raw: Option<&str>,
    previous: Option<&ResolvedStruct>,
) -> Result<ResolvedStruct> {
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
        if struct_type.field(key).is_none() {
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
    let mut children = Vec::with_capacity(object.len());
    for (child, child_path) in context
        .path
        .children(&struct_type.fields, context.target_tags)
    {
        let child_context = context.at(child_path);
        let default;
        let (child_value, source_is_default) = if let Some(value) = object.get(&child.meta.name) {
            (value, false)
        } else if let Some(value) = &child.meta.default {
            default = toml_default_to_json_value(value);
            (&default, true)
        } else {
            continue;
        };
        if json_value_is_empty(child_value) {
            continue;
        }

        let resolved_value = match &child.linked_field {
            LinkedField::Struct(nested_struct) => {
                let children = resolve_struct_json_value(
                    child_context,
                    nested_struct,
                    child_value,
                    if can_reuse_members(nested_struct) {
                        None
                    } else {
                        raw_child(&child.meta.name)
                    },
                )?;
                let value = DataValue::Struct(children);
                if source_is_default {
                    child_context.defaulted(value, child_value.to_string())
                } else {
                    child_context.explicit(value, child_value.to_string())
                }
            }
            LinkedField::List(element_type) => {
                let token = matches!(element_type.as_ref(), LinkedField::Struct(_))
                    .then(|| raw_child(&child.meta.name))
                    .flatten();
                // The enclosing object may differ. Only explicit struct arrays
                // retain their original spelling, including numeric tokens.
                if let Some(raw) = token
                    && child_value.is_array()
                    && let Some(last) = previous.and_then(|p| p.get(&child.meta.name))
                    && last.source.kind == ValueSourceKind::ExplicitCell
                    && last.source.raw_value.as_deref() == Some(raw)
                {
                    children.push(last.clone());
                    continue;
                }
                let raw = token
                    .map(|s| Ok(s.to_owned()))
                    .unwrap_or_else(|| json_value_to_cell(child_value))
                    .map_err(|_| {
                        resolver_value_error(
                            child_context,
                            CF_DATA_INVALID_TYPE,
                            format!(
                                "table `{}` row {} field `{}` must be a JSON array",
                                context.table_name, context.row_number, child_path.text
                            ),
                            child_value.to_string(),
                            "JSON array",
                            "Use JSON array syntax for list field values.",
                        )
                    })?;
                let kind = if source_is_default {
                    ValueSourceKind::DefaultValue
                } else {
                    ValueSourceKind::ExplicitCell
                };
                // The parent has already parsed real arrays. Preserve the raw
                // text for source traces and token-sensitive nested fields.
                let array = match (element_type.as_ref(), child_value.as_array()) {
                    (LinkedField::Struct(ty), Some(values))
                        if !source_is_default && can_reuse_members(ty) =>
                    {
                        super::struct_list::parsed(child_context, ty, values)?
                    }
                    (LinkedField::Struct(_), _) => {
                        child_context.parse_list_cell(element_type, &raw, kind)?
                    }
                    (_, Some(values)) if values.iter().all(|v| !v.is_f64()) => {
                        crate::data::typed_value::parse_list_json_value(
                            child_context.table_name,
                            child_context.row_number,
                            child_context.field_path,
                            element_type,
                            child_value,
                            child_context.row_source,
                            kind,
                        )?
                    }
                    _ => child_context.parse_list_cell(element_type, &raw, kind)?,
                };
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
                // JSON strings are already decoded. Preserve the scalar parser's
                // range checks and diagnostics without cloning a second String.
                if !source_is_default && let Some(text) = child_value.as_str() {
                    let scalar = child_context.parse_scalar_field(child, text)?;
                    children.push(child_context.explicit(
                        DataValue::Scalar(scalar),
                        crate::data::RawText::derived(text),
                    ));
                    continue;
                }
                if !source_is_default
                    && matches!(
                        child.linked_field,
                        LinkedField::Primitive(PrimitiveFieldType::Int | PrimitiveFieldType::Int64)
                    )
                    && let Some(n) = child_value.as_i64()
                {
                    children.push(child_context.explicit(
                        DataValue::Scalar(crate::data::ScalarValue::Int(n)),
                        crate::data::RawText::derived(&n.to_string()),
                    ));
                    continue;
                }
                let raw = child_context.json_value_to_scalar_cell(child_value)?;
                let scalar = child_context.parse_scalar_field(child, &raw)?;
                if source_is_default {
                    child_context.defaulted(DataValue::Scalar(scalar), raw)
                } else {
                    child_context.explicit(DataValue::Scalar(scalar), raw)
                }
            }
        };
        children.push(resolved_value);
    }
    Ok(ResolvedStruct::new(context.field_path, children))
}

// Only leaf objects can discard the per-element JSON spelling. Nested
// structures, lists and integer vectors can require original number tokens.
fn can_reuse_members(ty: &LinkedStructType<'_>) -> bool {
    ty.fields.iter().all(|field| {
        !matches!(
            field.linked_field,
            LinkedField::Struct(_) | LinkedField::List(_)
        ) && !field.primitive_type().is_some_and(|p| p.is_int_vector())
    })
}
