// Copyright (c) 2026 ConfigForge contributors
// SPDX-License-Identifier: Apache-2.0

use crate::{
    Result,
    data::DataSet,
    diagnostic::DiagnosticLocation,
    meta::{AssetsConfig, LinkedMetaModel, LinkedTableMeta, TargetTags},
};

use rayon::prelude::*;

use super::{
    ExportValidationView, ValidationContext,
    defaults::normalize_data_set,
    diagnostic::{ValidationOutcome, ValidationReport, error_issue_from_message},
    registry::{CompiledValidationPlan, ValidatorRegistry},
    table::validate_normalized_table_view_with_report,
};

pub fn validate_data_set(meta: &LinkedMetaModel<'_>, data_set: &DataSet) -> Result<()> {
    let data_set = normalize_data_set(meta, data_set)?;
    validate_normalized_data_set(meta, &data_set)
}

pub fn validate_data_set_with_report(
    meta: &LinkedMetaModel<'_>,
    data_set: &DataSet,
) -> Result<ValidationReport> {
    let data_set = normalize_data_set(meta, data_set)?;
    validate_normalized_data_set_with_report(meta, &data_set)
}

pub fn validate_data_set_for_target(
    meta: &LinkedMetaModel<'_>,
    target_tags: &TargetTags,
    data_set: &DataSet,
) -> Result<()> {
    let data_set = normalize_data_set(meta, data_set)?;
    validate_normalized_data_set_for_target(meta, target_tags, &data_set)
}

pub fn validate_data_set_for_target_with_report(
    meta: &LinkedMetaModel<'_>,
    target_tags: &TargetTags,
    data_set: &DataSet,
) -> Result<ValidationReport> {
    let data_set = normalize_data_set(meta, data_set)?;
    validate_normalized_data_set_for_target_with_report(meta, target_tags, &data_set)
}

pub fn validate_normalized_data_set(meta: &LinkedMetaModel<'_>, data_set: &DataSet) -> Result<()> {
    validate_normalized_data_set_with_report(meta, data_set).map(|_| ())
}

pub fn validate_normalized_data_set_with_report(
    meta: &LinkedMetaModel<'_>,
    data_set: &DataSet,
) -> Result<ValidationReport> {
    validate_full_data_set(meta, data_set, None, None, |view| {
        validate_normalized_table_view_with_report(view, None)
    })
}

pub fn validate_normalized_data_set_with_assets_and_report(
    meta: &LinkedMetaModel<'_>,
    assets: &AssetsConfig,
    data_set: &DataSet,
) -> Result<ValidationReport> {
    validate_full_data_set(meta, data_set, Some(assets), None, |view| {
        validate_normalized_table_view_with_report(view, None)
    })
}

pub fn validate_normalized_data_set_with_report_and_pool(
    meta: &LinkedMetaModel<'_>,
    data_set: &DataSet,
    pool: &rayon::ThreadPool,
) -> Result<ValidationReport> {
    validate_normalized_data_set_with_table_validator_and_pool(meta, data_set, pool, |view| {
        validate_normalized_table_view_with_report(view, None)
    })
}

pub(crate) fn validate_normalized_data_set_with_table_validator_and_pool(
    meta: &LinkedMetaModel<'_>,
    data_set: &DataSet,
    pool: &rayon::ThreadPool,
    table_validator: impl Fn(&super::ExportTableView<'_, '_>) -> ValidationReport + Sync,
) -> Result<ValidationReport> {
    validate_full_data_set(meta, data_set, None, Some(pool), table_validator)
}

fn collect_table_reports<T: Sync>(
    tables: &[T],
    pool: Option<&rayon::ThreadPool>,
    validate: impl Fn(&T) -> ValidationReport + Sync,
) -> ValidationReport {
    let mut report = ValidationReport::new();
    if let Some(pool) = pool {
        let reports = pool.install(|| tables.par_iter().map(&validate).collect::<Vec<_>>());
        for mut table_report in reports {
            report.append(&mut table_report);
        }
    } else {
        for table in tables {
            report.append(&mut validate(table));
        }
    }
    report
}

fn validate_full_data_set(
    meta: &LinkedMetaModel<'_>,
    data_set: &DataSet,
    assets: Option<&AssetsConfig>,
    pool: Option<&rayon::ThreadPool>,
    table_validator: impl Fn(&super::ExportTableView<'_, '_>) -> ValidationReport + Sync,
) -> Result<ValidationReport> {
    let view = ExportValidationView::full_with_pool(meta, data_set, pool);
    let mut report = collect_table_reports(&view.tables, pool, table_validator);
    for table in &meta.tables {
        if data_set.table(&table.meta.name).is_none() {
            report.push(missing_table_issue(table));
        }
    }
    report.extend(super::diagnostic::error_issues_from_result(
        crate::diagnostic::code::CF_VALIDATION_FOREIGN_KEY,
        "foreign_key",
        super::foreign_key::validate_foreign_keys_full(meta, &view),
        DiagnosticLocation::default(),
    ));
    let registry = ValidatorRegistry::with_builtin_validators();
    let plan = CompiledValidationPlan::compile(meta, &registry)?;
    let mut context = ValidationContext::new(meta, None, data_set, view);
    report.append(&mut plan.run(&context));
    if let Some(assets) = assets {
        report.append(&mut super::asset::validate_assets(
            meta,
            assets,
            None,
            &mut context.export_view,
        ));
    }
    enrich_source_locations(&mut report, data_set);
    enrich_record_keys(&mut report, meta, data_set);
    report.sort_by_stable_key();
    report_into_result(report)
}

fn missing_table_issue(table_meta: &LinkedTableMeta<'_>) -> super::diagnostic::ValidationIssue {
    error_issue_from_message(
        "table.missing",
        "required",
        format!("data set is missing table `{}`", table_meta.meta.name),
        DiagnosticLocation {
            table: Some(table_meta.meta.name.clone()),
            ..DiagnosticLocation::default()
        },
    )
}

pub fn validate_normalized_data_set_for_target(
    meta: &LinkedMetaModel<'_>,
    target_tags: &TargetTags,
    data_set: &DataSet,
) -> Result<()> {
    validate_normalized_data_set_for_target_with_report(meta, target_tags, data_set).map(|_| ())
}

pub fn validate_normalized_data_set_for_target_with_report(
    meta: &LinkedMetaModel<'_>,
    target_tags: &TargetTags,
    data_set: &DataSet,
) -> Result<ValidationReport> {
    validate_target_data_set(meta, target_tags, data_set, None, None, |view| {
        validate_normalized_table_view_with_report(view, Some(target_tags))
    })
    .map(TargetValidation::into_outcome)
    .and_then(ValidationOutcome::into_result)
}

pub fn validate_normalized_data_set_for_target_with_assets_and_report(
    meta: &LinkedMetaModel<'_>,
    assets: &AssetsConfig,
    target_tags: &TargetTags,
    data_set: &DataSet,
) -> Result<ValidationReport> {
    validate_target_data_set(meta, target_tags, data_set, Some(assets), None, |view| {
        validate_normalized_table_view_with_report(view, Some(target_tags))
    })
    .map(TargetValidation::into_outcome)
    .and_then(ValidationOutcome::into_result)
}

pub fn validate_normalized_data_set_for_target_with_report_and_pool(
    meta: &LinkedMetaModel<'_>,
    target_tags: &TargetTags,
    data_set: &DataSet,
    pool: &rayon::ThreadPool,
) -> Result<ValidationReport> {
    validate_normalized_data_set_for_target_with_table_view_validator_and_pool(
        meta,
        target_tags,
        data_set,
        pool,
        |table_view| validate_normalized_table_view_with_report(table_view, Some(target_tags)),
    )
}

pub fn validate_normalized_data_set_for_target_with_assets_report_and_pool(
    meta: &LinkedMetaModel<'_>,
    assets: &AssetsConfig,
    target_tags: &TargetTags,
    data_set: &DataSet,
    pool: &rayon::ThreadPool,
) -> Result<ValidationReport> {
    validate_target_for_export(meta, assets, target_tags, data_set, pool)?
        .into_outcome()
        .into_result()
}

#[cfg(test)]
pub fn validate_normalized_data_set_for_target_with_assets_outcome_and_pool(
    meta: &LinkedMetaModel<'_>,
    assets: &AssetsConfig,
    target_tags: &TargetTags,
    data_set: &DataSet,
    pool: &rayon::ThreadPool,
) -> Result<ValidationOutcome> {
    validate_target_for_export(meta, assets, target_tags, data_set, pool)
        .map(TargetValidation::into_outcome)
}

pub(crate) struct ValidatedExportView<'meta, 'data> {
    view: ExportValidationView<'meta, 'data>,
    report: ValidationReport,
}

impl<'meta, 'data> ValidatedExportView<'meta, 'data> {
    pub(crate) fn view(&self) -> &ExportValidationView<'meta, 'data> {
        &self.view
    }
    pub(crate) fn report(&self) -> &ValidationReport {
        &self.report
    }
}

pub(crate) enum TargetValidation<'meta, 'data> {
    Valid(ValidatedExportView<'meta, 'data>),
    Rejected(ValidationReport),
}

impl TargetValidation<'_, '_> {
    fn into_outcome(self) -> ValidationOutcome {
        match self {
            Self::Valid(valid) => valid.report,
            Self::Rejected(report) => report,
        }
        .into_outcome()
    }
}

pub(crate) fn validate_target_for_export<'meta, 'data>(
    meta: &'meta LinkedMetaModel<'meta>,
    assets: &AssetsConfig,
    target_tags: &TargetTags,
    data_set: &'data DataSet,
    pool: &rayon::ThreadPool,
) -> Result<TargetValidation<'meta, 'data>> {
    validate_target_data_set(
        meta,
        target_tags,
        data_set,
        Some(assets),
        Some(pool),
        |view| validate_normalized_table_view_with_report(view, Some(target_tags)),
    )
}

pub(crate) fn validate_normalized_data_set_for_target_with_table_view_validator_and_pool(
    meta: &LinkedMetaModel<'_>,
    target_tags: &TargetTags,
    data_set: &DataSet,
    pool: &rayon::ThreadPool,
    table_view_validator: impl Fn(&super::ExportTableView<'_, '_>) -> ValidationReport + Sync,
) -> Result<ValidationReport> {
    validate_target_data_set(
        meta,
        target_tags,
        data_set,
        None,
        Some(pool),
        table_view_validator,
    )
    .map(TargetValidation::into_outcome)
    .and_then(ValidationOutcome::into_result)
}

fn validate_target_data_set<'meta, 'data>(
    meta: &'meta LinkedMetaModel<'meta>,
    target_tags: &TargetTags,
    data_set: &'data DataSet,
    assets: Option<&AssetsConfig>,
    pool: Option<&rayon::ThreadPool>,
    table_view_validator: impl Fn(&super::ExportTableView<'_, '_>) -> ValidationReport + Sync,
) -> Result<TargetValidation<'meta, 'data>> {
    let export_view = match pool {
        Some(pool) => {
            ExportValidationView::for_target_with_pool(meta, data_set, target_tags, pool)?
        }
        None => ExportValidationView::for_target(meta, data_set, target_tags)?,
    };
    let report = collect_table_reports(&export_view.tables, pool, table_view_validator);
    finish_target_validation(
        meta,
        target_tags,
        data_set,
        assets,
        export_view,
        report,
        pool,
    )
}

pub(crate) fn validate_batched_export<'meta, 'data>(
    meta: &'meta LinkedMetaModel<'meta>,
    assets: &AssetsConfig,
    target_tags: &TargetTags,
    data_set: &'data DataSet,
    pool: &rayon::ThreadPool,
) -> Result<TargetValidation<'meta, 'data>> {
    // Scalar FKs use original text. Sum can read verified scalar inputs.
    // Other rules may read resolved values from any table.
    if meta.tables.iter().any(|table| {
        table.meta.validators.iter().any(|rule| rule.kind != "sum")
            || table.field_validators().next().is_some()
    }) {
        return validate_target_for_export(meta, assets, target_tags, data_set, pool);
    }
    let export_view = ExportValidationView::prepare_target(
        meta,
        data_set,
        target_tags,
        pool,
        Some(&crate::data::BatchCheck {
            resolved: super::table::scalar_batch_is_valid,
            plain: super::table::plain_row_is_valid,
        }),
    )?;
    let report = collect_table_reports(&export_view.tables, Some(pool), |view| {
        validate_normalized_table_view_with_report(view, Some(target_tags))
    });
    finish_target_validation(
        meta,
        target_tags,
        data_set,
        Some(assets),
        export_view,
        report,
        Some(pool),
    )
}

fn finish_target_validation<'meta, 'data>(
    meta: &'meta LinkedMetaModel<'meta>,
    target_tags: &TargetTags,
    data_set: &'data DataSet,
    assets: Option<&AssetsConfig>,
    export_view: ExportValidationView<'meta, 'data>,
    mut report: ValidationReport,
    pool: Option<&rayon::ThreadPool>,
) -> Result<TargetValidation<'meta, 'data>> {
    report.extend(
        super::diagnostic::error_issues_from_result(
            crate::diagnostic::code::CF_VALIDATION_FOREIGN_KEY,
            "foreign_key",
            super::foreign_key::validate_foreign_keys_for_target(
                meta,
                &export_view,
                target_tags,
                pool,
            ),
            DiagnosticLocation::default(),
        )
        .into_iter()
        .map(|issue| issue.with_target(target_tags.iter().collect::<Vec<_>>().join(","))),
    );

    let registry = ValidatorRegistry::with_builtin_validators();
    let plan = CompiledValidationPlan::compile(meta, &registry)?;
    let mut context =
        ValidationContext::new(meta, Some(target_tags.clone()), data_set, export_view);
    report.append(&mut plan.run_with_pool(&context, pool));
    if let Some(assets) = assets {
        report.append(&mut super::asset::validate_assets(
            meta,
            assets,
            Some(target_tags),
            &mut context.export_view,
        ));
    }

    enrich_source_locations(&mut report, data_set);
    enrich_record_keys(&mut report, meta, data_set);
    report.sort_by_stable_key();
    if report.has_error() {
        return Ok(TargetValidation::Rejected(report));
    }
    Ok(TargetValidation::Valid(ValidatedExportView {
        view: context.export_view,
        report,
    }))
}

fn report_into_result(report: ValidationReport) -> Result<ValidationReport> {
    report.into_outcome().into_result()
}

#[cfg(test)]
pub(crate) fn validate_table(
    meta: &LinkedTableMeta<'_>,
    table: &crate::data::DataTable,
) -> Result<()> {
    let table = super::defaults::normalize_table(meta, table)?;
    super::table::validate_normalized_table(meta, &table)
}

fn enrich_source_locations(report: &mut ValidationReport, data_set: &DataSet) {
    for issue in &mut report.issues {
        let location = &mut issue.location;
        let Some(table) = location
            .table
            .as_deref()
            .and_then(|name| data_set.table(name))
        else {
            continue;
        };
        let row_index = location.row_index.or_else(|| {
            location.source_row_number.and_then(|number| {
                let mut matches = table
                    .row_sources
                    .iter()
                    .enumerate()
                    .filter(|(_, source)| {
                        source.source_row_number == number
                            && location
                                .source_path
                                .as_ref()
                                .is_none_or(|path| path == &source.source_path)
                            && location
                                .source_sheet
                                .as_ref()
                                .is_none_or(|sheet| Some(sheet) == source.source_sheet.as_ref())
                    })
                    .map(|(index, _)| index);
                let first = matches.next();
                first.filter(|_| matches.next().is_none())
            })
        });
        let Some(row_index) = row_index else {
            continue;
        };
        table.enrich_location(row_index, location);
    }
}

fn enrich_record_keys(report: &mut ValidationReport, meta: &LinkedMetaModel<'_>, data: &DataSet) {
    for issue in &mut report.issues {
        if issue.code == crate::diagnostic::code::CF_DATA_INVALID_FOREIGN_KEY
            && let Some(table) = &issue.location.table
        {
            let key = if let Some(field) = &issue.location.field {
                format!("tables/{table}/fields/{field}")
            } else {
                format!("tables/{table}")
            };
            if let Some(source) = meta
                .model
                .declaration_sources
                .get(&key)
                .and_then(|sources| sources.first())
            {
                let mut source = source.clone();
                source.table = issue.location.table.clone();
                source.field = issue.location.field.clone();
                issue.related_locations.push(source);
            }
        }
        for related in &mut issue.related_locations {
            if related.source_path.is_none()
                && related.row_index.is_none()
                && let Some(name) = related.table.as_deref()
                && let Some(source) = meta
                    .model
                    .declaration_sources
                    .get(&format!("tables/{name}"))
                    .and_then(|sources| sources.first())
            {
                related.source_path = source.source_path.clone();
                related.source_row_number = source.source_row_number;
                related.source_column_number = source.source_column_number;
            }
        }
        let Some(name) = issue.location.table.as_deref() else {
            continue;
        };
        let (Some(table), Some(schema)) = (data.table(name), meta.table(name)) else {
            continue;
        };
        if let Some(index) = issue.location.row_index {
            issue.record_key = super::key_policy::raw_record_key(schema, table.rows.get(index));
        }
    }
}
