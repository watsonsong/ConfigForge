// Copyright (c) 2026 ConfigForge contributors
// SPDX-License-Identifier: Apache-2.0

use crate::{
    Result,
    meta::{ExportCondition, LinkedMetaModel, TargetTags, ValidationSeverity, ValidatorMeta},
};

use super::common::{
    field_value, linked_field, optional_bool, required_string, scalar_field_kind,
    validate_allowed_params, validator_config_error,
};
use super::numeric::{Number, numeric_field, optional_numeric};
use super::table_common::{GroupByConfig, GroupedRow, GroupedRows, RowGroupKey};
use crate::validation::diagnostic::ValidationIssueLocation;
use crate::validation::registry::{
    CompiledValidator, ValidatorFactory, ValidatorLocation, ValidatorScope,
};
use crate::validation::{ValidationContext, ValidationIssue};

pub struct SumValidatorFactory;

impl ValidatorFactory for SumValidatorFactory {
    fn kind(&self) -> &'static str {
        "sum"
    }

    fn scope(&self) -> ValidatorScope {
        ValidatorScope::Table
    }

    fn compile<'meta>(
        &self,
        meta: &'meta ValidatorMeta,
        location: ValidatorLocation<'meta>,
        linked_meta: &'meta LinkedMetaModel<'meta>,
    ) -> Result<Box<dyn CompiledValidator<'meta> + 'meta>> {
        let ValidatorLocation::Table { table_name } = location else {
            return Err(validator_config_error(
                "sum",
                "sum validator must be declared on a table".to_owned(),
                "field scope",
                "table scope",
                "Move the sum validator to [[tables.validators]].",
            ));
        };
        let table = super::common::linked_table(linked_meta, "sum", table_name)?;
        let config = SumConfig::compile(meta, table)?;
        Ok(Box::new(SumValidator {
            table_name,
            config,
            severity: meta.severity,
            export_when: meta.export_when.clone(),
            validator_name: meta.name.clone().unwrap_or_else(|| self.kind().to_owned()),
            message: meta.message.clone(),
        }))
    }
}

struct SumValidator<'meta> {
    table_name: &'meta str,
    config: SumConfig,
    severity: ValidationSeverity,
    export_when: ExportCondition,
    validator_name: String,
    message: Option<String>,
}

impl<'meta> CompiledValidator<'meta> for SumValidator<'meta> {
    fn kind(&self) -> &'static str {
        "sum"
    }

    fn validate<'data>(
        &self,
        ctx: &ValidationContext<'meta, 'data>,
        issues: &mut Vec<ValidationIssue>,
    ) {
        if !should_run(&self.export_when, ctx.target_tags.as_ref()) {
            return;
        }
        let Some(table_view) = ctx.export_view.table(self.table_name) else {
            return;
        };

        let grouped_rows = GroupedRows::from_table_view(table_view, &self.config.group_by);
        for (group_key, rows) in grouped_rows.iter() {
            let mut actual = self.config.zero;
            let mut invalid = false;
            for row in rows {
                let field = &self.config.field;
                if table_view.field_error(row.row_index, field).is_some() {
                    // The field validator already reports this cell.
                    invalid = true;
                    continue;
                }
                let reason = match numeric_field(table_view, row.visible_row_index, field) {
                    Ok(None) if self.config.skip_empty => continue,
                    Ok(None) => "expected a non-empty numeric value",
                    Err(()) => "expected a finite numeric value",
                    Ok(Some(value)) => {
                        if invalid {
                            continue;
                        }
                        if let Some(next) = actual.checked_add(value) {
                            actual = next;
                            continue;
                        }
                        "sum overflow"
                    }
                };
                invalid = true;
                let mut location = ValidationIssueLocation {
                    table: Some(self.table_name.to_owned()),
                    field: Some(field.clone()),
                    row_index: Some(row.row_index),
                    ..Default::default()
                };
                table_view
                    .table
                    .enrich_location(row.row_index, &mut location);
                let mut issue = ValidationIssue::new(
                    crate::diagnostic::code::CF_VALIDATION_SUM_INPUT,
                    self.severity,
                    self.validator_name.clone(),
                    self.message
                        .clone()
                        .unwrap_or_else(|| format!("field `{field}` sum: {reason}")),
                    location,
                );
                issue.target = ctx.target_tags.as_ref().map(format_target_tags);
                issue.current_value = Some(field_value(table_view, row.visible_row_index, field));
                issue.expected = Some(reason.to_owned());
                issue.context.insert("group".to_owned(), group_key.label());
                issues.push(issue);
            }
            if invalid {
                continue;
            }
            let matches = |bound| actual.within(bound, self.config.epsilon);
            if let Some(equals) = self.config.equals {
                if !matches(equals) {
                    issues.push(self.issue(
                        ctx,
                        group_key,
                        rows,
                        "validator.sum_mismatch",
                        actual,
                        format!("expected sum `{equals}`"),
                    ));
                }
                continue;
            }
            if let Some(min) = self.config.min
                && actual < min
                && !matches(min)
            {
                issues.push(self.issue(
                    ctx,
                    group_key,
                    rows,
                    "validator.sum_too_small",
                    actual,
                    format!("expected sum at least `{min}`"),
                ));
                continue;
            }
            if let Some(max) = self.config.max
                && actual > max
                && !matches(max)
            {
                issues.push(self.issue(
                    ctx,
                    group_key,
                    rows,
                    "validator.sum_too_large",
                    actual,
                    format!("expected sum at most `{max}`"),
                ));
            }
        }
    }
}

impl<'meta> SumValidator<'meta> {
    fn issue(
        &self,
        ctx: &ValidationContext<'meta, '_>,
        group_key: &RowGroupKey<'_>,
        rows: &[GroupedRow],
        code: &'static str,
        actual: Number,
        violation: String,
    ) -> ValidationIssue {
        let group_label = group_key.label();
        let message = self.message.clone().unwrap_or_else(|| {
            format!(
                "table `{}` group `{}` field `{}` sum {} actual `{actual}`",
                self.table_name, group_label, self.config.field, violation
            )
        });
        let mut issue = ValidationIssue::new(
            code,
            self.severity,
            self.validator_name.clone(),
            message,
            ValidationIssueLocation {
                table: Some(self.table_name.to_owned()),
                field: Some(self.config.field.clone()),
                ..Default::default()
            },
        );
        issue.target = ctx.target_tags.as_ref().map(format_target_tags);
        issue.current_value = Some(actual.to_string());
        issue.expected = Some(violation);
        issue.explanation = Some(format!("group: {group_label}"));
        issue.context.insert("group".to_owned(), group_label);
        if let Some(table) = ctx.export_view.table(self.table_name) {
            for row in rows {
                let mut location = ValidationIssueLocation {
                    table: Some(self.table_name.to_owned()),
                    field: Some(self.config.field.clone()),
                    row_index: Some(row.row_index),
                    ..Default::default()
                };
                table.table.enrich_location(row.row_index, &mut location);
                issue.related_locations.push(location);
            }
        }
        issue
    }
}

struct SumConfig {
    field: String,
    group_by: GroupByConfig,
    equals: Option<Number>,
    min: Option<Number>,
    max: Option<Number>,
    zero: Number,
    epsilon: Number,
    skip_empty: bool,
}

impl SumConfig {
    fn compile(meta: &ValidatorMeta, table: &crate::meta::LinkedTableMeta<'_>) -> Result<Self> {
        validate_allowed_params("sum", meta)?;
        let field = required_string(meta, "sum", "field")?;
        let field_meta = linked_field(table, "sum", &field)?;
        let Some(field_kind) = scalar_field_kind(field_meta) else {
            return Err(validator_config_error(
                "sum",
                format!(
                    "table `{}` validator `sum` field `{field}` must be scalar",
                    table.meta.name
                ),
                &field,
                "numeric scalar field",
                "Choose an int or float field for sum.",
            ));
        };
        if !field_kind.is_numeric() {
            return Err(validator_config_error(
                "sum",
                format!(
                    "table `{}` validator `sum` field `{field}` must be int or float",
                    table.meta.name
                ),
                &field,
                "int or float field",
                "Choose a numeric field for sum.",
            ));
        }

        let equals = optional_numeric(meta, "sum", "equals")?;
        let min = optional_numeric(meta, "sum", "min")?;
        let max = optional_numeric(meta, "sum", "max")?;
        if equals.is_some() && (min.is_some() || max.is_some()) {
            return Err(validator_config_error(
                "sum",
                "validator `sum` parameter `equals` cannot be combined with `min` or `max`"
                    .to_owned(),
                "equals with min/max",
                "equals alone, or min/max without equals",
                "Remove equals or remove min/max from the validator config.",
            ));
        }
        if equals.is_none() && min.is_none() && max.is_none() {
            return Err(validator_config_error(
                "sum",
                "validator `sum` must set `equals` or at least one of `min`/`max`".to_owned(),
                "missing sum constraint",
                "equals, min, or max",
                "Configure a target sum or an allowed sum range.",
            ));
        }
        if let (Some(min), Some(max)) = (min, max)
            && min > max
        {
            return Err(validator_config_error(
                "sum",
                "validator `sum` parameter `min` must be less than or equal to `max`".to_owned(),
                format!("min={min}, max={max}"),
                "min less than or equal to max",
                "Lower min or raise max so the bounds are satisfiable.",
            ));
        }
        let epsilon = optional_numeric(meta, "sum", "epsilon")?.unwrap_or(Number::Int(0));
        if epsilon < Number::Int(0) {
            return Err(validator_config_error(
                "sum",
                "validator `sum` parameter `epsilon` must be non-negative".to_owned(),
                epsilon.to_string(),
                "non-negative number",
                "Use zero or a positive tolerance value.",
            ));
        }

        Ok(Self {
            field,
            group_by: GroupByConfig::compile(meta, table, "sum")?,
            equals,
            min,
            max,
            zero: if field_kind == super::common::ScalarFieldKind::Int {
                Number::Int(0)
            } else {
                Number::Float(0.0)
            },
            epsilon,
            skip_empty: optional_bool(meta, "sum", "skip_empty")?.unwrap_or(false),
        })
    }
}

fn should_run(export_when: &ExportCondition, target_tags: Option<&TargetTags>) -> bool {
    if let Some(target_tags) = target_tags {
        export_when.matches(target_tags)
    } else {
        export_when.matches(&TargetTags::empty())
    }
}

fn format_target_tags(target_tags: &TargetTags) -> String {
    let tags = target_tags.iter().collect::<Vec<_>>();
    if tags.is_empty() {
        "<empty>".to_owned()
    } else {
        tags.join(",")
    }
}
