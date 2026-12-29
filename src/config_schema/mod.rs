// Copyright (c) 2026 ConfigForge contributors
// SPDX-License-Identifier: Apache-2.0

//! Offline JSON Schema documents describing TOML and domain YAML input, independent of runtime exports.
mod model;
mod validators;
mod yaml;

use serde_json::{Value, json};

#[derive(Clone, Copy)]
pub(crate) enum Document {
    YamlProject,
    YamlMeta,
    Project,
    Meta,
    Validator,
}

pub(crate) fn generate(document: Document) -> Value {
    let mut definitions = json!({});
    validators::define(&mut definitions);
    let (name, mut root) = match document {
        Document::YamlProject => ("YAML Project", yaml::root(&mut definitions, true)),
        Document::YamlMeta => ("YAML Meta", yaml::root(&mut definitions, false)),
        Document::Project => ("Project", model::root(&mut definitions, true)),
        Document::Meta => ("Meta", model::root(&mut definitions, false)),
        Document::Validator => (
            "Validator",
            json!({"oneOf":[reference("fieldValidator"),reference("tableValidator")]}),
        ),
    };
    root["$schema"] = json!("http://json-schema.org/draft-07/schema#");
    root["title"] = json!(format!("ConfigForge {name}"));
    root["definitions"] = definitions;
    root
}

fn reference(name: &str) -> Value {
    json!({"$ref":format!("#/definitions/{name}")})
}
fn array(items: Value) -> Value {
    json!({"type":"array","items":items})
}
fn strings() -> Value {
    array(json!({"type":"string"}))
}
fn choices(names: &[&str]) -> Value {
    json!({"type":"string","enum":names})
}
fn object(properties: Value, required: &[&str]) -> Value {
    let mut schema = json!({"type":"object","additionalProperties":false,"properties":properties});
    if !required.is_empty() {
        schema["required"] = json!(required);
    }
    schema
}
