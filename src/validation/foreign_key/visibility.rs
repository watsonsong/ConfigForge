// Copyright (c) 2026 ConfigForge contributors
// SPDX-License-Identifier: Apache-2.0

use super::diagnostics::foreign_key_config_error;
use crate::{
    Result,
    meta::{LinkedForeignKeyMeta, LinkedIndexMeta},
    validation::ExportTableView,
};

pub(super) fn validate_foreign_key_source_field_visibility(
    source_table_view: &ExportTableView<'_, '_>,
    foreign_key: &LinkedForeignKeyMeta<'_>,
) -> Result<()> {
    for field in &foreign_key.fields {
        if !source_table_view.is_field_visible(field.meta.name.as_str()) {
            return Err(foreign_key_config_error(
                source_table_view.meta,
                foreign_key,
                format!(
                    "table `{}` foreign key `{}` references non-exported source field `{}` for current target",
                    source_table_view.meta.meta.name, foreign_key.name, field.meta.name
                ),
                field.meta.name.as_str(),
                "source field exported for current target",
            ));
        }
    }
    Ok(())
}

pub(super) fn validate_foreign_key_target_field_visibility(
    source_table_view: &ExportTableView<'_, '_>,
    foreign_key: &LinkedForeignKeyMeta<'_>,
    target_table_view: &ExportTableView<'_, '_>,
    target_index: &LinkedIndexMeta<'_>,
) -> Result<()> {
    for field in &target_index.fields {
        if !target_table_view.is_field_visible(field.meta.name.as_str()) {
            return Err(foreign_key_config_error(
                source_table_view.meta,
                foreign_key,
                format!(
                    "table `{}` foreign key `{}` references non-exported target index field `{}.{}` for current target",
                    source_table_view.meta.meta.name,
                    foreign_key.name,
                    target_table_view.meta.meta.name,
                    field.meta.name
                ),
                format!("{}.{}", target_table_view.meta.meta.name, field.meta.name),
                "target index field exported for current target",
            ));
        }
    }
    Ok(())
}
