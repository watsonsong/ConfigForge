// Copyright (c) 2026 ConfigForge contributors
// SPDX-License-Identifier: Apache-2.0

use super::super::common::{optional_string_array, required_string, validate_allowed_params};
use super::{Run, invalid};
use crate::{
    Result,
    meta::{LinkedTableMeta, TargetTags, ValidatorMeta},
    validation::ExportTableView,
};

pub(super) struct Conditions(Vec<(String, bool)>);

impl Conditions {
    pub(super) fn compile(meta: &ValidatorMeta, table: &LinkedTableMeta<'_>) -> Result<Self> {
        let mut entries = Vec::new();
        for (key, expected) in [("requires", true), ("excludes", false)] {
            if let Some(names) = optional_string_array(meta, &meta.kind, key)? {
                if names.is_empty() {
                    return Err(invalid(&meta.kind, key, "at least one fragment"));
                }
                for name in names {
                    if table.fragment(&name).is_none() || entries.iter().any(|(n, _)| n == &name) {
                        return Err(invalid(&meta.kind, &name, "a declared fragment used once"));
                    }
                    entries.push((name, expected));
                }
            }
        }
        Ok(Self(entries))
    }

    pub(super) fn visible(&self, table: &LinkedTableMeta<'_>, tags: Option<&TargetTags>) -> bool {
        self.0.iter().all(|(name, _)| visible(table, name, tags))
    }

    pub(super) fn violation(&self, view: &ExportTableView<'_, '_>, row: usize) -> Option<String> {
        self.0
            .iter()
            .find(|(name, required)| view.resolved_path_value(row, name).is_some() != *required)
            .map(|(name, required)| {
                format!(
                    "fragment {name} {}",
                    if *required { "active" } else { "absent" }
                )
            })
    }
}

fn visible(table: &LinkedTableMeta<'_>, name: &str, tags: Option<&TargetTags>) -> bool {
    tags.is_none_or(|t| {
        table
            .fragment(name)
            .is_some_and(|f| f.meta.is_exported_for(t))
    })
}

pub(super) struct Spec {
    trigger: String,
    conditions: Conditions,
}

impl Spec {
    pub(super) fn compile(meta: &ValidatorMeta, table: &LinkedTableMeta<'_>) -> Result<Self> {
        validate_allowed_params(&meta.kind, meta)?;
        let trigger = required_string(meta, &meta.kind, "fragment")?;
        let conditions = Conditions::compile(meta, table)?;
        if table.fragment(&trigger).is_none()
            || conditions.0.is_empty()
            || conditions.0.iter().any(|(name, _)| name == &trigger)
        {
            return Err(invalid(
                &meta.kind,
                &trigger,
                "a declared trigger and at least one other fragment",
            ));
        }
        Ok(Self {
            trigger,
            conditions,
        })
    }

    pub(super) fn validate(&self, run: &mut Run<'_, '_, '_>) {
        if !visible(run.view.meta, &self.trigger, run.tags) {
            return;
        }
        if !self.conditions.visible(run.view.meta, run.tags) {
            run.config_error(&self.trigger, "visible fragment dependencies");
            return;
        }
        for i in 0..run.view.visible_rows.len() {
            if run.view.resolved_path_value(i, &self.trigger).is_some()
                && let Some(expected) = self.conditions.violation(run.view, i)
            {
                run.issues.push(run.issue(
                    run.location(i, &self.trigger),
                    format!("{} active", self.trigger),
                    expected,
                ));
            }
        }
    }
}
