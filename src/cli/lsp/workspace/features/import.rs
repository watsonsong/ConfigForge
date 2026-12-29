// Copyright (c) 2026 ConfigForge contributors
// SPDX-License-Identifier: Apache-2.0

use super::{Document, Path, PathBuf, Position, Range};
use crate::{CfsFrontend, ConfigFrontend, SourceFile, cli::lsp::symbols::frontend};
use serde_json::json;

// Only insert text. Existing imports, comments, and line endings stay intact.
// Reparse before offering the edit, including when a lookalike key occurs in
// a nested mapping or a multiline string.
pub(super) fn insertion(
    path: &Path,
    doc: &Document,
    imports: &[PathBuf],
    import: &str,
) -> Option<(Range, String)> {
    let text = &doc.text;
    let eol = if text.contains("\r\n") { "\r\n" } else { "\n" };
    let quoted = json!(import);
    let parser: &dyn ConfigFrontend = if doc.cfs {
        &CfsFrontend
    } else {
        frontend(path)?
    };
    let (offset, edit) = match parser.descriptor().id {
        "cfs" => (0, format!("import {quoted};{eol}")),
        id => {
            let toml = id == "toml";
            let delimiter = if toml { '=' } else { ':' };
            let existing = text.lines().find_map(|line| {
                let (key, tail) = line.split_once(delimiter)?;
                (key.trim() == "imports").then_some(tail.trim_start())
            });
            if let Some(tail) = existing {
                let start = text.substr_range(tail)?.start;
                if tail.starts_with('[') {
                    let comma = if imports.is_empty() { "" } else { ", " };
                    (start + 1, format!("{quoted}{comma}"))
                } else if !toml && (tail.is_empty() || tail.starts_with('#')) {
                    let list = text[start..].split_once('\n')?.1;
                    let first = list.lines().find(|line| {
                        !line.trim().is_empty() && !line.trim_start().starts_with('#')
                    })?;
                    let item = first.trim_start();
                    if !item.starts_with("- ") {
                        return None;
                    }
                    let indent = &first[..first.len() - item.len()];
                    (
                        text.substr_range(first)?.start,
                        format!("{indent}- {quoted}{eol}"),
                    )
                } else {
                    return None;
                }
            } else if toml {
                (0, format!("imports = [{quoted}]{eol}"))
            } else {
                (0, format!("imports: [{quoted}]{eol}"))
            }
        }
    };
    let mut preview = text.clone();
    preview.insert_str(offset, &edit);
    let next = parser.parse(&SourceFile::new(path, &preview)).ok()?.config;
    if next.imports.first()?.as_path() != Path::new(import) || next.imports[1..] != *imports {
        return None;
    }
    let prefix = &text[..offset];
    let pos = Position::new(
        prefix.matches('\n').count() as u32,
        prefix.rsplit('\n').next()?.encode_utf16().count() as u32,
    );
    Some((Range::new(pos, pos), edit))
}
