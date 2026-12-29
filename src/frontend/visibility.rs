// Copyright (c) 2026 ConfigForge contributors
// SPDX-License-Identifier: Apache-2.0

//! Resolve names before merging, at the declaration site (never on expanded copies).
use super::graph::Module;
use crate::{
    ConfigForgeError, ConfigValue, Diagnostic, DiagnosticLocation, DiagnosticSeverity, Result,
    diagnostic::code::CF_PROJECT_INVALID_CONFIG,
    meta::{FieldMeta, ValidatorMeta},
};
use std::{
    collections::HashMap,
    path::{Path, PathBuf},
};

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
enum Space {
    Type,
    Table,
    Asset,
}

struct Definition {
    owner: usize,
    key: String,
}

fn location(module: &Module, key: &str) -> DiagnosticLocation {
    module
        .config
        .declaration_sources
        .get(key)
        .and_then(|items| items.first())
        .cloned()
        .unwrap_or_else(|| DiagnosticLocation {
            source_path: Some(module.path.clone()),
            ..Default::default()
        })
}

fn relative(from: &Path, to: &Path) -> PathBuf {
    let mut base = from.parent();
    let mut path = PathBuf::new();
    while let Some(dir) = base {
        if let Ok(rest) = to.strip_prefix(dir) {
            return path.join(rest);
        }
        path.push("..");
        base = dir.parent();
    }
    to.to_owned()
}

pub(super) fn check(nodes: &[Module]) -> Result<()> {
    if nodes.len() < 2 {
        return Ok(());
    }
    let mut symbols = HashMap::new();
    for (owner, module) in nodes.iter().enumerate() {
        let mut add = |space, name: &str, category: &str| {
            // Duplicate definitions are diagnosed by the existing linker.
            symbols
                .entry((space, name.to_owned()))
                .and_modify(|slot| *slot = None)
                .or_insert(Some(Definition {
                    owner,
                    key: format!("{category}/{name}"),
                }));
        };
        let c = &module.config;
        for d in &c.enums {
            add(Space::Type, &d.name, "enums")
        }
        for d in &c.structs {
            add(Space::Type, &d.name, "structs")
        }
        for d in &c.tables {
            add(Space::Table, &d.name, "tables")
        }
        for d in &c.asset_kinds {
            add(Space::Asset, &d.name, "asset_kinds")
        }
    }
    let mut errors = Vec::new();
    for (id, module) in nodes.iter().enumerate() {
        references(&module.config, &mut |space, name, key| {
            let Some(Some(def)) = symbols.get(&(space, name.to_owned())) else {
                return;
            };
            if def.owner == id || module.imports.contains(&def.owner) {
                return;
            }
            let target = &nodes[def.owner];
            let import = relative(&module.path, &target.path);
            let mut d = Diagnostic::new(
                CF_PROJECT_INVALID_CONFIG,
                DiagnosticSeverity::Error,
                format!(
                    "{}: {key} references `{name}` without a direct import of `{}`",
                    module.path.display(),
                    import.display()
                ),
                location(module, key),
            )
            .with_source("project.imports")
            .with_domain("project")
            .with_hint(format!(
                "Add `{}` to the imports of `{}`.",
                import.display(),
                module.path.display()
            ));
            d.related_locations.push(location(target, &def.key));
            errors.push(d);
        });
    }
    if errors.is_empty() {
        Ok(())
    } else {
        Err(ConfigForgeError::from_diagnostics(errors))
    }
}

type Visit<'a> = dyn FnMut(Space, &str, &str) + 'a;

pub(crate) fn type_references(c: &super::ProjectConfig, mut visit: impl FnMut(&str, &str)) {
    references(c, &mut |space, name, key| {
        if space == Space::Type && crate::PrimitiveFieldType::parse(name).is_none() {
            visit(name, key);
        }
    });
}

fn references(c: &super::ProjectConfig, visit: &mut Visit<'_>) {
    for asset in &c.asset_kinds {
        if let Some(parent) = &asset.extends {
            visit(
                Space::Asset,
                parent,
                &format!("asset_kinds/{}/extends", asset.name),
            )
        }
    }
    for s in &c.structs {
        let key = format!("structs/{}", s.name);
        fields(&s.fields, &key, visit);
        for (i, fk) in s.foreign_keys.iter().enumerate() {
            let key = format!("{key}/foreign_keys/{i}");
            if let Some(table) = &fk.target_table {
                visit(Space::Table, table, &key)
            }
            for case in fk.cases.iter().flatten() {
                if let Some(table) = case.get("target_table").and_then(ConfigValue::as_str) {
                    visit(Space::Table, table, &key)
                }
            }
        }
    }
    for table in &c.tables {
        let key = format!("tables/{}", table.name);
        fields(&table.fields, &key, visit);
        validators(&table.validators, &key, visit);
        for (i, fk) in table.foreign_keys.iter().enumerate() {
            let key = format!("{key}/foreign_keys/{i}");
            visit(Space::Table, &fk.target_table, &key)
        }
        for fragment in &table.fragments {
            let key = format!("{key}/fragments/{}", fragment.name);
            if let Some(ty) = &fragment.type_name {
                visit(Space::Type, ty, &format!("{key}/type"))
            }
            fields(&fragment.fields, &key, visit);
        }
    }
}

fn fields(fields: &[FieldMeta], parent: &str, visit: &mut Visit<'_>) {
    for field in fields {
        let key = format!("{parent}/fields/{}", field.name);
        visit(
            Space::Type,
            field.foreign_key_scalar_type_name(),
            &format!("{key}/type"),
        );
        if let Some(asset) = &field.asset_kind {
            visit(Space::Asset, asset, &format!("{key}/asset_kind"))
        }
        if let Some(fk) = &field.foreign_key {
            visit(
                Space::Table,
                &fk.target_table,
                &format!("{key}/foreign_key"),
            )
        }
        validators(&field.validators, &key, visit);
    }
}

fn validators(rules: &[ValidatorMeta], key: &str, visit: &mut Visit<'_>) {
    for (i, rule) in rules
        .iter()
        .enumerate()
        .filter(|(_, rule)| rule.kind == "foreign_key")
    {
        let key = &format!("{key}/validators/{i}");
        if let Some(table) = rule
            .params
            .get("target_table")
            .and_then(ConfigValue::as_str)
        {
            visit(Space::Table, table, key)
        }
        if let Some(cases) = rule.params.get("cases").and_then(ConfigValue::as_array) {
            for case in cases {
                if let Some(table) = case.get("target_table").and_then(ConfigValue::as_str) {
                    visit(Space::Table, table, key)
                }
            }
        }
    }
}
