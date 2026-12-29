// Copyright (c) 2026 ConfigForge contributors
// SPDX-License-Identifier: Apache-2.0

use std::collections::BTreeSet;

use super::options::validate_export_condition_tags;
use crate::meta::{MetaDiagnostic, MetaDiagnosticCode, TableMeta};

pub(super) fn validate_indexes<'a>(
    model: &crate::meta::MetaModel,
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
        if let Some(reason) = advanced_error(model, table, index) {
            diagnostics.push(MetaDiagnostic::new(
                MetaDiagnosticCode::UnsupportedFeature,
                format!("table `{}` index `{}`: {reason}", table.name, index.name),
            ));
        }
        let error = match (index.kind.as_deref(), index.weight.as_deref()) {
            (None | Some("interval" | "inverted"), None) => None,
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

        if index.fields.is_empty() && !index.interval() {
            diagnostics.push(MetaDiagnostic::new(
                MetaDiagnosticCode::EmptyIndexFields,
                format!(
                    "table `{}` index `{}` must reference at least one field",
                    table.name, index.name
                ),
            ));
        }

        let mut key_columns = BTreeSet::new();
        for field_name in &index.fields {
            if !key_columns.insert(field_name) {
                diagnostics.push(MetaDiagnostic::new(
                    MetaDiagnosticCode::DuplicateFieldName,
                    format!(
                        "table `{}` index `{}` repeats key field `{field_name}`",
                        table.name, index.name
                    ),
                ));
            }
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

fn advanced_error(
    model: &crate::meta::MetaModel,
    table: &TableMeta,
    index: &crate::meta::IndexMeta,
) -> Option<&'static str> {
    use crate::meta::{IndexValue, PrimitiveFieldType as P, list_element_type_name};
    let integer = |ty| {
        matches!(
            ty,
            Some(P::Int | P::Int32 | P::Int64 | P::UInt | P::UInt32 | P::UInt64)
        )
    };
    match index.storage.as_deref() {
        None => {}
        Some("dense")
            if index.unique
                && index.fields.len() == 1
                && table
                    .field(&index.fields[0])
                    .is_some_and(|f| f.required && integer(f.primitive_type())) => {}
        Some("dense") => {
            return Some("dense storage requires a unique index on one required integer");
        }
        Some("prefix_sum") if index.kind.as_deref() == Some("weighted") => {}
        Some("prefix_sum") => return Some("prefix_sum storage requires kind=weighted"),
        Some(_) => return Some("unsupported index storage"),
    }
    let key = |ty: &str| {
        integer(P::parse(ty))
            || matches!(P::parse(ty), Some(P::String | P::Text | P::Asset | P::Bool))
            || model.enum_meta(ty).is_some()
    };
    if (index.interval() || index.inverted())
        && (index.unique || index.primary || index.ordered || !index.order_by.is_empty())
    {
        return Some(
            "interval and inverted require non-unique secondary indexes without ordered or order_by",
        );
    }
    if index.interval() {
        let endpoint = |name: &String| {
            table
                .field(name)
                .filter(|f| f.required)
                .and_then(|f| f.primitive_type())
        };
        let start = index.start.as_ref().and_then(endpoint);
        if !integer(start)
            || start != index.end.as_ref().and_then(endpoint)
            || !matches!(
                index.bounds.as_deref(),
                None | Some("closed" | "left_closed")
            )
            || !matches!(index.overlap.as_deref(), None | Some("allow" | "forbid"))
        {
            return Some(
                "interval needs required start/end of the same integer type, closed/left_closed bounds and allow/forbid overlap",
            );
        }
    } else if index.start.is_some()
        || index.end.is_some()
        || index.bounds.is_some()
        || index.overlap.is_some()
    {
        return Some("start/end, bounds and overlap require kind=interval");
    }
    if index.inverted()
        && (index.fields.len() != 1
            || !table.field(&index.fields[0]).is_some_and(|f| {
                f.required && list_element_type_name(&f.field_type).is_some_and(key)
            }))
    {
        return Some("inverted requires one required scalar key list");
    }
    let mut seen = BTreeSet::new();
    for name in &index.distinct_by {
        if index.weight.is_none()
            || !seen.insert(name)
            || !table
                .field(name)
                .is_some_and(|f| f.required && key(&f.field_type))
        {
            return Some("distinct_by requires weighted and distinct required scalar columns");
        }
    }
    for (name, value) in &index.filter {
        if index.unique
            || !table.field(name).is_some_and(|f| {
                f.required
                    && match (f.primitive_type(), value) {
                        (Some(P::String | P::Text | P::Asset), IndexValue::String(_))
                        | (Some(P::Bool), IndexValue::Bool(_)) => true,
                        (Some(P::UInt | P::UInt64), IndexValue::Int(n)) => *n >= 0,
                        (Some(P::UInt32), IndexValue::Int(n)) => u32::try_from(*n).is_ok(),
                        (Some(P::Int32), IndexValue::Int(n)) => i32::try_from(*n).is_ok(),
                        (Some(P::Int | P::Int64), IndexValue::Int(_)) => true,
                        _ => false,
                    }
            })
        {
            return Some(
                "where requires a non-unique index and matching required boolean, string or integer fields",
            );
        }
    }
    None
}
