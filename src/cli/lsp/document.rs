// Copyright (c) 2026 ConfigForge contributors
// SPDX-License-Identifier: Apache-2.0

use crate::frontend::editor_tokens;
use lsp_types::{Position, SymbolKind, TextDocumentContentChangeEvent};
use serde_json::{Value, json};

pub(super) struct Document {
    pub text: String,
    pub version: i32,
    pub cfs: bool,
    pub names: Vec<String>,
    pub symbols: Value,
}

fn offset(text: &str, position: Position) -> Option<usize> {
    let start = if position.line == 0 {
        0
    } else {
        text.match_indices('\n').nth(position.line as usize - 1)?.0 + 1
    };
    let mut units = position.character;
    let mut byte = start;
    for ch in text[start..].chars() {
        if units == 0 {
            break;
        }
        if matches!(ch, '\r' | '\n') {
            return None;
        }
        units = units.checked_sub(ch.len_utf16() as u32)?;
        byte += ch.len_utf8();
    }
    (units == 0).then_some(byte)
}

impl Document {
    pub fn new(text: String, version: i32, cfs: bool) -> Self {
        if !cfs {
            return Self {
                text,
                version,
                cfs,
                names: vec![],
                symbols: Value::Null,
            };
        }
        let mut symbols = Vec::new();
        let mut names = Vec::new();
        let mut depth = 0usize;
        let mut declaration = None;
        let mut line = 0;
        let mut cursor = 0;
        let mut column = 0;
        for word in editor_tokens(&text) {
            if word.starts_with("//") {
                continue;
            }
            if let Some(kind) = declaration.take()
                && word.starts_with(|c: char| c == '_' || c.is_alphabetic())
            {
                // Tokens borrow the original text. Advance the line cursor only once.
                let at = text
                    .substr_range(word)
                    .expect("CFS lexer borrows input")
                    .start;
                for ch in text[cursor..at].chars() {
                    if ch == '\n' {
                        line += 1;
                        column = 0;
                    } else {
                        column += ch.len_utf16() as u32;
                    }
                }
                cursor = at;
                let range = lsp_types::Range::new(
                    Position::new(line, column),
                    Position::new(line, column + word.encode_utf16().count() as u32),
                );
                symbols.push(json!({"name":word,"kind":kind,"range":range,"selectionRange":range}));
                if matches!(kind, SymbolKind::ENUM | SymbolKind::STRUCT) {
                    names.push(word.to_owned());
                }
            }
            match word {
                "{" => depth += 1,
                "}" => depth = depth.saturating_sub(1),
                _ if depth == 0 => {
                    declaration = match word {
                        "enum" => Some(SymbolKind::ENUM),
                        "struct" => Some(SymbolKind::STRUCT),
                        "table" | "collection" | "object" => Some(SymbolKind::CLASS),
                        "target" | "asset_kind" => Some(SymbolKind::MODULE),
                        _ => None,
                    }
                }
                _ => {}
            }
        }
        Self {
            text,
            version,
            cfs,
            names,
            symbols: Value::Array(symbols),
        }
    }

    pub fn offset(&self, p: Position) -> Option<usize> {
        offset(&self.text, p)
    }

    pub fn changed(
        &self,
        version: i32,
        changes: Vec<TextDocumentContentChangeEvent>,
    ) -> Option<Self> {
        if version <= self.version || changes.is_empty() {
            return None;
        }
        let mut text = self.text.clone();
        for change in changes {
            if let Some(range) = change.range {
                let start = offset(&text, range.start)?;
                let end = offset(&text, range.end)?;
                if start > end {
                    return None;
                }
                text.replace_range(start..end, &change.text);
            } else {
                text = change.text;
            }
        }
        Some(Self::new(text, version, self.cfs))
    }
}

pub(super) fn diagnostics(text: &str, error: crate::ConfigForgeError) -> Vec<Value> {
    let lines: Vec<_> = text.split('\n').collect();
    let mut diagnostics = Vec::new();
    for d in error.diagnostics() {
        let line = d
            .location
            .source_row_number
            .unwrap_or(1)
            .saturating_sub(1)
            .min(lines.len() - 1);
        let content = lines[line].trim_end_matches('\r');
        let mut chars = content.chars();
        let column = d
            .location
            .source_column_number
            .unwrap_or(1)
            .saturating_sub(1);
        let start = chars
            .by_ref()
            .take(column)
            .map(char::len_utf16)
            .sum::<usize>();
        // Highlight the offending identifier, including non-ASCII names.
        // At punctuation or EOF keep a single character or an empty range.
        let mut end = start;
        if let Some(first) = chars.next() {
            end += first.len_utf16();
            if first == '_' || first.is_alphabetic() {
                end += chars
                    .take_while(|c| *c == '_' || c.is_alphanumeric())
                    .map(char::len_utf16)
                    .sum::<usize>();
            }
        }
        diagnostics.push(json!({
            "source": "ConfigForge", "code": d.code, "severity": 1, "message": d.message,
            "range": {
                "start": {"line": line, "character": start},
                "end": {"line": line, "character": end}
            }
        }));
    }
    diagnostics
}
