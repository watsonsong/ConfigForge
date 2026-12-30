// Copyright (c) 2026 ConfigForge contributors
// SPDX-License-Identifier: Apache-2.0

use std::collections::BTreeMap;

use crate::{
    ConfigForgeError, Diagnostic, DiagnosticLocation, DiagnosticSeverity, Result,
    diagnostic::code::CF_VALIDATION_INVALID_CONFIG,
    meta::{LinkedMetaModel, ValidatorMeta},
};

use super::{
    ValidationContext, ValidationIssue, ValidationReport, builtins::color::ColorValidatorFactory,
    builtins::compare::CompareValidatorFactory, builtins::monotonic::MonotonicValidatorFactory,
    builtins::range::RangeValidatorFactory, builtins::regex::RegexValidatorFactory,
    builtins::required_when::RequiredWhenValidatorFactory,
    builtins::string_length::StringLengthValidatorFactory, builtins::sum::SumValidatorFactory,
    builtins::vector::VectorValidatorFactory,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ValidatorScope {
    Field,
    Record,
    Table,
    DataSet,
}

#[derive(Debug, Clone, Copy)]
pub enum ValidatorLocation<'meta> {
    Field {
        table_name: &'meta str,
        field_name: &'meta str,
    },
    Table {
        table_name: &'meta str,
    },
    DataSet,
}

pub trait ValidatorFactory: Send + Sync {
    fn kind(&self) -> &'static str;
    fn scope(&self) -> ValidatorScope;

    fn compile<'meta>(
        &self,
        meta: &'meta ValidatorMeta,
        location: ValidatorLocation<'meta>,
        linked_meta: &'meta LinkedMetaModel<'meta>,
    ) -> Result<Box<dyn CompiledValidator<'meta> + 'meta>>;
}

/// Scratch data scoped to a single plan run, never reused across targets.
#[derive(Default)]
pub struct ValidationCache {
    pub(super) edges: super::builtins::constraints::edges::Cache,
    pub(super) positions: super::builtins::position::Cache,
    pub(super) comparisons: super::builtins::constraints::expected_groups::Cache,
    pub(super) intervals: super::builtins::constraints::interval::Cache,
    pub(super) graphs: super::relation_graph::GraphCache,
}

pub trait CompiledValidator<'meta>: Send + Sync {
    fn kind(&self) -> &'static str;
    fn validate<'data>(
        &self,
        ctx: &ValidationContext<'meta, 'data>,
        issues: &mut Vec<ValidationIssue>,
    );

    fn validate_cached<'data>(
        &self,
        ctx: &ValidationContext<'meta, 'data>,
        issues: &mut Vec<ValidationIssue>,
        _cache: &mut ValidationCache,
    ) {
        self.validate(ctx, issues);
    }
}

pub struct ValidatorRegistry {
    factories: BTreeMap<String, Box<dyn ValidatorFactory>>,
}

impl ValidatorRegistry {
    pub fn new() -> Self {
        Self {
            factories: BTreeMap::new(),
        }
    }

    pub fn with_builtin_validators() -> Self {
        let mut registry = Self::new();
        registry.register(RangeValidatorFactory);
        super::builtins::constraints::register(&mut registry);
        registry.register(ColorValidatorFactory);
        registry.register(VectorValidatorFactory);
        registry.register(RegexValidatorFactory);
        registry.register(StringLengthValidatorFactory);
        registry.register(RequiredWhenValidatorFactory);
        registry.register(CompareValidatorFactory);
        super::builtins::graph::register(&mut registry);
        registry.register(SumValidatorFactory);
        registry.register(MonotonicValidatorFactory);
        registry
    }

    pub fn register(&mut self, factory: impl ValidatorFactory + 'static) {
        self.factories
            .insert(factory.kind().to_owned(), Box::new(factory));
    }

    pub(super) fn builtin_kinds(&self) -> impl Iterator<Item = (&str, ValidatorScope)> {
        self.factories
            .values()
            .map(|factory| (factory.kind(), factory.scope()))
    }

    pub fn require(&self, kind: &str) -> Result<&dyn ValidatorFactory> {
        self.factories
            .get(kind)
            .map(|factory| factory.as_ref())
            .ok_or_else(|| {
                validator_config_error(
                    kind,
                    format!("unknown validator kind `{kind}`"),
                    kind,
                    "registered validator kind",
                    "Use one of the built-in validator kinds or register a custom validator factory.",
                )
            })
    }
}

impl Default for ValidatorRegistry {
    fn default() -> Self {
        Self::new()
    }
}

pub struct CompiledValidationPlan<'meta> {
    validators: Vec<Planned<'meta>>,
}
struct Planned<'meta> {
    inner: Box<dyn CompiledValidator<'meta> + 'meta>,
    templates: Option<super::templates::Templates>,
}

impl<'meta> Planned<'meta> {
    fn run(
        &self,
        ctx: &ValidationContext<'meta, '_>,
        issues: &mut Vec<ValidationIssue>,
        cache: &mut ValidationCache,
    ) {
        let start = issues.len();
        self.inner.validate_cached(ctx, issues, cache);
        if let Some(templates) = &self.templates {
            for issue in &mut issues[start..] {
                templates.apply(issue, ctx);
            }
        }
    }
}

impl<'meta> CompiledValidationPlan<'meta> {
    pub fn compile(
        linked_meta: &'meta LinkedMetaModel<'meta>,
        registry: &ValidatorRegistry,
    ) -> Result<Self> {
        let mut validators = Vec::new();
        for table in &linked_meta.tables {
            for validator in &table.meta.validators {
                let factory = registry.require(&validator.kind)?;
                let location = ValidatorLocation::Table {
                    table_name: table.meta.name.as_str(),
                };
                validate_scope(factory, location, validator)?;
                validators.push(Planned {
                    inner: factory.compile(validator, location, linked_meta)?,
                    templates: super::templates::Templates::compile(validator)?,
                });
            }
            for (path, validator) in table.field_validators() {
                let factory = registry.require(&validator.kind)?;
                let location = ValidatorLocation::Field {
                    table_name: &table.meta.name,
                    field_name: path,
                };
                validate_scope(factory, location, validator)?;
                validators.push(Planned {
                    inner: factory.compile(validator, location, linked_meta)?,
                    templates: super::templates::Templates::compile(validator)?,
                });
            }
        }

        Ok(Self { validators })
    }

    pub fn run<'data>(&self, ctx: &ValidationContext<'meta, 'data>) -> ValidationReport {
        self.run_with_pool(ctx, None)
    }

    pub(super) fn run_with_pool(
        &self,
        ctx: &ValidationContext<'meta, '_>,
        pool: Option<&rayon::ThreadPool>,
    ) -> ValidationReport {
        use rayon::prelude::*;

        let mut report = ValidationReport::new();
        // Built-in sums are independent and do not share indexes. Each one
        // still adds values in original row order. Collect in declaration order.
        if let Some(pool) = pool
            && pool.current_num_threads() > 1
            && self.validators.len() > 1
            && self.validators.iter().all(|v| v.inner.kind() == "sum")
            && ctx
                .export_view
                .tables
                .iter()
                .any(|t| t.has_verified_scalars())
        {
            let groups = pool.install(|| {
                self.validators
                    .par_iter()
                    .map(|validator| {
                        let mut issues = Vec::new();
                        validator.run(ctx, &mut issues, &mut ValidationCache::default());
                        issues
                    })
                    .collect::<Vec<_>>()
            });
            report.extend(groups.into_iter().flatten());
        } else {
            let mut cache = ValidationCache::default();
            for validator in &self.validators {
                validator.run(ctx, &mut report.issues, &mut cache);
            }
        }
        merge_structural_issues(&mut report.issues);
        super::templates::merge_lengths(&mut report.issues);
        report
    }
}

// Shared indexes can serve rules with different severity and different templates.
// Keep the first strongest diagnostic for the same structural failure.
fn merge_structural_issues(issues: &mut Vec<ValidationIssue>) {
    use crate::meta::ValidationSeverity;
    let mut seen = std::collections::HashMap::new();
    let mut dropped = std::collections::HashSet::new();
    for (i, issue) in issues.iter_mut().enumerate() {
        let Some(identity) = issue.context.remove("structure") else {
            continue;
        };
        let loc = &issue.location;
        let entry = seen.entry((
            identity,
            loc.table.clone(),
            loc.row_index,
            loc.field.clone(),
        ));
        let (idx, level) = entry.or_insert((i, issue.severity));
        if *idx == i {
            continue;
        }
        if *level == ValidationSeverity::Warning && issue.severity == ValidationSeverity::Error {
            dropped.insert(*idx);
            *idx = i;
            *level = issue.severity;
        } else {
            dropped.insert(i);
        }
    }
    if !dropped.is_empty() {
        let mut n = 0;
        issues.retain(|_| {
            n += 1;
            !dropped.contains(&(n - 1))
        });
    }
}
fn validate_scope(
    factory: &dyn ValidatorFactory,
    location: ValidatorLocation<'_>,
    validator: &ValidatorMeta,
) -> Result<()> {
    let scope = factory.scope();
    let valid = matches!(
        (scope, location),
        (ValidatorScope::Field, ValidatorLocation::Field { .. })
            | (
                ValidatorScope::Table | ValidatorScope::Record,
                ValidatorLocation::Table { .. }
            )
            | (ValidatorScope::DataSet, ValidatorLocation::DataSet)
    );
    if valid {
        return Ok(());
    }

    let location_name = match location {
        ValidatorLocation::Field {
            table_name,
            field_name,
        } => format!("table `{table_name}` field `{field_name}`"),
        ValidatorLocation::Table { table_name } => format!("table `{table_name}`"),
        ValidatorLocation::DataSet => "data set".to_owned(),
    };
    Err(validator_config_error(
        &validator.kind,
        format!(
            "validator `{}` with scope `{:?}` cannot be declared at {location_name}",
            validator.kind, scope
        ),
        declaration_scope(location),
        expected_scope(scope),
        "Move the validator declaration to a location that matches the validator scope.",
    ))
}

fn declaration_scope(location: ValidatorLocation<'_>) -> &'static str {
    match location {
        ValidatorLocation::Field { .. } => "field scope",
        ValidatorLocation::Table { .. } => "table scope",
        ValidatorLocation::DataSet => "data set scope",
    }
}

fn expected_scope(scope: ValidatorScope) -> &'static str {
    match scope {
        ValidatorScope::Field => "field scope",
        ValidatorScope::Record | ValidatorScope::Table => "table scope",
        ValidatorScope::DataSet => "data set scope",
    }
}

pub(super) fn validator_config_error(
    kind: &str,
    message: String,
    current_value: impl Into<String>,
    expected: impl Into<String>,
    hint: impl Into<String>,
) -> ConfigForgeError {
    ConfigForgeError::from_diagnostic(
        Diagnostic::new(
            CF_VALIDATION_INVALID_CONFIG,
            DiagnosticSeverity::Error,
            message,
            DiagnosticLocation::default(),
        )
        .with_source(format!("validator.{kind}"))
        .with_domain("validation")
        .with_current_value(current_value)
        .with_expected(expected)
        .with_hint(hint),
    )
}
