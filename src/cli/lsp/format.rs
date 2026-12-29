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
    if token == "["
        && next == Some("]")
        && (prev == "]" || prev.starts_with(|c: char| c == '_' || c.is_alphabetic()))
    {
        return false;
    }
    !matches!(token, "," | ";" | ":" | "." | "(" | ")" | "]")
        && !matches!(prev, "(" | "[" | "." | "@")
}

pub(super) fn edits(text: &str, options: &FormattingOptions) -> Vec<TextEdit> {
    let Some(original) = model(text) else {
        return vec![];
    };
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
                for _ in 0..depth {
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
    if output == text || model(&output).as_ref() != Some(&original) {
        return vec![];
    }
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
    fn preserves_model_comments_strings_and_crlf() {
        let text = "/// 说明\r\nstruct Stats{hp:uint32 @range(1,99); // hp\r\nname:string=\"a//b { ; }\";}\r\n";
        let options = FormattingOptions {
            insert_spaces: true,
            tab_size: 2,
            ..Default::default()
        };
        let result = edits(text, &options);
        let out = &result[0].new_text;
        assert_eq!(
            out,
            "/// 说明\r\nstruct Stats {\r\n  hp: uint32 @range(1, 99); // hp\r\n  name: string = \"a//b { ; }\";\r\n}\r\n"
        );
        assert!(edits(out, &options).is_empty());
        assert!(edits("struct Incomplete {", &options).is_empty());
    }
}
