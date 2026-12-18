// Copyright (c) 2026 ConfigForge contributors
// SPDX-License-Identifier: Apache-2.0

use super::{
    common::{
        ScalarFieldKind, linked_field, nested, required_string, resolved_data_value,
        scalar_field_kind,
    },
    constraints::invalid,
    table_common::{GroupByConfig, GroupedRows},
};
use crate::{
    Result,
    data::{DataValue, ScalarValue},
    diagnostic::code::{CF_VALIDATION_INVALID_CONFIG, CF_VALIDATION_POSITION_DUPLICATE},
    meta::{LinkedTableMeta, ValidationSeverity, ValidatorMeta},
    validation::{ExportTableView, ValidationIssue, ValidationIssueLocation},
};
use std::collections::HashMap;

#[derive(Hash, Eq, PartialEq, Clone)]
struct Key {
    table: String,
    groups: GroupByConfig,
    order: String,
}
pub(super) struct Position {
    key: Key,
    first: bool,
    negate: bool,
}
struct Rank {
    group: usize,
    value: i64,
    first: bool,
    last: bool,
}
pub(in crate::validation) struct Index {
    groups: Vec<String>,
    rows: HashMap<usize, Rank>,
    duplicates: Vec<(usize, usize, i64, usize)>,
}
#[derive(Default)]
pub(in crate::validation) struct Cache(HashMap<Key, Index>);
impl Position {
    pub(super) fn compile(meta: &ValidatorMeta, t: &LinkedTableMeta<'_>) -> Result<Self> {
        let m = nested(meta, "position", &["group_by", "order_by", "select"])?;
        let order = required_string(&m, "range", "order_by")?;
        if scalar_field_kind(linked_field(t, "range", &order)?) != Some(ScalarFieldKind::Int) {
            return Err(invalid("range", "order_by", "integer field"));
        }
        let (first, negate) = match required_string(&m, "range", "select")?.as_str() {
            "first" => (true, false),
            "last" => (false, false),
            "not_first" => (true, true),
            "not_last" => (false, true),
            _ => {
                return Err(invalid(
                    "range",
                    "select",
                    "first, last, not_first or not_last",
                ));
            }
        };
        Ok(Self {
            key: Key {
                table: t.meta.name.clone(),
                groups: GroupByConfig::checked(&m, t)?,
                order,
            },
            first,
            negate,
        })
    }
    pub(super) fn index<'a>(
        &self,
        cache: &'a mut Cache,
        view: &ExportTableView<'_, '_>,
        issues: &mut Vec<ValidationIssue>,
    ) -> &'a Index {
        cache.0.entry(self.key.clone()).or_insert_with(|| {
            let key = &self.key;
            let mut index = Index {
                groups: vec![],
                rows: HashMap::new(),
                duplicates: Vec::new(),
            };
            if let Some(field) = key
                .groups
                .names()
                .chain([key.order.as_str()])
                .find(|f| !view.is_field_visible(f))
            {
                issues.push(ValidationIssue::new(
                    CF_VALIDATION_INVALID_CONFIG,
                    ValidationSeverity::Error,
                    "range",
                    format!("hidden position operand {field}"),
                    ValidationIssueLocation {
                        table: Some(key.table.clone()),
                        field: Some(field.into()),
                        ..Default::default()
                    },
                ));
                return index;
            }
            for (group, rows) in GroupedRows::from_table_view(view, &key.groups).iter() {
                let id = index.groups.len();
                index.groups.push(group.label());
                let mut values = HashMap::new();
                let mut valid = true;
                let mut lo = i64::MAX;
                let mut hi = i64::MIN;
                for row in rows {
                    let i = row.visible_row_index;
                    if !key.groups.valid_row(view, i)
                        || view.field_error(row.row_index, &key.order).is_some()
                    {
                        valid = false;
                        continue;
                    }
                    let Some(DataValue::Scalar(ScalarValue::Int(n))) =
                        resolved_data_value(view, i, &key.order)
                    else {
                        valid = false;
                        continue;
                    };
                    let orig = *values.entry(*n).or_insert(i);
                    if orig != i {
                        valid = false;
                        index.duplicates.push((i, orig, *n, id));
                    }
                    lo = lo.min(*n);
                    hi = hi.max(*n);
                }
                if !valid {
                    continue;
                }

                for (value, i) in values {
                    index.rows.insert(
                        i,
                        Rank {
                            group: id,
                            value,
                            first: value == lo,
                            last: value == hi,
                        },
                    );
                }
            }
            index
        })
    }
    pub(super) fn report_duplicates(
        &self,
        idx: &Index,
        view: &ExportTableView<'_, '_>,
        severity: ValidationSeverity,
        name: &str,
        issues: &mut Vec<ValidationIssue>,
    ) {
        let key = &self.key;
        for &(i, orig, n, id) in &idx.duplicates {
            let loc = |j: usize| ValidationIssueLocation {
                table: Some(key.table.clone()),
                field: Some(key.order.clone()),
                row_index: Some(view.visible_rows[j].row_index),
                source_row_number: view.visible_rows[j].source_row_number,
                ..Default::default()
            };
            let mut issue = ValidationIssue::new(
                CF_VALIDATION_POSITION_DUPLICATE,
                severity,
                name,
                format!("duplicate {}={n} in {}", key.order, idx.groups[id]),
                loc(i),
            );
            issue.related_locations.push(loc(orig));
            issue.current_value = Some(n.to_string());
            issue.context.extend([
                ("group".into(), idx.groups[id].clone()),
                ("order_value".into(), n.to_string()),
                (
                    "structure".into(),
                    format!("position:{:?}", key.groups.names().collect::<Vec<_>>()),
                ),
            ]);
            issues.push(issue);
        }
    }
    pub(super) fn accepts(&self, index: &Index, i: usize) -> bool {
        index
            .rows
            .get(&i)
            .is_some_and(|r| (if self.first { r.first } else { r.last }) != self.negate)
    }
}
impl Index {
    pub(super) fn enrich(&self, view: &ExportTableView<'_, '_>, issues: &mut [ValidationIssue]) {
        if issues.is_empty() {
            return;
        }
        let by_row: HashMap<_, _> = self
            .rows
            .iter()
            .map(|(i, r)| (view.visible_rows[*i].row_index, r))
            .collect();
        for issue in issues {
            if let Some(r) = issue.location.row_index.and_then(|i| by_row.get(&i)) {
                issue
                    .context
                    .insert("group".into(), self.groups[r.group].clone());
                issue
                    .context
                    .insert("order_value".into(), r.value.to_string());
            }
        }
    }
}
