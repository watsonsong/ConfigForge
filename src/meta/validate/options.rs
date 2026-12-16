// Copyright (c) 2026 ConfigForge contributors
// SPDX-License-Identifier: Apache-2.0

use crate::meta::model::normalize_tag;
use crate::meta::{ExportCondition, MetaDiagnostic, MetaDiagnosticCode, ValidatorMeta};

pub(super) fn validate_validator_meta(
    owner: &str,
    validator: &ValidatorMeta,
    diagnostics: &mut Vec<MetaDiagnostic>,
) {
    if validator.kind.trim().is_empty() {
        diagnostics.push(MetaDiagnostic::new(
            MetaDiagnosticCode::InvalidValidatorConfig,
            format!("{owner} kind must be non-empty"),
        ));
    }

    validate_export_condition_tags(owner, &validator.export_when, diagnostics);
}

pub(super) fn validate_export_condition_tags(
    owner: &str,
    condition: &ExportCondition,
    diagnostics: &mut Vec<MetaDiagnostic>,
) {
    for tag in condition
        .any
        .iter()
        .chain(condition.all.iter())
        .chain(condition.none.iter())
    {
        if normalize_tag(tag.clone()).as_deref() != Some(tag.as_str()) {
            diagnostics.push(MetaDiagnostic::new(
                MetaDiagnosticCode::UnsupportedFeature,
                format!(
                    "{owner} export_when tag `{tag}` is invalid; tags must be non-empty and trimmed"
                ),
            ));
        }
    }
}
