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
use super::table_common::{GroupByConfig, GroupedRow, GroupedRows};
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

        if let Some((list, member)) = self.config.field.rsplit_once("[].") {
            use super::common::{field_visible, occurrences, resolved_data_value};
            if !field_visible(table_view, &self.config.field, ctx.target_tags.as_ref()) {
                return;
            }
            for (i, visible) in table_view.visible_rows.iter().enumerate() {
                for path in occurrences(table_view, i, list) {
                    let Some(crate::data::DataValue::Array(values)) =
                        resolved_data_value(table_view, i, &path)
                    else {
                        continue;
                    };
                    let row = GroupedRow {
                        visible_row_index: i,
                        row_index: visible.row_index,
                        source_row_number: visible.source_row_number,
                    };
                    let inputs = (0..values.len()).map(|n| {
                        (
                            &row,
                            std::borrow::Cow::Owned(format!("{path}[{n}].{member}")),
                        )
                    });
                    self.check(ctx, table_view, &path, Some(&row), inputs, issues);
                }
            }
            return;
        }
        if table_view.visible_rows.len() >= 4096 && self.totals_pass(table_view) {
            return;
        }
        let grouped_rows = GroupedRows::from_table_view(table_view, &self.config.group_by);
        for (group_key, rows) in grouped_rows.iter() {
            let inputs = rows
                .iter()
                .map(|row| (row, std::borrow::Cow::Borrowed(self.config.field.as_str())));
            self.check(ctx, table_view, &group_key.label(), None, inputs, issues);
        }
    }
}

impl SumValidator<'_> {
    // A verified, flat table needs no path resolution. Bind the numeric
    // column once, and borrow raw group keys (including leading zeroes).
    fn scalar_totals(
        &self,
        view: &crate::validation::ExportTableView<'_, '_>,
        group: Option<&str>,
    ) -> bool {
        let path = &self.config.field;
        let Some(field) = view.meta.field(path) else {
            return false;
        };
        let mut totals = std::collections::BTreeMap::new();
        for (i, visible) in view.visible_rows.iter().enumerate() {
            let Some(row) = view.table.rows.get(visible.row_index) else {
                return false;
            };
            let key = group
                .and_then(|name| row.get(name))
                .map_or("", String::as_str);
            let total = totals.entry(key).or_insert(self.config.zero);
            let raw = row.get(path).map_or("", String::as_str);
            if raw.trim().is_empty() {
                if self.config.skip_empty {
                    continue;
                }
                return false;
            }
            let Ok(Some(value)) = super::numeric::verified_number(view, i, field, raw) else {
                return false;
            };
            let Some(next) = total.checked_add(value) else {
                return false;
            };
            *total = next;
        }
        totals.values().all(|&n| self.config.violation(n).is_none())
    }

    // Fully resolved views may contain defaults or decoded values. Use the
    // same exported group text as row_key, never the original CSV cell.
    fn resolved_totals(&self, rows: &[crate::data::ResolvedRow], group: Option<&str>) -> bool {
        use crate::data::{DataValue, ScalarValue};
        let mut totals = std::collections::BTreeMap::new();
        for row in rows {
            let key = match group {
                Some(name) => {
                    let Some(key) = row.get(name).and_then(|v| v.scalar_export_text()) else {
                        return false;
                    };
                    key
                }
                None => std::borrow::Cow::Borrowed(""),
            };
            let value = match row.get(&self.config.field).map(|v| &v.value) {
                Some(DataValue::Scalar(ScalarValue::Int(n))) => Number::Int(*n),
                Some(DataValue::Scalar(ScalarValue::UInt(n))) => Number::UInt(*n),
                Some(DataValue::Scalar(ScalarValue::Float(n))) if n.is_finite() => {
                    Number::Float(*n)
                }
                _ => return false,
            };
            let total = totals.entry(key).or_insert(self.config.zero);
            let Some(next) = total.checked_add(value) else {
                return false;
            };
            *total = next;
        }
        totals.values().all(|&n| self.config.violation(n).is_none())
    }

    // Keep only one running total per group in input order. Rebuild the normal
    // groups on any issue, including warnings, to retain all related locations.
    fn totals_pass(&self, view: &crate::validation::ExportTableView<'_, '_>) -> bool {
        if !self.config.field.contains('.') {
            let mut groups = self.config.group_by.names();
            let group = groups.next();
            if groups.next().is_none() && group.is_none_or(|name| !name.contains('.')) {
                if view.has_verified_scalars() {
                    return self.scalar_totals(view, group);
                }
                if let Some(table) = view.resolved_table()
                    && table.rows.len() == view.visible_rows.len()
                {
                    return self.resolved_totals(&table.rows, group);
                }
            }
        }
        let mut totals = std::collections::BTreeMap::new();
        let field = &self.config.field;
        for (i, row) in view.visible_rows.iter().enumerate() {
            if view.visible_raw_row(i).is_none() || view.field_error(row.row_index, field).is_some()
            {
                return false;
            }
            let total = totals
                .entry(self.config.group_by.row_key(view, i))
                .or_insert(self.config.zero);
            let value = match numeric_field(view, i, field) {
                Ok(Some(n)) => n,
                Ok(None) if self.config.skip_empty => continue,
                _ => return false,
            };
            let Some(next) = total.checked_add(value) else {
                return false;
            };
            *total = next;
        }
        totals.values().all(|&n| self.config.violation(n).is_none())
    }

    fn check<'a>(
        &self,
        ctx: &ValidationContext<'_, '_>,
        table_view: &crate::validation::ExportTableView<'_, '_>,
        label: &str,
        list_row: Option<&GroupedRow>,
        inputs: impl Iterator<Item = (&'a GroupedRow, std::borrow::Cow<'a, str>)> + Clone,
        issues: &mut Vec<ValidationIssue>,
    ) {
        let locations = inputs.clone();
        let mut actual = self.config.zero;
        let mut invalid = false;
        for (row, field) in inputs {
            let field = field.as_ref();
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
                field: Some(field.to_owned()),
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
            issue.context.insert("group".to_owned(), label.to_owned());
            issues.push(issue);
        }
        if invalid {
            return;
        }

        let Some((code, violation)) = self.config.violation(actual) else {
            return;
        };
        let group_label = label.to_owned();
        let field = if list_row.is_some() {
            label
        } else {
            &self.config.field
        };
        let message = self.message.clone().unwrap_or_else(|| {
            format!(
                "table `{}` group `{}` field `{}` sum {} actual `{actual}`",
                self.table_name, group_label, field, violation
            )
        });
        let mut issue = ValidationIssue::new(
            code,
            self.severity,
            self.validator_name.clone(),
            message,
            ValidationIssueLocation {
                table: Some(self.table_name.to_owned()),
                field: Some(field.to_owned()),
                row_index: list_row.map(|r| r.row_index),
                source_row_number: list_row.and_then(|r| r.source_row_number),
                ..Default::default()
            },
        );
        issue.target = ctx.target_tags.as_ref().map(format_target_tags);
        issue.current_value = Some(actual.to_string());
        issue.expected = Some(violation);
        issue.explanation = Some(format!("group: {group_label}"));
        issue.context.insert("group".to_owned(), group_label);
        if let Some(row) = list_row {
            table_view
                .table
                .enrich_location(row.row_index, &mut issue.location);
        }
        for (row, path) in locations {
            let mut location = ValidationIssueLocation {
                table: Some(self.table_name.to_owned()),
                field: Some(path.into_owned()),
                row_index: Some(row.row_index),
                ..Default::default()
            };
            table_view
                .table
                .enrich_location(row.row_index, &mut location);
            issue.related_locations.push(location);
        }
        issues.push(issue);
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
    fn violation(&self, actual: Number) -> Option<(&'static str, String)> {
        let matches = |bound| actual.within(bound, self.epsilon);
        if let Some(equals) = self.equals
            && !matches(equals)
        {
            return Some((
                crate::diagnostic::code::CF_VALIDATION_SUM_MISMATCH,
                format!("expected sum `{equals}`"),
            ));
        }
        if let Some(min) = self.min
            && actual < min
            && !matches(min)
        {
            return Some((
                crate::diagnostic::code::CF_VALIDATION_SUM_TOO_SMALL,
                format!("expected sum at least `{min}`"),
            ));
        }
        if let Some(max) = self.max
            && actual > max
            && !matches(max)
        {
            return Some((
                crate::diagnostic::code::CF_VALIDATION_SUM_TOO_LARGE,
                format!("expected sum at most `{max}`"),
            ));
        }
        None
    }

    fn compile(meta: &ValidatorMeta, table: &crate::meta::LinkedTableMeta<'_>) -> Result<Self> {
        validate_allowed_params("sum", meta)?;
        let field = required_string(meta, "sum", "field")?;
        let field_meta = if field.contains("[]") {
            if meta.params.contains_key("group_by") {
                return Err(super::constraints::invalid(
                    "sum",
                    "group_by",
                    "no row grouping for a list member",
                ));
            }
            super::common::validator_field(table, "sum", &field)?
        } else {
            linked_field(table, "sum", &field)?
        };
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
                format!("min={min}, max=`{max}`"),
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
