// Copyright (c) 2026 ConfigForge contributors
// SPDX-License-Identifier: Apache-2.0

use crate::{
    ConfigForgeError, Diagnostic, DiagnosticLocation, DiagnosticSeverity,
    diagnostic::code::{
        CF_DATA_INVALID_FOREIGN_KEY, CF_DATA_INVALID_TYPE, CF_VALIDATION_INVALID_CONFIG,
    },
    meta::{LinkedForeignKeyMeta, LinkedTableMeta},
    validation::validation_diagnostic_error,
};

pub(super) fn foreign_key_error(
    source_table_meta: &LinkedTableMeta<'_>,
    row_number: usize,
    foreign_key: &LinkedForeignKeyMeta<'_>,
    message: String,
    current_value: impl Into<String>,
) -> ConfigForgeError {
    ConfigForgeError::from_diagnostic(foreign_key_diagnostic(
        source_table_meta,
        row_number,
        foreign_key,
        message,
        current_value,
    ))
}

pub(super) fn foreign_key_diagnostic(
    source_table_meta: &LinkedTableMeta<'_>,
    row_number: usize,
    foreign_key: &LinkedForeignKeyMeta<'_>,
    message: String,
    current_value: impl Into<String>,
) -> Diagnostic {
    let mut diagnostic = Diagnostic::new(
        CF_DATA_INVALID_FOREIGN_KEY,
        DiagnosticSeverity::Error,
        message,
        DiagnosticLocation {
            table: Some(source_table_meta.meta.name.clone()),
            field: foreign_key
                .fields
                .first()
                .map(|field| field.meta.name.clone()),
            source_row_number: Some(row_number),
            ..DiagnosticLocation::default()
        },
    )
    .with_source("validation.foreign_key")
    .with_current_value(current_value)
    .with_expected(format!(
        "existing `{}`.`{}` key; allow_empty = {}",
        foreign_key.target_table_name, foreign_key.target_index_name, foreign_key.allow_empty
    ));
    diagnostic.related_locations.push(DiagnosticLocation {
        table: Some(foreign_key.target_table_name.to_owned()),
        ..Default::default()
    });
    diagnostic.context.insert(
        "target_index".to_owned(),
        foreign_key.target_index_name.to_owned(),
    );
    diagnostic
}

pub(super) fn foreign_key_config_error(
    source_table_meta: &LinkedTableMeta<'_>,
    foreign_key: &LinkedForeignKeyMeta<'_>,
    message: String,
    current_value: impl Into<String>,
    expected: impl Into<String>,
) -> ConfigForgeError {
    validation_diagnostic_error(
        CF_VALIDATION_INVALID_CONFIG,
        "validation.foreign_key.config",
        message,
        DiagnosticLocation {
            table: Some(source_table_meta.meta.name.clone()),
            field: foreign_key
                .fields
                .first()
                .map(|field| field.meta.name.clone()),
            ..DiagnosticLocation::default()
        },
        current_value,
        expected,
        "Check foreign key target table/index and target-aware export visibility.",
    )
}

pub(super) fn foreign_key_source_type_error(
    source_table_meta: &LinkedTableMeta<'_>,
    row_number: usize,
    _foreign_key: &LinkedForeignKeyMeta<'_>,
    field_name: impl Into<String>,
    message: String,
    current_value: impl Into<String>,
    expected: impl Into<String>,
) -> ConfigForgeError {
    validation_diagnostic_error(
        CF_DATA_INVALID_TYPE,
        "validation.foreign_key.source",
        message,
        DiagnosticLocation {
            table: Some(source_table_meta.meta.name.clone()),
            field: Some(field_name.into()),
            source_row_number: Some(row_number),
            ..DiagnosticLocation::default()
        },
        current_value,
        expected,
        "Check foreign key source field type and cell/default value shape.",
    )
}
