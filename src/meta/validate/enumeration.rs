// Copyright (c) 2026 ConfigForge contributors
// SPDX-License-Identifier: Apache-2.0

use super::names::validate_names;
use crate::meta::{MetaDiagnostic, MetaDiagnosticCode, MetaModel, enrich_diagnostics};

pub(super) fn validate_enums(model: &MetaModel, diagnostics: &mut Vec<MetaDiagnostic>) {
    for enum_meta in &model.enums {
        let start = diagnostics.len();
        validate_names(
            enum_meta.values.iter().map(|value| value.name.as_str()),
            MetaDiagnosticCode::DuplicateEnumValueName,
            &format!("enum `{}` value", enum_meta.name),
            None,
            diagnostics,
        );
        enrich_diagnostics(
            &model.declaration_sources,
            &format!("enums/{}", enum_meta.name),
            &mut diagnostics[start..],
        );
    }
}
