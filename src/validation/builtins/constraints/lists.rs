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
    by: Vec<String>,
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
        let LinkedField::List(element) = &field.linked_field else {
            return Err(invalid(kind, path, "a list field"));
        };
        let by = if matches!(rule, Rule::Unique)
            && matches!(element.as_ref(), LinkedField::Struct(_))
        {
            use super::super::common::{optional_string_array, required_string, scalar_field_kind};
            let members = if meta
                .params
                .get("by")
                .is_some_and(crate::ConfigValue::is_array)
            {
                optional_string_array(meta, kind, "by")?.unwrap_or_default()
            } else {
                vec![required_string(meta, kind, "by")?]
            };
            if members.is_empty()
                || members
                    .iter()
                    .collect::<std::collections::HashSet<_>>()
                    .len()
                    != members.len()
            {
                return Err(invalid(kind, "by", "one or more distinct scalar members"));
            }
            for member in &members {
                let key = validator_field(table, kind, &format!("{path}[].{member}"))?;
                if member.contains(['[', ']']) || scalar_field_kind(key).is_none() {
                    return Err(invalid(kind, "by", "a scalar member path"));
                }
            }
            members
        } else {
            if meta.params.contains_key("by") {
                return Err(invalid(kind, "by", "a struct list"));
            }
            Vec::new()
        };
        let bounds = if matches!(rule, Rule::Length) {
            validate_allowed_params(kind, meta)?;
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
            validate_allowed_params(kind, meta)?;
            None
        };
        Ok(Self { path, bounds, by })
    }

    pub(super) fn validate(&self, run: &mut Run<'_, '_, '_>) {
        if !field_visible(run.view, self.path, run.tags)
            || self
                .by
                .iter()
                .any(|m| !field_visible(run.view, &format!("{}[].{m}", self.path), run.tags))
        {
            return;
        }
        for (index, path) in (0..run.view.visible_rows.len()).flat_map(|i| {
            super::super::common::occurrences(run.view, i, self.path).map(move |p| (i, p))
        }) {
            let field_path = path.as_ref();
            let Some(DataValue::Array(values)) = resolved_data_value(run.view, index, field_path)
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
                        run.location(index, field_path),
                        values.len().to_string(),
                        expected,
                    ));
                }
                continue;
            }
            let mut first = HashMap::new();
            for (i, element) in values.iter().enumerate() {
                let key_path = |n: usize| match self.by.first() {
                    Some(m) => format!("{field_path}[{n}].{m}"),
                    None => format!("{field_path}[{n}]"),
                };
                let key = if self.by.is_empty() {
                    let DataValue::Scalar(value) = &element.value else {
                        continue;
                    };
                    vec![canonical_scalar(value)]
                } else {
                    let Some(parts) = self
                        .by
                        .iter()
                        .map(|m| {
                            let DataValue::Scalar(value) = resolved_data_value(
                                run.view,
                                index,
                                &format!("{field_path}[{i}].{m}"),
                            )?
                            else {
                                return None;
                            };
                            Some(canonical_scalar(value))
                        })
                        .collect::<Option<Vec<_>>>()
                    else {
                        continue;
                    };
                    parts
                };
                // Compare tuples directly. Display formatting never participates in equality.
                let entry = first.entry(key);
                if let std::collections::hash_map::Entry::Occupied(existing) = entry {
                    let original = *existing.get();
                    let path = key_path(i);
                    let previous = key_path(original);
                    let display = if self.by.len() > 1 {
                        self.by
                            .iter()
                            .zip(existing.key())
                            .map(|(m, v)| format!("{m}={v}"))
                            .collect::<Vec<_>>()
                            .join(", ")
                    } else {
                        existing.key()[0].clone()
                    };
                    let mut issue = run.issue(
                        run.location(index, &path),
                        display,
                        format!("a value distinct from {previous}"),
                    );
                    issue.context.insert("index".into(), (i + 1).to_string());
                    issue.context.insert(
                        "element".into(),
                        issue.current_value.clone().unwrap_or_default(),
                    );
                    issue.related_locations.push(run.location(index, &previous));
                    for member in self.by.iter().skip(1) {
                        for n in [i, original] {
                            issue
                                .related_locations
                                .push(run.location(index, &format!("{field_path}[{n}].{member}")));
                        }
                    }
                    run.issues.push(issue);
                } else {
                    entry.or_insert(i);
                }
            }
        }
    }
}
