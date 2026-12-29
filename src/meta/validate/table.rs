// Copyright (c) 2026 ConfigForge contributors
// SPDX-License-Identifier: Apache-2.0

use std::collections::BTreeSet;

use super::field::{validate_field_names, validate_field_options};
use super::foreign_key::validate_foreign_keys;
use super::fragment::validate_fragments;
use super::index::{validate_indexes, validate_primary_index};
use super::options::{validate_export_condition_tags, validate_validator_meta};
use super::source::validate_source_declaration;
use crate::meta::{
    MetaDiagnostic, MetaDiagnosticCode, MetaModel, TableKind, TableMeta, enrich_diagnostics,
};

pub(super) fn validate_table_meta(
    model: &MetaModel,
    table: &TableMeta,
    diagnostics: &mut Vec<MetaDiagnostic>,
) {
    validate_source_declaration(table, diagnostics);
    validate_object_table_restrictions(table, diagnostics);
    validate_export_condition_tags(
        &format!("table `{}`", table.name),
        &table.export_when,
        diagnostics,
    );

    for validator in &table.validators {
        validate_validator_meta(
            &format!("table `{}` validator", table.name),
            validator,
            diagnostics,
        );
    }

    let field_names = validate_field_names(
        &format!("table `{}`", table.name),
        table.fields.iter().map(|field| field.name.as_str()),
        diagnostics,
    );
    validate_fragments(model, table, &field_names, diagnostics);

    for field in &table.fields {
        let field_start = diagnostics.len();
        for validator in &field.validators {
            validate_validator_meta(
                &format!("table `{}` field `{}` validator", table.name, field.name),
                validator,
                diagnostics,
            );
        }
        validate_export_condition_tags(
            &format!("table `{}` field `{}`", table.name, field.name),
            &field.export_when,
            diagnostics,
        );
        validate_field_options(
            model,
            &format!("table `{}`", table.name),
            field,
            diagnostics,
        );
        for diagnostic in &mut diagnostics[field_start..] {
            diagnostic.location.table = Some(table.name.clone());
            diagnostic.location.field = Some(field.name.clone());
        }
        enrich_diagnostics(
            &model.declaration_sources,
            &format!("tables/{}/fields/{}", table.name, field.name),
            &mut diagnostics[field_start..],
        );
    }

    let primary_indexes = validate_indexes(model, table, &field_names, diagnostics);
    validate_row_export_policy(table, &field_names, diagnostics);
    validate_primary_index(table, &primary_indexes, diagnostics);
    validate_foreign_keys(model, table, &field_names, diagnostics);
}

fn validate_object_table_restrictions(table: &TableMeta, diagnostics: &mut Vec<MetaDiagnostic>) {
    if table.kind != TableKind::Object {
        return;
    }

    let owner = format!("table `{}`", table.name);
    if table.row_export.is_some() {
        diagnostics.push(MetaDiagnostic::new(
            MetaDiagnosticCode::UnsupportedFeature,
            format!(
                "{owner} is an ObjectTable, but ObjectTable Step 1 does not support `row_export`"
            ),
        ));
    }
    if !table.fragments.is_empty() {
        diagnostics.push(MetaDiagnostic::new(
            MetaDiagnosticCode::UnsupportedFeature,
            format!("{owner} is an ObjectTable, but ObjectTable Step 1 does not support fragments"),
        ));
    }
    if !table.indexes.is_empty() {
        diagnostics.push(MetaDiagnostic::new(
            MetaDiagnosticCode::UnsupportedFeature,
            format!("{owner} is an ObjectTable, but ObjectTable Step 1 does not support indexes"),
        ));
    }
    if table.primary_index.is_some() {
        diagnostics.push(MetaDiagnostic::new(
            MetaDiagnosticCode::UnsupportedFeature,
            format!(
                "{owner} is an ObjectTable, but ObjectTable Step 1 does not support `primary_index`"
            ),
        ));
    }
    if table.preserve_source_order {
        diagnostics.push(MetaDiagnostic::new(
            MetaDiagnosticCode::UnsupportedFeature,
            format!("{owner} is an ObjectTable, but ObjectTable Step 1 does not support `preserve_source_order`"),
        ));
    }
    if table.polymorphic {
        diagnostics.push(MetaDiagnostic::new(
            MetaDiagnosticCode::UnsupportedFeature,
            format!(
                "{owner} is an ObjectTable, but ObjectTable Step 1 does not support `polymorphic`"
            ),
        ));
    }

    for field in &table.fields {
        if field.unique {
            diagnostics.push(MetaDiagnostic::new(
                MetaDiagnosticCode::UnsupportedFeature,
                format!(
                    "{owner} field `{}` is in an ObjectTable, but ObjectTable Step 1 does not support unique field indexes",
                    field.name
                ),
            ));
        }
    }
}

fn validate_row_export_policy(
    table: &TableMeta,
    field_names: &BTreeSet<&str>,
    diagnostics: &mut Vec<MetaDiagnostic>,
) {
    let Some(row_export) = &table.row_export else {
        return;
    };

    for field_name in [
        row_export.required_tags_field.as_deref(),
        row_export.excluded_tags_field.as_deref(),
    ]
    .into_iter()
    .flatten()
    {
        if !field_names.contains(field_name) {
            diagnostics.push(MetaDiagnostic::new(
                MetaDiagnosticCode::MissingFieldReference,
                format!(
                    "table `{}` row_export references unknown field `{}`",
                    table.name, field_name
                ),
            ));
        }
    }
}
