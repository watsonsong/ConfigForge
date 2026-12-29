// Copyright (c) 2026 ConfigForge contributors
// SPDX-License-Identifier: Apache-2.0

use super::super::features::similar;
use super::{Space, Uri, Workspace};
use lsp_types::Range;
use std::collections::HashMap;

pub(in crate::cli::lsp::workspace) struct Checked {
    pub space: Space,
    pub name: String,
    pub range: Range,
    pub declaration: bool,
    pub unresolved: bool,
    pub issue: Option<crate::cli::lsp::members::Problem>,
    pub suggestions: Vec<String>,
}

impl Checked {
    pub fn label(&self) -> String {
        match &self.space {
            Space::Table => "table".into(),
            Space::Asset => "asset kind".into(),
            Space::SearchPath => "asset search path".into(),
            Space::Field(owner) => format!("field in {owner}"),
            Space::Relation(owner) => format!("foreign key in {owner}"),
            Space::Index(table) => format!("index in {table}"),
            Space::Type => unreachable!(),
        }
    }
}

impl Workspace {
    pub(super) fn same_enum(&self, source: &Uri, target: &Uri, ty: &str) -> bool {
        let (Some((a, x)), Some((b, y))) = (self.resolve(source, ty), self.resolve(target, ty))
        else {
            return false;
        };
        a == b && x.kind == lsp_types::SymbolKind::ENUM && y.kind == lsp_types::SymbolKind::ENUM
    }

    // Tokens, diagnostics and edits must agree on the same binding. Resolve
    // candidates once per namespace, and rank spellings only for code actions.
    pub(in crate::cli::lsp::workspace) fn member_checks(
        &self,
        uri: &Uri,
        selection: Option<Range>,
    ) -> Vec<Checked> {
        let module = &self.modules[uri];
        if module.schema.sites.is_empty() {
            return vec![];
        }
        let files = self.component(uri);
        let graph = self.lookup(&files, None);
        let mut spaces = HashMap::new();
        let mut checks = vec![];
        for (file, site) in &graph.sites {
            if *file != uri || site.space == Space::Type {
                continue;
            }
            let Some(range) = site.range else { continue };
            if selection.is_some_and(|r| r.end < range.start || r.start > range.end) {
                continue;
            }
            let names = spaces
                .entry(&site.space)
                .or_insert_with(|| graph.declarations(self, uri, &site.space, None));
            let bound = names.get(&site.name);
            if !site.declaration
                && let Some(Some((owner, d))) = bound
                && *owner == uri
                && d.range == Some(range)
            {
                continue;
            }
            let extending = module
                .schema
                .inheritance
                .iter()
                .find(|(r, _)| *r == range)
                .map(|(_, child)| child);
            let target_error = |owner: &Uri, name: &str| {
                module.schema.target_error(
                    range,
                    &self.modules[owner].schema,
                    &site.space,
                    name,
                    |ty| self.same_enum(uri, owner, ty),
                )
            };
            let issue = match bound {
                _ if extending == Some(&site.name) => Some("Self-referencing".into()),
                Some(Some((owner, _))) => target_error(owner, &site.name),
                Some(None) if site.declaration => Some("Duplicate".into()),
                Some(None) => Some("Ambiguous".into()),
                None if site.declaration => None,
                // Fragment prefixes lead to a field scope, but are not fields.
                None if matches!(&site.space,Space::Field(key) if graph.children.contains_key(&(key.clone(),site.name.clone()))) =>
                {
                    continue;
                }
                // Diagnose an unknown target once, rather than flagging all its members.
                None if site.space.parent().is_some_and(|(kind, parent)| {
                    !graph
                        .declarations(self, uri, &kind, Some(parent))
                        .get(parent)
                        .is_some_and(Option::is_some)
                }) =>
                {
                    continue;
                }
                None if matches!(site.space, Space::Table | Space::Asset) => {
                    Some("Unknown or not directly imported".into())
                }
                None => Some("Unknown".into()),
            };
            let mut suggestions = vec![];
            let invalid_index = matches!(site.space, Space::Index(_))
                && bound.is_some_and(Option::is_some)
                && issue.is_some();
            if selection.is_some() && !site.declaration && (bound.is_none() || invalid_index) {
                for (name, candidate) in names.iter() {
                    if candidate.is_some_and(|(owner, _)| {
                        !matches!(site.space, Space::Index(_))
                            || target_error(owner, name).is_none()
                    }) && Some(name) != extending
                        && (invalid_index || similar(&site.name, name))
                        && crate::frontend::cfs_identifier(name)
                    {
                        suggestions.push(name.clone());
                    }
                }
            }
            // Never choose between multiple alternative keys on a user's behalf.
            if invalid_index && suggestions.len() != 1 {
                suggestions.clear();
            }
            checks.push(Checked {
                space: site.space.clone(),
                name: site.name.clone(),
                range,
                declaration: site.declaration,
                unresolved: bound.is_none() && !site.declaration,
                issue,
                suggestions,
            });
        }
        checks
    }
}
