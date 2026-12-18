// Copyright (c) 2026 ConfigForge contributors
// SPDX-License-Identifier: Apache-2.0

use super::super::{
    common::{
        ScalarFieldKind, linked_field, required_string, resolved_data_value, scalar_field_kind,
        validate_allowed_params,
    },
    table_common::{GroupByConfig, GroupedRows},
};
use super::{Run, expected_groups, invalid};
use crate::{
    meta::LinkedMetaModel,
    validation::{ExportTableView, ValidationContext, ValidationIssueLocation},
};
fn integer_value(view: &ExportTableView<'_, '_>, row: usize, field: &str) -> Option<i64> {
    match resolved_data_value(view, row, field) {
        Some(DataValue::Scalar(ScalarValue::Int(n))) => Some(*n),
        _ => None,
    }
}
mod coverage;
use crate::{
    Result,
    data::{DataValue, ScalarValue},
    meta::{LinkedTableMeta, ValidatorMeta},
};
use coverage::Coverage;

pub(super) struct Sequence<'a> {
    coverage: Option<Box<Coverage<'a>>>,
    field: String,
    group_by: GroupByConfig,
    start: Option<i64>,
    end: Option<i64>,
    step: i64,
}

impl<'a> Sequence<'a> {
    pub(super) fn compile(
        meta: &ValidatorMeta,
        table: &'a LinkedTableMeta<'a>,
        model: &'a LinkedMetaModel<'a>,
    ) -> Result<Self> {
        let kind = "continuous";
        validate_allowed_params(kind, meta)?;
        let field = required_string(meta, kind, "field")?;
        if scalar_field_kind(linked_field(table, kind, &field)?) != Some(ScalarFieldKind::Int) {
            return Err(invalid(kind, &field, "an integer field"));
        }
        let integer = |name: &str| {
            meta.params
                .get(name)
                .map(|v| {
                    v.as_integer()
                        .ok_or_else(|| invalid(kind, name, "an integer"))
                })
                .transpose()
        };
        let step = integer("step")?.unwrap_or(1);
        let start = integer("start")?;
        let end = integer("end")?;
        if step <= 0 {
            return Err(invalid(kind, "step", "a positive integer"));
        }
        if let (Some(lo), Some(hi)) = (start, end)
            && (lo > hi || (i128::from(hi) - i128::from(lo)) % i128::from(step) != 0)
        {
            return Err(invalid(
                kind,
                "start/end",
                "ascending bounds aligned to step",
            ));
        }
        let coverage = if meta.params.contains_key("relation") {
            Some(Box::new(Coverage::compile(
                meta, table, model, &field, start, end,
            )?))
        } else {
            for name in ["start_field", "end_field", "parent_when"] {
                if meta.params.contains_key(name) {
                    return Err(invalid(kind, name, "a relation"));
                }
            }
            None
        };
        let group_by = GroupByConfig::compile(meta, table, kind)?;
        Ok(Self {
            coverage,
            field,
            group_by,
            start,
            end,
            step,
        })
    }

    pub(super) fn validate(
        &self,
        run: &mut Run<'_, 'a, '_>,
        ctx: &ValidationContext<'a, '_>,
        cache: &mut expected_groups::Cache,
    ) {
        if !run.operands_visible(std::iter::once(self.field.as_str())) {
            return;
        }
        if let Some(coverage) = &self.coverage {
            coverage.validate(run, ctx, cache, &self.field, self.step);
            return;
        }
        let groups = GroupedRows::from_table_view(run.view, &self.group_by);
        for (key, rows) in groups.iter() {
            let mut values = Vec::with_capacity(rows.len());
            let mut invalid_group = false;
            for row in rows {
                let index = row.visible_row_index;
                if run.view.field_error(row.row_index, &self.field).is_some()
                    || run.view.visible_resolved_row(index).is_none()
                {
                    invalid_group = true;
                    break;
                }
                if let Some(value) = integer_value(run.view, index, &self.field) {
                    values.push((value, index));
                }
            }
            if invalid_group || values.is_empty() {
                continue;
            }
            values.sort_unstable();
            let group = key.label();
            let mut report =
                |(value, index): (i64, usize), expected: String, previous: Option<usize>| {
                    let mut issue = run.issue(
                        run.location(index, &self.field),
                        value.to_string(),
                        format!("{expected} in group {group}"),
                    );
                    if let Some(previous) = previous {
                        issue
                            .related_locations
                            .push(run.location(previous, &self.field));
                    }
                    issue.context.insert("group".into(), group.clone());
                    run.issues.push(issue);
                };
            let mut previous = values[0];
            if let Some(start) = self.start
                && previous.0 != start
            {
                report(previous, format!("start {start}"), None);
            }
            for &current in &values[1..] {
                if current.0 == previous.0 {
                    report(
                        current,
                        format!("unique value (duplicate {})", current.0),
                        Some(previous.1),
                    );
                    continue;
                }
                let expected = i128::from(previous.0) + i128::from(self.step);
                if i128::from(current.0) != expected {
                    report(
                        current,
                        format!("{expected} after {} (step {})", previous.0, self.step),
                        Some(previous.1),
                    );
                }
                previous = current;
            }
            if let Some(end) = self.end
                && previous.0 != end
            {
                report(previous, format!("end {end}"), None);
            }
        }
    }
}
