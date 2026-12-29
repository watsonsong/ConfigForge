// Copyright (c) 2026 ConfigForge contributors
// SPDX-License-Identifier: Apache-2.0

use super::MetaDiagnostic;
use crate::DiagnosticLocation;
use std::collections::BTreeMap;
pub type DeclarationSources = BTreeMap<String, Vec<DiagnosticLocation>>;

pub(crate) fn enrich_diagnostics(
    sources: &DeclarationSources,
    key: &str,
    diagnostics: &mut [MetaDiagnostic],
) {
    let Some(locations) = sources.get(key) else {
        return;
    };
    for diagnostic in diagnostics {
        if diagnostic.location.source_row_number.is_some() {
            continue;
        }
        if let Some(primary) = locations.last() {
            diagnostic.location.source_path = primary.source_path.clone();
            diagnostic.location.source_row_number = primary.source_row_number;
            diagnostic.location.source_column_number = primary.source_column_number;
        }
        if locations.len() > 1 {
            diagnostic
                .related_locations
                .extend_from_slice(&locations[..locations.len() - 1]);
        }
    }
}
