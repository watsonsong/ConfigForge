// Copyright (c) 2026 ConfigForge contributors
// SPDX-License-Identifier: Apache-2.0

use super::super::{
    common::{
        field_value, field_visible, linked_table, optional_bool, optional_string, parent_missing,
        required_string, scalar_field_kind, validate_allowed_params, validator_field,
    },
    condition::RowCondition,
};
use super::{Run, fragments::Conditions, invalid};
use crate::{
    Result,
    meta::{LinkedIndexMeta, LinkedMetaModel, LinkedTableMeta, ValidatorMeta},
    validation::ValidationContext,
};
use std::collections::HashMap;

const KIND: &str = "foreign_key";
pub(super) struct Spec<'a> {
    path: &'a str,
    target: String,
    index: &'a LinkedIndexMeta<'a>,
    conditions: Conditions,
    predicate: Option<RowCondition>,
    allow_empty: bool,
    export: bool,
}

impl<'a> Spec<'a> {
    pub(super) fn compile(
        meta: &ValidatorMeta,
        table: &'a LinkedTableMeta<'a>,
        path: &'a str,
        model: &'a LinkedMetaModel<'a>,
    ) -> Result<Self> {
        validate_allowed_params(KIND, meta)?;
        let field = validator_field(table, KIND, path)?;
        let mut export = true;
        if let Some(fk) = &field.meta.foreign_key
            && path
                .split_once('.')
                .is_some_and(|(root, _)| table.fragment(root).is_some())
        {
            if fk.linked_field.is_some() || field.meta.validators.iter().any(|v| v.kind == KIND) {
                return Err(invalid(
                    KIND,
                    path,
                    "one fragment reference declaration without linked_field",
                ));
            }
            export = fk.export;
        }
        let target = required_string(meta, KIND, "target_table")?;
        let other = linked_table(model, KIND, &target)?;
        let index = match optional_string(meta, KIND, "target_index")? {
            Some(name) => other.index(&name),
            None => other.primary_index(),
        }
        .filter(|i| i.meta.unique && i.fields.len() == 1)
        .ok_or_else(|| invalid(KIND, "target_index", "a single-field unique index"))?;
        let key = &index.fields[0];
        if scalar_field_kind(field).is_none()
            || scalar_field_kind(field) != scalar_field_kind(key)
            || field.foreign_key_enum_name() != key.foreign_key_enum_name()
        {
            return Err(invalid(KIND, path, "a scalar matching the target key type"));
        }
        let conditions = Conditions::compile(meta, other)?;
        let predicate = meta
            .params
            .get("target_when")
            .map(|v| RowCondition::compile(KIND, other, v))
            .transpose()?;
        let allow_empty = optional_bool(meta, KIND, "allow_empty")?.unwrap_or(!field.meta.required);
        Ok(Self {
            path,
            target,
            index,
            conditions,
            predicate,
            allow_empty,
            export,
        })
    }

    pub(super) fn validate(&self, run: &mut Run<'_, 'a, '_>, ctx: &ValidationContext<'a, '_>) {
        if (run.tags.is_some() && !self.export) || !field_visible(run.view, self.path, run.tags) {
            return;
        }
        let key = &self.index.fields[0].meta.name;
        let Some(target) = ctx.export_view.table(&self.target).filter(|view| {
            run.tags.is_none_or(|t| self.index.meta.is_exported_for(t))
                && view.is_field_visible(key)
                && self.conditions.visible(view.meta, run.tags)
                && self.predicate.as_ref().is_none_or(|p| p.visible(view))
        }) else {
            run.config_error(
                self.path,
                "visible target table, index and condition operands",
            );
            return;
        };
        let lookup: HashMap<_, _> = (0..target.visible_rows.len())
            .map(|i| (field_value(target, i, key), i))
            .collect();
        for i in 0..run.view.visible_rows.len() {
            if parent_missing(run.view, i, self.path) {
                continue;
            }
            let value = field_value(run.view, i, self.path);
            if value.trim().is_empty() && self.allow_empty {
                continue;
            }
            let found = lookup
                .get(&value)
                .copied()
                .filter(|_| !value.trim().is_empty());
            let expected = if let Some(row) = found {
                if let Some(reason) = self.conditions.violation(target, row) {
                    reason
                } else if self
                    .predicate
                    .as_ref()
                    .is_some_and(|p| !p.matches(target, row))
                {
                    "target satisfying target_when".into()
                } else {
                    continue;
                }
            } else {
                format!("existing {}.{} key", self.target, self.index.meta.name)
            };
            let mut issue = run.issue(run.location(i, self.path), value, expected);
            if let Some(row) = found {
                issue
                    .related_locations
                    .push(Run::view_location(target, row, key));
            }
            run.issues.push(issue);
        }
    }
}
