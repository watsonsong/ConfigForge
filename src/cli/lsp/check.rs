// Copyright (c) 2026 ConfigForge contributors
// SPDX-License-Identifier: Apache-2.0

//! One-shot check for saved workspaces, kept out of the interactive stdio loop.
use super::{symbols::Module, workspace::similar};
use crate::{
    AssetResolver, ConfigForgeError, Diagnostic, DiagnosticSeverity, FrontendRegistry,
    ProjectConfig, ProjectLoader, TargetTags,
};
use std::{fs, path::Path};

pub(in crate::cli) fn check_project(
    path: &Path,
    registry: &FrontendRegistry,
) -> anyhow::Result<bool> {
    let path = path.canonicalize().unwrap_or_else(|_| path.to_owned());
    let diagnostics = check(&path, registry).unwrap_or_else(|e| e.diagnostics());
    let ok = !diagnostics
        .iter()
        .any(|d| d.severity == DiagnosticSeverity::Error);
    println!(
        "{}",
        serde_json::json!({"schema_version":1,"diagnostics":diagnostics})
    );
    Ok(ok)
}

fn check(path: &Path, registry: &FrontendRegistry) -> crate::Result<Vec<Diagnostic>> {
    let (project, audit) = ProjectConfig::inspect_imports(path, ProjectLoader::new(registry))?;
    let meta = project.raw_meta_model();
    let linked = meta
        .link()
        .map_err(crate::meta::meta_diagnostics_to_report)
        .map_err(ConfigForgeError::MetaValidation)?;
    let resolver = AssetResolver::new(&linked, &project.assets)?;
    let mut results = vec![];
    let mut defaults = vec![];
    for file in audit.files {
        let text = fs::read_to_string(&file).map_err(|source| ConfigForgeError::ReadFile {
            path: file.clone(),
            source,
            import_chain: None,
        })?;
        for field in Module::parse(&file, &text, false).schema.asset_fields {
            if let (Some(kind), Some((range, value))) = (field.kind, field.literal)
                && !value.trim().is_empty()
            {
                defaults.push((file.clone(), range, kind, value));
            }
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
    for (target, tags) in targets {
        let mut rows = if project.tables.is_empty() {
            vec![]
        } else {
            crate::build::check_rows(&project, &linked, &tags).unwrap_or_else(|e| e.diagnostics())
        };
        for d in &mut rows {
            if let (Some(root), Some(file)) = (&project.project.input, &mut d.location.source_path)
                && file.is_relative()
            {
                *file = root.join(&*file);
            }
            if let (Some(table), Some(field)) = (&d.location.table, &d.location.field)
                && let Some(en) = enum_at(&meta, table, field)
                && let Some(raw) = &d.current_value
                && !en.values.iter().any(|v| v.name == *raw)
            {
                let mut candidates = en.values.iter().filter(|v| similar(raw, &v.name));
                if let Some(v) = candidates.next()
                    && candidates.next().is_none()
                {
                    d.context.insert("replacement".into(), v.name.clone());
                }
            }
        }
        for (file, range, kind, value) in &defaults {
            let issues = match resolver.resolve_for_target_with_diagnostics(kind, value, &tags) {
                Ok((_, issues)) => issues,
                Err(e) => e.diagnostics(),
            };
            for mut d in issues {
                d.location.source_path = Some(file.clone());
                d.location.source_row_number = Some(range.start.line as usize + 1);
                d.context.insert(
                    "literal_range".into(),
                    serde_json::to_string(range).unwrap(),
                );
                d.context.insert("asset_kind".into(), kind.clone());
                d.context.insert("asset_input".into(), value.clone());
                rows.push(d);
            }
        }
        for mut issue in rows {
            issue.target = Some(target.clone());
            resolver.advise(&mut issue, &tags, similar);
            results.push(issue);
        }
    }
    Ok(results)
}

fn enum_at<'a>(
    meta: &'a crate::meta::MetaModel,
    table: &str,
    path: &str,
) -> Option<&'a crate::meta::EnumMeta> {
    let mut fields = &meta.table(table)?.fields;
    let mut parts = path.split('.').peekable();
    while let Some(segment) = parts.next() {
        let name = segment.split('[').next()?;
        let field = fields.iter().find(|f| f.name == name)?;
        let ty = field.foreign_key_scalar_type_name();
        if parts.peek().is_none() {
            return meta.enum_meta(ty);
        }
        fields = &meta.struct_meta(ty)?.fields;
    }
    None
}
