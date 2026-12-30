// Copyright (c) 2026 ConfigForge contributors
// SPDX-License-Identifier: Apache-2.0

use super::{
    cache::ForeignKeyTargetKeySet,
    diagnostics::foreign_key_error,
    list::{foreign_key_list_source_field, validate_list_elements, validate_list_foreign_key_row},
};
use crate::{
    Result,
    data::{DataRow, DataValue, ResolvedRow},
    meta::{LinkedForeignKeyMeta, LinkedTableMeta},
    validation::{
        ExportTableView,
        diagnostic::ValidationErrors,
        key_policy::{borrowed_cell_key, raw_cell_ref},
    },
};

pub(super) fn validate_foreign_key_source_rows(
    view: &ExportTableView<'_, '_>,
    foreign_key: &LinkedForeignKeyMeta<'_>,
    target_keys: &ForeignKeyTargetKeySet<'_>,
    pool: Option<&rayon::ThreadPool>,
) -> Result<()> {
    // Probe only the success case in parallel. Revisit failures serially
    // to retain all diagnostics, source locations and their original order.
    if let Some(pool) = pool
        && pool.current_num_threads() > 1
        && view.visible_rows.len() >= 16384
        && let [field] = foreign_key.fields.as_slice()
        && foreign_key_list_source_field(foreign_key).is_none()
    {
        use rayon::prelude::*;
        let valid = pool.install(|| {
            view.visible_rows
                .par_iter()
                .with_min_len(4096)
                .all(|visible| {
                    let Some(row) = view.table.rows.get(visible.row_index) else {
                        return false;
                    };
                    let key = raw_cell_ref(row, &field.meta.name);
                    if key.trim().is_empty() {
                        foreign_key.allow_empty
                    } else {
                        target_keys.contains_single(key)
                    }
                })
        });
        if valid {
            return Ok(());
        }
    }
    let mut errors = ValidationErrors::default();
    for (i, visible) in view.visible_rows.iter().enumerate() {
        let Some(row) = view.visible_raw_row(i) else {
            continue;
        };
        let number = visible.source_row_number.unwrap_or(visible.row_index + 1);
        if let Err(error) = validate_foreign_key_row(
            view.meta,
            row,
            number,
            foreign_key,
            target_keys,
            view.visible_resolved_row(i),
        ) {
            errors.push(view.table.enrich_error_location(visible.row_index, error));
        }
    }
    errors.finish()
}

fn validate_foreign_key_row(
    source_table_meta: &LinkedTableMeta<'_>,
    row: &DataRow,
    row_number: usize,
    foreign_key: &LinkedForeignKeyMeta<'_>,
    target_keys: &ForeignKeyTargetKeySet<'_>,
    resolved: Option<&ResolvedRow>,
) -> Result<()> {
    if let Some(list_field) = foreign_key_list_source_field(foreign_key) {
        if let Some(value) = resolved.and_then(|row| row.get(&list_field.meta.name))
            && let DataValue::Array(elements) = &value.value
        {
            return validate_list_elements(
                source_table_meta,
                row_number,
                foreign_key,
                list_field,
                target_keys,
                elements,
                value.source.raw_value.as_deref().unwrap_or_default(),
            );
        }
        return validate_list_foreign_key_row(
            source_table_meta,
            row,
            row_number,
            foreign_key,
            list_field,
            target_keys,
        );
    }

    if foreign_key.fields.len() == 1 {
        return validate_single_foreign_key_row(
            source_table_meta,
            row,
            row_number,
            foreign_key,
            target_keys,
        );
    }

    validate_composite_foreign_key_row(source_table_meta, row, row_number, foreign_key, target_keys)
}

fn validate_single_foreign_key_row(
    source_table_meta: &LinkedTableMeta<'_>,
    row: &DataRow,
    row_number: usize,
    foreign_key: &LinkedForeignKeyMeta<'_>,
    target_keys: &ForeignKeyTargetKeySet<'_>,
) -> Result<()> {
    let key = raw_cell_ref(row, &foreign_key.fields[0].meta.name);
    if key.trim().is_empty() {
        if foreign_key.allow_empty {
            return Ok(());
        }
        let message = format!(
            "table `{}` row {} foreign key `{}` is empty but `allow_empty = false`",
            source_table_meta.meta.name, row_number, foreign_key.name
        );
        return Err(foreign_key_error(
            source_table_meta,
            row_number,
            foreign_key,
            message,
            key,
        ));
    }
    if !target_keys.contains_single(key) {
        let current_value = format!("{:?}", [key]);
        let message = format!(
            "table `{}` row {} foreign key `{}` references missing `{}.{}` key `{current_value}`",
            source_table_meta.meta.name,
            row_number,
            foreign_key.name,
            foreign_key.target_table_name,
            foreign_key.target_index_name,
        );
        return Err(foreign_key_error(
            source_table_meta,
            row_number,
            foreign_key,
            message,
            current_value,
        ));
    }
    Ok(())
}

fn validate_composite_foreign_key_row(
    source_table_meta: &LinkedTableMeta<'_>,
    row: &DataRow,
    row_number: usize,
    foreign_key: &LinkedForeignKeyMeta<'_>,
    target_keys: &ForeignKeyTargetKeySet<'_>,
) -> Result<()> {
    let key = borrowed_cell_key(row, &foreign_key.fields);
    let empty_count = key.iter().filter(|value| value.trim().is_empty()).count();
    // All-empty keys can mean "no relationship"; partial composite keys are always ambiguous.
    if empty_count == key.len() {
        if foreign_key.allow_empty {
            return Ok(());
        }
        let message = format!(
            "table `{}` row {} foreign key `{}` is empty but `allow_empty = false`",
            source_table_meta.meta.name, row_number, foreign_key.name
        );
        return Err(foreign_key_error(
            source_table_meta,
            row_number,
            foreign_key,
            message,
            format!("{:?}", key),
        ));
    }
    if empty_count > 0 {
        let message = format!(
            "table `{}` row {} foreign key `{}` has partial empty key `{:?}`",
            source_table_meta.meta.name, row_number, foreign_key.name, key
        );
        return Err(foreign_key_error(
            source_table_meta,
            row_number,
            foreign_key,
            message,
            format!("{:?}", key),
        ));
    }
    if !target_keys.contains_composite(&key) {
        let message = format!(
            "table `{}` row {} foreign key `{}` references missing `{}.{}` key `{:?}`",
            source_table_meta.meta.name,
            row_number,
            foreign_key.name,
            foreign_key.target_table_name,
            foreign_key.target_index_name,
            key
        );
        return Err(foreign_key_error(
            source_table_meta,
            row_number,
            foreign_key,
            message,
            format!("{:?}", key),
        ));
    }
    Ok(())
}
