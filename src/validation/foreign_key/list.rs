// Copyright (c) 2026 ConfigForge contributors
// SPDX-License-Identifier: Apache-2.0

use super::{
    cache::ForeignKeyTargetKeySet,
    diagnostics::{foreign_key_diagnostic, foreign_key_error, foreign_key_source_type_error},
};
use crate::{
    ConfigForgeError, Result,
    data::{
        ArrayElementValue, DataRow, ValueSourceKind,
        typed_value::parse_list_cell_value,
        value_conversion::{json_value_is_empty, json_value_to_cell, toml_default_to_json_value},
    },
    meta::{LinkedField, LinkedFieldMeta, LinkedForeignKeyMeta, LinkedTableMeta},
    validation::diagnostic::ValidationErrors,
};

pub(super) fn validate_list_foreign_key_row(
    source_table_meta: &LinkedTableMeta<'_>,
    row: &DataRow,
    row_number: usize,
    foreign_key: &LinkedForeignKeyMeta<'_>,
    list_field: &LinkedFieldMeta<'_>,
    target_keys: &ForeignKeyTargetKeySet,
) -> Result<()> {
    let raw_cell = row
        .get(&list_field.meta.name)
        .map(String::as_str)
        .unwrap_or_default();
    let default_raw;
    let raw = if raw_cell.trim().is_empty() {
        match list_field.meta.default.as_ref() {
            Some(default) => {
                let default_value = toml_default_to_json_value(default);
                if json_value_is_empty(&default_value) {
                    raw_cell
                } else {
                    default_raw = json_value_to_cell(&default_value).map_err(|_| {
                        foreign_key_source_type_error(
                            source_table_meta,
                            row_number,
                            foreign_key,
                            list_field.meta.name.as_str(),
                            format!(
                                "table `{}` row {} foreign key `{}` source field `{}` default must be a JSON array",
                                source_table_meta.meta.name, row_number, foreign_key.name, list_field.meta.name
                            ),
                            "non-array default value",
                            "JSON array default for list foreign key source field",
                        )
                    })?;
                    default_raw.as_str()
                }
            }
            None => raw_cell,
        }
    } else {
        raw_cell
    };
    if raw.trim().is_empty() {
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
            raw,
        ));
    }
    let LinkedField::List(element_type) = &list_field.linked_field else {
        return Err(foreign_key_source_type_error(
            source_table_meta,
            row_number,
            foreign_key,
            list_field.meta.name.as_str(),
            format!(
                "table `{}` foreign key `{}` expected list source field `{}`",
                source_table_meta.meta.name, foreign_key.name, list_field.meta.name
            ),
            list_field.meta.name.as_str(),
            "list source field for list foreign key",
        ));
    };
    let elements = parse_list_cell_value(
        &source_table_meta.meta.name,
        row_number,
        &list_field.meta.name,
        element_type,
        raw,
        None,
        ValueSourceKind::ExplicitCell,
    )
    .map_err(|error| match error {
        ConfigForgeError::Validation(message) => foreign_key_source_type_error(
            source_table_meta,
            row_number,
            foreign_key,
            list_field.meta.name.as_str(),
            message.replace(
                " field `",
                &format!(" foreign key `{}` source field `", foreign_key.name),
            ),
            raw,
            "list value containing scalar foreign key elements",
        ),
        other => other,
    })?;
    validate_list_elements(
        source_table_meta,
        row_number,
        foreign_key,
        list_field,
        target_keys,
        &elements,
        raw,
    )
}

pub(super) fn validate_list_elements(
    source_table_meta: &LinkedTableMeta<'_>,
    row_number: usize,
    foreign_key: &LinkedForeignKeyMeta<'_>,
    list_field: &LinkedFieldMeta<'_>,
    target_keys: &ForeignKeyTargetKeySet,
    elements: &[ArrayElementValue],
    raw: &str,
) -> Result<()> {
    if elements.is_empty() && !foreign_key.allow_empty {
        let message = format!(
            "table `{}` row {} foreign key `{}` is empty but `allow_empty = false`",
            source_table_meta.meta.name, row_number, foreign_key.name
        );
        return Err(foreign_key_error(
            source_table_meta,
            row_number,
            foreign_key,
            message,
            raw,
        ));
    }
    let mut errors = ValidationErrors::default();
    for (index, element) in elements.iter().enumerate() {
        let key_value = element.scalar_export_string().ok_or_else(|| {
            foreign_key_source_type_error(
                source_table_meta,
                row_number,
                foreign_key,
                format!("{}[{index}]", list_field.meta.name),
                format!(
                    "table `{}` row {} foreign key `{}` source field `{}[{}]` must be a scalar key value",
                    source_table_meta.meta.name, row_number, foreign_key.name, list_field.meta.name, index
                ),
                "non-scalar list element",
                "scalar foreign key element value",
            )
        })?;
        if !target_keys.contains_single(&key_value) {
            let current_value = format!("{:?}", vec![key_value.as_str()]);
            let message = format!(
                "table `{}` row {} foreign key `{}` source field `{}[{}]` references missing `{}.{}` key `{:?}`",
                source_table_meta.meta.name,
                row_number,
                foreign_key.name,
                list_field.meta.name,
                index,
                foreign_key.target_table_name,
                foreign_key.target_index_name,
                vec![key_value.as_str()]
            );
            let mut issue = foreign_key_diagnostic(
                source_table_meta,
                row_number,
                foreign_key,
                message,
                current_value,
            );
            // Keep the source column for enrichment; identify this exact occurrence separately.
            issue.context.insert(
                "element_path".into(),
                format!("{}[{index}]", list_field.meta.name),
            );
            errors.push(ConfigForgeError::from_diagnostic(issue));
        }
    }
    errors.finish()
}

pub(super) fn foreign_key_list_source_field<'a, 'meta>(
    foreign_key: &'a LinkedForeignKeyMeta<'meta>,
) -> Option<&'a LinkedFieldMeta<'meta>> {
    foreign_key
        .fields
        .iter()
        .find(|field| matches!(field.linked_field, LinkedField::List(_)))
}
