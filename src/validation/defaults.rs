// Copyright (c) 2026 ConfigForge contributors
// SPDX-License-Identifier: Apache-2.0

use crate::{
    Result,
    data::{DataSet, DataTable, DefaultRows, value_conversion::default_value_to_cell},
    meta::{LinkedMetaModel, LinkedTableMeta},
};

use rayon::prelude::*;

use super::fragment_field_key;

pub fn normalize_data_set(meta: &LinkedMetaModel<'_>, data_set: &DataSet) -> Result<DataSet> {
    collect_normalized(
        data_set
            .tables()
            .iter()
            .map(|table| normalize_table_for_data_set(meta, data_set, table)),
    )
}

pub fn normalize_data_set_with_pool(
    meta: &LinkedMetaModel<'_>,
    data_set: &DataSet,
    pool: &rayon::ThreadPool,
) -> Result<DataSet> {
    normalize_data_set_with_normalizer_and_pool(data_set, pool, |table| {
        normalize_table_for_data_set(meta, data_set, table)
    })
}

/// Build owns the raw tables. Move rows and their source maps through normalization
/// so they are not retained twice while the typed export view is alive.
pub(crate) fn normalize_owned_data_set_with_pool(
    meta: &LinkedMetaModel<'_>,
    mut data_set: DataSet,
    pool: &rayon::ThreadPool,
) -> Result<DataSet> {
    let inputs = data_set
        .tables
        .into_iter()
        .map(|table| {
            let defaults = data_set
                .default_rows
                .remove(&table.name)
                .unwrap_or_default();
            (table, defaults)
        })
        .collect::<Vec<_>>();
    let results = pool.install(|| {
        inputs
            .into_par_iter()
            .map(|(table, defaults)| normalize_owned_table(meta, table, defaults))
            .collect::<Vec<_>>()
    });
    collect_normalized(results.into_iter())
}

pub fn normalize_table(meta: &LinkedTableMeta<'_>, table: &DataTable) -> Result<DataTable> {
    apply_field_defaults(meta, table)
}

fn normalize_table_for_data_set(
    meta: &LinkedMetaModel<'_>,
    data_set: &DataSet,
    table: &DataTable,
) -> Result<(DataTable, DefaultRows)> {
    let defaults = data_set
        .default_rows
        .get(&table.name)
        .cloned()
        .unwrap_or_default();
    normalize_owned_table(meta, table.clone(), defaults)
}

fn normalize_owned_table(
    meta: &LinkedMetaModel<'_>,
    mut normalized: DataTable,
    mut defaults: DefaultRows,
) -> Result<(DataTable, DefaultRows)> {
    if let Some(table_meta) = meta.table(&normalized.name) {
        fill_defaults(table_meta, &mut normalized, |path, row| {
            if let Some(rows) = defaults.get_mut(path) {
                rows.push(row);
            } else {
                defaults.insert(path.to_owned(), vec![row]);
            }
        })?;
    }
    Ok((normalized, defaults))
}

fn collect_normalized(
    results: impl Iterator<Item = Result<(DataTable, DefaultRows)>>,
) -> Result<DataSet> {
    let mut tables = Vec::with_capacity(results.size_hint().0);
    let mut defaults = std::collections::HashMap::new();
    for result in results {
        let (table, paths) = result?;
        if !paths.is_empty() {
            defaults.insert(table.name.clone(), paths);
        }
        tables.push(table);
    }
    let mut normalized = DataSet::try_new(tables)?;
    normalized.default_rows = defaults;
    Ok(normalized)
}

pub(super) fn normalize_data_set_with_normalizer_and_pool(
    data_set: &DataSet,
    pool: &rayon::ThreadPool,
    normalizer: impl Fn(&DataTable) -> Result<(DataTable, DefaultRows)> + Sync,
) -> Result<DataSet> {
    let normalized = pool.install(|| {
        data_set
            .tables()
            .par_iter()
            .map(&normalizer)
            .collect::<Vec<_>>()
    });
    collect_normalized(normalized.into_iter())
}

pub fn apply_field_defaults(meta: &LinkedTableMeta<'_>, table: &DataTable) -> Result<DataTable> {
    let mut table = table.clone();
    fill_defaults(meta, &mut table, |_, _| {})?;
    Ok(table)
}

fn fill_defaults(
    meta: &LinkedTableMeta<'_>,
    table: &mut DataTable,
    mut record: impl FnMut(&str, usize),
) -> Result<()> {
    let default_fields = meta
        .fields
        .iter()
        .filter(|field| field.meta.default.is_some())
        .collect::<Vec<_>>();
    if default_fields.is_empty() && meta.fragments.is_empty() {
        return Ok(());
    }
    for row_index in 0..table.rows.len() {
        let active_fragments = table
            .row_source(row_index)
            .map(|source| source.fragments.clone())
            .unwrap_or_default();
        let row = &mut table.rows[row_index];
        for field in &default_fields {
            let needs_default = row
                .get(&field.meta.name)
                .map(|value| value.trim().is_empty())
                .unwrap_or(true);
            if !needs_default {
                continue;
            }

            if let Some(default) = &field.meta.default {
                record(&field.meta.name, row_index);
                row.insert(
                    field.meta.name.clone(),
                    default_value_to_cell(&meta.meta.name, &field.meta.name, default)?,
                );
            }
        }

        for fragment_name in active_fragments {
            let Some(fragment) = meta.fragment(&fragment_name) else {
                continue;
            };
            if fragment.struct_type().is_some() {
                continue;
            }
            for field in &fragment.fields {
                let key = fragment_field_key(fragment.meta.name.as_str(), field.meta.name.as_str());
                let needs_default = row
                    .get(&key)
                    .map(|value| value.trim().is_empty())
                    .unwrap_or(true);
                if !needs_default {
                    continue;
                }

                if let Some(default) = &field.meta.default {
                    record(&key, row_index);
                    row.insert(
                        key,
                        default_value_to_cell(&meta.meta.name, &field.meta.name, default)?,
                    );
                }
            }
        }
    }

    Ok(())
}
