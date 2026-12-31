// Copyright (c) 2026 ConfigForge contributors
// SPDX-License-Identifier: Apache-2.0

use crate::frontend::editor_tokens;
use serde_json::{Value, json};

const TYPES: &[&str] = &[
    "int",
    "uint",
    "int32",
    "uint32",
    "int64",
    "uint64",
    "float",
    "bool",
    "string",
    "text",
    "asset",
    "color",
    "vector2",
    "vector3",
    "vector4",
    "vector2_int",
    "vector3_int",
    "vector4_int",
];
const TOP: &[&str] = &[
    "import",
    "project",
    "assets",
    "asset_kind",
    "defaults",
    "target",
    "enum",
    "struct",
    "object",
    "table",
    "collection",
    "polymorphic",
];
const ANNOTATIONS: &[&str] = &[
    "required",
    "range",
    "length",
    "ref",
    "asset_kind",
    "foreign_key",
    "export_any",
    "validate",
];

fn tokens(prefix: &str) -> Option<Vec<&str>> {
    let mut words = editor_tokens(prefix);
    if let Some(last) = words.last()
        && prefix.ends_with(last)
        && (last.starts_with("//") || last.starts_with('"'))
    {
        return None;
    }
    words.retain(|s| !s.starts_with("//"));
    Some(words)
}

pub(super) fn complete(prefix: &str, names: &[String]) -> Value {
    let Some(mut words) = tokens(prefix) else {
        return json!([]);
    };
    // Ignore the identifier currently being typed. The client filters on its prefix.
    if words.last().is_some_and(|s| {
        prefix.ends_with(s) && s.starts_with(|c: char| c.is_alphabetic() || c == '_')
    }) {
        words.pop();
    }
    let mut blocks = Vec::new();
    let mut start = 0;
    for (i, &s) in words.iter().enumerate() {
        match s {
            "{" => {
                let head = &words[start..i];
                blocks.push(*head.iter().find(|&&t| t != "polymorphic").unwrap_or(&""));
                start = i + 1;
            }
            "}" => {
                blocks.pop();
                start = i + 1;
            }
            ";" => start = i + 1,
            _ => {}
        }
    }
    let scope = blocks.last().copied();
    let statement = &words[start..];
    let field = matches!(
        scope,
        Some("collection" | "table" | "object" | "struct" | "fragment")
    );
    let options: &[&str] = match statement {
        [.., ":"] if field => {
            return types(names, true, true);
        }
        [.., ":", "list", "<"] if field => {
            return types(names, true, false);
        }
        [.., "@"] if field && !statement.contains(&":") => ANNOTATIONS,
        [.., "required", "="] | [.., "required", "("] => &["true", "false"],
        ["source" | "override_source"] => &["csv", "xlsx"],
        ["export"] if scope == Some("target") => {
            let registry = crate::generator::GeneratorRegistry::with_builtin_generators();
            return Value::Array(
                registry
                    .type_names()
                    .into_iter()
                    .map(|id| json!({"label":id,"kind":20}))
                    .collect(),
            );
        }
        ["primary"] => &["unique", "index"],
        [.., "unique"] => &["index"],
        ["polymorphic"] => &["collection"],
        [] => match scope {
            None => TOP,
            Some("collection" | "object" | "table") => &[
                "source",
                "override_source",
                "primary",
                "unique",
                "index",
                "fragment",
                "rules",
                "validate",
            ],
            Some("defaults") => &["required", "csv", "xlsx"],
            Some("project") => &["name", "input", "desc"],
            Some("target") => &["tags", "export"],
            Some("export") => &["output", "file_name"],
            Some("rules") => &["validate"],
            _ => &[],
        },
        _ => &[],
    };
    Value::Array(
        options
            .iter()
            .map(|s| json!({"label":s,"kind":14}))
            .collect(),
    )
}

pub(super) fn signature(prefix: &str) -> Value {
    let Some(words) = tokens(prefix) else {
        return Value::Null;
    };
    let mut depth = 0usize;
    let mut active = 0;
    for (i, &word) in words.iter().enumerate().rev() {
        match word {
            ")" | "]" | "}" => depth += 1,
            "(" if depth == 0 && i > 0 => {
                let name = words[i - 1];
                let params: &[&str] = match name {
                    "range" => &["min", "max"],
                    "length" => &["min = …", "max = …", "when_any = […]"],
                    "ref" => &["table", "excludes = […]", "when_any = […]"],
                    "required" => &["boolean"],
                    "validate" => &["validator(…)"],
                    "export_any" => &["tag", "…"],
                    "xlsx" | "csv"
                        if i >= 2 && matches!(words[i - 2], "source" | "override_source") =>
                    {
                        if name == "xlsx" {
                            &["path", "sheet"]
                        } else {
                            &["path"]
                        }
                    }
                    "xlsx" | "csv" => &["header_row = …", "data_start_row = …"],
                    _ => return Value::Null,
                };
                let parameters: Vec<_> = params.iter().map(|s| json!({"label":s})).collect();
                return json!({"activeSignature":0,"activeParameter":active.min(params.len()-1),
                    "signatures":[{"label":format!("{name}({})",params.join(", ")),"parameters":parameters}]});
            }
            "(" | "[" | "{" if depth > 0 => depth -= 1,
            "," if depth == 0 => active += 1,
            "{" | ";" | "[" if depth == 0 => break,
            _ => {}
        }
    }
    Value::Null
}

pub(super) fn types(names: &[String], cfs: bool, allow_list: bool) -> Value {
    Value::Array(
        TYPES
            .iter()
            .map(|&name| {
                if cfs {
                    crate::frontend::cfs_scalar(name)
                } else {
                    name
                }
            })
            .map(|s| json!({"label":s,"kind":25}))
            .chain(allow_list.then(|| json!({"label":"list","kind":25,"detail":"list<T>"})))
            .chain(
                names
                    .iter()
                    .filter(|name| !cfs || !crate::frontend::cfs_type_reserved(name))
                    .map(|s| json!({"label":s,"kind":7,"detail":"ConfigForge type"})),
            )
            .collect(),
    )
}

#[test]
fn export_completions_use_the_project_schema_ids() {
    use crate::config_schema::{Document, generate};
    let suggestions = complete("target client { export t", &[]);
    let ids: Vec<_> = suggestions
        .as_array()
        .unwrap()
        .iter()
        .map(|v| v["label"].clone())
        .collect();
    assert!(ids.contains(&json!("python")));
    assert!(ids.contains(&json!("angelscript_unreal")));
    assert!(ids.contains(&json!("go")));
    for kind in [Document::Project, Document::YamlProject] {
        assert_eq!(
            generate(kind)["definitions"]["export"]["properties"]["type"]["enum"],
            json!(ids)
        );
    }
}
