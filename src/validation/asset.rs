// Copyright (c) 2026 ConfigForge contributors
// SPDX-License-Identifier: Apache-2.0

use crate::{
    ConfigForgeError,
    asset::{AssetResolutionCache, AssetResolver, asset_field_paths},
    data::{DataRow, DataTable, ResolvedRow},
    diagnostic::{DiagnosticLocation, code},
    meta::{AssetsConfig, LinkedField, LinkedFieldMeta, LinkedMetaModel, TargetTags},
};

use super::{
    ExportTableView, ValidationIssue, ValidationReport, diagnostic::error_issues_from_result,
};

pub(super) fn validate_assets(
    meta: &LinkedMetaModel<'_>,
    assets: &AssetsConfig,
    scope: Option<&TargetTags>,
    export_view: &mut super::ExportValidationView<'_, '_>,
) -> ValidationReport {
    let empty = TargetTags::empty();
    let target_tags = scope.unwrap_or(&empty);
    let mut report = ValidationReport::new();
    let resolver = match AssetResolver::new(meta, assets) {
        Ok(resolver) => resolver,
        Err(error) => {
            report.extend(asset_issues_from_error(
                error,
                DiagnosticLocation::default(),
                target_tags,
                None,
                Some("valid asset resolver configuration".to_owned()),
            ));
            return report;
        }
    };

    let mut cache = AssetResolutionCache::new(resolver, target_tags);
    for table_view in &mut export_view.tables {
        validate_table_assets(table_view, &mut cache, scope, &mut report);
    }
    report.sort_by_stable_key();
    report
}

fn validate_table_assets(
    table_view: &mut ExportTableView<'_, '_>,
    cache: &mut AssetResolutionCache<'_>,
    scope: Option<&TargetTags>,
    report: &mut ValidationReport,
) {
    let table = table_view.table;
    let meta = table_view.meta;
    // The base schema and the target scope are constant across all rows.
    let base_paths = asset_field_paths(meta, &[], scope);
    if base_paths.is_empty() && meta.fragments.is_empty() {
        return;
    }
    for visible_row_index in 0..table_view.visible_rows.len() {
        let visible_row = table_view.visible_rows[visible_row_index];
        let Some(row) = table.rows.get(visible_row.row_index) else {
            continue;
        };
        let issue_start = report.issues.len();
        let mut resolved_row = table_view
            .resolved_table_mut()
            .and_then(|table| table.rows.get_mut(visible_row_index));
        let row_number = visible_row
            .source_row_number
            .unwrap_or(visible_row.row_index + 1);

        let active_fragments = table
            .row_source(visible_row.row_index)
            .map(|source| source.fragments.as_slice())
            .unwrap_or(&[]);
        let fragment_paths;
        let patterns = if active_fragments.is_empty() {
            &base_paths
        } else {
            fragment_paths = asset_field_paths(meta, active_fragments, scope);
            &fragment_paths
        };
        for (pattern, field) in patterns {
            let paths = crate::data::element_paths(resolved_row.as_deref(), pattern);
            for concrete in paths {
                let field_path = concrete.as_ref();
                if let Some(canonical) = validate_asset_field_path(
                    cache,
                    meta.meta.name.as_str(),
                    row,
                    resolved_row.as_deref(),
                    row_number,
                    field_path,
                    field,
                    report,
                ) && let Some(value) = resolved_row
                    .as_deref_mut()
                    .and_then(|row| crate::data::resolved_string_mut(row, field_path))
                {
                    // Preserve the original source trace and the normalized cells used by keys.
                    *value = canonical;
                }
            }
        }
        enrich_asset_row_issues(report, issue_start, table, visible_row.row_index);
    }
}

fn enrich_asset_row_issues(
    report: &mut ValidationReport,
    start: usize,
    table: &DataTable,
    row_index: usize,
) {
    for issue in &mut report.issues[start..] {
        issue.location.row_index = Some(row_index);
        table.enrich_location(row_index, &mut issue.location);
    }
}

#[allow(clippy::too_many_arguments)]
fn validate_asset_field_path(
    cache: &mut AssetResolutionCache<'_>,
    table_name: &str,
    row: &DataRow,
    resolved_row: Option<&ResolvedRow>,
    row_number: usize,
    field_path: &str,
    field: &LinkedFieldMeta<'_>,
    report: &mut ValidationReport,
) -> Option<String> {
    let element = match &field.linked_field {
        LinkedField::List(ty) => ty.as_ref(),
        ty => ty,
    };
    if !matches!(
        element,
        LinkedField::Primitive(crate::meta::PrimitiveFieldType::Asset)
    ) {
        return None;
    }
    let asset_kind = field.meta.asset_kind.as_deref()?;
    let value = resolved_row
        .and_then(|r| crate::data::resolved_string(r, field_path))
        .or_else(|| raw_cell(row, field_path))
        .unwrap_or_default()
        .to_owned();
    if value.trim().is_empty() {
        return None;
    }
    let target_tags = cache.tags();
    let resolution = cache.resolve(asset_kind, &value);
    let canonical = resolution
        .canonical
        .as_ref()
        .filter(|path| *path != &value)
        .cloned();
    if !resolution.diagnostics.is_empty() {
        let error = ConfigForgeError::from_diagnostics(resolution.diagnostics.clone());
        let mut issues = asset_issues_from_error(
            error,
            DiagnosticLocation {
                table: Some(table_name.to_owned()),
                field: Some(field_path.to_owned()),
                source_row_number: Some(row_number),
                ..DiagnosticLocation::default()
            },
            target_tags,
            Some(value.clone()),
            Some(format!("valid `{asset_kind}` asset reference")),
        );
        for issue in &mut issues {
            issue.context.insert("asset_input".into(), value.clone());
            issue
                .context
                .insert("asset_kind".into(), asset_kind.to_owned());
        }
        report.extend(issues);
    }
    canonical
}

fn raw_cell<'a>(row: &'a DataRow, field_path: &str) -> Option<&'a str> {
    row.get(field_path).map(String::as_str)
}

fn asset_issues_from_error(
    error: ConfigForgeError,
    location: DiagnosticLocation,
    target_tags: &TargetTags,
    current_value: Option<String>,
    expected: Option<String>,
) -> Vec<ValidationIssue> {
    let mut issues = error_issues_from_result(
        code::CF_DATA_INVALID_ASSET_REF,
        "asset",
        Err(error),
        location,
    );
    if issues.is_empty() {
        issues.push(ValidationIssue::error(
            code::CF_DATA_INVALID_ASSET_REF,
            "asset",
            "asset reference validation failed",
            DiagnosticLocation::default(),
        ));
    }
    let target = target_tags.iter().collect::<Vec<_>>().join(",");
    issues
        .into_iter()
        .map(|mut issue| {
            if !target.is_empty() {
                issue = issue.with_target(target.clone());
            }
            if issue.current_value.is_none()
                && let Some(current_value) = &current_value
            {
                issue = issue.with_current_value(current_value.clone());
            }
            if issue.expected.is_none()
                && let Some(expected) = &expected
            {
                issue = issue.with_expected(expected.clone());
            }
            if issue.domain.is_none() {
                issue = issue.with_domain("data");
            }
            if issue.hint.is_none() {
                issue = issue.with_hint(
                    "Check the asset kind configuration, search paths, and referenced asset value.",
                );
            }
            issue
        })
        .collect()
}
