// Copyright (c) 2026 ConfigForge contributors
// SPDX-License-Identifier: Apache-2.0

use super::options::validate_export_condition_tags;
use crate::meta::{
    ExportCondition, MetaDiagnostic, MetaDiagnosticCode, SourceRef, TableKind, TableMeta,
};

pub(super) fn validate_source_declaration(
    table: &TableMeta,
    diagnostics: &mut Vec<MetaDiagnostic>,
) {
    if table.source.is_some() && !table.sources.is_empty() {
        diagnostics.push(MetaDiagnostic::new(
            MetaDiagnosticCode::InvalidSourceDeclaration,
            format!(
                "table `{}` declares both legacy `source` and `sources`; use exactly one source form",
                table.name
            ),
        ));
    }

    if table.kind == TableKind::Collection
        && table.sources.len() > 1
        && !table.is_variant_source_mode()
    {
        diagnostics.push(MetaDiagnostic::new(
            MetaDiagnosticCode::UnsupportedFeature,
            format!(
                "table `{}` declares multiple sources, but only polymorphic collection tables with fragments support variant source mode",
                table.name
            ),
        ));
    }

    for source in &table.sources {
        if source.export_when != ExportCondition::default() {
            diagnostics.push(MetaDiagnostic::new(
                MetaDiagnosticCode::UnsupportedFeature,
                format!(
                    "table `{}` base source `{}` declares `export_when`, but source-level target filtering is currently supported only for `override_sources`",
                    table.name, source.path
                ),
            ));
        }
    }

    if !table.override_sources.is_empty()
        && table.kind == TableKind::Collection
        && table.primary_index().is_none()
    {
        diagnostics.push(MetaDiagnostic::new(
            MetaDiagnosticCode::InvalidSourceDeclaration,
            format!(
                "table `{}` declares override_sources, but collection table overrides require a primary index",
                table.name
            ),
        ));
    }

    for source in table
        .source
        .iter()
        .chain(table.sources.iter())
        .chain(table.override_sources.iter())
    {
        if !matches!(source.provider.as_str(), "csv" | "xlsx") {
            diagnostics.push(MetaDiagnostic::new(
                MetaDiagnosticCode::InvalidSourceDeclaration,
                format!(
                    "table `{}` source `{}` uses unsupported provider `{}`; supported providers are `csv` and `xlsx`",
                    table.name, source.path, source.provider
                ),
            ));
        }
        if source
            .sheet
            .as_ref()
            .is_some_and(|sheet| source.provider != "xlsx" || sheet.trim().is_empty())
        {
            diagnostics.push(MetaDiagnostic::new(
                MetaDiagnosticCode::InvalidSourceDeclaration,
                format!("table `{}` source `{}` requires a non-empty sheet name and provider = xlsx when sheet is set", table.name, source.path),
            ));
        }
        validate_source_row_layout(table, source, diagnostics);
    }

    for source in &table.override_sources {
        validate_export_condition_tags(
            &format!("table `{}` override source `{}`", table.name, source.path),
            &source.export_when,
            diagnostics,
        );
    }
}

fn validate_source_row_layout(
    table: &TableMeta,
    source: &SourceRef,
    diagnostics: &mut Vec<MetaDiagnostic>,
) {
    if source.header_row == 0 {
        diagnostics.push(MetaDiagnostic::new(
            MetaDiagnosticCode::InvalidSourceDeclaration,
            format!(
                "table `{}` source `{}` declares `header_row = 0`, but source row positions are 1-based",
                table.name, source.path
            ),
        ));
    }
    if source.data_start_row == 0 {
        diagnostics.push(MetaDiagnostic::new(
            MetaDiagnosticCode::InvalidSourceDeclaration,
            format!(
                "table `{}` source `{}` declares `data_start_row = 0`, but source row positions are 1-based",
                table.name, source.path
            ),
        ));
    }
    if source.header_row > 0
        && source.data_start_row > 0
        && source.data_start_row <= source.header_row
    {
        diagnostics.push(MetaDiagnostic::new(
            MetaDiagnosticCode::InvalidSourceDeclaration,
            format!(
                "table `{}` source `{}` declares `data_start_row = {}` before or at `header_row = {}`; data rows must start after the header row",
                table.name, source.path, source.data_start_row, source.header_row
            ),
        ));
    }
}
