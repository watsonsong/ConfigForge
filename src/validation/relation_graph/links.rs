// Copyright (c) 2026 ConfigForge contributors
// SPDX-License-Identifier: Apache-2.0

use super::{unique_targets, visit_keys};
use crate::{
    DiagnosticLocation, Result,
    diagnostic::code::CF_VALIDATION_REFERENCE_QUERY,
    meta::{LinkedMetaModel, TargetTags},
    validation::{ExportTableView, ExportValidationView, validation_diagnostic_error},
};
use std::collections::HashMap;

pub(crate) struct RowLink {
    pub(crate) field: String,
    pub(crate) relation: String,
    pub(crate) table: String,
    pub(crate) index: String,
    pub(crate) target_row: usize,
}

// Index each referenced key once per source table. Preserve repeated list positions.
pub(crate) fn row_links<'a>(
    model: &'a LinkedMetaModel<'a>,
    view: &ExportValidationView<'a, '_>,
    source: &ExportTableView<'a, '_>,
    tags: &TargetTags,
) -> Result<Vec<Vec<RowLink>>> {
    let mut links: Vec<_> = source.visible_rows.iter().map(|_| Vec::new()).collect();
    let mut indexes = HashMap::new();
    for fk in source
        .meta
        .foreign_keys
        .iter()
        .filter(|fk| fk.is_exported_for(tags))
    {
        let invalid = || {
            validation_diagnostic_error(
                CF_VALIDATION_REFERENCE_QUERY,
                "validation.snapshot",
                format!(
                    "invalid or ambiguous link {}.{}",
                    source.table.name, fk.name
                ),
                DiagnosticLocation {
                    table: Some(source.table.name.clone()),
                    ..Default::default()
                },
                fk.name,
                "visible fields and a unique target",
                "Validate this target before inspection.",
            )
        };
        let target = view.table(fk.target_table_name).ok_or_else(invalid)?;
        let index = target
            .meta
            .index(fk.target_index_name)
            .ok_or_else(invalid)?;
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
            return Err(invalid());
        }
        let lookup = indexes
            .entry((fk.target_table_name, fk.target_index_name))
            .or_insert_with(|| unique_targets(target, index));
        for (i, row) in links.iter_mut().enumerate() {
            let mut missing = false;
            let ok = visit_keys(source, i, fk, |key, field| {
                if let Some(&target_row) = lookup.get(&key) {
                    row.push(RowLink {
                        field,
                        relation: fk.name.into(),
                        table: fk.target_table_name.into(),
                        index: fk.target_index_name.into(),
                        target_row,
                    });
                } else {
                    missing = true;
                }
            });
            if missing || !ok {
                return Err(invalid());
            }
        }
    }
    crate::validation::builtins::constraints::reference::collect_links(
        model, view, source, tags, &mut links,
    )?;
    Ok(links)
}
