// Copyright (c) 2026 ConfigForge contributors
// SPDX-License-Identifier: Apache-2.0

use super::super::{
    common::{optional_usize, validate_allowed_params},
    condition::RowCondition,
    table_common::{GroupByConfig, GroupedRows},
};
use super::{Run, expected_groups, expected_groups::Cache, invalid};
use crate::{
    Result,
    meta::{LinkedTableMeta, ValidatorMeta},
    validation::ValidationIssueLocation,
};
use crate::{meta::LinkedMetaModel, validation::ValidationContext};

enum Source<'a> {
    Local(GroupByConfig),
    Relation(expected_groups::Spec<'a>),
}
pub(super) struct Spec<'a> {
    groups: Source<'a>,
    when: Option<RowCondition>,
    min: usize,
    max: usize,
}
impl<'a> Spec<'a> {
    pub(super) fn compile(
        m: &ValidatorMeta,
        model: &'a LinkedMetaModel<'a>,
        t: &'a LinkedTableMeta<'a>,
    ) -> Result<Self> {
        let k = "group_count";
        validate_allowed_params(k, m)?;
        let min = optional_usize(m, k, "min")?;
        let max = optional_usize(m, k, "max")?;
        if (min.is_none() && max.is_none()) || min.zip(max).is_some_and(|(a, b)| a > b) {
            return Err(invalid(
                k,
                "min/max",
                "one or two ordered nonnegative bounds",
            ));
        }
        Ok(Self {
            groups: if m.params.contains_key("relation") {
                Source::Relation(expected_groups::Spec::compile(m, t, model)?)
            } else {
                if m.params.contains_key("parent_when") {
                    return Err(invalid(k, "parent_when", "a relation"));
                }
                Source::Local(GroupByConfig::checked(m, t)?)
            },
            when: m
                .params
                .get("when")
                .map(|v| RowCondition::compile(k, t, v))
                .transpose()?,
            min: min.unwrap_or(0),
            max: max.unwrap_or(usize::MAX),
        })
    }
    pub(super) fn validate(
        &self,
        run: &mut Run<'_, 'a, '_>,
        ctx: &ValidationContext<'a, '_>,
        cache: &mut Cache,
    ) {
        if let Source::Local(groups) = &self.groups
            && !run.operands_visible(groups.names())
        {
            return;
        }
        if self.when.as_ref().is_some_and(|w| !w.visible(run.view)) {
            run.config_error("when", "visible condition fields");
            return;
        }
        let view = run.view;

        // A row with an unresolved group key can contribute at most one match.
        let matches = |i| match &self.when {
            Some(w) => w.try_matches(view, i),
            None => Some(true),
        };
        let relation_groups = match &self.groups {
            Source::Relation(spec) => spec.collect(run, ctx, cache, |i| matches(i) != Some(false)),
            Source::Local(_) => None,
        };
        let mut check = |label: String,
                         rows: Vec<usize>,
                         unassigned: usize,
                         parent: Option<ValidationIssueLocation>| {
            let mut matched = Vec::new();
            let mut unknown = 0;
            for &i in &rows {
                match matches(i) {
                    Some(true) => matched.push(i),
                    Some(false) => {}
                    None => unknown += 1,
                }
            }
            let count = matched.len();
            let over = count > self.max;
            let possible = count.saturating_add(unknown).saturating_add(unassigned);
            if !over && possible >= self.min {
                return;
            }
            if let (Some(parent), Source::Relation(spec)) = (parent, &self.groups) {
                let fk = spec.fk;
                let detail = |i| run.location(i, &fk.fields[0].meta.name);
                let location = matched
                    .get(self.max)
                    .map(|&i| detail(i))
                    .unwrap_or_else(|| parent.clone());
                let actual = if count == possible {
                    count.to_string()
                } else {
                    format!("{count}–{possible}")
                };
                let expected = match (self.min, self.max) {
                    (n, m) if n == m => format!("{n} 条"),
                    (0, m) => format!("最多 {m} 条"),
                    (n, usize::MAX) => format!("至少 {n} 条"),
                    (n, m) => format!("{n}–{m} 条"),
                };
                let mut issue = run.issue(location, actual.clone(), expected.clone());
                issue.context.extend([
                    ("group".into(), label.clone()),
                    ("relation".into(), fk.name.into()),
                    ("parent_table".into(), fk.target_table_name.into()),
                    ("detail_table".into(), view.table.name.clone()),
                ]);
                issue.explanation = Some(format!(
                    "{label} 在 {} 中匹配 {actual} 条，要求{expected}。",
                    view.table.name
                ));
                issue.hint = Some(
                    if over {
                        "请核对超额明细及其关联键。"
                    } else if rows.is_empty() {
                        "请补充明细或核对外键值。"
                    } else {
                        "请检查明细筛选条件和有效条目数。"
                    }
                    .into(),
                );
                if over {
                    issue.related_locations.push(parent);
                    if self.max > 0 {
                        issue.related_locations.push(detail(matched[0]));
                    }
                } else if let Some(&i) = rows.first() {
                    issue.related_locations.push(detail(i));
                }
                run.issues.push(issue);
                return;
            }
            let loc = |i: usize| ValidationIssueLocation {
                table: Some(view.table.name.clone()),
                row_index: Some(view.visible_rows[i].row_index),
                source_row_number: view.visible_rows[i].source_row_number,
                ..Default::default()
            };
            let primary = matched.get(self.max).or_else(|| rows.first()).copied();
            let location = primary.map(loc).unwrap_or_else(|| ValidationIssueLocation {
                table: Some(view.table.name.clone()),
                ..Default::default()
            });
            let expected = if over {
                format!("最多 {} 条", self.max)
            } else {
                format!("至少 {} 条", self.min)
            };
            let mut issue = run.issue(location, count.to_string(), expected.clone());
            issue.explanation = Some(format!("{label} 已匹配 {count} 条，要求{expected}。"));
            issue.context.insert("group".into(), label);
            issue
                .related_locations
                .extend(matched.into_iter().filter(|i| Some(*i) != primary).map(loc));
            run.issues.push(issue);
        };
        let Source::Local(local) = &self.groups else {
            if let Some(groups) = relation_groups {
                for g in groups.selected {
                    check(g.label, g.rows, g.uncertain, Some(g.parent));
                }
            }
            return;
        };
        let groups = GroupedRows::from_table_view(view, local);
        let unassigned = (0..view.visible_rows.len())
            .filter(|&i| !local.valid_row(view, i) && matches(i) != Some(false))
            .count();
        if local.is_empty() && view.visible_rows.is_empty() {
            check("<all>".into(), vec![], unassigned, None);
        }
        for (key, rows) in groups.iter() {
            let rows: Vec<_> = rows
                .iter()
                .map(|r| r.visible_row_index)
                .filter(|&i| local.valid_row(view, i))
                .collect();
            if !rows.is_empty() {
                check(key.label(), rows, unassigned, None);
            }
        }
    }
}
