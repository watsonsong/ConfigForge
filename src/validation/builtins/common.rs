// Copyright (c) 2026 ConfigForge contributors
// SPDX-License-Identifier: Apache-2.0

use std::collections::BTreeSet;

use crate::{
    ConfigForgeError, Diagnostic, DiagnosticLocation, DiagnosticSeverity, Result,
    data::DataValue,
    diagnostic::code::CF_VALIDATION_INVALID_CONFIG,
    meta::{
        LinkedField, LinkedFieldMeta, LinkedMetaModel, LinkedTableMeta, PrimitiveFieldType,
        ValidatorMeta,
    },
};

use crate::validation::{
    ExportTableView,
    key_policy::{KeyPolicy, key_value_for_view},
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum ScalarFieldKind {
    Int,
    Float,
    Bool,
    String,
    Text,
    Asset,
    Enum,
}

impl ScalarFieldKind {
    pub(super) fn is_numeric(self) -> bool {
        matches!(self, Self::Int | Self::Float)
    }

    pub(super) fn is_string_like(self) -> bool {
        matches!(self, Self::String | Self::Text | Self::Asset)
    }

    pub(super) fn supports_regex(self) -> bool {
        self.is_string_like() || matches!(self, Self::Enum)
    }

    pub(super) fn is_comparable(self) -> bool {
        matches!(
            self,
            Self::Int | Self::Float | Self::String | Self::Text | Self::Asset | Self::Enum
        )
    }

    #[allow(dead_code)]
    pub(super) fn is_stable_key_capable(self) -> bool {
        matches!(
            self,
            Self::Int
                | Self::Float
                | Self::Bool
                | Self::String
                | Self::Text
                | Self::Asset
                | Self::Enum
        )
    }

    #[allow(dead_code)]
    pub(super) fn is_stable_sort_capable(self) -> bool {
        self.is_comparable()
    }
}

pub(super) fn validate_allowed_params(kind: &str, meta: &ValidatorMeta) -> Result<()> {
    let description = crate::validation::catalog::lookup(kind).ok_or_else(|| {
        validator_config_error(
            kind,
            format!("unknown validator {kind}"),
            kind,
            "registered built-in",
            "Check validator kind.",
        )
    })?;
    let allowed = description
        .parameters
        .iter()
        .map(|p| p.name)
        .collect::<BTreeSet<_>>();
    for key in meta.params.keys() {
        if !allowed.contains(key.as_str()) {
            return Err(validator_config_error(
                kind,
                format!("validator `{kind}` has unknown parameter `{key}`"),
                key,
                format!(
                    "one of: {}",
                    allowed.iter().copied().collect::<Vec<_>>().join(", ")
                ),
                "Remove the unknown parameter or fix the parameter spelling.",
            ));
        }
    }
    Ok(())
}

pub(super) fn nested(meta: &ValidatorMeta, key: &str, allowed: &[&str]) -> Result<ValidatorMeta> {
    let table = meta.params[key]
        .as_table()
        .filter(|t| t.keys().all(|s| allowed.contains(&s.as_str())))
        .ok_or_else(|| {
            super::constraints::invalid(&meta.kind, key, "a table with supported parameters")
        })?;
    let mut inner = meta.clone();
    inner.params = table.iter().map(|(k, v)| (k.clone(), v.clone())).collect();
    Ok(inner)
}

pub(super) fn required_string(meta: &ValidatorMeta, kind: &str, key: &str) -> Result<String> {
    optional_string(meta, kind, key)?.ok_or_else(|| {
        validator_config_error(
            kind,
            format!("validator `{kind}` must set string parameter `{key}`"),
            "missing parameter",
            format!("string parameter `{key}`"),
            "Add the required string parameter to the validator config.",
        )
    })
}

pub(super) fn optional_string(
    meta: &ValidatorMeta,
    kind: &str,
    key: &str,
) -> Result<Option<String>> {
    let Some(value) = meta.params.get(key) else {
        return Ok(None);
    };
    value
        .as_str()
        .map(|value| Some(value.to_owned()))
        .ok_or_else(|| {
            validator_config_error(
                kind,
                format!("validator `{kind}` parameter `{key}` must be string"),
                value.to_string(),
                "string",
                "Use a TOML string value for this validator parameter.",
            )
        })
}

#[allow(dead_code)]
pub(super) fn optional_string_array(
    meta: &ValidatorMeta,
    kind: &str,
    key: &str,
) -> Result<Option<Vec<String>>> {
    let Some(value) = meta.params.get(key) else {
        return Ok(None);
    };
    let Some(values) = value.as_array() else {
        return Err(validator_config_error(
            kind,
            format!("validator `{kind}` parameter `{key}` must be an array of strings"),
            value.to_string(),
            "array of strings",
            "Use a TOML array containing only string values.",
        ));
    };
    values
        .iter()
        .map(|value| {
            value.as_str().map(str::to_owned).ok_or_else(|| {
                validator_config_error(
                    kind,
                    format!("validator `{kind}` parameter `{key}` must be an array of strings"),
                    value.to_string(),
                    "string array element",
                    "Use only TOML string values in this array.",
                )
            })
        })
        .collect::<Result<Vec<_>>>()
        .map(Some)
}

pub(super) fn optional_bool(meta: &ValidatorMeta, kind: &str, key: &str) -> Result<Option<bool>> {
    let Some(value) = meta.params.get(key) else {
        return Ok(None);
    };
    value.as_bool().map(Some).ok_or_else(|| {
        validator_config_error(
            kind,
            format!("validator `{kind}` parameter `{key}` must be bool"),
            value.to_string(),
            "bool",
            "Use true or false for this validator parameter.",
        )
    })
}

pub(super) fn optional_number(meta: &ValidatorMeta, kind: &str, key: &str) -> Result<Option<f64>> {
    use super::numeric::{Number, optional_numeric};
    match optional_numeric(meta, kind, key)? {
        None => Ok(None),
        Some(Number::Float(v)) => Ok(Some(v)),
        Some(Number::UInt(n)) if Number::Float(n as f64) == Number::UInt(n) => Ok(Some(n as f64)),
        Some(Number::UInt(n)) => Err(validator_config_error(
            kind,
            "unsigned integer loses precision as float".to_owned(),
            n.to_string(),
            "exactly representable number",
            "Use an exactly representable value.",
        )),
        Some(Number::Int(value)) => Number::exact_float(value).map(Some).ok_or_else(|| {
            validator_config_error(
                kind,
                format!("validator `{kind}` parameter `{key}` loses precision as float"),
                value.to_string(),
                "exactly representable number",
                "Use an exactly representable value.",
            )
        }),
    }
}

pub(super) fn optional_usize(meta: &ValidatorMeta, kind: &str, key: &str) -> Result<Option<usize>> {
    let Some(value) = meta.params.get(key) else {
        return Ok(None);
    };
    let Some(value) = value.as_integer() else {
        return Err(validator_config_error(
            kind,
            format!("validator `{kind}` parameter `{key}` must be non-negative integer"),
            value.to_string(),
            "non-negative integer",
            "Use a non-negative integer for this validator parameter.",
        ));
    };
    usize::try_from(value).map(Some).map_err(|_| {
        validator_config_error(
            kind,
            format!("validator `{kind}` parameter `{key}` must be non-negative integer"),
            value.to_string(),
            "non-negative integer",
            "Use a non-negative integer for this validator parameter.",
        )
    })
}

pub(super) fn linked_table<'meta>(
    linked_meta: &'meta LinkedMetaModel<'meta>,
    validator_kind: &str,
    table_name: &str,
) -> Result<&'meta LinkedTableMeta<'meta>> {
    linked_meta.table(table_name).ok_or_else(|| {
        validator_config_error(
            validator_kind,
            format!("{validator_kind} validator references unknown table `{table_name}`"),
            table_name,
            "declared table name",
            "Check the validator table reference and Meta table declarations.",
        )
    })
}

pub(super) fn linked_field<'meta>(
    table: &'meta LinkedTableMeta<'meta>,
    validator_kind: &str,
    field_name: &str,
) -> Result<&'meta LinkedFieldMeta<'meta>> {
    table.field(field_name).ok_or_else(|| {
        validator_config_error(
            validator_kind,
            format!(
                "table `{}` {validator_kind} validator references unknown field `{field_name}`",
                table.meta.name
            ),
            field_name,
            format!("declared field in table `{}`", table.meta.name),
            "Check the validator field reference and table field declarations.",
        )
    })
}

fn path_field<'a, 'meta>(
    table: &'a LinkedTableMeta<'meta>,
    path: &str,
    tags: Option<&crate::meta::TargetTags>,
) -> Option<&'a LinkedFieldMeta<'meta>> {
    let mut names = path.split('.');
    let mut segment = names.next()?;
    let root = segment.strip_suffix("[]").unwrap_or(segment);
    let mut field = if let Some(fragment) = table.fragment(root) {
        if tags.is_some_and(|tags| !fragment.meta.is_exported_for(tags)) {
            return None;
        }
        segment = names.next()?;
        fragment
            .field(segment.strip_suffix("[]").unwrap_or(segment))
            .filter(|f| tags.is_none_or(|t| f.meta.is_exported_for(t)))?
    } else {
        table.field(root)?
    };
    for name in names {
        let ty = match &field.linked_field {
            LinkedField::List(t) if segment.ends_with("[]") => t.as_ref(),
            _ if segment.ends_with("[]") => return None,
            t => t,
        };
        let LinkedField::Struct(parent) = ty else {
            return None;
        };
        segment = name;
        let name = name.strip_suffix("[]").unwrap_or(name);
        field = parent.fields.iter().find(|f| f.meta.name == name)?;
        if tags.is_some_and(|tags| !field.meta.is_exported_for(tags)) {
            return None;
        }
    }
    (!segment.ends_with("[]")).then_some(field)
}

pub(super) fn same_scope(kind: &str, anchor: &str, other: &str) -> Result<()> {
    if anchor.rsplit_once("[]").map(|p| p.0) != other.rsplit_once("[]").map(|p| p.0) {
        return Err(validator_config_error(
            kind,
            format!("Fields {anchor} and {other} must share the same list scope"),
            other,
            anchor,
            "Use the same list prefix through the last [].",
        ));
    }
    Ok(())
}

// The concrete prefix already contains every enclosing list index.
pub(super) fn sibling_path<'a>(anchor: &str, other: &'a str) -> std::borrow::Cow<'a, str> {
    match (anchor.rsplit_once(']'), other.rsplit_once("[]")) {
        (Some((prefix, _)), Some((_, suffix))) => format!("{prefix}]{suffix}").into(),
        _ => other.into(),
    }
}

pub(super) fn set_element_index(issue: &mut crate::validation::ValidationIssue, path: &str) {
    if let Some((_, tail)) = path.rsplit_once('[')
        && let Some((index, _)) = tail.split_once(']')
        && let Ok(i) = index.parse::<usize>()
    {
        issue.context.insert("index".into(), (i + 1).to_string());
    }
}

pub(super) fn validator_field<'meta>(
    table: &'meta LinkedTableMeta<'meta>,
    kind: &str,
    path: &str,
) -> Result<&'meta LinkedFieldMeta<'meta>> {
    match path_field(table, path, None) {
        Some(field) => Ok(field),
        None => linked_field(table, kind, path),
    }
}

pub(super) fn field_visible(
    view: &ExportTableView<'_, '_>,
    path: &str,
    tags: Option<&crate::meta::TargetTags>,
) -> bool {
    let root = path.split(['.', '[']).next().unwrap_or(path);
    (view.is_field_visible(root) || view.meta.fragment(root).is_some())
        && path_field(view.meta, path, tags).is_some()
}

// A field declaration is compiled once. Only iterate indices present in this row.
pub(super) fn occurrences<'a>(
    view: &ExportTableView<'_, '_>,
    row: usize,
    path: &'a str,
) -> impl Iterator<Item = std::borrow::Cow<'a, str>> {
    crate::data::element_paths(view.visible_resolved_row(row), path)
}

pub(super) fn parent_missing(view: &ExportTableView<'_, '_>, index: usize, path: &str) -> bool {
    path.rsplit_once('.').is_some_and(|(parent, _)| {
        if parent.ends_with(']') {
            return false;
        }
        !matches!(
            resolved_data_value(view, index, parent),
            Some(DataValue::Struct(_))
        )
    })
}

pub(super) fn scalar_field_kind(field: &LinkedFieldMeta<'_>) -> Option<ScalarFieldKind> {
    match &field.linked_field {
        LinkedField::Primitive(
            PrimitiveFieldType::Int32
            | PrimitiveFieldType::UInt32
            | PrimitiveFieldType::Int64
            | PrimitiveFieldType::UInt64
            | PrimitiveFieldType::UInt
            | PrimitiveFieldType::Int,
        ) => Some(ScalarFieldKind::Int),
        LinkedField::Primitive(PrimitiveFieldType::Float) => Some(ScalarFieldKind::Float),
        LinkedField::Primitive(PrimitiveFieldType::Bool) => Some(ScalarFieldKind::Bool),
        LinkedField::Primitive(PrimitiveFieldType::String) => Some(ScalarFieldKind::String),
        LinkedField::Primitive(PrimitiveFieldType::Text) => Some(ScalarFieldKind::Text),
        LinkedField::Primitive(PrimitiveFieldType::Asset) => Some(ScalarFieldKind::Asset),
        LinkedField::Enum(_) => Some(ScalarFieldKind::Enum),
        LinkedField::Primitive(
            PrimitiveFieldType::Color
            | PrimitiveFieldType::Vector2
            | PrimitiveFieldType::Vector3
            | PrimitiveFieldType::Vector4
            | PrimitiveFieldType::Vector2Int
            | PrimitiveFieldType::Vector3Int
            | PrimitiveFieldType::Vector4Int,
        ) => None,
        LinkedField::Struct(_) | LinkedField::List(_) => None,
    }
}

pub(super) fn literal_to_string(
    kind: &str,
    key: &str,
    value: &crate::ConfigValue,
) -> Result<String> {
    if let Some(value) = value.as_str() {
        return Ok(value.to_owned());
    }
    if let Some(value) = value.as_integer() {
        return Ok(value.to_string());
    }
    if let Some(value) = value.as_float()
        && value.is_finite()
    {
        return Ok(value.to_string());
    }
    if let Some(value) = value.as_bool() {
        return Ok(value.to_string());
    }
    Err(validator_config_error(
        kind,
        format!("validator `{kind}` parameter `{key}` must be string, integer, float or bool"),
        value.to_string(),
        "string, integer, float or bool",
        "Use a scalar TOML value for this validator parameter.",
    ))
}

pub(super) fn literal_array_to_strings(
    kind: &str,
    key: &str,
    value: &crate::ConfigValue,
) -> Result<Vec<String>> {
    let Some(values) = value.as_array() else {
        return Err(validator_config_error(
            kind,
            format!("validator `{kind}` parameter `{key}` must be an array"),
            value.to_string(),
            "array",
            "Use a TOML array for this validator parameter.",
        ));
    };
    values
        .iter()
        .map(|value| literal_to_string(kind, key, value))
        .collect()
}

pub(super) fn validator_config_error(
    kind: &str,
    message: String,
    current_value: impl Into<String>,
    expected: impl Into<String>,
    hint: impl Into<String>,
) -> ConfigForgeError {
    ConfigForgeError::from_diagnostic(
        Diagnostic::new(
            CF_VALIDATION_INVALID_CONFIG,
            DiagnosticSeverity::Error,
            message,
            DiagnosticLocation::default(),
        )
        .with_source(format!("validator.{kind}"))
        .with_domain("validation")
        .with_current_value(current_value)
        .with_expected(expected)
        .with_hint(hint),
    )
}

pub(super) fn resolved_data_value<'a>(
    table_view: &'a ExportTableView<'_, '_>,
    visible_row_index: usize,
    field_name: &str,
) -> Option<&'a DataValue> {
    table_view
        .resolved_path_value(visible_row_index, field_name)
        .map(|value| &value.value)
}

pub(super) fn field_value(
    table_view: &ExportTableView<'_, '_>,
    visible_row_index: usize,
    field_name: &str,
) -> String {
    field_text(table_view, visible_row_index, field_name).into_owned()
}

pub(super) fn field_text<'a>(
    table_view: &'a ExportTableView<'_, '_>,
    visible_row_index: usize,
    field_name: &str,
) -> std::borrow::Cow<'a, str> {
    if field_name.contains('.') {
        return table_view
            .resolved_path_value(visible_row_index, field_name)
            .and_then(|v| v.scalar_export_text())
            .unwrap_or_default();
    }
    key_value_for_view(
        KeyPolicy::ScalarExport,
        table_view,
        visible_row_index,
        field_name,
    )
}

pub(super) fn is_empty_value(value: &str) -> bool {
    value.trim().is_empty()
}

/// Numeric keys are extracted once. Text and enum keys retain scalar export semantics.
#[derive(Debug, Clone, PartialEq, PartialOrd)]
pub(super) enum ComparisonKey {
    Missing,
    Numeric(super::numeric::Number),
    Text(String),
}

impl ComparisonKey {
    pub(super) fn read(
        view: &ExportTableView<'_, '_>,
        index: usize,
        path: &str,
        kind: ScalarFieldKind,
    ) -> Self {
        if kind.is_numeric() {
            return match super::numeric::numeric_field(view, index, path) {
                Ok(Some(n)) => Self::Numeric(n),
                _ => Self::Missing,
            };
        }
        Self::Text(field_value(view, index, path))
    }

    pub(super) fn is_empty(&self) -> bool {
        match self {
            Self::Missing => true,
            Self::Numeric(_) => false,
            Self::Text(s) => is_empty_value(s),
        }
    }
}

impl std::fmt::Display for ComparisonKey {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Missing => Ok(()),
            Self::Numeric(n) => n.fmt(f),
            Self::Text(s) => s.fmt(f),
        }
    }
}
