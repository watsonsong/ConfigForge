// Copyright (c) 2026 ConfigForge contributors
// SPDX-License-Identifier: Apache-2.0

mod asset;
mod default_value;
mod enumeration;
mod field;
mod foreign_key;
mod fragment;
mod index;
mod names;
mod options;
mod source;
mod structure;
mod table;

use crate::meta::{MetaDiagnostic, MetaModel, enrich_diagnostics};
use asset::validate_asset_kinds;
use enumeration::validate_enums;
use names::validate_unique_names;
use structure::validate_struct_meta;
use table::validate_table_meta;

pub fn validate_meta_model(model: &MetaModel) -> Vec<MetaDiagnostic> {
    let mut diagnostics = Vec::new();
    validate_unique_names(model, &mut diagnostics);
    validate_asset_kinds(model, &mut diagnostics);
    validate_enums(model, &mut diagnostics);
    for struct_meta in &model.structs {
        let start = diagnostics.len();
        validate_struct_meta(model, struct_meta, &mut diagnostics);
        enrich_diagnostics(
            &model.declaration_sources,
            &format!("structs/{}", struct_meta.name),
            &mut diagnostics[start..],
        );
    }
    for table in &model.tables {
        let start = diagnostics.len();
        validate_table_meta(model, table, &mut diagnostics);
        for diagnostic in &mut diagnostics[start..] {
            if let Some(field) = &diagnostic.location.field {
                let key = format!("tables/{}/fields/{field}", table.name);
                enrich_diagnostics(
                    &model.declaration_sources,
                    &key,
                    std::slice::from_mut(diagnostic),
                );
            }
            diagnostic
                .location
                .table
                .get_or_insert_with(|| table.name.clone());
        }
        enrich_diagnostics(
            &model.declaration_sources,
            &format!("tables/{}", table.name),
            &mut diagnostics[start..],
        );
    }
    diagnostics.sort();
    diagnostics
}
