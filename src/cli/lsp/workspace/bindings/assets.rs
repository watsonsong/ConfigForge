// Copyright (c) 2026 ConfigForge contributors
// SPDX-License-Identifier: Apache-2.0

use super::super::{Document, Module, path};
use super::{Bindings, Space, Uri, Workspace};
use crate::cli::lsp::members::AssetField;
use crate::{
    EffectiveAssetKind,
    meta::{AssetExtensionPolicy, AssetPathStyle},
};
use lsp_types::Range;
use std::collections::{HashMap, HashSet};

pub(in crate::cli::lsp::workspace) struct Finding {
    pub range: Range,
    pub message: String,
    pub fixes: Vec<(String, Range, String)>,
}

impl Finding {
    fn new(range: Range, message: String) -> Self {
        Self {
            range,
            message,
            fixes: vec![],
        }
    }
}

impl Workspace {
    pub(in crate::cli::lsp::workspace) fn asset_checks(
        &self,
        uri: &Uri,
        edit: Option<(&Document, Range)>,
    ) -> Vec<Finding> {
        let module = &self.modules[uri];
        let schema = &module.schema;
        if schema.asset_fields.is_empty() && schema.inheritance.is_empty() {
            return vec![];
        }
        let files = self.component(uri);
        let graph = self.lookup(&files, None);
        let visible = graph.declarations(self, uri, &Space::Asset, None);
        let mut result = vec![];
        for (range, child) in &schema.inheritance {
            let Some(parent) = schema.assets.get(child).and_then(|a| a.extends.as_ref()) else {
                continue;
            };
            if child != parent && self.asset_chain(&graph, uri, parent, Some(child)).is_err() {
                result.push(Finding::new(
                    *range,
                    format!("Asset inheritance cycle through '{child}' and '{parent}'"),
                ));
            }
        }
        let mut paths = HashMap::new();
        for file in &files {
            if let Some(m) = self.get(file) {
                for p in &m.schema.paths {
                    paths
                        .entry(&p.name)
                        .and_modify(|v| *v = None)
                        .or_insert(Some(p));
                }
            }
        }
        for field in &schema.asset_fields {
            let doc = edit.and_then(|(doc, selection)| {
                let intersects = |r: Range| r.start <= selection.end && selection.start <= r.end;
                (intersects(field.range)
                    || field
                        .literal
                        .as_ref()
                        .is_some_and(|(range, _)| intersects(*range)))
                .then_some(doc)
            });
            if field.ty != "asset"
                && crate::meta::list_element_type_name(&field.ty) != Some("asset")
            {
                let mut finding = Finding::new(
                    field.range,
                    format!(
                        "Field '{}' declares asset_kind but has type '{}'; expected asset",
                        field.name, field.ty
                    ),
                );
                if doc.is_some() && !field.ty.contains(['[', '<']) {
                    finding.fixes.push((
                        "Change field type to asset".into(),
                        field.range,
                        "asset".into(),
                    ));
                }
                result.push(finding);
                continue;
            }
            let Some(kind) = &field.kind else {
                let mut finding = Finding::new(
                    field.range,
                    format!("Asset field '{}' requires asset_kind", field.name),
                );
                if let Some(doc) = doc {
                    for (name, binding) in &visible {
                        if binding.is_some()
                            && matches!(self.asset_chain(&graph, uri, name, None), Ok(Some(_)))
                            && let Some((range, edit)) = add_kind(uri, doc, field, name)
                        {
                            finding
                                .fixes
                                .push((format!("Use asset kind {name}"), range, edit));
                        }
                    }
                }
                result.push(finding);
                continue;
            };
            let Some((range, value)) = &field.literal else {
                continue;
            };
            if value.trim().is_empty() {
                continue;
            }
            let Ok(Some(effective)) = self.asset_chain(&graph, uri, kind, None) else {
                continue;
            };
            let selected = if effective.search_paths.is_empty() {
                paths.values().copied().collect::<Option<Vec<_>>>()
            } else {
                effective
                    .search_paths
                    .iter()
                    .map(|name| paths.get(name).copied().flatten())
                    .collect()
            };
            let Some(selected) = selected else { continue };
            let mounts = selected
                .iter()
                .filter_map(|p| p.mount.as_deref())
                .collect::<Vec<_>>();
            if let Err(error) = effective.check_literal(value, &mounts) {
                let mut finding = Finding::new(
                    *range,
                    format!("Invalid asset default for '{}': {error}", field.name),
                );
                if let Some(doc) = doc
                    && effective.path_style == AssetPathStyle::Relative
                    && effective.extension_policy == AssetExtensionPolicy::Forbidden
                    && let Some((base, ext)) = value.rsplit_once('.')
                    && !ext.contains(['/', '\\'])
                    && effective.check_literal(base, &mounts).is_ok()
                    && let (Some(file), Some(start), Some(end)) =
                        (path(uri), doc.offset(range.start), doc.offset(range.end))
                    && Module::parse(
                        &file,
                        &format!("{}{base}{}", &doc.text[..start], &doc.text[end..]),
                        doc.cfs,
                    )
                    .schema
                    .asset_fields
                    .iter()
                    .any(|f| {
                        f.literal
                            .as_ref()
                            .is_some_and(|(r, value)| r.start == range.start && value == base)
                    })
                {
                    finding.fixes.push((
                        "Remove forbidden asset extension".into(),
                        *range,
                        base.to_string(),
                    ));
                }
                result.push(finding);
            }
        }
        result
    }

    // Follow each extends edge from its own file. Missing and ambiguous names
    // already have diagnostics at their use sites.
    fn asset_chain(
        &self,
        graph: &Bindings<'_>,
        uri: &Uri,
        name: &str,
        origin: Option<&str>,
    ) -> Result<Option<EffectiveAssetKind>, ()> {
        let mut chain = vec![];
        let mut file = uri;
        let mut current = name;
        let mut seen = HashSet::new();
        loop {
            let Some(Some((owner, _))) = graph
                .declarations(self, file, &Space::Asset, Some(current))
                .remove(current)
            else {
                return Ok(None);
            };
            if !seen.insert((owner, current)) {
                return if origin.is_none() { Err(()) } else { Ok(None) };
            }
            if owner == uri && origin == Some(current) {
                return Err(());
            }
            let asset = &self.modules[owner].schema.assets[current];
            chain.push(asset);
            let Some(parent) = asset.extends.as_deref() else {
                break;
            };
            current = parent;
            file = owner;
        }
        let mut kinds = chain.into_iter().rev();
        let mut effective = EffectiveAssetKind::from_raw(kinds.next().unwrap());
        for child in kinds {
            effective.apply_child(child)
        }
        Ok(Some(effective))
    }
}

// Try a local insertion appropriate to the existing mapping. Only return
// edits that round-trip through the actual frontend at the intended field.
fn add_kind(uri: &Uri, doc: &Document, field: &AssetField, name: &str) -> Option<(Range, String)> {
    let file = path(uri)?;
    let start = doc.offset(field.range.start)?;
    let prefix = &doc.text[..start];
    let quoted = prefix.ends_with(['"', '\'']);

    let mut point = field.range.end;
    point.character += u32::from(quoted);
    let insert = Range::new(point, point);
    let value = serde_json::to_string(name).ok()?;
    let eol = if doc.text.contains("\r\n") {
        "\r\n"
    } else {
        "\n"
    };
    let mut edits = vec![];
    if doc.cfs {
        let name_start = field.declaration?.start;
        edits.push((
            Range::new(name_start, name_start),
            format!("@asset_kind({value}) "),
        ));
    } else if file.extension()?.eq_ignore_ascii_case("toml") {
        edits.push((insert, format!(", asset_kind = {value}")));
        edits.push((insert, format!("{eol}asset_kind = {value}")));
    } else {
        let line = prefix.rsplit('\n').next()?;
        let indent = &line[..line.len() - line.trim_start().len()];
        edits.push((insert, format!(", asset_kind: {value}")));
        edits.push((insert, format!("{eol}{indent}asset_kind: {value}")));
        let mut first = field.range.start;
        first.character -= u32::from(quoted);
        edits.push((
            Range::new(first, point),
            format!("{{type: asset, asset_kind: {value}}}"),
        ));
    }
    for (range, text) in edits {
        let tail = doc.text.get(doc.offset(range.end)?..)?;
        let candidate = format!("{}{text}{tail}", &doc.text[..doc.offset(range.start)?]);
        let parsed = Module::parse(&file, &candidate, doc.cfs);
        if parsed.schema.asset_fields.iter().any(|f| {
            f.name == field.name
                && f.range.start.line == field.range.start.line
                && f.kind.as_deref() == Some(name)
        }) {
            return Some((range, text));
        }
    }
    None
}
