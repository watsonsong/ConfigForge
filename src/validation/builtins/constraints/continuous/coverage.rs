// Copyright (c) 2026 ConfigForge contributors
// SPDX-License-Identifier: Apache-2.0

use super::{
    ExportTableView, LinkedMetaModel, LinkedTableMeta, Result, Run, ScalarFieldKind,
    ValidationContext, ValidationIssueLocation, ValidatorMeta, expected_groups, integer_value,
    invalid, linked_field, required_string, scalar_field_kind,
};
use crate::validation::builtins::common::linked_table;

const KIND: &str = "continuous";
enum Bound {
    Constant(i64),
    Parent(String),
}

impl Bound {
    fn compile(
        meta: &ValidatorMeta,
        parent: &LinkedTableMeta<'_>,
        name: &str,
        constant: Option<i64>,
    ) -> Result<Self> {
        match (constant, meta.params.contains_key(name)) {
            (Some(n), false) => Ok(Self::Constant(n)),
            (None, true) => {
                let field = required_string(meta, KIND, name)?;
                let f = linked_field(parent, KIND, &field)?;
                if !f.meta.required || scalar_field_kind(f) != Some(ScalarFieldKind::Int) {
                    return Err(invalid(KIND, name, "a required integer parent field"));
                }
                Ok(Self::Parent(field))
            }
            _ => Err(invalid(
                KIND,
                name,
                "exactly one constant or parent field per bound",
            )),
        }
    }

    fn field(&self) -> Option<&str> {
        match self {
            Self::Constant(_) => None,
            Self::Parent(name) => Some(name),
        }
    }

    fn read(&self, view: &ExportTableView<'_, '_>, i: usize) -> Option<i64> {
        match self {
            Self::Constant(n) => Some(*n),
            Self::Parent(name)
                if view
                    .field_error(view.visible_rows[i].row_index, name)
                    .is_none() =>
            {
                integer_value(view, i, name)
            }
            _ => None,
        }
    }
}

pub(super) struct Coverage<'a> {
    groups: expected_groups::Spec<'a>,
    start: Bound,
    end: Bound,
}

impl<'a> Coverage<'a> {
    pub(super) fn compile(
        meta: &ValidatorMeta,
        table: &'a LinkedTableMeta<'a>,
        model: &'a LinkedMetaModel<'a>,
        field: &str,
        start: Option<i64>,
        end: Option<i64>,
    ) -> Result<Self> {
        if !linked_field(table, KIND, field)?.meta.required {
            return Err(invalid(KIND, "field", "a required integer detail field"));
        }
        let groups = expected_groups::Spec::compile(meta, table, model)?;
        let parent = linked_table(model, KIND, groups.fk.target_table_name)?;
        Ok(Self {
            groups,
            start: Bound::compile(meta, parent, "start_field", start)?,
            end: Bound::compile(meta, parent, "end_field", end)?,
        })
    }

    pub(super) fn validate(
        &self,
        run: &mut Run<'_, 'a, '_>,
        ctx: &ValidationContext<'a, '_>,
        cache: &mut expected_groups::Cache,
        field: &str,
        step: i64,
    ) {
        let Some(groups) = self.groups.collect(run, ctx, cache, |_| true) else {
            return;
        };
        let Some(parent) = ctx.export_view.table(self.groups.fk.target_table_name) else {
            return;
        };
        for bound in [&self.start, &self.end] {
            if let Some(name) = bound.field()
                && !parent.is_field_visible(name)
            {
                run.config_error(name, "a visible parent bound");
                return;
            }
        }
        for group in groups.selected {
            let i = group.parent_index;
            let (Some(lo), Some(hi)) = (self.start.read(parent, i), self.end.read(parent, i))
            else {
                continue;
            };
            let (lo, hi, step) = (i128::from(lo), i128::from(hi), i128::from(step));
            if lo > hi || (hi - lo) % step != 0 {
                // Constant-only ranges have already been checked at compile time.
                let Some(name) = self.end.field().or(self.start.field()) else {
                    continue;
                };
                let mut issue = run.issue(
                    Run::view_location(parent, i, name),
                    format!("{lo}–{hi}"),
                    format!("起点不大于终点，差值为步长 {step} 的整数倍"),
                );
                if let Some(other) = self.start.field()
                    && other != name
                {
                    issue
                        .related_locations
                        .push(Run::view_location(parent, i, other));
                }
                self.groups
                    .annotate(&mut issue, &group.label, &run.view.table.name);
                issue.hint = Some("请先修正主表的起止范围或步长。".into());
                run.issues.push(issue);
                continue;
            }
            let mut uncertain = group.uncertain > 0;
            let mut values = Vec::with_capacity(group.rows.len());
            for &j in &group.rows {
                if run
                    .view
                    .field_error(run.view.visible_rows[j].row_index, field)
                    .is_none()
                    && let Some(n) = integer_value(run.view, j, field)
                {
                    values.push((i128::from(n), j));
                } else {
                    uncertain = true;
                }
            }
            values.sort_unstable();
            let view = run.view;
            let loc = |j| Run::view_location(view, j, field);
            let mut report =
                |row: Option<usize>, related: Option<usize>, actual: String, hint: &str| {
                    let location: ValidationIssueLocation =
                        row.map(loc).unwrap_or_else(|| group.parent.clone());
                    let expected = format!("{lo}–{hi}（步长 {step}）");
                    let mut issue = run.issue(location, actual.clone(), expected.clone());
                    self.groups
                        .annotate(&mut issue, &group.label, &view.table.name);
                    issue.explanation =
                        Some(format!("{} 应为 {expected}，实际为{actual}。", group.label));
                    issue.hint = Some(hint.into());
                    if let Some(j) = related {
                        issue.related_locations.push(loc(j));
                    }
                    if row.is_some() {
                        issue.related_locations.push(group.parent.clone());
                    }
                    run.issues.push(issue);
                };
            if group.rows.is_empty() {
                if !uncertain {
                    report(
                        None,
                        None,
                        "整组缺失".into(),
                        "请按主表范围补齐明细或核对关联键。",
                    );
                }
                continue;
            }
            // Advance only over valid slots. Never allocate the expected range.
            let mut next = lo;
            let mut previous = None;
            let mut first = None;
            for (value, j) in values {
                if let Some((old, k)) = first
                    && old == value
                {
                    report(
                        Some(j),
                        Some(k),
                        format!("重复 {value}"),
                        "请核对两条重复记录。",
                    );
                    continue;
                }
                first = Some((value, j));
                if value < lo || value > hi {
                    report(
                        Some(j),
                        None,
                        format!("越界 {value}"),
                        "请核对主表范围与明细值。",
                    );
                    continue;
                }
                if (value - lo) % step != 0 {
                    report(
                        Some(j),
                        None,
                        format!("步长错位 {value}"),
                        "请按起点和步长调整明细值。",
                    );
                    continue;
                }
                if !uncertain && value > next {
                    report(
                        Some(j),
                        previous,
                        missing(next, value - step),
                        "请补齐缺失的序列值。",
                    );
                }
                previous = Some(j);
                next = value + step;
            }
            if !uncertain && next <= hi {
                report(
                    previous,
                    None,
                    missing(next, hi),
                    "请按主表范围补齐剩余序列值。",
                );
            }
        }
    }
}

fn missing(start: i128, end: i128) -> String {
    if start == end {
        format!("缺少 {start}")
    } else {
        format!("缺少 {start}–{end}")
    }
}
