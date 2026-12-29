// Copyright (c) 2026 ConfigForge contributors
// SPDX-License-Identifier: Apache-2.0

use std::collections::BTreeSet;

use super::options::validate_export_condition_tags;
use crate::meta::{
    FieldMeta, MetaDiagnostic, MetaDiagnosticCode, MetaModel, PrimitiveFieldType, TableKind,
    TableMeta,
};

pub(super) fn validate_foreign_keys(
    model: &MetaModel,
    table: &TableMeta,
    field_names: &BTreeSet<&str>,
    diagnostics: &mut Vec<MetaDiagnostic>,
) {
    let mut foreign_key_names = BTreeSet::new();
    let mut linked_field_names = BTreeSet::new();
    for foreign_key in table.resolved_foreign_keys() {
        let owner = format!("table `{}` foreign key `{}`", table.name, foreign_key.name);
        if let Some(name) = foreign_key.declared_at.reverse_field()
            && (name.trim().is_empty()
                || table.kind != TableKind::Collection
                || foreign_key
                    .fields
                    .iter()
                    .any(|n| !table.field(n).is_some_and(|f| f.required)))
        {
            diagnostics.push(MetaDiagnostic::new(MetaDiagnosticCode::InvalidForeignKeyDeclaration,
            format!("{owner} reverse_field needs a non-empty name and required CollectionTable source fields")));
        }
        if foreign_key.name.trim().is_empty() {
            diagnostics.push(MetaDiagnostic::new(
                MetaDiagnosticCode::InvalidForeignKeyDeclaration,
                format!("{owner} name must be non-empty"),
            ));
        }
        if !foreign_key_names.insert(foreign_key.name) {
            diagnostics.push(MetaDiagnostic::new(
                MetaDiagnosticCode::InvalidForeignKeyDeclaration,
                format!(
                    "table `{}` foreign key `{}` is defined more than once",
                    table.name, foreign_key.name
                ),
            ));
        }
        validate_export_condition_tags(&owner, foreign_key.export_when, diagnostics);

        if let Some(linked_field) = foreign_key.linked_field {
            if linked_field.trim().is_empty() {
                diagnostics.push(MetaDiagnostic::new(
                    MetaDiagnosticCode::InvalidForeignKeyDeclaration,
                    format!("{owner} linked_field must be non-empty"),
                ));
            }
            if !linked_field_names.insert(linked_field) {
                diagnostics.push(MetaDiagnostic::new(
                    MetaDiagnosticCode::InvalidForeignKeyDeclaration,
                    format!(
                        "table `{}` foreign key linked_field `{}` is defined more than once",
                        table.name, linked_field
                    ),
                ));
            }
            if field_names.contains(linked_field) {
                diagnostics.push(MetaDiagnostic::new(
                    MetaDiagnosticCode::InvalidForeignKeyDeclaration,
                    format!(
                        "{owner} linked_field `{linked_field}` conflicts with source field of the same name"
                    ),
                ));
            }
            if table
                .fragments
                .iter()
                .any(|fragment| fragment.name == linked_field)
            {
                diagnostics.push(MetaDiagnostic::new(
                    MetaDiagnosticCode::InvalidForeignKeyDeclaration,
                    format!(
                        "{owner} linked_field `{linked_field}` conflicts with fragment of the same name"
                    ),
                ));
            }
        }

        if foreign_key.fields.is_empty() {
            diagnostics.push(MetaDiagnostic::new(
                MetaDiagnosticCode::InvalidForeignKeyDeclaration,
                format!("{owner} must reference at least one source field"),
            ));
        }

        let mut source_field_names = BTreeSet::new();
        for field_name in &foreign_key.fields {
            if field_name.contains('.') {
                diagnostics.push(MetaDiagnostic::new(
                    MetaDiagnosticCode::UnsupportedFeature,
                    format!("{owner} references `{field_name}`, but fragment/nested field foreign keys are not supported"),
                ));
                continue;
            }
            if !source_field_names.insert(*field_name) {
                diagnostics.push(MetaDiagnostic::new(
                    MetaDiagnosticCode::InvalidForeignKeyDeclaration,
                    format!("{owner} references source field `{field_name}` more than once"),
                ));
            }
            if !field_names.contains(field_name) {
                diagnostics.push(MetaDiagnostic::new(
                    MetaDiagnosticCode::MissingFieldReference,
                    format!("{owner} references unknown source field `{field_name}`"),
                ));
            }
        }

        validate_target(model, &owner, &table.fields, &foreign_key, diagnostics);
    }
}

pub(super) fn validate_struct_keys(
    model: &MetaModel,
    structure: &crate::meta::StructMeta,
    names: &BTreeSet<&str>,
    diagnostics: &mut Vec<MetaDiagnostic>,
) {
    let mut seen = BTreeSet::new();
    let mut helpers = BTreeSet::new();
    for raw in &structure.foreign_keys {
        let base = raw.target(
            raw.target_table.as_deref().unwrap_or_default(),
            raw.target_index.as_deref(),
        );
        let fk = base.resolve(&structure.fields);
        let owner = format!("struct {} foreign key {}", structure.name, fk.name);
        let invalid = |reason: &str| {
            MetaDiagnostic::new(
                MetaDiagnosticCode::InvalidForeignKeyDeclaration,
                format!("{owner}: {reason}"),
            )
        };
        validate_export_condition_tags(&owner, fk.export_when, diagnostics);
        let helper = fk.linked_field.unwrap_or(fk.name);
        if fk.name.trim().is_empty()
            || !seen.insert(raw.name.as_str())
            || helper.trim().is_empty()
            || !helpers.insert(helper.to_owned())
            || names.contains(helper)
        {
            diagnostics.push(invalid(
                "expected unique non-empty relation and lookup names without member conflicts",
            ));
        }
        if fk.fields.len() < 2 || fk.fields.iter().collect::<BTreeSet<_>>().len() != fk.fields.len()
        {
            diagnostics.push(invalid("expected at least two distinct scalar members"));
        }
        for name in &fk.fields {
            if !structure.fields.iter().any(|f| {
                f.name == *name && crate::meta::list_element_type_name(&f.field_type).is_none()
            }) {
                diagnostics.push(invalid(&format!("unknown or non-scalar member {name}")));
            }
        }
        match (&raw.target_table, &raw.discriminator, &raw.cases) {
            (Some(_), None, None) => {
                validate_target(model, &owner, &structure.fields, &fk, diagnostics)
            }
            (None, Some(name), Some(cases)) if !cases.is_empty() && raw.target_index.is_none() => {
                let tag = structure
                    .fields
                    .iter()
                    .find(|f| f.name == *name && f.required);
                let mut values = BTreeSet::new();
                for case in cases {
                    let value = match (tag.map(|f| f.field_type.as_str()), case.get("value")) {
                        (
                            Some("int" | "uint" | "int32" | "uint32" | "int64" | "uint64" | "i64"),
                            Some(crate::ConfigValue::Integer(n)),
                        ) => n.to_string(),
                        (Some("string"), Some(crate::ConfigValue::String(s))) => s.clone(),
                        (Some(ty), Some(crate::ConfigValue::String(s)))
                            if model
                                .enum_meta(ty)
                                .is_some_and(|e| e.values.iter().any(|v| v.name == *s)) =>
                        {
                            s.clone()
                        }
                        _ => {
                            diagnostics.push(invalid(
                                "each case must match a required sibling discriminator",
                            ));
                            continue;
                        }
                    };
                    if !values.insert(value.clone()) {
                        diagnostics.push(invalid("duplicate discriminator value"));
                    }
                    if case.keys().any(|k| {
                        !matches!(
                            k.as_str(),
                            "value"
                                | "target_table"
                                | "target_index"
                                | "requires"
                                | "excludes"
                                | "target_when"
                        )
                    }) || case.get("target_index").is_some_and(|v| !v.is_str())
                    {
                        diagnostics.push(invalid("invalid case parameters"));
                    }
                    let target = raw.target(
                        case.get("target_table")
                            .and_then(crate::ConfigValue::as_str)
                            .unwrap_or_default(),
                        case.get("target_index")
                            .and_then(crate::ConfigValue::as_str),
                    );
                    validate_target(
                        model,
                        &format!("{owner} case {value}"),
                        &structure.fields,
                        &target.resolve(&structure.fields),
                        diagnostics,
                    );
                }
            }
            _ => diagnostics.push(invalid(
                "specify either a fixed target or a discriminator with nonempty cases",
            )),
        }
    }
}

fn validate_target(
    model: &MetaModel,
    owner: &str,
    source_fields: &[FieldMeta],
    foreign_key: &crate::meta::ResolvedForeignKeyMeta<'_>,
    diagnostics: &mut Vec<MetaDiagnostic>,
) {
    if foreign_key.target_table.trim().is_empty() {
        diagnostics.push(MetaDiagnostic::new(
            MetaDiagnosticCode::InvalidForeignKeyDeclaration,
            format!("{owner} target_table must be non-empty"),
        ));
        return;
    }

    let Some(target_table) = model.table(foreign_key.target_table) else {
        diagnostics.push(MetaDiagnostic::new(
            MetaDiagnosticCode::InvalidForeignKeyDeclaration,
            format!(
                "{owner} references unknown target table `{}`",
                foreign_key.target_table
            ),
        ));
        return;
    };
    if target_table.kind != TableKind::Collection {
        diagnostics.push(MetaDiagnostic::new(
                MetaDiagnosticCode::UnsupportedFeature,
                format!("{owner} uses ObjectTable `{}` as target, but foreign key targets must be CollectionTable indexes", target_table.name),
            ));
    }

    let target_index = if let Some(target_index_name) = foreign_key.target_index {
        match target_table.index(target_index_name) {
            Some(index) => Some(index),
            None => {
                diagnostics.push(MetaDiagnostic::new(
                    MetaDiagnosticCode::InvalidForeignKeyDeclaration,
                    format!(
                        "{owner} references unknown target index `{}.{}`",
                        target_table.name, target_index_name
                    ),
                ));
                None
            }
        }
    } else {
        match target_table.primary_index() {
            Some(index) => Some(index),
            None => {
                diagnostics.push(MetaDiagnostic::new(
                        MetaDiagnosticCode::InvalidForeignKeyDeclaration,
                        format!(
                            "{owner} omits `target_index`, but target table `{}` has no primary index; configure a primary index or specify `target_index`",
                            target_table.name
                        ),
                    ));
                None
            }
        }
    };

    let Some(target_index) = target_index else {
        return;
    };
    if !(target_index.unique || target_index.primary) {
        diagnostics.push(MetaDiagnostic::new(
            MetaDiagnosticCode::InvalidForeignKeyDeclaration,
            format!(
                "{owner} references target index `{}.{}` which is not unique",
                target_table.name, target_index.name
            ),
        ));
    }
    if foreign_key.is_field_level() && target_index.fields.len() != 1 {
        diagnostics.push(MetaDiagnostic::new(
                MetaDiagnosticCode::InvalidForeignKeyDeclaration,
                format!(
                    "{owner} references composite index `{}.{}`; field-level foreign key only supports single-field index, use [[tables.foreign_keys]] for composite keys",
                    target_table.name, target_index.name
                ),
            ));
    }
    if foreign_key.fields.len() != target_index.fields.len() {
        diagnostics.push(MetaDiagnostic::new(
            MetaDiagnosticCode::InvalidForeignKeyDeclaration,
            format!(
                "{owner} has {} source fields but target index `{}.{}` has {} fields",
                foreign_key.fields.len(),
                target_table.name,
                target_index.name,
                target_index.fields.len()
            ),
        ));
        return;
    }

    for (source_field_name, target_field_name) in foreign_key
        .fields
        .iter()
        .zip(target_index.fields.iter().map(String::as_str))
    {
        let Some(source_field) = source_fields.iter().find(|f| f.name == *source_field_name) else {
            continue;
        };
        let Some(target_field) = target_table.field(target_field_name) else {
            continue;
        };
        if !foreign_key_field_types_compatible(model, source_field, target_field) {
            diagnostics.push(MetaDiagnostic::new(
                    MetaDiagnosticCode::InvalidForeignKeyDeclaration,
                    format!(
                        "{owner} source field `{}` type `{}` is incompatible with target field `{}.{}` type `{}`",
                        source_field.name,
                        source_field.field_type,
                        target_table.name,
                        target_field.name,
                        target_field.field_type
                    ),
                ));
        }
    }
}

fn foreign_key_field_types_compatible(
    model: &MetaModel,
    source: &FieldMeta,
    target: &FieldMeta,
) -> bool {
    let source_primitive = PrimitiveFieldType::parse(source.foreign_key_scalar_type_name());
    match (source_primitive, target.primitive_type()) {
        (Some(source), Some(target)) => return source == target,
        (Some(_), None) | (None, Some(_)) => return false,
        (None, None) => {}
    }
    let source_type = source.foreign_key_scalar_type_name();
    let target_type = target.field_type.as_str();
    if model.enum_meta(source_type).is_some() || model.enum_meta(target_type).is_some() {
        return source_type == target_type
            && model.enum_meta(source_type).is_some()
            && model.enum_meta(target_type).is_some();
    }
    false
}
