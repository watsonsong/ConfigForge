// Copyright (c) 2026 ConfigForge contributors
// SPDX-License-Identifier: Apache-2.0

#![allow(dead_code)]

use std::{borrow::Cow, cmp::Ordering, collections::BTreeMap};

use crate::{
    Result,
    meta::{LinkedTableMeta, ValidatorMeta},
};

use super::common::{
    ComparisonKey, ScalarFieldKind, field_text, field_value, linked_field, optional_string_array,
    scalar_field_kind, validator_config_error,
};
use crate::validation::ExportTableView;

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub(crate) struct GroupByConfig {
    fields: Vec<GroupField>,
}

impl GroupByConfig {
    pub(super) fn checked(meta: &ValidatorMeta, table: &LinkedTableMeta<'_>) -> Result<Self> {
        let config = Self::compile(meta, table, &meta.kind)?;
        if meta.params.contains_key("group_by")
            && (config.is_empty()
                || config
                    .names()
                    .collect::<std::collections::HashSet<_>>()
                    .len()
                    != config.fields.len())
        {
            return Err(super::constraints::invalid(
                &meta.kind,
                "group_by",
                "distinct nonempty grouping fields",
            ));
        }
        Ok(config)
    }
    pub(super) fn names(&self) -> impl Iterator<Item = &str> {
        self.fields.iter().map(|f| f.name.as_str())
    }
    pub(super) fn valid_row(&self, view: &ExportTableView<'_, '_>, i: usize) -> bool {
        self.names().all(|f| {
            view.field_error(view.visible_rows[i].row_index, f)
                .is_none()
                && super::common::resolved_data_value(view, i, f).is_some()
        })
    }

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

// These groups live only for one validator run. Interval caches retain owned keys.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum RowGroupKey<'a> {
    Single(&'a str, Cow<'a, str>),
    Owned(GroupKey),
}

impl RowGroupKey<'_> {
    pub(crate) fn label(&self) -> String {
        match self {
            Self::Single(field, value) => format!("{field}={value}"),
            Self::Owned(key) => key.label(),
        }
    }
}

#[derive(Debug, Clone)]
pub(crate) struct GroupedRows<'a> {
    groups: BTreeMap<RowGroupKey<'a>, Vec<GroupedRow>>,
}

impl<'a> GroupedRows<'a> {
    pub(crate) fn from_table_view(
        table_view: &'a ExportTableView<'_, '_>,
        group_by: &'a GroupByConfig,
    ) -> Self {
        let mut groups = BTreeMap::new();
        for (visible_row_index, visible_row) in table_view.visible_rows.iter().enumerate() {
            if table_view.table.rows.get(visible_row.row_index).is_none() {
                continue;
            }
            groups
                .entry(match group_by.fields.as_slice() {
                    [field] => RowGroupKey::Single(
                        &field.name,
                        field_text(table_view, visible_row_index, &field.name),
                    ),
                    _ => RowGroupKey::Owned(group_by.key_for(table_view, visible_row_index)),
                })
                .or_insert_with(Vec::new)
                .push(GroupedRow {
                    visible_row_index,
                    row_index: visible_row.row_index,
                    source_row_number: visible_row.source_row_number,
                });
        }
        Self { groups }
    }

    pub(crate) fn iter(&self) -> impl Iterator<Item = (&RowGroupKey<'a>, &[GroupedRow])> {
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

    pub(crate) fn sort_rows(
        &self,
        table_view: &ExportTableView<'_, '_>,
        rows: &[GroupedRow],
    ) -> Vec<OrderedRow> {
        let mut rows = rows
            .iter()
            .filter_map(|grouped_row| {
                table_view.table.rows.get(grouped_row.row_index)?;
                let value = ComparisonKey::read(
                    table_view,
                    grouped_row.visible_row_index,
                    &self.field,
                    self.kind,
                );
                Some(OrderedRow {
                    visible_row_index: grouped_row.visible_row_index,
                    row_index: grouped_row.row_index,
                    source_row_number: grouped_row.source_row_number,
                    order_value: value,
                })
            })
            .collect::<Vec<_>>();
        rows.sort_by(|left, right| {
            left.order_value
                .partial_cmp(&right.order_value)
                .unwrap_or(Ordering::Equal)
                .then(left.row_index.cmp(&right.row_index))
        });
        rows
    }
}

#[derive(Debug, Clone, PartialEq)]
pub(crate) struct OrderedRow {
    pub(crate) visible_row_index: usize,
    pub(crate) row_index: usize,
    pub(crate) source_row_number: Option<usize>,
    pub(super) order_value: ComparisonKey,
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        data::{DataResolver, DataTable},
        meta::MetaModel,
        validation::VisibleRow,
    };

    #[test]
    fn single_group_borrows_text_and_preserves_visible_order_and_defaults() {
        let meta = MetaModel::from_toml_str(
            r#"
            [[tables]]
            name = "items"
            source = "items.csv"
            [[tables.fields]]
            name = "bucket"
            type = "int"
            default = 1
        "#,
        )
        .unwrap();
        let linked = meta.link().unwrap();
        let schema = linked.table("items").unwrap();
        let table = DataTable::new(
            "items",
            vec![
                BTreeMap::from([("bucket".to_owned(), "01".to_owned())]),
                BTreeMap::from([("bucket".to_owned(), "2".to_owned())]),
                BTreeMap::new(),
                BTreeMap::from([("bucket".to_owned(), "01".to_owned())]),
            ],
        );
        let config = GroupByConfig {
            fields: vec![GroupField {
                name: "bucket".into(),
            }],
        };
        let visible = [0, 2, 3];
        let resolved =
            DataResolver::resolve_table_rows(schema, &table, None, visible, |_, _, error| {
                Err(error)
            })
            .unwrap();
        for values in [Some(resolved), None] {
            let typed = values.is_some();
            let view = ExportTableView::new(
                schema,
                &table,
                ["bucket"].into_iter().collect(),
                visible
                    .into_iter()
                    .map(|row_index| VisibleRow {
                        row_index,
                        source_row_number: Some(row_index + 1),
                    })
                    .collect(),
                values,
            );
            let grouped = GroupedRows::from_table_view(&view, &config);
            let actual = grouped
                .iter()
                .map(|(key, rows)| {
                    for row in rows {
                        assert_eq!(
                            key.label(),
                            config.key_for(&view, row.visible_row_index).label()
                        );
                    }
                    (
                        key.label(),
                        rows.iter().map(|r| r.row_index).collect::<Vec<_>>(),
                    )
                })
                .collect::<Vec<_>>();
            assert!(
                grouped
                    .groups
                    .keys()
                    .any(|key| matches!(key, RowGroupKey::Single("bucket", Cow::Borrowed("01"))))
            );
            let padded = ("bucket=01".to_owned(), vec![0, 3]);
            assert_eq!(
                actual,
                if typed {
                    vec![padded, ("bucket=1".to_owned(), vec![2])]
                } else {
                    vec![("bucket=".to_owned(), vec![2]), padded]
                }
            );
        }
    }
}
