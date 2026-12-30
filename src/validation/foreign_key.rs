// Copyright (c) 2026 ConfigForge contributors
// SPDX-License-Identifier: Apache-2.0

mod cache;
mod diagnostics;
mod list;
mod rows;
mod visibility;

use super::{ExportValidationView, diagnostic::ValidationErrors};
use crate::{
    Result,
    meta::{LinkedMetaModel, TargetTags},
};
use cache::{ForeignKeyTargetKeyCache, ForeignKeyTargetViewScope};
use diagnostics::foreign_key_config_error;
use rows::validate_foreign_key_source_rows;
use visibility::{
    validate_foreign_key_source_field_visibility, validate_foreign_key_target_field_visibility,
};

pub(super) fn validate_foreign_keys_full(
    meta: &LinkedMetaModel<'_>,
    view: &ExportValidationView<'_, '_>,
) -> Result<()> {
    let mut errors = ValidationErrors::default();
    let mut target_key_cache = ForeignKeyTargetKeyCache::new(ForeignKeyTargetViewScope::Full);
    for source_table_meta in &meta.tables {
        let Some(source_view) = view.table(&source_table_meta.meta.name) else {
            continue;
        };
        errors.check_each(&source_table_meta.foreign_keys, |foreign_key| {
            let target_table_meta = meta.table(foreign_key.target_table_name).ok_or_else(|| {
                foreign_key_config_error(
                    source_table_meta,
                    foreign_key,
                    format!(
                        "table `{}` foreign key `{}` references unknown target table `{}`",
                        source_table_meta.meta.name,
                        foreign_key.name,
                        foreign_key.target_table_name
                    ),
                    foreign_key.target_table_name,
                    "declared foreign key target table",
                )
            })?;
            let target_index = target_table_meta
                .index(foreign_key.target_index_name)
                .ok_or_else(|| {
                    foreign_key_config_error(
                        source_table_meta,
                        foreign_key,
                        format!(
                            "table `{}` foreign key `{}` references unknown target index `{}.{}`",
                            source_table_meta.meta.name,
                            foreign_key.name,
                            target_table_meta.meta.name,
                            foreign_key.target_index_name
                        ),
                        format!(
                            "{}.{}",
                            target_table_meta.meta.name, foreign_key.target_index_name
                        ),
                        "declared target table index",
                    )
                })?;
            let target_table = view.table(&target_table_meta.meta.name).ok_or_else(|| {
                foreign_key_config_error(
                    source_table_meta,
                    foreign_key,
                    format!(
                        "data set is missing foreign key target table `{}`",
                        target_table_meta.meta.name
                    ),
                    "missing target table data",
                    format!("data table `{}`", target_table_meta.meta.name),
                )
            })?;
            let target_keys = target_key_cache.get_or_build(
                &target_table_meta.meta.name,
                target_table.table,
                target_index,
                None,
            );
            validate_foreign_key_source_rows(source_view, foreign_key, target_keys, None)
        });
    }
    errors.finish()
}

pub(super) fn validate_foreign_keys_for_target(
    meta: &LinkedMetaModel<'_>,
    export_view: &ExportValidationView<'_, '_>,
    target_tags: &TargetTags,
    pool: Option<&rayon::ThreadPool>,
) -> Result<()> {
    let mut errors = ValidationErrors::default();
    let mut target_key_cache = ForeignKeyTargetKeyCache::new(ForeignKeyTargetViewScope::Target);
    for source_table_view in &export_view.tables {
        errors.check_each(&source_table_view.meta.foreign_keys, |foreign_key| {
            if !foreign_key.is_exported_for(target_tags) {
                return Ok(());
            }
            validate_foreign_key_source_field_visibility(source_table_view, foreign_key)?;
            let target_table_meta = meta.table(foreign_key.target_table_name).ok_or_else(|| {
                foreign_key_config_error(
                    source_table_view.meta,
                    foreign_key,
                    format!(
                        "table `{}` foreign key `{}` references unknown target table `{}`",
                        source_table_view.meta.meta.name,
                        foreign_key.name,
                        foreign_key.target_table_name
                    ),
                    foreign_key.target_table_name,
                    "declared foreign key target table",
                )
            })?;
            let Some(target_table_view) = export_view.table(foreign_key.target_table_name) else {
                return Err(foreign_key_config_error(
                    source_table_view.meta,
                    foreign_key,
                    format!(
                        "table `{}` foreign key `{}` references target table `{}` which is not exported for current target",
                        source_table_view.meta.meta.name,
                        foreign_key.name,
                        foreign_key.target_table_name
                    ),
                    foreign_key.target_table_name,
                    "target table exported for current target",
                ));
            };
            let target_index = target_table_meta
                .index(foreign_key.target_index_name)
                .ok_or_else(|| {
                    foreign_key_config_error(
                        source_table_view.meta,
                        foreign_key,
                        format!(
                            "table `{}` foreign key `{}` references unknown target index `{}.{}`",
                            source_table_view.meta.meta.name,
                            foreign_key.name,
                            target_table_meta.meta.name,
                            foreign_key.target_index_name
                        ),
                        format!(
                            "{}.{}",
                            target_table_meta.meta.name, foreign_key.target_index_name
                        ),
                        "declared target table index",
                    )
                })?;
            if !target_index.meta.is_exported_for(target_tags) {
                return Err(foreign_key_config_error(
                    source_table_view.meta,
                    foreign_key,
                    format!(
                        "table `{}` foreign key `{}` references target index `{}.{}` which is not exported for current target",
                        source_table_view.meta.meta.name,
                        foreign_key.name,
                        target_table_meta.meta.name,
                        target_index.meta.name
                    ),
                    format!("{}.{}", target_table_meta.meta.name, target_index.meta.name),
                    "target index exported for current target",
                ));
            }
            validate_foreign_key_target_field_visibility(
                source_table_view,
                foreign_key,
                target_table_view,
                target_index,
            )?;
            let target_keys = target_key_cache.get_or_build(
                &target_table_meta.meta.name,
                target_table_view.table,
                target_index,
                Some(target_table_view),
            );
            validate_foreign_key_source_rows(source_table_view, foreign_key, target_keys, pool)
        });
    }
    errors.finish()
}
