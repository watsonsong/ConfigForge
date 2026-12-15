// Copyright (c) 2026 ConfigForge contributors
// SPDX-License-Identifier: Apache-2.0

use super::super::common::{
    field_visible, optional_usize, resolved_data_value, validate_allowed_params, validator_field,
};
use super::{Rule, Run, ValidatorFactory, invalid};
use crate::{
    Result,
    data::DataValue,
    meta::{LinkedField, LinkedTableMeta, ValidatorMeta},
    validation::key_policy::canonical_scalar,
};
use std::collections::HashMap;

pub(super) struct List<'a> {
    path: &'a str,
    bounds: Option<(usize, usize)>,
}

impl<'a> List<'a> {
    pub(super) fn compile(
        rule: Rule,
        meta: &ValidatorMeta,
        table: &LinkedTableMeta<'_>,
        path: &'a str,
    ) -> Result<Self> {
        let kind = rule.kind();
        let field = validator_field(table, kind, path)?;
        if !matches!(field.linked_field, LinkedField::List(_)) {
            return Err(invalid(kind, path, "a scalar list field"));
        }
        let bounds = if matches!(rule, Rule::Length) {
            validate_allowed_params(kind, meta, &["min", "max"])?;
            let min = optional_usize(meta, kind, "min")?;
            let max = optional_usize(meta, kind, "max")?;
            if (min.is_none() && max.is_none()) || min.zip(max).is_some_and(|(lo, hi)| lo > hi) {
                return Err(invalid(
                    kind,
                    "min/max",
                    "at least one bound with min <= max",
                ));
            }
            Some((min.unwrap_or(0), max.unwrap_or(usize::MAX)))
        } else {
            validate_allowed_params(kind, meta, &[])?;
            None
        };
        Ok(Self { path, bounds })
    }

    pub(super) fn validate(&self, run: &mut Run<'_, '_, '_>) {
        if !field_visible(run.view, self.path, run.tags) {
            return;
        }
        for index in 0..run.view.visible_rows.len() {
            let Some(DataValue::Array(values)) = resolved_data_value(run.view, index, self.path)
            else {
                continue;
            };
            if let Some((min, max)) = self.bounds {
                if !(min..=max).contains(&values.len()) {
                    let expected = if values.len() < min {
                        format!("at least {min} elements")
                    } else {
                        format!("at most {max} elements")
                    };
                    run.issues.push(run.issue(
                        run.location(index, self.path),
                        values.len().to_string(),
                        expected,
                    ));
                }
                continue;
            }
            let mut first = HashMap::new();
            for (i, element) in values.iter().enumerate() {
                let DataValue::Scalar(value) = &element.value else {
                    continue;
                };
                let key = canonical_scalar(value);
                let original = *first.entry(key.clone()).or_insert(i);
                if original != i {
                    let path = format!("{}[{i}]", self.path);
                    let previous = format!("{}[{original}]", self.path);
                    let mut issue = run.issue(
                        run.location(index, &path),
                        key,
                        format!("a value distinct from {previous}"),
                    );
                    issue.related_locations.push(run.location(index, &previous));
                    run.issues.push(issue);
                }
            }
        }
    }
}
