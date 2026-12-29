// Copyright (c) 2026 ConfigForge contributors
// SPDX-License-Identifier: Apache-2.0

//! Saved cell coordinates and bindings for the VS Code data providers.
pub(super) mod rename;
mod schema;
use super::{members::Space, symbols::Module};
use crate::{
    AssetResolver, DataLoader, FrontendRegistry, ProjectConfig, ProjectLoader, SourceReadPlan,
    TargetTags,
};
use serde_json::json;
use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    path::Path,
};

pub(in crate::cli) fn index_data(path: &Path, registry: &FrontendRegistry) -> anyhow::Result<bool> {
    let entry = path.canonicalize()?;
    let (project, audit) = ProjectConfig::inspect_imports(&entry, ProjectLoader::new(registry))?;
    let meta = project.raw_meta_model();
    let linked = meta
        .link()
        .map_err(crate::meta::meta_diagnostics_to_report)
        .map_err(crate::ConfigForgeError::MetaValidation)?;
    let resolver = AssetResolver::new(&linked, &project.assets)?;
    let mut declarations = vec![];
    let mut literals = vec![];
    let schema_files = &audit.files;
    let mut properties = vec![];
    for file in schema_files {
        let module = Module::parse(file, &fs::read_to_string(file)?, false);
        for (ty, value, range) in module.schema.enum_literals {
            if meta.enum_meta(&ty).is_some() {
                literals.push(json!({"type":ty,"value":value,"file":file,"range":range}));
            }
        }
        for site in module.schema.sites {
            if site.declaration
                && let Space::Field(owner) = site.space
                && let Some(name) = owner.strip_prefix("structs/")
                && let Some(range) = site.range
            {
                properties.push(json!({"owner":name,"value":site.name,"file":file,"range":range}));
            }
        }
        for (ty, value, range) in module.enum_values {
            let description = meta
                .enum_meta(&ty)
                .and_then(|e| e.values.iter().find(|v| v.name == value))
                .and_then(|v| v.desc.as_deref());
            declarations.push(json!({"type":ty,"value":value,"file":file,"range":range,
                "description":description}));
        }
    }
    // Keep descriptions and inherited policies out of per-row payloads.
    let mut descriptions = BTreeMap::new();
    for table in &meta.tables {
        let fields = table
            .fields
            .iter()
            .filter_map(|f| f.desc.as_ref().map(|desc| (&f.name, desc)))
            .collect::<BTreeMap<_, _>>();
        if !fields.is_empty() {
            descriptions.insert(&table.name, fields);
        }
    }
    let mut policies = BTreeMap::new();
    for kind in &meta.asset_kinds {
        if let Some(k) = resolver.effective_kind(&kind.name) {
            let roots = project
                .assets
                .search_paths
                .iter()
                .filter(|s| k.search_paths.is_empty() || k.search_paths.contains(&s.name))
                .map(|s| json!({"root":s.root,"mount":s.mount}))
                .collect::<Vec<_>>();
            policies.insert(&kind.name,json!({
                "roots":roots,"baseDirs":k.base_dirs,"pathStyle":k.path_style,
                "wrappers":k.strip_wrappers,"objectSeparator":k.object_separator,
                "extensions":k.extensions,"sidecars":k.require_sidecars,
                "caseSensitive":k.case_sensitive.or(project.assets.case_sensitive).unwrap_or(false),
                "required":k.require_existing.or(project.assets.require_existing).unwrap_or(false)
            }));
        }
    }
    let mut targets = project
        .targets
        .iter()
        .map(|t| (t.name.clone(), t.target_tags()))
        .collect::<Vec<_>>();
    if targets.is_empty() {
        targets.push(("default".into(), TargetTags::empty()));
    }
    let mut views = vec![];
    if let Some(input) = &project.project.input {
        for (name, tags) in targets {
            let (relations, bindings) = schema::relations(&meta, &tags);
            let plan = SourceReadPlan::from_tables(
                meta.tables.iter().filter(|t| t.is_exported_for(&tags)),
                Some(&tags),
            )?;
            let data = DataLoader::new(input).read_sources(&plan)?.into_data_set();
            let mut rows = vec![];
            let mut assets = BTreeMap::new();
            for f in meta.structs.iter().flat_map(|s| &s.fields) {
                if let Some(kind) = f.asset_kind.as_deref() {
                    assets
                        .entry(kind)
                        .or_insert_with(|| catalog(&project, &resolver, kind, &tags));
                }
            }
            for table in &data.tables {
                let Some(schema) = meta.table(&table.name) else {
                    continue;
                };
                for (i, row) in table.rows.iter().enumerate() {
                    if schema.row_export.as_ref().is_some_and(|policy| {
                        !policy.matches(&tags, |key| row.get(key).map(String::as_str))
                    }) {
                        continue;
                    }
                    let mut cells = vec![];
                    for (field, value) in row {
                        let Some(source) = table.cell_source(i, field) else {
                            continue;
                        };
                        let f = schema.field(field);
                        let ty = f
                            .and_then(|f| meta.enum_meta(&f.field_type))
                            .map(|e| &e.name);
                        let kind = f.and_then(|f| f.asset_kind.as_deref());
                        if let Some(kind) = kind {
                            let catalog = assets
                                .entry(kind)
                                .or_insert_with(|| catalog(&project, &resolver, kind, &tags));
                            if !value.is_empty()
                                && !catalog.contains_key(value)
                                && let Ok(r) = resolver.resolve_for_target(kind, value, &tags)
                                && r.resolved_filesystem_path.is_file()
                            {
                                catalog.insert(value.clone(), r.resolved_filesystem_path);
                            }
                        }
                        if let Some(field) = f
                            && (crate::meta::list_element_type_name(&field.field_type).is_some()
                                || meta.struct_meta(&field.field_type).is_some())
                            && let Ok(nested) = serde_json::from_str(value)
                        {
                            nested_assets(&meta, field, &nested, &mut |kind, raw| {
                                if let Some(catalog) = assets.get_mut(kind)
                                    && !catalog.contains_key(raw)
                                    && let Ok(r) = resolver.resolve_for_target(kind, raw, &tags)
                                    && r.resolved_filesystem_path.is_file()
                                {
                                    catalog.insert(raw.to_owned(), r.resolved_filesystem_path);
                                }
                            });
                        }
                        cells.push(json!({"field":field,"value":value,"type":ty,"kind":kind,
                            "file":input.join(&source.source_path),"sheet":source.source_sheet,
                            "row":source.source_row_number,"column":source.source_column_number}));
                    }
                    rows.push(json!({"table":table.name,"cells":cells}));
                }
            }
            views.push(json!({"name":name,"relations":relations,"bindingPlan":bindings,"rows":rows,"assets":assets}));
        }
    }
    println!(
        "{}",
        json!({"schema_version":1,"declarations":declarations,"views":views,
            "descriptions":descriptions,"policies":policies,"shapes":schema::shapes(&meta),
            "properties":properties,"literals":literals,"schemaFiles":schema_files})
    );
    Ok(true)
}

// Resolve actual nested spellings even when the bounded completion catalog
// omitted the file or listed it with a different extension policy.
fn nested_assets(
    meta: &crate::meta::MetaModel,
    field: &crate::meta::FieldMeta,
    value: &serde_json::Value,
    visit: &mut impl FnMut(&str, &str),
) {
    let ty = field.foreign_key_scalar_type_name();
    let mut element = |value: &serde_json::Value| {
        if let Some(kind) = field.asset_kind.as_deref()
            && let Some(raw) = value.as_str().filter(|s| !s.is_empty())
        {
            visit(kind, raw);
        } else if let Some(shape) = meta.struct_meta(ty)
            && let Some(object) = value.as_object()
        {
            for member in &shape.fields {
                if let Some(child) = object.get(&member.name) {
                    nested_assets(meta, member, child, visit);
                }
            }
        }
    };
    if crate::meta::list_element_type_name(&field.field_type).is_some() {
        if let Some(items) = value.as_array() {
            items.iter().for_each(element);
        }
    } else {
        element(value);
    }
}

// Bound directory traversal and resolve every spelling through the actual target rules.
fn catalog(
    project: &ProjectConfig,
    resolver: &AssetResolver,
    kind: &str,
    tags: &TargetTags,
) -> BTreeMap<String, std::path::PathBuf> {
    let mut result = BTreeMap::new();
    let Some(k) = resolver.effective_kind(kind) else {
        return result;
    };
    let mut budget = 4096usize;
    for search in &project.assets.search_paths {
        if !k.search_paths.contains(&search.name) {
            continue;
        }
        let mut dirs = vec![search.root.clone()];
        while let Some(dir) = dirs.pop() {
            let Ok(entries) = fs::read_dir(dir) else {
                continue;
            };
            let mut paths = BTreeSet::new();
            for entry in entries.flatten() {
                if budget == 0 {
                    break;
                }
                budget -= 1;
                if entry.file_name().to_string_lossy().starts_with('.') {
                    continue;
                }
                let Ok(ty) = entry.file_type() else { continue };
                if ty.is_dir() {
                    dirs.push(entry.path());
                }
                if ty.is_file() {
                    paths.insert(entry.path());
                }
            }
            for file in paths {
                let Ok(relative) = file.strip_prefix(&search.root) else {
                    continue;
                };
                for raw in [relative.to_path_buf(), relative.with_extension("")] {
                    let value = raw.to_string_lossy().replace('\\', "/");
                    if let Ok(r) = resolver.resolve_for_target(kind, &value, tags)
                        && r.resolved_filesystem_path == file
                    {
                        result.insert(value, file.clone());
                        break;
                    }
                }
            }
            if budget == 0 {
                return result;
            }
        }
    }
    result
}
