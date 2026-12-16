// Copyright (c) 2026 ConfigForge contributors
// SPDX-License-Identifier: Apache-2.0

#![allow(dead_code)]

use std::{cmp::Ordering, collections::BTreeMap};

use crate::{
    Result,
    meta::{LinkedTableMeta, ValidatorMeta},
};

use super::common::{
    ScalarFieldKind, compare_values, field_value, is_empty_value, linked_field,
    optional_string_array, scalar_field_kind, validator_config_error,
};
use crate::validation::ExportTableView;

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub(crate) struct GroupByConfig {
    fields: Vec<GroupField>,
}

impl GroupByConfig {
    pub(crate) fn compile(
        meta: &ValidatorMeta,
        table: &LinkedTableMeta<'_>,
        kind: &str,
    ) -> Result<Self> {
        let fields = optional_string_array(meta, kind, "group_by")?.unwrap_or_default();
        let fields = fields
            .into_iter()
            .map(|field| {
                let field_meta = linked_field(table, kind, &field)?;
                let field_kind = scalar_field_kind(field_meta).ok_or_else(|| {
                    validator_config_error(
                        kind,
                        format!(
                        "table `{}` validator `{kind}` group_by field `{field}` must be scalar",
                        table.meta.name
                        ),
                        &field,
                        "stable-key scalar field",
                        "Use an int, float, bool, string, text, asset, or enum field for group_by.",
                    )
                })?;
                if !field_kind.is_stable_key_capable() {
                    return Err(validator_config_error(
                        kind,
                        format!(
                        "table `{}` validator `{kind}` group_by field `{field}` must be stable-key capable",
                        table.meta.name
                        ),
                        &field,
                        "stable-key scalar field",
                        "Use a field type with deterministic grouping semantics.",
                    ));
                }
                Ok(GroupField { name: field })
            })
            .collect::<Result<Vec<_>>>()?;
        Ok(Self { fields })
    }

    pub(crate) fn is_empty(&self) -> bool {
        self.fields.is_empty()
    }

    pub(crate) fn key_for(
        &self,
        table_view: &ExportTableView<'_, '_>,
        visible_row_index: usize,
    ) -> GroupKey {
        if self.fields.is_empty() {
            return GroupKey::WholeTable;
        }
        GroupKey::Fields(
            self.fields
                .iter()
                .map(|field| GroupKeyPart {
                    field: field.name.clone(),
                    value: field_value(table_view, visible_row_index, &field.name),
                })
                .collect(),
        )
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
struct GroupField {
    name: String,
}

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum GroupKey {
    WholeTable,
    Fields(Vec<GroupKeyPart>),
}

impl GroupKey {
    pub(crate) fn label(&self) -> String {
        match self {
            Self::WholeTable => "<all>".to_owned(),
            Self::Fields(parts) => parts
                .iter()
                .map(|part| format!("{}={}", part.field, part.value))
                .collect::<Vec<_>>()
                .join(","),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) struct GroupKeyPart {
    field: String,
    value: String,
}

#[derive(Debug, Clone)]
pub(crate) struct GroupedRows {
    groups: BTreeMap<GroupKey, Vec<GroupedRow>>,
}

impl GroupedRows {
    pub(crate) fn from_table_view(
        table_view: &ExportTableView<'_, '_>,
        group_by: &GroupByConfig,
    ) -> Self {
        let mut groups = BTreeMap::new();
        for (visible_row_index, visible_row) in table_view.visible_rows.iter().enumerate() {
            if table_view.table.rows.get(visible_row.row_index).is_none() {
                continue;
            }
            groups
                .entry(group_by.key_for(table_view, visible_row_index))
                .or_insert_with(Vec::new)
                .push(GroupedRow {
                    visible_row_index,
                    row_index: visible_row.row_index,
                    source_row_number: visible_row.source_row_number,
                });
        }
        Self { groups }
    }

    pub(crate) fn iter(&self) -> impl Iterator<Item = (&GroupKey, &[GroupedRow])> {
        self.groups.iter().map(|(key, rows)| (key, rows.as_slice()))
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct GroupedRow {
    pub(crate) visible_row_index: usize,
    pub(crate) row_index: usize,
    pub(crate) source_row_number: Option<usize>,
}

#[derive(Debug, Clone)]
pub(crate) struct OrderByConfig {
    field: String,
    kind: ScalarFieldKind,
}

impl OrderByConfig {
    pub(crate) fn compile(table: &LinkedTableMeta<'_>, kind: &str, field: String) -> Result<Self> {
        let field_meta = linked_field(table, kind, &field)?;
        let field_kind = scalar_field_kind(field_meta).ok_or_else(|| {
            validator_config_error(
                kind,
                format!(
                    "table `{}` validator `{kind}` order_by field `{field}` must be scalar",
                    table.meta.name
                ),
                &field,
                "stable-sort scalar field",
                "Use an int, float, string, text, asset, or enum field for order_by.",
            )
        })?;
        if !field_kind.is_stable_sort_capable() {
            return Err(validator_config_error(
                kind,
                format!(
                    "table `{}` validator `{kind}` order_by field `{field}` must be stable-sort capable",
                    table.meta.name
                ),
                &field,
                "stable-sort scalar field",
                "Use a comparable field type for order_by.",
            ));
        }
        Ok(Self {
            field,
            kind: field_kind,
        })
    }

    pub(crate) fn field(&self) -> &str {
        &self.field
    }

    pub(crate) fn compare_values(&self, left: &str, right: &str) -> Option<Ordering> {
        compare_values(self.kind, left, right)
    }

    pub(crate) fn sort_rows(
        &self,
        table_view: &ExportTableView<'_, '_>,
        rows: &[GroupedRow],
    ) -> Vec<OrderedRow> {
        let mut rows = rows
            .iter()
            .filter_map(|grouped_row| {
                table_view.table.rows.get(grouped_row.row_index)?;
                let value = field_value(table_view, grouped_row.visible_row_index, &self.field);
                Some(OrderedRow {
                    visible_row_index: grouped_row.visible_row_index,
                    row_index: grouped_row.row_index,
                    source_row_number: grouped_row.source_row_number,
                    order_value: value,
                })
            })
            .collect::<Vec<_>>();
        rows.sort_by(|left, right| {
            compare_values(self.kind, &left.order_value, &right.order_value)
                .unwrap_or(Ordering::Equal)
                .then(left.row_index.cmp(&right.row_index))
        });
        rows
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct OrderedRow {
    pub(crate) visible_row_index: usize,
    pub(crate) row_index: usize,
    pub(crate) source_row_number: Option<usize>,
    pub(crate) order_value: String,
}

pub(crate) fn parse_numeric_value(
    kind: &str,
    field: &str,
    value: &str,
    skip_empty: bool,
) -> Result<Option<f64>> {
    if is_empty_value(value) {
        if skip_empty {
            return Ok(None);
        }
        return Err(validator_config_error(
            kind,
            format!("validator `{kind}` field `{field}` value must not be empty"),
            "empty value",
            "finite number",
            "Fill the numeric field or enable skip_empty if empty values should be ignored.",
        ));
    }
    value
        .parse::<f64>()
        .ok()
        .filter(|value| value.is_finite())
        .map(Some)
        .ok_or_else(|| {
            validator_config_error(
                kind,
                format!("validator `{kind}` field `{field}` value `{value}` must be finite number"),
                value,
                "finite number",
                "Use a numeric cell value that can be parsed as a finite float.",
            )
        })
}
