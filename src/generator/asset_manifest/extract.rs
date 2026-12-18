// Copyright (c) 2026 ConfigForge contributors
// SPDX-License-Identifier: Apache-2.0

use std::collections::{BTreeMap, BTreeSet};

use crate::{
    asset::asset_field_paths,
    data::{DataTable, ExportTableView},
    meta::TargetTags,
    validation::key_policy::{raw_record_key_or_row_fallback, resolved_path_value},
};

use super::{AssetManifestEntry, AssetReferenceEntry, options::AssetManifestOptions};

pub(super) fn extract_table_asset_references(
    references: &mut Vec<AssetManifestEntry>,
    view: &ExportTableView<'_, '_>,
    target_tags: &TargetTags,
    options: &AssetManifestOptions,
) -> crate::Result<()> {
    let table = view.table;
    for (visible, row) in view.resolved_rows()? {
        let index = visible.row_index;
        let fragments = table
            .row_source(index)
            .map(|source| source.fragments.as_slice())
            .unwrap_or(&[]);
        let mut record_key = None;
        for (pattern, field) in asset_field_paths(view.meta, fragments, Some(target_tags)) {
            let paths = crate::data::element_paths(Some(row), &pattern);
            for concrete in paths {
                let field_path = concrete.into_owned();
                let Some(kind) = &field.meta.asset_kind else {
                    continue;
                };
                let Some(value) = resolved_path_value(Some(row), &field_path)
                    .and_then(|value| value.scalar_export_string())
                else {
                    continue;
                };
                let path = value.trim();
                if path.is_empty() {
                    continue;
                }
                let key = record_key.get_or_insert_with(|| {
                    raw_record_key_or_row_fallback(view.meta, table, index, &table.rows[index])
                });
                references.push(AssetManifestEntry {
                    kind: kind.clone(),
                    path: path.to_owned(),
                    referenced_by: vec![AssetReferenceEntry {
                        table: table.name.clone(),
                        row: key.clone(),
                        source: options
                            .include_source_location
                            .then(|| source_location(table, index, &field_path))
                            .flatten(),
                        field: field_path,
                    }],
                });
            }
        }
    }
    Ok(())
}

pub(super) fn build_manifest_entries(
    references: Vec<AssetManifestEntry>,
    options: &AssetManifestOptions,
) -> Vec<AssetManifestEntry> {
    if !options.deduplicate {
        let mut entries = references;
        entries.sort_by(|left, right| {
            (&left.kind, &left.path, &left.referenced_by).cmp(&(
                &right.kind,
                &right.path,
                &right.referenced_by,
            ))
        });
        return entries;
    }

    let mut grouped: BTreeMap<(String, String), BTreeSet<AssetReferenceEntry>> = BTreeMap::new();
    for entry in references {
        grouped
            .entry((entry.kind, entry.path))
            .or_default()
            .extend(entry.referenced_by);
    }
    grouped
        .into_iter()
        .map(|((kind, path), referenced_by)| AssetManifestEntry {
            kind,
            path,
            referenced_by: referenced_by.into_iter().collect(),
        })
        .collect()
}

fn source_location(table: &DataTable, row_index: usize, field_path: &str) -> Option<String> {
    let mut location = crate::DiagnosticLocation {
        field: Some(field_path.to_owned()),
        ..Default::default()
    };
    table.enrich_location(row_index, &mut location);
    Some(format!(
        "{}:{}",
        location.source_path?.display(),
        location.source_row_number?
    ))
}
