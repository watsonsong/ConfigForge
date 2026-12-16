// Copyright (c) 2026 ConfigForge contributors
// SPDX-License-Identifier: Apache-2.0

use std::collections::BTreeSet;

use crate::meta::{
    DeclarationSources, MetaDiagnostic, MetaDiagnosticCode, MetaModel, PrimitiveFieldType,
    enrich_diagnostics,
};

pub(super) fn validate_unique_names(model: &MetaModel, diagnostics: &mut Vec<MetaDiagnostic>) {
    validate_names(
        model.tables.iter().map(|table| table.name.as_str()),
        MetaDiagnosticCode::DuplicateTableName,
        "table",
        Some((&model.declaration_sources, "tables")),
        diagnostics,
    );
    validate_names(
        model.enums.iter().map(|enum_meta| enum_meta.name.as_str()),
        MetaDiagnosticCode::DuplicateEnumName,
        "enum",
        Some((&model.declaration_sources, "enums")),
        diagnostics,
    );
    validate_names(
        model
            .structs
            .iter()
            .map(|struct_meta| struct_meta.name.as_str()),
        MetaDiagnosticCode::DuplicateStructName,
        "struct",
        Some((&model.declaration_sources, "structs")),
        diagnostics,
    );
    validate_names(
        model
            .asset_kinds
            .iter()
            .map(|asset_kind| asset_kind.name.as_str()),
        MetaDiagnosticCode::DuplicateAssetKindName,
        "asset kind",
        Some((&model.declaration_sources, "asset_kinds")),
        diagnostics,
    );
    validate_type_namespace_names(model, diagnostics);
}

fn validate_type_namespace_names(model: &MetaModel, diagnostics: &mut Vec<MetaDiagnostic>) {
    let enum_names = model
        .enums
        .iter()
        .map(|enum_meta| enum_meta.name.as_str())
        .collect::<BTreeSet<_>>();
    for struct_meta in &model.structs {
        if enum_names.contains(struct_meta.name.as_str()) {
            diagnostics.push(MetaDiagnostic::new(
                MetaDiagnosticCode::DuplicateTypeName,
                format!(
                    "type `{}` is defined as both enum and struct",
                    struct_meta.name
                ),
            ));
        }
    }

    for type_name in model
        .enums
        .iter()
        .map(|enum_meta| enum_meta.name.as_str())
        .chain(
            model
                .structs
                .iter()
                .map(|struct_meta| struct_meta.name.as_str()),
        )
    {
        if PrimitiveFieldType::parse(type_name).is_some() {
            diagnostics.push(MetaDiagnostic::new(
                MetaDiagnosticCode::ReservedTypeName,
                format!("custom type `{type_name}` conflicts with a primitive field type"),
            ));
        }
        if matches!(type_name, "MetaModel" | "LinkedMetaModel") {
            diagnostics.push(MetaDiagnostic::new(
                MetaDiagnosticCode::ReservedTypeName,
                format!("custom type `{type_name}` conflicts with an internal meta model type"),
            ));
        }
    }
}

pub(super) fn validate_names<'a>(
    names: impl Iterator<Item = &'a str>,
    code: MetaDiagnosticCode,
    kind: &str,
    sources: Option<(&DeclarationSources, &str)>,
    diagnostics: &mut Vec<MetaDiagnostic>,
) {
    let mut seen = BTreeSet::new();
    for name in names {
        if !seen.insert(name) {
            let mut diagnostic = MetaDiagnostic::new(
                code,
                format!("{} `{}` is defined more than once", kind, name),
            );
            if kind == "table" {
                diagnostic.location.table = Some(name.to_owned());
            }
            if let Some((sources, category)) = sources {
                enrich_diagnostics(
                    sources,
                    &format!("{category}/{name}"),
                    std::slice::from_mut(&mut diagnostic),
                );
            }
            diagnostics.push(diagnostic);
        }
    }
}
