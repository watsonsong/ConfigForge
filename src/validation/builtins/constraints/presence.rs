// Copyright (c) 2026 ConfigForge contributors
// SPDX-License-Identifier: Apache-2.0

use super::super::{
    common::{linked_field, optional_string_array, resolved_data_value, validate_allowed_params},
    condition::RowCondition,
};
use super::{Rule, Run, ValidatorFactory, invalid};
use crate::{
    Result,
    data::{DataValue, ScalarValue},
    meta::{LinkedTableMeta, ValidatorMeta},
};
use std::collections::HashSet;

pub(super) struct Presence {
    fields: Vec<String>,
    when: Option<RowCondition>,
    min: usize,
    max: usize,
    expected: String,
}

impl Presence {
    pub(super) fn compile(
        rule: Rule,
        meta: &ValidatorMeta,
        table: &LinkedTableMeta<'_>,
    ) -> Result<Self> {
        let kind = rule.kind();
        validate_allowed_params(kind, meta, &["fields", "when"])?;
        let fields = optional_string_array(meta, kind, "fields")?.unwrap_or_default();
        let mut names = HashSet::new();
        if fields.len() < 2 || fields.iter().any(|name| !names.insert(name)) {
            return Err(invalid(kind, "fields", "at least two distinct field names"));
        }
        for name in &fields {
            linked_field(table, kind, name)?;
        }
        let when = meta
            .params
            .get("when")
            .map(|value| RowCondition::compile(kind, table, value))
            .transpose()?;
        let (min, max, description) = match rule {
            Rule::Exclusive => (0, 1, "at most one"),
            Rule::AtLeastOne => (1, fields.len(), "at least one"),
            Rule::ExactlyOne => (1, 1, "exactly one"),
            _ => unreachable!("only record rules compile presence checks"),
        };
        let expected = format!("{description} of [{}]", fields.join(", "));
        Ok(Self {
            fields,
            when,
            min,
            max,
            expected,
        })
    }

    pub(super) fn validate(&self, run: &mut Run<'_, '_, '_>) {
        if !run.operands_visible(self.fields.iter().map(String::as_str)) {
            return;
        }
        let mut filled = Vec::new();
        for (index, row) in run.view.visible_rows.iter().enumerate() {
            if self
                .when
                .as_ref()
                .is_some_and(|when| !when.matches(run.view, index))
            {
                continue;
            }
            // A malformed operand is not evidence of an empty field.
            if run.view.visible_resolved_row(index).is_none()
                || self
                    .fields
                    .iter()
                    .any(|name| run.view.field_error(row.row_index, name).is_some())
            {
                continue;
            }
            filled.clear();
            for field in &self.fields {
                let present = match resolved_data_value(run.view, index, field) {
                    None => false,
                    Some(DataValue::Array(items)) => !items.is_empty(),
                    Some(DataValue::Scalar(ScalarValue::String(text))) => !text.trim().is_empty(),
                    Some(_) => true,
                };
                if present {
                    filled.push(field.as_str());
                }
            }
            if !(self.min..=self.max).contains(&filled.len()) {
                let actual = format!("{} filled [{}]", filled.len(), filled.join(", "));
                let mut locations = self
                    .fields
                    .iter()
                    .filter(|field| filled.is_empty() || filled.contains(&field.as_str()))
                    .map(|field| run.location(index, field));
                let mut issue = run.issue(
                    locations.next().expect("non-empty field group"),
                    actual,
                    self.expected.clone(),
                );
                issue.related_locations.extend(locations);
                run.issues.push(issue);
            }
        }
    }
}
