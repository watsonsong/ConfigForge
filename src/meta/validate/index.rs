// Copyright (c) 2026 ConfigForge contributors
// SPDX-License-Identifier: Apache-2.0

use std::collections::BTreeSet;

use super::options::validate_export_condition_tags;
use crate::meta::{MetaDiagnostic, MetaDiagnosticCode, TableMeta};

pub(super) fn validate_indexes<'a>(
    table: &'a TableMeta,
    field_names: &BTreeSet<&str>,
    diagnostics: &mut Vec<MetaDiagnostic>,
) -> Vec<&'a str> {
    let mut index_names = BTreeSet::new();
    let mut primary_indexes = Vec::new();
    for index in &table.indexes {
        validate_export_condition_tags(
            &format!("table `{}` index `{}`", table.name, index.name),
            &index.export_when,
            diagnostics,
        );
        let mut columns = BTreeSet::new();
        for order in &index.order_by {
            let field = order.field();
            if index.unique
                || index.ordered
                || !columns.insert(field)
                || index.fields.iter().any(|key| key == field)
                || !table.field(field).is_some_and(|f| f.required)
            {
                diagnostics.push(MetaDiagnostic::new(MetaDiagnosticCode::UnsupportedFeature,
                    format!("table `{}` index `{}`: order_by requires a non-unique unordered group and distinct required non-key fields, got `{field}`",table.name,index.name)));
            }
        }
        let error = match (index.kind.as_deref(), index.weight.as_deref()) {
            (None, None) => None,
            (None, Some(_)) => Some("weight requires kind = `weighted`"),
            (Some("weighted"), _) if index.unique || index.primary => {
                Some("weighted indexes must be non-unique secondary indexes")
            }
            (Some("weighted"), None) => Some("weighted index requires a weight field"),
            (Some("weighted"), Some(name)) => match table.field(name) {
                Some(field)
                    if field.required
                        && matches!(
                            field.field_type.as_str(),
                            "int" | "int32" | "int64" | "i64" | "uint" | "uint32" | "uint64"
                        ) =>
                {
                    None
                }
                _ => Some("weight must reference a required integer field"),
            },
            _ => Some("unsupported index kind"),
        };
        if let Some(reason) = error {
            diagnostics.push(MetaDiagnostic::new(
                MetaDiagnosticCode::UnsupportedFeature,
                format!("table `{}` index `{}`: {reason}", table.name, index.name),
            ));
        }
        if !index_names.insert(index.name.as_str()) {
            diagnostics.push(MetaDiagnostic::new(
                MetaDiagnosticCode::DuplicateIndexName,
                format!(
                    "table `{}` index `{}` is defined more than once",
                    table.name, index.name
                ),
            ));
        }

        if index.fields.is_empty() {
            diagnostics.push(MetaDiagnostic::new(
                MetaDiagnosticCode::EmptyIndexFields,
                format!(
                    "table `{}` index `{}` must reference at least one field",
                    table.name, index.name
                ),
            ));
        }

        for field_name in &index.fields {
            if !field_names.contains(field_name.as_str()) {
                diagnostics.push(MetaDiagnostic::new(
                    MetaDiagnosticCode::MissingFieldReference,
                    format!(
                        "table `{}` index `{}` references unknown field `{}`",
                        table.name, index.name, field_name
                    ),
                ));
            }
        }

        if index.primary {
            primary_indexes.push(index.name.as_str());
            if !index.unique {
                diagnostics.push(MetaDiagnostic::new(
                    MetaDiagnosticCode::InvalidPrimaryIndex,
                    format!(
                        "table `{}` index `{}` is primary but is not unique",
                        table.name, index.name
                    ),
                ));
            }
        }
    }

    primary_indexes
}

pub(super) fn validate_primary_index(
    table: &TableMeta,
    primary_indexes: &[&str],
    diagnostics: &mut Vec<MetaDiagnostic>,
) {
    if primary_indexes.len() > 1 {
        diagnostics.push(MetaDiagnostic::new(
            MetaDiagnosticCode::PrimaryIndexMismatch,
            format!(
                "table `{}` declares multiple primary indexes: {}",
                table.name,
                primary_indexes.join(", ")
            ),
        ));
    }

    let primary_index_name = match table.primary_index.as_deref() {
        Some(primary_index_name) => primary_index_name,
        None => return,
    };

    let primary_index = if let Some(primary_index) = table.index(primary_index_name) {
        primary_index
    } else {
        diagnostics.push(MetaDiagnostic::new(
            MetaDiagnosticCode::InvalidPrimaryIndex,
            format!(
                "table `{}` primary_index `{}` does not exist",
                table.name, primary_index_name
            ),
        ));
        return;
    };

    if !primary_index.unique {
        diagnostics.push(MetaDiagnostic::new(
            MetaDiagnosticCode::InvalidPrimaryIndex,
            format!(
                "table `{}` primary_index `{}` is not unique",
                table.name, primary_index_name
            ),
        ));
    }

    if let Some(marked_primary) = primary_indexes.first()
        && *marked_primary != primary_index_name
    {
        diagnostics.push(MetaDiagnostic::new(
            MetaDiagnosticCode::PrimaryIndexMismatch,
            format!(
                "table `{}` primary_index `{}` conflicts with primary index `{}`",
                table.name, primary_index_name, marked_primary
            ),
        ));
    }
}
