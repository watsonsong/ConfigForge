// Copyright (c) 2026 ConfigForge contributors
// SPDX-License-Identifier: Apache-2.0

use super::{location, unique_targets, visit_keys};
use crate::{
    DiagnosticLocation, Result,
    diagnostic::code::CF_VALIDATION_REFERENCE_QUERY,
    meta::TargetTags,
    validation::{
        ExportValidationView,
        key_policy::{raw_cell_key, raw_record_key_or_row_fallback},
        validation_diagnostic_error,
    },
};

#[derive(serde::Serialize)]
pub(crate) struct Reference {
    pub(crate) record_key: String,
    pub(crate) relation: String,
    pub(crate) location: DiagnosticLocation,
}

// A one-shot query streams incoming occurrences for one target record. It does
// not require a graph rule or run business checks that could block inspection.
pub(crate) fn references<'a>(
    model: &'a crate::meta::LinkedMetaModel<'a>,
    view: &ExportValidationView<'a, '_>,
    tags: &TargetTags,
    table: &str,
    key: &[String],
) -> Result<Vec<Reference>> {
    let invalid = |message: &str| {
        validation_diagnostic_error(
            CF_VALIDATION_REFERENCE_QUERY,
            "validation.refs",
            format!("cannot query {table} {key:?}: {message}"),
            DiagnosticLocation {
                table: Some(table.into()),
                ..Default::default()
            },
            format!("{key:?}"),
            "one visible record with a unique primary key",
            "Check target tags, key order, and FK visibility.",
        )
    };
    let target = view
        .table(table)
        .ok_or_else(|| invalid("unknown or filtered table"))?;
    let primary = target
        .meta
        .primary_index()
        .filter(|index| {
            index.meta.is_exported_for(tags)
                && index
                    .fields
                    .iter()
                    .all(|f| target.is_field_visible(&f.meta.name))
        })
        .ok_or_else(|| invalid("no visible primary index"))?;
    if key.len() != primary.fields.len() || key.iter().any(|v| v.trim().is_empty()) {
        return Err(invalid("wrong key arity or empty component"));
    }
    target.check_resolution(Some(tags))?;
    let lookup = |index: &crate::meta::LinkedIndexMeta<'_>, wanted: &[String]| {
        unique_targets(target, index)
            .get(wanted)
            .copied()
            .ok_or_else(|| invalid("target key is absent or ambiguous in the current target"))
    };
    let index = lookup(primary, key)?;
    let row = target.visible_raw_row(index).expect("matched visible row");
    let mut keys = std::collections::HashMap::new();
    keys.insert(primary.meta.name.as_str(), key.to_vec());
    let mut result = Vec::new();
    for source in &view.tables {
        let mut relations = Vec::new();
        for fk in source
            .meta
            .foreign_keys
            .iter()
            .filter(|fk| fk.target_table_name == table && fk.is_exported_for(tags))
        {
            let index = target
                .meta
                .index(fk.target_index_name)
                .ok_or_else(|| invalid("unknown FK index"))?;
            if !index.meta.is_exported_for(tags)
                || index
                    .fields
                    .iter()
                    .any(|f| !target.is_field_visible(&f.meta.name))
                || fk
                    .fields
                    .iter()
                    .any(|f| !source.is_field_visible(&f.meta.name))
            {
                return Err(invalid(&format!(
                    "hidden field or index for {}.{}",
                    source.table.name, fk.name
                )));
            }
            if let std::collections::hash_map::Entry::Vacant(entry) =
                keys.entry(fk.target_index_name)
            {
                let values = raw_cell_key(row, &index.fields);
                if values.iter().any(|v| v.trim().is_empty()) {
                    continue;
                }
                lookup(index, &values)?;
                entry.insert(values);
            }
            relations.push(fk);
        }
        let members =
            crate::validation::builtins::constraints::reference::FieldReference::incoming(
                model, source, target, index, tags,
            )?;
        if relations.is_empty() && members.is_empty() {
            continue;
        }
        source.check_resolution(Some(tags))?;
        let show_key = source.meta.primary_index().is_none_or(|idx| {
            idx.meta.is_exported_for(tags)
                && idx
                    .fields
                    .iter()
                    .all(|f| source.is_field_visible(&f.meta.name))
        });
        for (i, visible) in source.visible_rows.iter().enumerate() {
            let Some(raw) = source.visible_raw_row(i) else {
                continue;
            };
            let mut emit = |relation: &str, field: &str| {
                let record_key = if show_key {
                    raw_record_key_or_row_fallback(
                        source.meta,
                        source.table,
                        visible.row_index,
                        raw,
                    )
                } else {
                    format!(
                        "row={}",
                        visible.source_row_number.unwrap_or(visible.row_index + 1)
                    )
                };
                result.push(Reference {
                    record_key,
                    relation: relation.into(),
                    location: location(source, i, field),
                });
            };
            for fk in &relations {
                let ok = visit_keys(source, i, fk, |value, field| {
                    if value == keys[fk.target_index_name] {
                        emit(fk.name, &field);
                    }
                });
                if !ok {
                    return Err(invalid(&format!(
                        "invalid reference {}.{} at row {}",
                        source.table.name,
                        fk.name,
                        visible.source_row_number.unwrap_or(visible.row_index + 1)
                    )));
                }
            }
            for member in &members {
                member.visit(source, i, &mut emit);
            }
        }
    }
    Ok(result)
}
