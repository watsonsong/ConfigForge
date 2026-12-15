// Copyright (c) 2026 ConfigForge contributors
// SPDX-License-Identifier: Apache-2.0

mod continuous;
mod lists;
mod presence;

use crate::{
    Result,
    meta::{LinkedMetaModel, TargetTags, ValidatorMeta},
    validation::{
        ExportTableView, ValidationContext, ValidationIssue, ValidationIssueLocation,
        registry::{
            CompiledValidator, ValidatorFactory, ValidatorLocation, ValidatorRegistry,
            ValidatorScope,
        },
    },
};

use super::common::{linked_table, validator_config_error};

#[derive(Clone, Copy)]
enum Rule {
    Unique,
    Length,
    Exclusive,
    AtLeastOne,
    ExactlyOne,
    Continuous,
}

pub(in crate::validation) fn register(registry: &mut ValidatorRegistry) {
    for rule in [
        Rule::Unique,
        Rule::Length,
        Rule::Exclusive,
        Rule::AtLeastOne,
        Rule::ExactlyOne,
        Rule::Continuous,
    ] {
        registry.register(rule);
    }
}

impl Rule {
    fn code(self) -> &'static str {
        use crate::diagnostic::code;
        match self {
            Self::Unique => code::CF_VALIDATION_DUPLICATE_LIST_ELEMENT,
            Self::Length => code::CF_VALIDATION_LIST_LENGTH,
            Self::Exclusive => code::CF_VALIDATION_MUTUALLY_EXCLUSIVE,
            Self::AtLeastOne => code::CF_VALIDATION_AT_LEAST_ONE,
            Self::ExactlyOne => code::CF_VALIDATION_EXACTLY_ONE,
            Self::Continuous => code::CF_VALIDATION_CONTINUOUS,
        }
    }
}

impl ValidatorFactory for Rule {
    fn kind(&self) -> &'static str {
        match self {
            Self::Unique => "unique_within_list",
            Self::Length => "list_length",
            Self::Exclusive => "mutually_exclusive",
            Self::AtLeastOne => "at_least_one",
            Self::ExactlyOne => "exactly_one",
            Self::Continuous => "continuous",
        }
    }

    fn scope(&self) -> ValidatorScope {
        match self {
            Self::Unique | Self::Length => ValidatorScope::Field,
            Self::Continuous => ValidatorScope::Table,
            _ => ValidatorScope::Record,
        }
    }

    fn compile<'a>(
        &self,
        meta: &'a ValidatorMeta,
        location: ValidatorLocation<'a>,
        model: &'a LinkedMetaModel<'a>,
    ) -> Result<Box<dyn CompiledValidator<'a> + 'a>> {
        let kind = self.kind();
        let (table_name, check) = match (self, location) {
            (
                Self::Unique | Self::Length,
                ValidatorLocation::Field {
                    table_name,
                    field_name,
                },
            ) => {
                let table = linked_table(model, kind, table_name)?;
                (
                    table_name,
                    Check::List(lists::List::compile(*self, meta, table, field_name)?),
                )
            }
            (Self::Continuous, ValidatorLocation::Table { table_name }) => {
                let table = linked_table(model, kind, table_name)?;
                (
                    table_name,
                    Check::Sequence(continuous::Sequence::compile(meta, table)?),
                )
            }
            (
                Self::Exclusive | Self::AtLeastOne | Self::ExactlyOne,
                ValidatorLocation::Table { table_name },
            ) => {
                let table = linked_table(model, kind, table_name)?;
                (
                    table_name,
                    Check::Presence(presence::Presence::compile(*self, meta, table)?),
                )
            }
            _ => return Err(invalid(kind, "scope", "a matching validator scope")),
        };
        Ok(Box::new(Constraint {
            rule: *self,
            meta,
            table_name,
            check,
        }))
    }
}

fn invalid(kind: &str, parameter: &str, expected: &str) -> crate::ConfigForgeError {
    validator_config_error(
        kind,
        format!("validator `{kind}` requires {expected} for `{parameter}`"),
        parameter,
        expected,
        "Check the validator declaration and field types.",
    )
}

enum Check<'a> {
    List(lists::List<'a>),
    Presence(presence::Presence),
    Sequence(continuous::Sequence),
}

struct Constraint<'a> {
    rule: Rule,
    meta: &'a ValidatorMeta,
    table_name: &'a str,
    check: Check<'a>,
}

impl<'a> CompiledValidator<'a> for Constraint<'a> {
    fn kind(&self) -> &'static str {
        self.rule.kind()
    }

    fn validate<'data>(
        &self,
        ctx: &ValidationContext<'a, 'data>,
        issues: &mut Vec<ValidationIssue>,
    ) {
        let Some(view) = ctx.export_view.table(self.table_name) else {
            return;
        };
        let tags = ctx.target_tags.as_ref();
        if !self
            .meta
            .export_when
            .matches(tags.unwrap_or(&TargetTags::empty()))
        {
            return;
        }
        let mut run = Run {
            view,
            meta: self.meta,
            rule: self.rule,
            tags,
            issues,
        };
        match &self.check {
            Check::List(list) => list.validate(&mut run),
            Check::Presence(group) => group.validate(&mut run),
            Check::Sequence(sequence) => sequence.validate(&mut run),
        }
    }
}

// All row arguments here are visible indices. Convert to source coordinates once.
struct Run<'r, 'meta, 'data> {
    view: &'r ExportTableView<'meta, 'data>,
    meta: &'meta ValidatorMeta,
    rule: Rule,
    tags: Option<&'r TargetTags>,
    issues: &'r mut Vec<ValidationIssue>,
}

impl Run<'_, '_, '_> {
    fn operands_visible<'a>(&mut self, mut fields: impl Iterator<Item = &'a str>) -> bool {
        let Some(field) = fields.find(|f| !self.view.is_field_visible(f)) else {
            return true;
        };
        let mut issue = self.issue(
            ValidationIssueLocation {
                table: Some(self.view.table.name.clone()),
                field: Some(field.into()),
                ..Default::default()
            },
            field.into(),
            "visible validator operand".into(),
        );
        issue.code = crate::diagnostic::code::CF_VALIDATION_INVALID_CONFIG.into();
        issue.severity = crate::meta::ValidationSeverity::Error;
        issue.message = format!(
            "validator `{}` field `{field}` is hidden for current target",
            self.rule.kind()
        );
        self.issues.push(issue);
        false
    }

    fn location(&self, index: usize, field: &str) -> ValidationIssueLocation {
        let row = &self.view.visible_rows[index];
        let mut location = ValidationIssueLocation {
            table: Some(self.view.table.name.clone()),
            field: Some(field.into()),
            row_index: Some(row.row_index),
            source_row_number: row.source_row_number,
            ..Default::default()
        };
        self.view
            .table
            .enrich_location(row.row_index, &mut location);
        location
    }

    fn issue(
        &self,
        location: ValidationIssueLocation,
        actual: String,
        expected: String,
    ) -> ValidationIssue {
        let message = self.meta.message.clone().unwrap_or_else(|| {
            format!(
                "table `{}` field `{}` {}: expected {expected}, got {actual}",
                self.view.table.name,
                location.field.as_deref().unwrap_or_default(),
                self.rule.kind()
            )
        });
        let mut issue = ValidationIssue::new(
            self.rule.code(),
            self.meta.severity,
            self.meta.name.as_deref().unwrap_or(self.rule.kind()),
            message,
            location,
        );
        issue.target = self.tags.map(|tags| {
            let tags = tags.iter().collect::<Vec<_>>().join(",");
            if tags.is_empty() {
                "<empty>".into()
            } else {
                tags
            }
        });
        issue.current_value = Some(actual);
        issue.expected = Some(expected);
        issue
    }
}
