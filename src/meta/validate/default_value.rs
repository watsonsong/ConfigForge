// Copyright (c) 2026 ConfigForge contributors
// SPDX-License-Identifier: Apache-2.0

use crate::meta::{
    FieldMeta, MetaDiagnostic, MetaDiagnosticCode, MetaModel, PrimitiveFieldType,
    list_element_type_name,
};

pub(super) fn validate_default_value(
    model: &MetaModel,
    owner: &str,
    field: &FieldMeta,
    diagnostics: &mut Vec<MetaDiagnostic>,
) {
    let default = if let Some(default) = &field.default {
        default
    } else {
        return;
    };

    let valid = if let Some(element_type) = list_element_type_name(&field.field_type) {
        default.as_array().is_some_and(|values| {
            values
                .iter()
                .all(|value| default_value_matches_type(model, element_type, value))
        })
    } else {
        match PrimitiveFieldType::parse(&field.field_type) {
            Some(PrimitiveFieldType::Int | PrimitiveFieldType::Int64) => {
                default.as_integer().is_some()
            }
            Some(PrimitiveFieldType::Int32) => default
                .as_integer()
                .is_some_and(|v| i32::try_from(v).is_ok()),
            Some(PrimitiveFieldType::UInt32) => default
                .as_integer()
                .is_some_and(|v| u32::try_from(v).is_ok()),
            Some(PrimitiveFieldType::UInt | PrimitiveFieldType::UInt64) => {
                default.as_integer().is_some_and(|v| v >= 0)
                    || default.as_str().is_some_and(|v| v.parse::<u64>().is_ok())
            }
            Some(PrimitiveFieldType::Float) => {
                default.as_integer().is_some() || default.as_float().is_some_and(f64::is_finite)
            }
            Some(PrimitiveFieldType::Bool) => default.as_bool().is_some(),
            Some(
                PrimitiveFieldType::String | PrimitiveFieldType::Text | PrimitiveFieldType::Asset,
            ) => default.as_str().is_some(),
            Some(primitive) if primitive.is_builtin_value_type() => default.as_str().is_some(),
            Some(_) => false,
            None => {
                if model.struct_meta(&field.field_type).is_some() {
                    return;
                }
                model
                    .enum_meta(&field.field_type)
                    .and_then(|enum_meta| {
                        default.as_str().map(|default_value| {
                            enum_meta
                                .values
                                .iter()
                                .any(|enum_value| enum_value.name == default_value)
                        })
                    })
                    .unwrap_or(false)
            }
        }
    };

    if !valid {
        diagnostics.push(MetaDiagnostic::new(
            MetaDiagnosticCode::InvalidDefaultValue,
            format!(
                "{} field `{}` default value does not match type `{}`",
                owner, field.name, field.field_type
            ),
        ));
    }
}

fn default_value_matches_type(
    model: &MetaModel,
    field_type: &str,
    default: &crate::ConfigValue,
) -> bool {
    match PrimitiveFieldType::parse(field_type) {
        Some(PrimitiveFieldType::Int | PrimitiveFieldType::Int64) => default.as_integer().is_some(),
        Some(PrimitiveFieldType::Int32) => default
            .as_integer()
            .is_some_and(|v| i32::try_from(v).is_ok()),
        Some(PrimitiveFieldType::UInt32) => default
            .as_integer()
            .is_some_and(|v| u32::try_from(v).is_ok()),
        Some(PrimitiveFieldType::UInt | PrimitiveFieldType::UInt64) => {
            default.as_integer().is_some_and(|v| v >= 0)
                || default.as_str().is_some_and(|v| v.parse::<u64>().is_ok())
        }
        Some(PrimitiveFieldType::Float) => {
            default.as_integer().is_some() || default.as_float().is_some_and(f64::is_finite)
        }
        Some(PrimitiveFieldType::Bool) => default.as_bool().is_some(),
        Some(PrimitiveFieldType::String | PrimitiveFieldType::Text | PrimitiveFieldType::Asset) => {
            default.as_str().is_some()
        }
        Some(primitive) if primitive.is_builtin_value_type() => default.as_str().is_some(),
        Some(_) => false,
        None => model.enum_meta(field_type).is_some_and(|enum_meta| {
            default.as_str().is_some_and(|default_value| {
                enum_meta
                    .values
                    .iter()
                    .any(|enum_value| enum_value.name == default_value)
            })
        }),
    }
}
