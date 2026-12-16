// Copyright (c) 2026 ConfigForge contributors
// SPDX-License-Identifier: Apache-2.0

use std::collections::BTreeSet;

use super::field::{validate_field_names, validate_field_options};
use super::options::{validate_export_condition_tags, validate_validator_meta};
use crate::meta::{
    FragmentMeta, MetaDiagnostic, MetaDiagnosticCode, MetaModel, TableKind, TableMeta,
};

pub(super) fn validate_fragments(
    model: &MetaModel,
    table: &TableMeta,
    field_names: &BTreeSet<&str>,
    diagnostics: &mut Vec<MetaDiagnostic>,
) {
    let owner = format!("table `{}`", table.name);
    let fragment_names = validate_field_names(
        &format!("{owner} fragment"),
        table
            .fragments
            .iter()
            .map(|fragment| fragment.name.as_str()),
        diagnostics,
    );

    if !table.fragments.is_empty() {
        if table.kind != TableKind::Collection {
            diagnostics.push(MetaDiagnostic::new(
                MetaDiagnosticCode::UnsupportedFeature,
                format!("{owner} declares fragments, but fragments are only supported on collection tables"),
            ));
        }
        if !table.polymorphic {
            diagnostics.push(MetaDiagnostic::new(
                MetaDiagnosticCode::UnsupportedFeature,
                format!("{owner} declares fragments, but `polymorphic = true` is required"),
            ));
        }
    }

    for fragment in &table.fragments {
        validate_fragment_meta(model, table, fragment, field_names, diagnostics);
    }

    for source in table.sources.iter().chain(table.override_sources.iter()) {
        if !source.fragments.is_empty() {
            if table.kind != TableKind::Collection || !table.polymorphic {
                diagnostics.push(MetaDiagnostic::new(
                    MetaDiagnosticCode::UnsupportedFeature,
                    format!(
                        "table `{}` source `{}` declares fragments, but fragments require a polymorphic collection table",
                        table.name, source.path
                    ),
                ));
            }
            for fragment_name in &source.fragments {
                if !fragment_names.contains(fragment_name.as_str()) {
                    diagnostics.push(MetaDiagnostic::new(
                        MetaDiagnosticCode::MissingFieldReference,
                        format!(
                            "table `{}` source `{}` references unknown fragment `{}`",
                            table.name, source.path, fragment_name
                        ),
                    ));
                }
            }
        }
    }
}

fn validate_fragment_meta(
    model: &MetaModel,
    table: &TableMeta,
    fragment: &FragmentMeta,
    field_names: &BTreeSet<&str>,
    diagnostics: &mut Vec<MetaDiagnostic>,
) {
    let owner = format!("table `{}` fragment `{}`", table.name, fragment.name);
    if field_names.contains(fragment.name.as_str()) {
        diagnostics.push(MetaDiagnostic::new(
            MetaDiagnosticCode::DuplicateFieldName,
            format!(
                "table `{}` fragment `{}` conflicts with a common field of the same name",
                table.name, fragment.name
            ),
        ));
    }
    validate_export_condition_tags(&owner, &fragment.export_when, diagnostics);
    if fragment.type_name.is_some() && !fragment.fields.is_empty() {
        diagnostics.push(MetaDiagnostic::new(
            MetaDiagnosticCode::UnsupportedFeature,
            format!(
                "{} declares both `type` and inline fields; fragment payload must use exactly one form",
                owner
            ),
        ));
    }
    if let Some(type_name) = fragment.type_name.as_deref()
        && model.struct_meta(type_name).is_none()
    {
        diagnostics.push(MetaDiagnostic::new(
            MetaDiagnosticCode::UnknownFieldType,
            format!("{} references unknown struct type `{}`", owner, type_name),
        ));
    }
    validate_field_names(
        &owner,
        fragment.fields.iter().map(|field| field.name.as_str()),
        diagnostics,
    );
    for field in &fragment.fields {
        if !field.validators.is_empty() {
            diagnostics.push(MetaDiagnostic::new(
                MetaDiagnosticCode::UnsupportedFeature,
                format!(
                    "{} field `{}` declares validators, but fragment field validators are not implemented yet",
                    owner, field.name
                ),
            ));
        }
        for validator in &field.validators {
            validate_validator_meta(
                &format!("{} field `{}` validator", owner, field.name),
                validator,
                diagnostics,
            );
        }
        validate_export_condition_tags(
            &format!("{} field `{}`", owner, field.name),
            &field.export_when,
            diagnostics,
        );
        validate_field_options(model, &owner, field, diagnostics);
    }
}
