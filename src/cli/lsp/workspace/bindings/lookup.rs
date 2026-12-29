// Copyright (c) 2026 ConfigForge contributors
// SPDX-License-Identifier: Apache-2.0

//! Read-only queries tolerate unrelated broken modules. Rename still requires
//! a complete snapshot of the whole connected component.
use super::{Bindings, Module, Position, Site, Space, Uri, Workspace};
use crate::cli::lsp::symbols::Probe;
use lsp_types::CompletionItemKind;
use serde_json::{Value, json};
use std::collections::BTreeMap;

impl Workspace {
    pub(super) fn lookup<'a>(
        &self,
        files: &'a std::collections::BTreeSet<Uri>,
        overlay: Option<(&Uri, &Module)>,
    ) -> Bindings<'a> {
        let modules = files
            .iter()
            .filter_map(|file| {
                let m = match overlay {
                    Some((uri, module)) if uri == file => module,
                    _ => self.get(file)?,
                };
                (!m.invalid).then_some((file, m))
            })
            .collect();
        Bindings::collect(&modules, self)
    }

    pub(in crate::cli::lsp::workspace) fn member_navigation(
        &self,
        method: &str,
        uri: &Uri,
        p: Position,
        include: bool,
    ) -> Option<Value> {
        let files = self.component(uri);
        let graph = self.lookup(&files, None);
        let selected = graph.at(uri, p)?;
        let resolve = |file| {
            graph
                .declarations(self, file, &selected.space, Some(&selected.name))
                .remove(&selected.name)
                .flatten()
        };
        let (owner, d) = resolve(uri)?;
        if method == "textDocument/hover" {
            let text = self
                .get(owner)?
                .schema
                .descriptions
                .get(&(d.space.clone(), d.name.clone()))?;
            return Some(
                json!({"range":selected.range?,"contents":{"kind":"plaintext","value":text}}),
            );
        }
        let declaration = d.range?;
        if method == "textDocument/definition" {
            return Some(json!({"uri":owner,"range":declaration}));
        }
        let mut results = vec![];
        if include {
            results.push(json!({"uri":owner,"range":declaration}));
        }
        let mut visible = BTreeMap::new();
        for &(file, ref site) in &graph.sites {
            if site.declaration || site.space != selected.space || site.name != selected.name {
                continue;
            }
            let Some(range) = site.range else { continue };
            // A primary CFS index also supplies primary_index at the same token.
            if file == owner && range == declaration {
                continue;
            }
            if *visible
                .entry(file)
                .or_insert_with(|| resolve(file).is_some_and(|(u, _)| u == owner))
            {
                results.push(json!({"uri":file,"range":range}));
            }
        }
        Some(Value::Array(results))
    }

    pub(in crate::cli::lsp::workspace) fn member_items(&self, uri: &Uri, probe: &Probe) -> Value {
        let files = self.component(uri);
        let graph = self.lookup(&files, Some((uri, &probe.module)));
        let Some(site) = graph.at(uri, probe.position).filter(|s| !s.declaration) else {
            return json!([]);
        };
        let Some(range) = site.range else {
            return json!([]);
        };
        let (kind, detail) = match &site.space {
            Space::Table => (CompletionItemKind::CLASS, "table".into()),
            Space::Field(owner) => (CompletionItemKind::FIELD, format!("field in {owner}")),
            Space::Relation(owner) => (
                CompletionItemKind::REFERENCE,
                format!("foreign key in {owner}"),
            ),
            Space::Index(table) => (CompletionItemKind::KEYWORD, format!("index in {table}")),
            Space::Asset => (CompletionItemKind::CLASS, "asset kind".into()),
            Space::SearchPath => (CompletionItemKind::FOLDER, "asset search path".into()),
            Space::Type => return json!([]),
        };
        let extending = probe
            .module
            .schema
            .inheritance
            .iter()
            .find(|(r, _)| Some(*r) == site.range);
        let mut items = vec![];
        for (name, binding) in graph.declarations(self, uri, &site.space, None) {
            if binding.is_none_or(|(owner, _)| {
                if !matches!(site.space, Space::Index(_)) {
                    return false;
                }
                let target = if owner == uri {
                    &probe.module
                } else {
                    &self.modules[owner]
                };
                probe
                    .module
                    .schema
                    .target_error(range, &target.schema, &site.space, &name, |ty| {
                        self.same_enum(uri, owner, ty)
                    })
                    .is_some()
            }) || extending.is_some_and(|(_, child)| child == &name)
            {
                continue;
            }
            let text = format!("{}{name}{}", probe.open, probe.close);
            items.push(
                json!({"label":name,"kind":kind,"detail":detail,"insertText":text,
                "textEdit":{"range":probe.replace,"newText":text}}),
            );
        }
        Value::Array(items)
    }
}

pub(super) type Candidates<'a> = BTreeMap<String, Option<(&'a Uri, &'a Site)>>;
impl Bindings<'_> {
    pub(super) fn declarations<'a>(
        &'a self,
        ws: &Workspace,
        uri: &Uri,
        space: &Space,
        only: Option<&str>,
    ) -> Candidates<'a> {
        let direct = |file: &Uri| {
            file == uri
                || ws
                    .edges
                    .get(uri)
                    .is_some_and(|imports| imports.contains(file))
        };
        let mut candidates = BTreeMap::new();
        let scope = if let Some((kind, name)) = space.parent() {
            // Nested struct members follow the declared type through field paths.
            let mut parents = self.sites.iter().filter(|(file, s)| {
                s.declaration
                    && s.name == name
                    && s.space == kind
                    && (kind == Space::Type || direct(file))
            });
            let Some((owner, _)) = parents.next() else {
                return candidates;
            };
            if parents.next().is_some() {
                return candidates;
            }
            Some(*owner)
        } else {
            None
        };
        for (file, d) in &self.sites {
            if !d.declaration || only.is_some_and(|name| name != d.name) {
                continue;
            }
            let implicit = matches!((space,&d.space),(Space::Relation(a),Space::Field(b)) if a==b && self.implicit.contains(&(a.clone(),d.name.clone())));
            if &d.space != space && !implicit {
                continue;
            }
            if let Some(owner) = scope {
                if owner != *file {
                    continue;
                }
            } else if *space != Space::SearchPath && !direct(file) {
                continue;
            }
            candidates
                .entry(d.name.clone())
                .and_modify(|v| *v = None)
                .or_insert(d.range.map(|_| (*file, d)));
        }
        candidates
    }
}
