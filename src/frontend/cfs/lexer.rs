// Copyright (c) 2026 ConfigForge contributors
// SPDX-License-Identifier: Apache-2.0

use super::{SourceFile, domain::Marker, error};
use crate::Result;

#[derive(Clone, Copy)]
pub(super) struct Token<'a> {
    pub text: &'a str,
    pub at: Marker,
}

pub(crate) fn identifier(text: &str) -> bool {
    let mut chars = text.chars();
    chars.next().is_some_and(|c| c == '_' || c.is_alphabetic())
        && chars.all(|c| c == '_' || c.is_alphanumeric())
}

pub(super) fn lex<'a>(source: &SourceFile<'a>) -> Result<Vec<Token<'a>>> {
    scan(source, false)
}

// Keep usable tokens around an incomplete edit. Never pass these to the build parser.
pub(crate) fn editor_tokens(text: &str) -> Vec<&str> {
    let source = SourceFile::new(std::path::Path::new("editor.cfs"), text);
    scan(&source, true)
        .unwrap_or_default()
        .into_iter()
        .map(|token| token.text)
        .filter(|s| !s.is_empty())
        .collect()
}

fn scan<'a>(source: &SourceFile<'a>, editing: bool) -> Result<Vec<Token<'a>>> {
    let mut tokens = Vec::new();
    let mut stack = Vec::new();
    let mut end = Marker { line: 1, column: 1 };
    for (line_no, line) in source.text().split('\n').enumerate() {
        let mut chars = line.char_indices().peekable();
        let mut column = 1;
        while let Some((start, c)) = chars.next() {
            let at = Marker {
                line: line_no + 1,
                column,
            };
            let rest = &line[start..];
            let mut emit = true;
            if c.is_whitespace() {
                emit = false
            } else if rest.starts_with("//") {
                if editing || rest.starts_with("///") {
                    tokens.push(Token { text: rest, at })
                }
                break;
            } else if c == '"' {
                let mut closed = false;
                while let Some((_, ch)) = chars.next() {
                    match ch {
                        '\\' => {
                            chars.next();
                        }
                        '"' => {
                            closed = true;
                            break;
                        }
                        _ => {}
                    }
                }
                if !closed && !editing {
                    return Err(error(source, at, "unterminated CFS string", None));
                }
            } else if c == '_' || c.is_alphabetic() {
                while chars
                    .next_if(|(_, x)| *x == '_' || x.is_alphanumeric())
                    .is_some()
                {}
            } else if c.is_ascii_digit() || c == '-' {
                while chars
                    .next_if(|(_, x)| x.is_ascii_digit() || *x == '.')
                    .is_some()
                {}
                if chars.next_if(|(_, x)| matches!(x, 'e' | 'E')).is_some() {
                    chars.next_if(|(_, x)| matches!(x, '+' | '-'));
                    while chars.next_if(|(_, x)| x.is_ascii_digit()).is_some() {}
                }
            } else if "<>=!".contains(c) {
                // In list<T>=value, the closing angle and default are separate tokens.
                let mut preceding = tokens
                    .iter()
                    .rev()
                    .map(|t| t.text)
                    .filter(|s| !s.starts_with("//"));
                if c != '>'
                    || !matches!(
                        (preceding.next(), preceding.next(), preceding.next()),
                        (Some(_), Some("<"), Some("list"))
                    )
                {
                    chars.next_if(|(_, x)| *x == '=');
                }
            } else if !editing && "({[".contains(c) {
                if stack.len() >= 48 {
                    return Err(error(source, at, "CFS nesting exceeds 48", None));
                }
                stack.push((c, at));
            } else if !editing && ")}]".contains(c) {
                let Some((open, pos)) = stack.pop() else {
                    return Err(error(source, at, "unexpected closing delimiter", None));
                };
                if !matches!((open, c), ('(', ')') | ('{', '}') | ('[', ']')) {
                    return Err(error(source, at, "mismatched closing delimiter", Some(pos)));
                }
            } else if !editing && !";:,.@*+".contains(c) {
                return Err(error(
                    source,
                    at,
                    format!("unexpected CFS character {c}"),
                    None,
                ));
            }
            let text = &line[start..chars.peek().map_or(line.len(), |x| x.0)];
            column += text.chars().count();
            if emit {
                tokens.push(Token { text, at })
            }
        }
        end = Marker {
            line: line_no + 1,
            column: line.chars().count() + 1,
        };
    }
    if let Some((_, at)) = stack.pop() {
        return Err(error(source, at, "unclosed delimiter", None));
    }
    tokens.push(Token { text: "", at: end });
    Ok(tokens)
}
