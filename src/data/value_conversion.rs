// Copyright (c) 2026 ConfigForge contributors
// SPDX-License-Identifier: Apache-2.0

use crate::{ConfigForgeError, Result, diagnostic::code::CF_DATA_INVALID_TYPE};

use super::{DataRow, data_diagnostic_error};

pub(crate) fn non_empty_row_value<'a>(row: &'a DataRow, field_path: &str) -> Option<&'a str> {
    row.get(field_path)
        .map(String::as_str)
        .filter(|value| !value.trim().is_empty())
}

pub(crate) fn non_empty_default(default: Option<&crate::ConfigValue>) -> Option<serde_json::Value> {
    default
        .map(toml_default_to_json_value)
        .filter(|value| !json_value_is_empty(value))
}

pub(crate) fn toml_default_to_json_value(value: &crate::ConfigValue) -> serde_json::Value {
    match value {
        crate::ConfigValue::String(value) => serde_json::Value::String(value.clone()),
        crate::ConfigValue::Integer(value) => serde_json::Value::Number((*value).into()),
        crate::ConfigValue::Float(value) => serde_json::Number::from_f64(*value)
            .map(serde_json::Value::Number)
            .unwrap_or(serde_json::Value::Null),
        crate::ConfigValue::Boolean(value) => serde_json::Value::Bool(*value),
        crate::ConfigValue::Array(values) => {
            serde_json::Value::Array(values.iter().map(toml_default_to_json_value).collect())
        }
        _ => serde_json::Value::Null,
    }
}

pub(crate) fn json_value_is_empty(value: &serde_json::Value) -> bool {
    matches!(value, serde_json::Value::Null)
        || value.as_str().map(str::trim).is_some_and(str::is_empty)
}

pub(crate) fn json_value_to_scalar_cell(value: &serde_json::Value) -> Result<String> {
    match value {
        serde_json::Value::String(value) => Ok(value.clone()),
        serde_json::Value::Number(value) => Ok(value.to_string()),
        serde_json::Value::Bool(value) => Ok(value.to_string()),
        _ => Err(data_value_conversion_error(
            "struct scalar field value must be string, number, or bool".to_owned(),
            json_value_kind(value),
            "JSON string, number, or bool scalar",
            "Use scalar JSON values for struct scalar fields.",
        )),
    }
}

pub(crate) fn json_value_to_scalar_cell_for_field(
    value: &serde_json::Value,
    table_name: &str,
    row_number: usize,
    field_path: impl std::fmt::Display,
) -> Result<String> {
    json_value_to_scalar_cell(value).map_err(|_| {
        data_value_conversion_error(
            format!(
                "table `{table_name}` row {row_number} field `{field_path}` must be a scalar value"
            ),
            json_value_kind(value),
            "JSON string, number, or bool scalar",
            "Use scalar JSON values for struct scalar fields.",
        )
    })
}

pub(crate) fn json_value_to_cell(value: &serde_json::Value) -> Result<String> {
    match value {
        serde_json::Value::String(value) => Ok(value.clone()),
        serde_json::Value::Number(value) => Ok(value.to_string()),
        serde_json::Value::Bool(value) => Ok(value.to_string()),
        serde_json::Value::Array(_) | serde_json::Value::Object(_) => Ok(value.to_string()),
        serde_json::Value::Null => Err(data_value_conversion_error(
            "field value must not be null".to_owned(),
            "null JSON value",
            "non-null JSON value",
            "Remove null values or omit optional fields instead.",
        )),
    }
}

pub(crate) fn default_value_to_cell(
    table_name: &str,
    field_name: &str,
    default: &crate::ConfigValue,
) -> Result<String> {
    json_value_to_cell(&toml_default_to_json_value(default)).map_err(|_| {
        data_value_conversion_error(
            format!(
                "table `{table_name}` field `{field_name}` has unsupported default value `{default}`"
            ),
            default.to_string(),
            "default value convertible to a data cell",
            "Use string, number, bool, array, or table defaults; null-like defaults are not supported.",
        )
    })
}

fn data_value_conversion_error(
    message: String,
    current: impl Into<String>,
    expected: impl Into<String>,
    hint: impl Into<String>,
) -> ConfigForgeError {
    data_diagnostic_error(
        CF_DATA_INVALID_TYPE,
        "data.value_conversion",
        message,
        current,
        expected,
        hint,
    )
}

fn json_value_kind(value: &serde_json::Value) -> &'static str {
    match value {
        serde_json::Value::Null => "null JSON value",
        serde_json::Value::Bool(_) => "bool JSON value",
        serde_json::Value::Number(_) => "number JSON value",
        serde_json::Value::String(_) => "string JSON value",
        serde_json::Value::Array(_) => "array JSON value",
        serde_json::Value::Object(_) => "object JSON value",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn converts_toml_scalar_defaults_to_json_values() {
        assert_eq!(
            toml_default_to_json_value(&toml::Value::String("hello".to_owned())),
            serde_json::Value::String("hello".to_owned())
        );
        assert_eq!(
            toml_default_to_json_value(&toml::Value::Integer(42)),
            serde_json::json!(42)
        );
        assert_eq!(
            toml_default_to_json_value(&toml::Value::Float(1.5)),
            serde_json::json!(1.5)
        );
        assert_eq!(
            toml_default_to_json_value(&toml::Value::Boolean(true)),
            serde_json::Value::Bool(true)
        );
    }

    #[test]
    fn treats_null_and_blank_strings_as_empty() {
        assert!(json_value_is_empty(&serde_json::Value::Null));
        assert!(json_value_is_empty(&serde_json::Value::String(
            "  ".to_owned()
        )));
        assert!(!json_value_is_empty(&serde_json::json!(0)));
        assert!(!json_value_is_empty(&serde_json::Value::String(
            "x".to_owned()
        )));
    }

    #[test]
    fn converts_json_scalar_values_to_cells() {
        assert_eq!(
            json_value_to_scalar_cell(&serde_json::Value::String("x".to_owned())).unwrap(),
            "x"
        );
        assert_eq!(
            json_value_to_scalar_cell(&serde_json::json!(42)).unwrap(),
            "42"
        );
        assert_eq!(
            json_value_to_scalar_cell(&serde_json::Value::Bool(false)).unwrap(),
            "false"
        );
        assert!(json_value_to_scalar_cell(&serde_json::json!({ "x": 1 })).is_err());
    }

    #[test]
    fn default_value_to_cell_converts_list_defaults_to_json_cells() {
        let cell = default_value_to_cell(
            "items",
            "ids",
            &toml::Value::Array(vec![toml::Value::Integer(1), toml::Value::Integer(2)]),
        )
        .unwrap();

        assert_eq!(cell, "[1,2]");
    }

    #[test]
    fn default_value_to_cell_reports_context_for_unsupported_defaults() {
        let error = default_value_to_cell(
            "items",
            "stats",
            &toml::Value::Datetime("2026-01-01".parse().expect("valid datetime")),
        )
        .unwrap_err();

        assert!(error.to_string().contains("items"));
        assert!(error.to_string().contains("stats"));
    }
}
