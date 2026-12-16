// Copyright (c) 2026 ConfigForge contributors
// SPDX-License-Identifier: Apache-2.0

use crate::asset::model::{EffectiveAssetKind, ResolvedAssetRef};
use crate::diagnostic::code::CF_DATA_INVALID_ASSET_REF;
use crate::{ConfigForgeError, Diagnostic, DiagnosticLocation, DiagnosticSeverity};

pub(super) fn asset_kind_error(
    kind: &EffectiveAssetKind,
    message: String,
    current_value: impl Into<String>,
    expected: impl Into<String>,
    hint: impl Into<String>,
) -> ConfigForgeError {
    asset_diagnostic_error(
        message,
        Some(kind.name.as_str()),
        None,
        current_value,
        expected,
        hint,
    )
}

pub(super) fn resolved_asset_error(
    kind: &EffectiveAssetKind,
    resolved: &ResolvedAssetRef,
    message: String,
    current_value: impl Into<String>,
    expected: impl Into<String>,
    hint: impl Into<String>,
) -> ConfigForgeError {
    asset_diagnostic_error(
        message,
        Some(kind.name.as_str()),
        Some(resolved.logical_ref.as_str()),
        current_value,
        expected,
        hint,
    )
}

pub(super) fn asset_error(
    message: String,
    current_value: impl Into<String>,
    expected: impl Into<String>,
    hint: impl Into<String>,
) -> ConfigForgeError {
    asset_diagnostic_error(message, None, None, current_value, expected, hint)
}

fn asset_diagnostic_error(
    message: String,
    asset_kind: Option<&str>,
    asset_ref: Option<&str>,
    current_value: impl Into<String>,
    expected: impl Into<String>,
    hint: impl Into<String>,
) -> ConfigForgeError {
    let mut diagnostic = Diagnostic::new(
        CF_DATA_INVALID_ASSET_REF,
        DiagnosticSeverity::Error,
        message,
        DiagnosticLocation::default(),
    )
    .with_source("asset.resolver")
    .with_domain("data")
    .with_current_value(current_value)
    .with_expected(expected)
    .with_hint(hint);
    if let Some(kind) = asset_kind {
        diagnostic
            .context
            .insert("asset_kind".to_owned(), kind.to_owned());
    }
    if let Some(reference) = asset_ref {
        diagnostic
            .context
            .insert("asset_ref".to_owned(), reference.to_owned());
    }
    ConfigForgeError::from_diagnostic(diagnostic)
}
