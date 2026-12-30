// Copyright (c) 2026 ConfigForge contributors
// SPDX-License-Identifier: Apache-2.0

mod import;
use super::super::members::Space;
use super::{Document, Workspace, path};
use crate::{CfsFrontend, ConfigFrontend, SourceFile, frontend::editor_tokens};
use lsp_types::{Position, Range, SymbolKind, Uri};
use serde_json::{Value, json};
use std::path::{Path, PathBuf};

pub(in crate::cli::lsp) const TOKEN_TYPES: [&str; 9] = [
    "enum",
    "struct",
    "property",
    "enumMember",
    "class",
    "type",
    "namespace",
    "variable",
    "interface",
];

fn token_id(kind: SymbolKind) -> u32 {
    match kind {
        SymbolKind::ENUM => 0,
        SymbolKind::STRUCT => 1,
        SymbolKind::PROPERTY => 2,
        SymbolKind::ENUM_MEMBER => 3,
        SymbolKind::CLASS => 4,
        SymbolKind::TYPE_PARAMETER => 5,
        SymbolKind::NAMESPACE => 6,
        SymbolKind::KEY => 7,
        SymbolKind::INTERFACE => 8,
        _ => unreachable!("unexpected schema symbol kind"),
    }
}

fn relative(from: &Path, to: &Path) -> Option<String> {
    let mut prefix = PathBuf::new();
    for dir in from.parent()?.ancestors() {
        if let Ok(rest) = to.strip_prefix(dir) {
            return Some(
                prefix
                    .join(rest)
                    .to_str()?
                    .replace(std::path::MAIN_SEPARATOR, "/"),
            );
        }
        prefix.push("..");
    }
    None
}

pub(in crate::cli::lsp) fn similar(a: &str, b: &str) -> bool {
    if a.eq_ignore_ascii_case(b) {
        return true;
    }
    let mut left = a.chars();
    let mut right = b.chars();
    while let (Some(l), Some(r)) = (left.next(), right.next()) {
        if l != r {
            let mut swapped_left = left.clone();
            let mut swapped_right = right.clone();
            let swapped = swapped_left.next() == Some(r)
                && swapped_right.next() == Some(l)
                && swapped_left.as_str() == swapped_right.as_str();
            return swapped
                || left.as_str() == right.as_str()
                || left.clone().eq(std::iter::once(r).chain(right.clone()))
                || right.eq(std::iter::once(l).chain(left));
        }
    }
    a.chars().count().abs_diff(b.chars().count()) == 1
}

impl Workspace {
    pub(in crate::cli::lsp) fn semantic(&self, uri: &Uri) -> Value {
        let Some(m) = self.get(uri) else {
            return Value::Null;
        };
        let mut tokens = vec![];
        for d in &m.definitions {
            tokens.push((d.range, d.kind, 1));
        }
        for (r, k) in &m.members {
            tokens.push((*r, *k, 1));
        }
        for usage in &m.usages {
            if let Some((_, def)) = self.resolve(uri, &usage.name) {
                tokens.push((usage.range, def.kind, 0));
            }
        }
        for check in self.member_checks(uri, None) {
            if check.issue.is_some() && !check.declaration {
                continue;
            }
            let kind = match check.space {
                Space::Field(_) => SymbolKind::PROPERTY,
                Space::Table => SymbolKind::CLASS,
                Space::Asset => SymbolKind::TYPE_PARAMETER,
                Space::SearchPath => SymbolKind::NAMESPACE,
                Space::Index(_) => SymbolKind::KEY,
                Space::Relation(_) => SymbolKind::INTERFACE,
                Space::Type => continue,
            };
            tokens.push((check.range, kind, u32::from(check.declaration)));
        }
        tokens.sort_by_key(|t| t.0.start);
        tokens.dedup_by_key(|t| t.0.start);
        let mut data = Vec::with_capacity(tokens.len() * 5);
        let mut last = Position::default();
        for (r, kind, modifiers) in tokens {
            let line = r.start.line - last.line;
            let column = if line == 0 {
                r.start.character - last.character
            } else {
                r.start.character
            };
            data.extend([
                line,
                column,
                r.end.character - r.start.character,
                token_id(kind),
                modifiers,
            ]);
            last = r.start;
        }
        json!({"data":data})
    }

    fn import_fix(&self, uri: &Uri, space: &Space, name: &str) -> Option<String> {
        let mut candidates = self.component(uri).into_iter().filter(|file| {
            self.get(file).is_some_and(|m| match space {
                Space::Type => m.by_name.contains_key(name),
                Space::Table | Space::Asset => m
                    .schema
                    .sites
                    .iter()
                    .any(|s| s.declaration && &s.space == space && s.name == name),
                _ => false,
            })
        });
        let target = candidates.next()?;
        if candidates.next().is_some() {
            return None;
        }
        let m = self.get(&target)?;
        if m.definitions.iter().any(|d| {
            m.by_name[&d.name].is_none() || self.visible(uri).any(|(_, other)| other.name == d.name)
        }) {
            return None;
        }
        let mut declared = std::collections::HashSet::new();
        for site in &m.schema.sites {
            if !site.declaration || !matches!(site.space, Space::Asset | Space::Table) {
                continue;
            }
            if !declared.insert((&site.space, &site.name))
                || std::iter::once(uri)
                    .chain(self.edges.get(uri).into_iter().flatten())
                    .filter_map(|u| self.get(u))
                    .any(|other| {
                        other
                            .schema
                            .sites
                            .iter()
                            .any(|d| d.declaration && d.space == site.space && d.name == site.name)
                    })
            {
                return None;
            }
        }
        relative(&path(uri)?, &path(&target)?)
    }

    pub(in crate::cli::lsp) fn fixes(&self, uri: &Uri, doc: &Document, selection: Range) -> Value {
        let Some(m) = self.get(uri) else {
            return Value::Null;
        };
        let mut actions = vec![];
        let intersects = |r: Range| r.start <= selection.end && selection.start <= r.end;
        let mut offer = |title: String, range: Range, text: String| {
            actions.push(json!({"title":title,"kind":"quickfix",
                "edit":{"documentChanges":[{"textDocument":{"uri":uri,"version":doc.version},
                    "edits":[{"range":range,"newText":text}]}]}}));
        };
        let mut imported = std::collections::HashSet::new();
        let mut suggest_import =
            |space: &Space, name: &str, offer: &mut dyn FnMut(String, Range, String)| {
                if let Some(import) = self.import_fix(uri, space, name)
                    && imported.insert(import.clone())
                    && let Some(file) = path(uri)
                    && let Some((range, text)) = import::insertion(&file, doc, &m.imports, &import)
                {
                    offer(format!("Import {name} from {import}"), range, text);
                }
            };
        for finding in self.asset_checks(uri, Some((doc, selection))) {
            if intersects(finding.range) {
                for (title, range, text) in finding.fixes {
                    offer(title, range, text)
                }
            }
        }
        for check in self.member_checks(uri, Some(selection)) {
            if check.unresolved && matches!(check.space, Space::Table | Space::Asset) {
                suggest_import(&check.space, &check.name, &mut offer);
            }
            if check.suggestions.is_empty()
                && let Some((range, ty)) = check.issue.and_then(|i| i.change)
            {
                let ty = if doc.cfs {
                    crate::frontend::cfs_scalar(&ty).to_owned()
                } else {
                    ty
                };
                offer(format!("Change source field type to {ty}"), range, ty);
            }
            for replacement in check.suggestions {
                offer(
                    format!("Change {} to {replacement}", check.name),
                    check.range,
                    replacement,
                );
            }
        }
        for u in &m.usages {
            if !intersects(u.range) || self.visible(uri).any(|(_, d)| d.name == u.name) {
                continue;
            }
            suggest_import(&Space::Type, &u.name, &mut offer);
            for (_, d) in self.visible(uri) {
                if similar(&d.name, &u.name)
                    && self.resolve(uri, &d.name).is_some()
                    && crate::frontend::cfs_identifier(&d.name)
                {
                    offer(
                        format!("Change {} to {}", u.name, d.name),
                        u.range,
                        d.name.clone(),
                    );
                }
            }
        }
        if doc.cfs && m.invalid {
            for diagnostic in &m.diagnostics {
                let Ok(range) = serde_json::from_value::<Range>(diagnostic["range"].clone()) else {
                    continue;
                };
                if !intersects(range)
                    || !diagnostic["message"]
                        .as_str()
                        .is_some_and(|s| s.contains("expected ';'"))
                {
                    continue;
                }
                let Some(at) = doc.offset(range.start) else {
                    continue;
                };
                let Some(prev) = editor_tokens(&doc.text[..at])
                    .into_iter()
                    .rev()
                    .find(|s| !s.starts_with("//"))
                else {
                    continue;
                };
                let end = doc
                    .text
                    .substr_range(prev)
                    .expect("lexer borrows input")
                    .end;
                let mut fixed = doc.text.clone();
                fixed.insert(end, ';');
                if CfsFrontend
                    .parse(&SourceFile::new(Path::new("fix.cfs"), &fixed))
                    .is_ok()
                {
                    let prefix = &doc.text[..end];
                    let pos = Position::new(
                        prefix.matches('\n').count() as u32,
                        prefix
                            .rsplit('\n')
                            .next()
                            .unwrap_or("")
                            .encode_utf16()
                            .count() as u32,
                    );
                    offer(
                        "Insert missing semicolon".into(),
                        Range::new(pos, pos),
                        ";".into(),
                    );
                }
            }
        }
        Value::Array(actions)
    }
}
