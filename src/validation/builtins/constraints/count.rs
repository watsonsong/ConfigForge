// Copyright (c) 2026 ConfigForge contributors
// SPDX-License-Identifier: Apache-2.0

use super::super::{
    common::{optional_usize, validate_allowed_params},
    condition::RowCondition,
    table_common::{GroupByConfig, GroupedRows},
};
use super::{Run, invalid};
use crate::{
    Result,
    meta::{LinkedTableMeta, ValidatorMeta},
    validation::ValidationIssueLocation,
};

pub(super) struct Spec {
    groups: GroupByConfig,
    when: Option<RowCondition>,
    min: usize,
    max: usize,
}
impl Spec {
    pub(super) fn compile(m: &ValidatorMeta, t: &LinkedTableMeta<'_>) -> Result<Self> {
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
            groups: GroupByConfig::checked(m, t)?,
            when: m
                .params
                .get("when")
                .map(|v| RowCondition::compile(k, t, v))
                .transpose()?,
            min: min.unwrap_or(0),
            max: max.unwrap_or(usize::MAX),
        })
    }
    pub(super) fn validate(&self, run: &mut Run<'_, '_, '_>) {
        if !run.operands_visible(self.groups.names()) {
            return;
        }
        if self.when.as_ref().is_some_and(|w| !w.visible(run.view)) {
            run.config_error("when", "visible condition fields");
            return;
        }
        let view = run.view;
        let groups = GroupedRows::from_table_view(view, &self.groups);
        // A row with an unresolved group key can contribute at most one match.
        let matches = |i| match &self.when {
            Some(w) => w.try_matches(view, i),
            None => Some(true),
        };
        let unassigned = (0..view.visible_rows.len())
            .filter(|&i| !self.groups.valid_row(view, i) && matches(i) != Some(false))
            .count();
        let mut check = |label: String, rows: Vec<usize>| {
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
            if !over && count + unknown + unassigned >= self.min {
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
        if self.groups.is_empty() && view.visible_rows.is_empty() {
            check("<all>".into(), vec![]);
        }
        for (key, rows) in groups.iter() {
            let rows: Vec<_> = rows
                .iter()
                .map(|r| r.visible_row_index)
                .filter(|&i| self.groups.valid_row(view, i))
                .collect();
            if !rows.is_empty() {
                check(key.label(), rows);
            }
        }
    }
}
