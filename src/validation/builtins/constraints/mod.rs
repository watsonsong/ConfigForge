// Copyright (c) 2026 ConfigForge contributors
// SPDX-License-Identifier: Apache-2.0

mod arithmetic;
mod collection;
mod continuous;
mod count;
mod cross_table_compare;
pub(in crate::validation) mod edges;
pub(in crate::validation) mod expected_groups;
mod fragments;
pub(in crate::validation) mod interval;
mod lists;
pub(super) fn pairwise<'a>(
    meta: &'a ValidatorMeta,
    location: ValidatorLocation<'a>,
    model: &'a LinkedMetaModel<'a>,
) -> Result<Box<dyn CompiledValidator<'a> + 'a>> {
    Rule::Pair.compile(meta, location, model)
}
mod placeholder;
mod presence;
pub(in crate::validation) mod reference;
mod weighted_sum;

use crate::{
    Result,
    meta::{LinkedMetaModel, TargetTags, ValidatorMeta},
    validation::{
        ExportTableView, ValidationContext, ValidationIssue, ValidationIssueLocation,
        registry::{
            CompiledValidator, ValidationCache, ValidatorFactory, ValidatorLocation,
            ValidatorRegistry, ValidatorScope,
        },
    },
};

use super::common::{linked_table, validator_config_error};

#[derive(Clone, Copy)]
enum Rule {
    Symmetric,
    Count,
    Across,
    Contains,
    Same,
    Pair,
    Arithmetic,
    Fragment,
    Reference,
    Unique,
    Length,
    Exclusive,
    AtLeastOne,
    ExactlyOne,
    Continuous,
    DateRange,
    NoOverlap,
    NoGap,
    Coverage,
    WeightedSum,
    CrossTableCompare,
    Placeholder,
}

pub(in crate::validation) fn register(registry: &mut ValidatorRegistry) {
    for rule in [
        Rule::Same,
        Rule::Contains,
        Rule::Count,
        Rule::Symmetric,
        Rule::Across,
        Rule::Arithmetic,
        Rule::Fragment,
        Rule::Reference,
        Rule::Unique,
        Rule::Length,
        Rule::Exclusive,
        Rule::AtLeastOne,
        Rule::ExactlyOne,
        Rule::Continuous,
        Rule::DateRange,
        Rule::NoOverlap,
        Rule::NoGap,
        Rule::Coverage,
        Rule::WeightedSum,
        Rule::CrossTableCompare,
        Rule::Placeholder,
    ] {
        registry.register(rule);
    }
}

impl Rule {
    fn code(self) -> &'static str {
        use crate::diagnostic::code;
        match self {
            Self::Pair => crate::diagnostic::code::CF_VALIDATION_COMPARE_FAILED,
            Self::Same => code::CF_VALIDATION_SAME_LENGTH,
            Self::Contains => code::CF_VALIDATION_LIST_CONTAINS,
            Self::Count => code::CF_VALIDATION_GROUP_COUNT,
            Self::Symmetric => code::CF_VALIDATION_SYMMETRIC_RELATION,
            Self::Across => code::CF_VALIDATION_UNIQUE_ACROSS_LISTS,
            Self::Arithmetic => code::CF_VALIDATION_ARITHMETIC,
            Self::Fragment => code::CF_VALIDATION_FRAGMENT,
            Self::Reference => code::CF_VALIDATION_FOREIGN_KEY,
            Self::Unique => code::CF_VALIDATION_DUPLICATE_LIST_ELEMENT,
            Self::Length => code::CF_VALIDATION_LIST_LENGTH,
            Self::Exclusive => code::CF_VALIDATION_MUTUALLY_EXCLUSIVE,
            Self::AtLeastOne => code::CF_VALIDATION_AT_LEAST_ONE,
            Self::ExactlyOne => code::CF_VALIDATION_EXACTLY_ONE,
            Self::Continuous => code::CF_VALIDATION_CONTINUOUS,
            Self::DateRange => code::CF_VALIDATION_DATE_RANGE,
            Self::NoOverlap => code::CF_VALIDATION_INTERVAL_OVERLAP,
            Self::NoGap => code::CF_VALIDATION_INTERVAL_GAP,
            Self::Placeholder => code::CF_VALIDATION_PLACEHOLDER,
            Self::CrossTableCompare => code::CF_VALIDATION_CROSS_TABLE_COMPARE,
            Self::WeightedSum => code::CF_VALIDATION_WEIGHTED_SUM,
            Self::Coverage => code::CF_VALIDATION_INTERVAL_COVERAGE,
        }
    }
}

impl ValidatorFactory for Rule {
    fn kind(&self) -> &'static str {
        match self {
            Self::Pair => "compare",
            Self::Same => "same_length",
            Self::Contains => "list_contains",
            Self::Count => "group_count",
            Self::Symmetric => "symmetric_relation",
            Self::Across => "unique_across_lists",
            Self::Arithmetic => "arithmetic",
            Self::Fragment => "fragment_presence",
            Self::Reference => "foreign_key",
            Self::Unique => "unique_within_list",
            Self::Length => "list_length",
            Self::Exclusive => "mutually_exclusive",
            Self::AtLeastOne => "at_least_one",
            Self::ExactlyOne => "exactly_one",
            Self::Continuous => "continuous",
            Self::DateRange => "date_range",
            Self::NoOverlap => "no_overlap",
            Self::NoGap => "no_gap",
            Self::Placeholder => "placeholder",
            Self::CrossTableCompare => "cross_table_compare",
            Self::WeightedSum => "weighted_sum",
            Self::Coverage => "interval_coverage",
        }
    }

    fn scope(&self) -> ValidatorScope {
        match self {
            Self::Reference | Self::Unique | Self::Length => ValidatorScope::Field,
            Self::Count
            | Self::Symmetric
            | Self::Across
            | Self::WeightedSum
            | Self::Continuous
            | Self::NoOverlap
            | Self::NoGap
            | Self::Coverage => ValidatorScope::Table,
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
            (Self::Count, ValidatorLocation::Table { table_name }) => (
                table_name,
                Check::Count(count::Spec::compile(
                    meta,
                    model,
                    linked_table(model, kind, table_name)?,
                )?),
            ),
            (
                Self::Symmetric | Self::CrossTableCompare,
                ValidatorLocation::Table { table_name },
            ) if matches!(self, Self::Symmetric) || meta.params.contains_key("edges") => (
                table_name,
                Check::Edges(edges::Spec::compile(
                    meta,
                    linked_table(model, kind, table_name)?,
                )?),
            ),
            (
                Self::Pair | Self::Same | Self::Contains | Self::Across,
                ValidatorLocation::Table { table_name },
            ) => (
                table_name,
                Check::Collection(collection::Spec::compile(
                    *self,
                    meta,
                    linked_table(model, kind, table_name)?,
                )?),
            ),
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
            (
                Self::DateRange | Self::NoOverlap | Self::NoGap | Self::Coverage,
                ValidatorLocation::Table { table_name },
            ) => {
                let table = linked_table(model, kind, table_name)?;
                (
                    table_name,
                    Check::Interval(interval::Spec::compile(*self, meta, table)?),
                )
            }
            (Self::Arithmetic, ValidatorLocation::Table { table_name }) => {
                let table = linked_table(model, kind, table_name)?;
                (
                    table_name,
                    Check::Arithmetic(arithmetic::Spec::compile(meta, table)?),
                )
            }
            (Self::Fragment, ValidatorLocation::Table { table_name }) => {
                let table = linked_table(model, kind, table_name)?;
                (
                    table_name,
                    Check::Fragment(fragments::Spec::compile(meta, table)?),
                )
            }
            (
                Self::Reference,
                ValidatorLocation::Field {
                    table_name,
                    field_name,
                },
            ) => {
                let table = linked_table(model, kind, table_name)?;
                (
                    table_name,
                    Check::Reference(Box::new(reference::Spec::compile(
                        meta, table, field_name, model,
                    )?)),
                )
            }
            (Self::Placeholder, ValidatorLocation::Table { table_name }) => {
                let table = linked_table(model, kind, table_name)?;
                (
                    table_name,
                    Check::Placeholder(placeholder::Spec::compile(meta, table)?),
                )
            }
            (Self::CrossTableCompare, ValidatorLocation::Table { table_name }) => {
                let table = linked_table(model, kind, table_name)?;
                (
                    table_name,
                    Check::CrossTableCompare(cross_table_compare::Spec::compile(
                        meta, table, model,
                    )?),
                )
            }
            (Self::WeightedSum, ValidatorLocation::Table { table_name }) => {
                let table = linked_table(model, kind, table_name)?;
                (
                    table_name,
                    Check::WeightedSum(weighted_sum::Spec::compile(meta, table)?),
                )
            }
            (Self::Continuous, ValidatorLocation::Table { table_name }) => {
                let table = linked_table(model, kind, table_name)?;
                (
                    table_name,
                    Check::Sequence(continuous::Sequence::compile(meta, table, model)?),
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

pub(super) fn invalid(kind: &str, parameter: &str, expected: &str) -> crate::ConfigForgeError {
    validator_config_error(
        kind,
        format!("validator `{kind}` requires {expected} for `{parameter}`"),
        parameter,
        expected,
        "Check the validator declaration and field types.",
    )
}

enum Check<'a> {
    Count(count::Spec<'a>),
    Edges(edges::Spec),
    Collection(collection::Spec),
    Arithmetic(arithmetic::Spec),
    Fragment(fragments::Spec),
    Reference(Box<reference::Spec<'a>>),
    List(lists::List<'a>),
    Presence(presence::Presence),
    Sequence(continuous::Sequence<'a>),
    Interval(interval::Spec),
    WeightedSum(weighted_sum::Spec),
    CrossTableCompare(cross_table_compare::Spec<'a>),
    Placeholder(placeholder::Spec),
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
        self.validate_cached(ctx, issues, &mut ValidationCache::default());
    }

    fn validate_cached<'data>(
        &self,
        ctx: &ValidationContext<'a, 'data>,
        issues: &mut Vec<ValidationIssue>,
        cache: &mut ValidationCache,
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
            Check::Count(s) => s.validate(&mut run, ctx, &mut cache.comparisons),
            Check::Edges(s) => s.validate(&mut run, &mut cache.edges),
            Check::Collection(spec) => spec.validate(&mut run),
            Check::Arithmetic(spec) => spec.validate(&mut run),
            Check::Fragment(spec) => spec.validate(&mut run),
            Check::Reference(spec) => spec.validate(&mut run, ctx),
            Check::Placeholder(spec) => spec.validate(&mut run),
            Check::CrossTableCompare(spec) => spec.validate(&mut run, ctx, &mut cache.comparisons),
            Check::WeightedSum(spec) => spec.validate(&mut run),
            Check::List(list) => list.validate(&mut run),
            Check::Presence(group) => group.validate(&mut run),
            Check::Sequence(sequence) => sequence.validate(&mut run, ctx, &mut cache.comparisons),
            Check::Interval(spec) => spec.validate(&mut run, &mut cache.intervals),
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
    fn config_error(&mut self, field: &str, expected: &str) {
        let mut issue = self.issue(
            ValidationIssueLocation {
                table: Some(self.view.table.name.clone()),
                field: Some(field.to_owned()),
                ..Default::default()
            },
            "hidden operand".into(),
            expected.into(),
        );
        issue.code = crate::diagnostic::code::CF_VALIDATION_INVALID_CONFIG.into();
        issue.severity = crate::meta::ValidationSeverity::Error;
        self.issues.push(issue);
    }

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
        Self::view_location(self.view, index, field)
    }

    fn view_location(
        view: &ExportTableView<'_, '_>,
        index: usize,
        field: &str,
    ) -> ValidationIssueLocation {
        let row = &view.visible_rows[index];
        let mut location = ValidationIssueLocation {
            table: Some(view.table.name.clone()),
            field: Some(field.into()),
            row_index: Some(row.row_index),
            source_row_number: row.source_row_number,
            ..Default::default()
        };
        view.table.enrich_location(row.row_index, &mut location);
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
                location.table.as_deref().unwrap_or(&self.view.table.name),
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
