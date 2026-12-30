// Copyright (c) 2026 ConfigForge contributors
// SPDX-License-Identifier: Apache-2.0

use super::{Module, Path, Position, Range, editor_tokens};

// Check a partial identifier against its actual structural role.
// This avoids offering types in unrelated string values or comments.
pub(in crate::cli::lsp) struct Probe {
    pub member: bool,
    pub position: Position,
    pub replace: Range,
    pub module: Module,
    pub open: &'static str,
    pub close: &'static str,
}

pub(in crate::cli::lsp) fn probe(
    path: &Path,
    text: &str,
    offset: usize,
    cfs: bool,
) -> Option<Probe> {
    const MARKER: &str = "ConfigForgeCompletionProbe";
    let prefix = &text[..offset];
    let start = prefix
        .trim_end_matches(|ch: char| ch == '_' || ch.is_alphanumeric())
        .len();
    let end = text.len()
        - text[offset..]
            .trim_start_matches(|ch: char| ch == '_' || ch.is_alphanumeric())
            .len();
    let before = &text[..start];
    let after = &text[end..];
    let path_start = before
        .trim_end_matches(|c: char| c.is_alphanumeric() || matches!(c, '_' | '.' | '[' | ']'));
    let quoted = before.ends_with(['"', '\'']);
    let nested = before.ends_with('.') && path_start.ends_with(['"', '\'']);
    let (open, close) = if quoted || nested {
        let quote = if nested { path_start } else { before }
            .chars()
            .next_back()?;
        if after.starts_with(quote) || after.starts_with("[]") || after.starts_with('.') {
            ("", "")
        } else if quote == '"' {
            ("", "\"")
        } else {
            ("", "'")
        }
    } else if !cfs && path.extension()?.eq_ignore_ascii_case("toml") {
        ("\"", "\"")
    } else {
        ("", "")
    };
    let token = format!("{open}{MARKER}{close}");
    let candidate = format!("{before}{token}{after}");
    let mut module = Module::parse(path, &candidate, cfs);
    if module.invalid {
        if cfs {
            module = repair_cfs(path, &format!("{before}{token}"))?;
        } else {
            // Complete an unfinished inline array or mapping on this line.
            // The real parser below still decides whether the property is a reference.
            let line = before.rsplit('\n').next()?;
            let mut stack = Vec::new();
            for ch in line.chars() {
                match ch {
                    '[' => stack.push(']'),
                    '{' => stack.push('}'),
                    ']' | '}' => {
                        stack.pop();
                    }
                    _ => {}
                }
            }
            if stack.is_empty() || stack.len() > 48 {
                return None;
            }
            let suffix = stack.into_iter().rev().collect::<String>();
            module = Module::parse(path, &format!("{before}{token}{suffix}{after}"), false);
        }
    }
    let line = prefix.bytes().filter(|&b| b == b'\n').count() as u32;
    let column = before.rsplit('\n').next()?.encode_utf16().count() as u32;
    let position = Position::new(line, column + open.len() as u32);
    let replace = Range::new(
        Position::new(line, column),
        Position::new(
            line,
            column + text[start..end].encode_utf16().count() as u32,
        ),
    );
    let member = module.schema.sites.iter().any(|s| {
        !s.declaration
            && s.name
                .split('.')
                .any(|part| part.trim_end_matches("[]") == MARKER)
            && s.range
                .is_some_and(|r| r.start <= position && position < r.end)
    });
    if !member
        && !module
            .usages
            .iter()
            .any(|u| u.name == MARKER && u.range.start == position)
    {
        return None;
    }
    Some(Probe {
        module,
        member,
        position,
        replace,
        open,
        close,
    })
}

// Close unfinished arguments and enclosing CFS blocks in a temporary copy.
// The parser must still locate the marker in a known reference property.
fn repair_cfs(path: &Path, prefix: &str) -> Option<Module> {
    let mut stack = vec![];
    for word in editor_tokens(prefix) {
        match word {
            "(" => stack.push(')'),
            "[" => stack.push(']'),
            "{" => stack.push('}'),
            ")" | "]" | "}" => {
                stack.pop()?;
            }
            _ => {}
        }
    }
    if stack.len() > 48 {
        return None;
    }
    let mut repaired = prefix.to_owned();
    while stack.contains(&')') || stack.contains(&']') {
        repaired.push(stack.pop()?);
    }
    for suffix in [";", ">;", " probe_field: int;"] {
        let text = format!("{repaired}{suffix}{}", "}".repeat(stack.len()));
        let m = Module::parse(path, &text, true);
        if !m.invalid {
            return Some(m);
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn replace_only_the_identifier_inside_a_quoted_member_path() {
        let text = "[[tables]]\nname='items'\nkind='collection'\nsources=[{path='items.csv'}]\nvalidators=[{kind='sum',field='stats.power'}]";
        let start = text.find("power").unwrap();
        let probe = probe(Path::new("ConfigForge.toml"), text, start + 2, false).unwrap();
        assert!(probe.member);
        assert_eq!((probe.open, probe.close), ("", ""));
        assert_eq!(
            probe.replace.end.character - probe.replace.start.character,
            5
        );
        assert_eq!(probe.position, probe.replace.start);
    }

    #[test]
    fn recover_partial_arrays_without_completing_comments() {
        let path = Path::new("ConfigForge.toml");
        let text = "[[asset_kinds]]\nname='Icon'\nsearch_paths = [";
        let result = probe(path, text, text.len(), false).unwrap();
        assert!(result.member);
        assert_eq!((result.open, result.close), ("\"", "\""));
        let comment = "# search_paths = [";
        assert!(probe(path, comment, comment.len(), false).is_none());
    }
}
