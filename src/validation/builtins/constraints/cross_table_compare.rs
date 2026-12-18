// Copyright (c) 2026 ConfigForge contributors
// SPDX-License-Identifier: Apache-2.0

use super::super::{
    common::{
        ComparisonKey, ScalarFieldKind, linked_field, optional_bool, required_string,
        scalar_field_kind, validate_allowed_params,
    },
    compare::CompareOp,
};
use super::expected_groups::Cache;
use super::{Run, invalid};
use crate::{
    Result,
    diagnostic::code::CF_VALIDATION_INVALID_CONFIG,
    meta::{
        LinkedForeignKeyMeta, LinkedIndexMeta, LinkedMetaModel, LinkedTableMeta,
        ValidationSeverity, ValidatorMeta,
    },
    validation::{ValidationContext, ValidationIssueLocation, key_policy::raw_cell_key},
};

const KIND: &str = "cross_table_compare";

pub(super) struct Spec<'a> {
    fk: &'a LinkedForeignKeyMeta<'a>,
    index: &'a LinkedIndexMeta<'a>,
    left: String,
    right: String,
    op: CompareOp,
    kind: ScalarFieldKind,
    skip: bool,
}

impl<'a> Spec<'a> {
    pub(super) fn compile(
        meta: &ValidatorMeta,
        table: &'a LinkedTableMeta<'a>,
        model: &'a LinkedMetaModel<'a>,
    ) -> Result<Self> {
        validate_allowed_params(KIND, meta)?;
        let (fk, target, index) = super::expected_groups::bind(meta, table, model, KIND)?;
        let left = required_string(meta, KIND, "left")?;
        let right = required_string(meta, KIND, "right")?;
        let kind = scalar_field_kind(linked_field(table, KIND, &left)?)
            .filter(|k| k.is_comparable())
            .ok_or_else(|| invalid(KIND, "left", "a comparable scalar"))?;
        if Some(kind) != scalar_field_kind(linked_field(target, KIND, &right)?) {
            return Err(invalid(KIND, "right", "matching comparable scalar types"));
        }
        let op = CompareOp::parse(&required_string(meta, KIND, "op")?)
            .ok_or_else(|| invalid(KIND, "op", "==, !=, <, <=, >, >="))?;
        Ok(Self {
            fk,
            index,
            left,
            right,
            kind,
            op,
            skip: optional_bool(meta, KIND, "skip_if_either_empty")?.unwrap_or(true),
        })
    }

    pub(super) fn validate(
        &self,
        run: &mut Run<'_, 'a, '_>,
        ctx: &ValidationContext<'a, '_>,
        cache: &mut Cache,
    ) {
        let fk = self.fk;
        let target = ctx.export_view.table(fk.target_table_name);
        let hidden_fk = run.tags.is_some_and(|tags| !fk.is_exported_for(tags));
        if hidden_fk || target.is_some_and(|view| !view.is_field_visible(&self.right)) {
            let (table, field) = if hidden_fk {
                (run.view.table.name.as_str(), fk.name)
            } else {
                (fk.target_table_name, self.right.as_str())
            };
            let mut issue = run.issue(
                ValidationIssueLocation {
                    table: Some(table.into()),
                    field: Some(field.into()),
                    ..Default::default()
                },
                field.into(),
                "visible relation and comparison operands".into(),
            );
            issue.code = CF_VALIDATION_INVALID_CONFIG.into();
            issue.severity = ValidationSeverity::Error;
            issue.message = format!("validator {KIND} references hidden {table}.{field}");
            run.issues.push(issue);
            return;
        }
        // The FK pass diagnoses hidden keys, missing target tables and unmatched references.
        let Some(target) = target else {
            return;
        };
        if !run.operands_visible(std::iter::once(self.left.as_str()))
            || run
                .tags
                .is_some_and(|tags| !self.index.meta.is_exported_for(tags))
            || fk
                .fields
                .iter()
                .any(|f| !run.view.is_field_visible(&f.meta.name))
            || self
                .index
                .fields
                .iter()
                .any(|f| !target.is_field_visible(&f.meta.name))
        {
            return;
        }
        let lookup = super::expected_groups::lookup(cache, fk, self.index, target);
        for (i, row) in run.view.visible_rows.iter().enumerate() {
            let key = raw_cell_key(&run.view.table.rows[row.row_index], &fk.fields);
            if key.iter().any(|s| s.trim().is_empty()) {
                continue;
            }
            let Some(&Some(j)) = lookup.get(&key) else {
                continue;
            };
            if run.view.field_error(row.row_index, &self.left).is_some()
                || target
                    .field_error(target.visible_rows[j].row_index, &self.right)
                    .is_some()
            {
                continue;
            }
            let left = ComparisonKey::read(run.view, i, &self.left, self.kind);
            let right = ComparisonKey::read(target, j, &self.right, self.kind);
            if left.is_empty() || right.is_empty() {
                if self.skip {
                    continue;
                }
            } else if left
                .partial_cmp(&right)
                .is_none_or(|ord| self.op.matches(ord))
            {
                continue;
            }
            let mut issue = run.issue(
                run.location(i, &self.left),
                left.to_string(),
                format!(
                    "{} {}.{} ({right})",
                    self.op.as_str(),
                    fk.target_table_name,
                    self.right
                ),
            );
            issue.context.extend([
                ("left_value".into(), left.to_string()),
                ("right_value".into(), right.to_string()),
                ("op".into(), self.op.as_str().into()),
            ]);
            issue.context.insert("relation".into(), fk.name.into());
            issue
                .related_locations
                .push(Run::view_location(target, j, &self.right));
            run.issues.push(issue);
        }
    }
}
