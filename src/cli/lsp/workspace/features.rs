// Copyright (c) 2026 ConfigForge contributors
// SPDX-License-Identifier: Apache-2.0

use super::{Document, Workspace, path};
use crate::{CfsFrontend, ConfigFrontend, SourceFile, frontend::editor_tokens};
use lsp_types::{Position, Range, SymbolKind, Uri};
use serde_json::{Value, json};
use std::path::{Path, PathBuf};

pub(in crate::cli::lsp) const TOKEN_TYPES: [&str; 5] =
    ["enum", "struct", "property", "enumMember", "class"];

fn token_id(kind: SymbolKind) -> u32 {
    match kind {
        SymbolKind::ENUM => 0,
        SymbolKind::STRUCT => 1,
        SymbolKind::PROPERTY => 2,
        SymbolKind::ENUM_MEMBER => 3,
        SymbolKind::CLASS => 4,
        _ => unreachable!("unexpected CFS symbol kind"),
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

fn similar(a: &str, b: &str) -> bool {
    if a.eq_ignore_ascii_case(b) {
        return true;
    }
    let mut left = a.chars();
    let mut right = b.chars();
    while let (Some(l), Some(r)) = (left.next(), right.next()) {
        if l != r {
            return left.as_str() == right.as_str()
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
        tokens.sort_by_key(|t| t.0.start);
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

    fn import_fix(&self, uri: &Uri, name: &str) -> Option<String> {
        let mut candidates = self
            .component(uri)
            .into_iter()
            .filter(|file| self.get(file).is_some_and(|m| m.by_name.contains_key(name)));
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
        for u in &m.usages {
            if !intersects(u.range) || self.visible(uri).any(|(_, d)| d.name == u.name) {
                continue;
            }
            if doc.cfs
                && let Some(import) = self.import_fix(uri, &u.name)
            {
                let eol = if doc.text.contains("\r\n") {
                    "\r\n"
                } else {
                    "\n"
                };
                let quoted = json!(import);
                offer(
                    format!("Import {} from {import}", u.name),
                    Range::default(),
                    format!("import {quoted};{eol}"),
                );
            }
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
