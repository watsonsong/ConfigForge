// Copyright (c) 2026 ConfigForge contributors
// SPDX-License-Identifier: Apache-2.0

use crate::{
    Result,
    meta::{ExportCondition, LinkedMetaModel, TargetTags, ValidationSeverity, ValidatorMeta},
};

use super::common::{
    optional_bool, scalar_field_kind, validate_allowed_params, validator_config_error,
};
use super::numeric::{Number, numeric_field, optional_numeric};
use crate::validation::diagnostic::ValidationIssueLocation;
use crate::validation::registry::{
    CompiledValidator, ValidatorFactory, ValidatorLocation, ValidatorScope,
};
use crate::validation::{ValidationContext, ValidationIssue};

pub struct RangeValidatorFactory;

impl ValidatorFactory for RangeValidatorFactory {
    fn kind(&self) -> &'static str {
        "range"
    }

    fn scope(&self) -> ValidatorScope {
        ValidatorScope::Field
    }

    fn compile<'meta>(
        &self,
        meta: &'meta ValidatorMeta,
        location: ValidatorLocation<'meta>,
        linked_meta: &'meta LinkedMetaModel<'meta>,
    ) -> Result<Box<dyn CompiledValidator<'meta> + 'meta>> {
        let ValidatorLocation::Field {
            table_name,
            field_name,
        } = location
        else {
            return Err(validator_config_error(
                "range",
                "range validator can only be declared on a field".to_owned(),
                "table scope",
                "field scope",
                "Move the range validator to [[tables.fields.validators]].",
            ));
        };

        let table = super::common::linked_table(linked_meta, "range", table_name)?;
        let field = super::common::validator_field(table, "range", field_name)?;
        if !scalar_field_kind(field).is_some_and(|kind| kind.is_numeric()) {
            return Err(validator_config_error(
                "range",
                format!(
                    "table `{table_name}` field `{field_name}` validator `range` can only be used on int or float fields"
                ),
                field_name,
                "int or float field",
                "Attach range to a numeric scalar field.",
            ));
        }
        let config = RangeValidatorConfig::compile(meta)?;
        if config.min.is_none() && config.max.is_none() {
            return Err(validator_config_error(
                "range",
                format!(
                    "table `{table_name}` field `{field_name}` validator `range` must set at least one of `min` or `max`"
                ),
                "missing bounds",
                "min or max",
                "Configure at least one numeric bound.",
            ));
        }
        if let (Some(min), Some(max)) = (config.min, config.max)
            && min > max
        {
            return Err(validator_config_error(
                "range",
                format!(
                    "table `{table_name}` field `{field_name}` validator `range` has min greater than max"
                ),
                format!("min={min}, max={max}"),
                "min less than or equal to max",
                "Lower min or raise max so the bounds are satisfiable.",
            ));
        }

        Ok(Box::new(RangeValidator {
            table_name,
            field_name,

            position: meta
                .params
                .contains_key("position")
                .then(|| super::position::Position::compile(meta, table))
                .transpose()?,
            config,
            severity: meta.severity,
            export_when: meta.export_when.clone(),
            validator_name: meta.name.clone().unwrap_or_else(|| self.kind().to_owned()),
            message: meta.message.clone(),
        }))
    }
}

struct RangeValidator<'meta> {
    table_name: &'meta str,
    field_name: &'meta str,

    config: RangeValidatorConfig,
    position: Option<super::position::Position>,
    severity: ValidationSeverity,
    export_when: ExportCondition,
    validator_name: String,
    message: Option<String>,
}

impl<'meta> CompiledValidator<'meta> for RangeValidator<'meta> {
    fn kind(&self) -> &'static str {
        "range"
    }

    fn validate<'data>(
        &self,
        ctx: &ValidationContext<'meta, 'data>,
        issues: &mut Vec<ValidationIssue>,
    ) {
        self.validate_cached(ctx, issues, &mut Default::default());
    }
    fn validate_cached<'data>(
        &self,
        ctx: &ValidationContext<'meta, 'data>,
        issues: &mut Vec<ValidationIssue>,
        cache: &mut crate::validation::registry::ValidationCache,
    ) {
        if !self.should_run(ctx.target_tags.as_ref()) {
            return;
        }

        let Some(table_view) = ctx.export_view.table(self.table_name) else {
            return;
        };
        if !super::common::field_visible(table_view, self.field_name, ctx.target_tags.as_ref()) {
            return;
        }

        let selection = self
            .position
            .as_ref()
            .map(|p| (p, p.index(&mut cache.positions, table_view, issues)));
        if let Some((p, idx)) = selection {
            p.report_duplicates(idx, table_view, self.severity, &self.validator_name, issues);
        }
        let start = issues.len();
        for (visible_row_index, visible_row, path) in table_view
            .visible_rows
            .iter()
            .enumerate()
            .flat_map(|(i, row)| {
                super::common::occurrences(table_view, i, self.field_name).map(move |p| (i, row, p))
            })
        {
            let field_name = path.as_ref();
            if selection.is_some_and(|(p, idx)| !p.accepts(idx, visible_row_index)) {
                continue;
            }

            if table_view.table.rows.get(visible_row.row_index).is_none()
                || super::common::parent_missing(table_view, visible_row_index, field_name)
            {
                continue;
            }
            let parsed_value = match numeric_field(table_view, visible_row_index, field_name) {
                Ok(Some(value)) => value,
                Err(()) => continue,
                Ok(None) if self.config.allow_empty => continue,
                Ok(None) => {
                    issues.push(self.issue(
                        field_name,
                        ctx,
                        visible_row.row_index,
                        visible_row.source_row_number,
                        None,
                        "must not be empty".to_owned(),
                    ));
                    continue;
                }
            };
            if let Some(min) = self.config.min {
                let violates = if self.config.exclusive_min {
                    parsed_value <= min
                } else {
                    parsed_value < min
                };
                if violates {
                    issues.push(self.issue(
                        field_name,
                        ctx,
                        visible_row.row_index,
                        visible_row.source_row_number,
                        Some(parsed_value),
                        format!("is below min `{min}`"),
                    ));
                    continue;
                }
            }

            if let Some(max) = self.config.max {
                let violates = if self.config.exclusive_max {
                    parsed_value >= max
                } else {
                    parsed_value > max
                };
                if violates {
                    issues.push(self.issue(
                        field_name,
                        ctx,
                        visible_row.row_index,
                        visible_row.source_row_number,
                        Some(parsed_value),
                        format!("exceeds max `{max}`"),
                    ));
                }
            }
        }
        if let Some((_, idx)) = selection {
            idx.enrich(table_view, &mut issues[start..]);
        }
    }
}

impl<'meta> RangeValidator<'meta> {
    fn should_run(&self, target_tags: Option<&TargetTags>) -> bool {
        if let Some(target_tags) = target_tags {
            return self.export_when.matches(target_tags);
        }

        self.export_when.matches(&TargetTags::empty())
    }

    fn issue(
        &self,
        field_name: &str,
        ctx: &ValidationContext<'meta, '_>,
        row_index: usize,
        source_row_number: Option<usize>,
        actual: Option<Number>,
        violation: String,
    ) -> ValidationIssue {
        let row_number = source_row_number.unwrap_or(row_index + 1);
        let message = self.message.clone().unwrap_or_else(|| {
            format!(
                "table `{}` row {} field `{}` value {}",
                self.table_name, row_number, field_name, violation
            )
        });
        let mut issue = ValidationIssue::new(
            crate::diagnostic::code::CF_VALIDATION_RANGE_VIOLATION,
            self.severity,
            self.validator_name.clone(),
            message,
            ValidationIssueLocation {
                table: Some(self.table_name.to_owned()),
                field: Some(field_name.to_owned()),
                row_index: Some(row_index),
                source_row_number,
                ..Default::default()
            },
        );
        issue.expected = Some(violation);
        issue.current_value = actual.map(|n| n.to_string());
        issue.target = ctx.target_tags.as_ref().map(format_target_tags);
        issue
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

struct RangeValidatorConfig {
    min: Option<Number>,
    max: Option<Number>,
    exclusive_min: bool,
    exclusive_max: bool,
    allow_empty: bool,
}

impl RangeValidatorConfig {
    fn compile(meta: &ValidatorMeta) -> Result<Self> {
        validate_allowed_params("range", meta)?;

        Ok(Self {
            min: optional_numeric(meta, "range", "min")?,
            max: optional_numeric(meta, "range", "max")?,
            exclusive_min: optional_bool(meta, "range", "exclusive_min")?.unwrap_or(false),
            exclusive_max: optional_bool(meta, "range", "exclusive_max")?.unwrap_or(false),
            allow_empty: optional_bool(meta, "range", "allow_empty")?.unwrap_or(true),
        })
    }
}
