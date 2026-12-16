// Copyright (c) 2026 ConfigForge contributors
// SPDX-License-Identifier: Apache-2.0

use std::{collections::BTreeMap, path::PathBuf};

#[cfg(test)]
use std::collections::HashMap;

use crate::{
    ConfigForgeError, Result,
    diagnostic::code::CF_DATA_SOURCE_SCHEMA_INVALID,
    meta::{ColorChannel, ColorSpace},
};

use super::{RowSourceInfo, data_diagnostic_error};

#[derive(Debug, Clone, PartialEq)]
#[cfg(test)]
pub struct ResolvedDataSet {
    pub tables: Vec<ResolvedTable>,
    table_index: HashMap<String, usize>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct ResolvedTable {
    pub name: String,
    pub rows: Vec<ResolvedRow>,
    pub row_sources: Vec<RowSourceInfo>,
}

/// Top-level values already carry their field name in the source trace.
/// Store exactly the present values, including active fragments, in key order.
/// Nested objects still need separate keys because their traces contain full paths.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct ResolvedRow(Box<[ResolvedValue]>);

impl ResolvedRow {
    pub(super) fn from_sorted_fields(mut values: Vec<ResolvedValue>, has_fragments: bool) -> Self {
        if has_fragments {
            values.sort_by(|a, b| a.source.raw_field_path.cmp(&b.source.raw_field_path));
            // Repeated fragment names resolve to the same value.
            values.dedup_by(|a, b| a.source.raw_field_path == b.source.raw_field_path);
        }
        Self(values.into_boxed_slice())
    }

    pub(crate) fn position(&self, name: &str) -> Option<usize> {
        self.0
            .binary_search_by(|v| v.source.raw_field_path.as_str().cmp(name))
            .ok()
    }

    pub fn get(&self, name: &str) -> Option<&ResolvedValue> {
        self.position(name).map(|i| &self.0[i])
    }

    pub(super) fn get_mut(&mut self, name: &str) -> Option<&mut ResolvedValue> {
        self.position(name).map(|i| &mut self.0[i])
    }

    pub(crate) fn has_field_at(&self, position: usize, name: &str) -> bool {
        self.0
            .get(position)
            .is_some_and(|v| v.source.raw_field_path == name)
    }

    pub fn contains_key(&self, name: &str) -> bool {
        self.position(name).is_some()
    }

    pub fn len(&self) -> usize {
        self.0.len()
    }

    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    pub fn values(&self) -> std::slice::Iter<'_, ResolvedValue> {
        self.0.iter()
    }

    pub fn keys(&self) -> impl ExactSizeIterator<Item = &String> + DoubleEndedIterator {
        self.values().map(|v| &v.source.raw_field_path)
    }

    pub fn iter(&self) -> <&Self as IntoIterator>::IntoIter {
        self.into_iter()
    }
}

impl<'a> IntoIterator for &'a ResolvedRow {
    type Item = (&'a String, &'a ResolvedValue);
    type IntoIter =
        std::iter::Map<std::slice::Iter<'a, ResolvedValue>, fn(&'a ResolvedValue) -> Self::Item>;

    fn into_iter(self) -> Self::IntoIter {
        self.values()
            .map(|value| (&value.source.raw_field_path, value))
    }
}

impl std::ops::Index<&str> for ResolvedRow {
    type Output = ResolvedValue;
    fn index(&self, name: &str) -> &Self::Output {
        self.get(name).expect("missing resolved field")
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct ResolvedValue {
    pub value: DataValue,
    pub source: ValueSourceTrace,
}

#[derive(Debug, Clone, PartialEq)]
pub struct ArrayElementValue {
    pub value: DataValue,
    pub raw_value: Option<String>,
}

#[derive(Debug, Clone, PartialEq)]
pub enum DataValue {
    Scalar(ScalarValue),
    Color(ColorValue),
    Vector(VectorValue),
    Struct(BTreeMap<String, ResolvedValue>),
    Array(Vec<ArrayElementValue>),
}

#[derive(Debug, Clone, PartialEq)]
pub struct ColorValue {
    pub r: f64,
    pub g: f64,
    pub b: f64,
    pub a: f64,
    pub channel: ColorChannel,
    pub color_space: ColorSpace,
}

#[derive(Debug, Clone, PartialEq)]
pub enum VectorValue {
    Float(Vec<f64>),
    Int(Vec<i64>),
}

#[derive(Debug, Clone, PartialEq)]
pub enum ScalarValue {
    String(String),
    Int(i64),
    Float(f64),
    Bool(bool),
    Enum(String),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ValueSourceKind {
    ExplicitCell,
    DefaultValue,
    ComputedEmptyObject,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ValueSourceTrace {
    pub raw_field_path: String,
    pub kind: ValueSourceKind,
    pub source_index: Option<usize>,
    pub source_path: Option<PathBuf>,
    pub source_row_number: Option<usize>,
    pub raw_value: Option<String>,
}

#[cfg(test)]
impl ResolvedDataSet {
    pub fn try_new(tables: Vec<ResolvedTable>) -> Result<Self> {
        let mut table_index = HashMap::new();
        for (index, table) in tables.iter().enumerate() {
            if table_index.insert(table.name.clone(), index).is_some() {
                return Err(resolved_model_error(
                    format!(
                        "resolved data set declares duplicate table `{}`",
                        table.name
                    ),
                    &table.name,
                    "unique table names in resolved data set",
                    "Check data resolver output table names.",
                ));
            }
        }

        Ok(Self {
            tables,
            table_index,
        })
    }

    pub fn table(&self, name: &str) -> Option<&ResolvedTable> {
        self.table_index
            .get(name)
            .and_then(|index| self.tables.get(*index))
    }
}

impl ResolvedTable {
    pub fn new(
        name: impl Into<String>,
        rows: Vec<ResolvedRow>,
        row_sources: Vec<RowSourceInfo>,
    ) -> Result<Self> {
        let name = name.into();
        if rows.len() != row_sources.len() {
            return Err(resolved_model_error(
                format!(
                    "resolved table `{}` has {} rows but {} row source records",
                    name,
                    rows.len(),
                    row_sources.len()
                ),
                format!("{} rows / {} row sources", rows.len(), row_sources.len()),
                "one row source record per resolved data row",
                "Fix data resolver row source tracking to match resolved rows.",
            ));
        }
        Ok(Self {
            name,
            rows,
            row_sources,
        })
    }
}

fn resolved_model_error(
    message: String,
    current: impl Into<String>,
    expected: impl Into<String>,
    hint: impl Into<String>,
) -> ConfigForgeError {
    data_diagnostic_error(
        CF_DATA_SOURCE_SCHEMA_INVALID,
        "data.resolved",
        message,
        current,
        expected,
        hint,
    )
}

impl ResolvedValue {
    pub fn explicit(
        raw_field_path: impl Into<String>,
        value: DataValue,
        raw_value: impl Into<String>,
        row_source: Option<&RowSourceInfo>,
    ) -> Self {
        Self {
            value,
            source: ValueSourceTrace::new(
                raw_field_path,
                ValueSourceKind::ExplicitCell,
                Some(raw_value.into()),
                row_source,
            ),
        }
    }

    pub fn defaulted(
        raw_field_path: impl Into<String>,
        value: DataValue,
        raw_value: impl Into<String>,
        row_source: Option<&RowSourceInfo>,
    ) -> Self {
        Self {
            value,
            source: ValueSourceTrace::new(
                raw_field_path,
                ValueSourceKind::DefaultValue,
                Some(raw_value.into()),
                row_source,
            ),
        }
    }

    pub fn computed_empty_object(
        raw_field_path: impl Into<String>,
        value: DataValue,
        row_source: Option<&RowSourceInfo>,
    ) -> Self {
        Self {
            value,
            source: ValueSourceTrace::new(
                raw_field_path,
                ValueSourceKind::ComputedEmptyObject,
                None,
                row_source,
            ),
        }
    }

    pub fn scalar_export_string(&self) -> Option<String> {
        // Assets may be completed after validation. Keep their authored text
        // for diagnostics, and preserve numeric spellings in named payloads.
        if let DataValue::Scalar(ScalarValue::String(value)) = &self.value {
            return Some(value.clone());
        }
        self.source.raw_value.clone().or_else(|| match &self.value {
            DataValue::Scalar(value) => Some(value.to_export_string()),
            _ => None,
        })
    }
}

impl ArrayElementValue {
    pub fn new(value: DataValue, raw_value: Option<String>) -> Self {
        Self { value, raw_value }
    }

    pub fn scalar(scalar: ScalarValue, raw_value: Option<String>) -> Self {
        Self::new(DataValue::Scalar(scalar), raw_value)
    }

    pub fn scalar_export_string(&self) -> Option<String> {
        self.raw_value.clone().or_else(|| match &self.value {
            DataValue::Scalar(value) => Some(value.to_export_string()),
            _ => None,
        })
    }
}

impl ScalarValue {
    pub fn to_export_string(&self) -> String {
        match self {
            Self::String(value) | Self::Enum(value) => value.clone(),
            Self::Int(value) => value.to_string(),
            Self::Float(value) => value.to_string(),
            Self::Bool(value) => value.to_string(),
        }
    }
}

impl ValueSourceTrace {
    pub fn new(
        raw_field_path: impl Into<String>,
        kind: ValueSourceKind,
        raw_value: Option<String>,
        row_source: Option<&RowSourceInfo>,
    ) -> Self {
        Self {
            raw_field_path: raw_field_path.into(),
            kind,
            source_index: row_source.map(|source| source.source_index),
            source_path: row_source.map(|source| source.source_path.clone()),
            source_row_number: row_source.map(|source| source.source_row_number),
            raw_value,
        }
    }
}

#[cfg(test)]
mod tests {
    use std::mem::size_of;

    use super::*;

    #[test]
    fn array_element_is_lighter_than_full_resolved_value() {
        assert!(size_of::<ArrayElementValue>() < size_of::<ResolvedValue>());
    }

    #[test]
    fn array_element_keeps_scalar_export_fallback_without_source_trace() {
        let explicit = ArrayElementValue::scalar(ScalarValue::Int(7), Some("007".to_owned()));
        assert_eq!(explicit.scalar_export_string().as_deref(), Some("007"));

        let fallback = ArrayElementValue::scalar(ScalarValue::Bool(true), None);
        assert_eq!(fallback.scalar_export_string().as_deref(), Some("true"));
    }
}
