// Copyright (c) 2026 ConfigForge contributors
// SPDX-License-Identifier: Apache-2.0

//! Reflow CFS whitespace only. The strict frontend must accept both versions.
use crate::{CfsFrontend, ConfigFrontend, ProjectConfig, SourceFile, frontend::editor_tokens};
use lsp_types::{FormattingOptions, Position, Range, TextEdit};
use std::path::Path;

fn model(text: &str) -> Option<ProjectConfig> {
    let source = SourceFile::new(Path::new("format.cfs"), text);
    let mut model = CfsFrontend.parse(&source).ok()?.config;
    model.declaration_sources.clear();
    Some(model)
}

fn separate(prev: &str, token: &str, next: Option<&str>) -> bool {
    if token == "<" && prev == "list" || token == ">" || prev == "<" {
        return false;
    }
    if prev != "with"
        && token == "["
        && next == Some("]")
        && (prev == "]" || prev.starts_with(|c: char| c == '_' || c.is_alphabetic()))
    {
        return false;
    }
    !matches!(token, "," | ";" | ":" | "." | "(" | ")" | "]")
        && !matches!(prev, "(" | "[" | "." | "@")
}

pub(in crate::cli) fn format_file(path: &Path, check: bool) -> anyhow::Result<bool> {
    use anyhow::Context;
    anyhow::ensure!(
        path.extension().is_some_and(|ext| ext == "cfs"),
        "expected a .cfs file"
    );
    let text = std::fs::read_to_string(path).with_context(|| path.display().to_string())?;
    let options = FormattingOptions {
        insert_spaces: true,
        tab_size: 4,
        insert_final_newline: Some(true),
        ..Default::default()
    };
    let output = formatted(&text, &options)
        .with_context(|| format!("{}: invalid CFS or unsafe formatting", path.display()))?;
    if output != text {
        if check {
            eprintln!("{} needs formatting", path.display());
            return Ok(false);
        }
        std::fs::write(path, output)?;
    }
    Ok(true)
}

fn formatted(text: &str, options: &FormattingOptions) -> Option<String> {
    let original = model(text)?;
    let indent = if options.insert_spaces {
        " ".repeat(options.tab_size.clamp(1, 16) as usize)
    } else {
        "\t".into()
    };
    let newline = if text.contains("\r\n") { "\r\n" } else { "\n" };
    let tokens = editor_tokens(text);
    let mut depth = 0usize;
    let mut output = String::new();
    let mut prev = "";
    let mut cursor = 0;
    for (i, &raw) in tokens.iter().enumerate() {
        let span = text.substr_range(raw).expect("tokens borrow the document");
        let breaks = text[cursor..span.start]
            .bytes()
            .filter(|&b| b == b'\n')
            .count();
        cursor = span.end;
        let token = raw.trim_end_matches('\r');
        let comment = token.starts_with("//");
        if matches!(token, "}" | "]" | ")") {
            depth = depth.saturating_sub(1);
        }
        if !output.is_empty() {
            let split = breaks > 0
                || (!comment
                    && (prev == ";"
                        || (prev == "{" && token != "}")
                        || (token == "}" && prev != "{")
                        || (prev == "}" && !matches!(token, "," | ";" | ")" | "]"))));
            if split {
                output.push_str(newline);
                if breaks > 1 {
                    output.push_str(newline);
                }
                let continuation = matches!(token, "with" | "+" | "-" | "*" | "/");
                for _ in 0..depth + usize::from(continuation) {
                    output.push_str(&indent);
                }
            } else if comment || separate(prev, token, tokens.get(i + 1).copied()) {
                output.push(' ');
            }
        }
        output.push_str(token);
        if matches!(token, "{" | "[" | "(") {
            depth += 1;
        }
        prev = token;
    }
    if options.insert_final_newline.unwrap_or(false) || text.ends_with('\n') {
        output.push_str(newline);
    }
    (model(&output)? == original).then_some(output)
}

pub(super) fn edits(text: &str, options: &FormattingOptions) -> Vec<TextEdit> {
    let Some(output) = formatted(text, options).filter(|s| s != text) else {
        return vec![];
    };
    let end = Position::new(
        text.bytes().filter(|&b| b == b'\n').count() as u32,
        text.rsplit('\n')
            .next()
            .unwrap_or("")
            .encode_utf16()
            .count() as u32,
    );
    vec![TextEdit::new(Range::new(Position::default(), end), output)]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn formats_list_defaults_without_changing_comparisons() {
        let text = "collection t{ids:list < u32 >=[1,2];rules{a+b>=1;}}";
        let options = FormattingOptions {
            insert_spaces: true,
            tab_size: 4,
            ..Default::default()
        };
        let formatted = edits(text, &options);
        let out = &formatted[0].new_text;
        assert!(out.contains("ids: list<u32> = [1, 2];"), "{out}");
        assert!(out.contains("a + b >= 1;"));
        assert!(edits(out, &options).is_empty());
    }

    #[test]
    fn preserves_model_comments_strings_and_crlf() {
        let text = "/// 说明\r\nstruct Stats{@range(1,99) hp:u32; // hp\r\nname:string=\"a//b { ; }\";}\r\n";
        let options = FormattingOptions {
            insert_spaces: true,
            tab_size: 2,
            ..Default::default()
        };
        let result = edits(text, &options);
        let out = &result[0].new_text;
        assert_eq!(
            out,
            "/// 说明\r\nstruct Stats {\r\n  @range(1, 99) hp: u32; // hp\r\n  name: string = \"a//b { ; }\";\r\n}\r\n"
        );
        assert!(edits(out, &options).is_empty());
        assert!(edits("struct Incomplete {", &options).is_empty());
    }
}
