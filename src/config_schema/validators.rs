// Copyright (c) 2026 ConfigForge contributors
// SPDX-License-Identifier: Apache-2.0

use super::{Value, array, json, object, reference, strings};
use crate::validation::catalog::{self, COMMON, Parameter};

pub(super) fn define(defs: &mut Value) {
    defs["tags"] = object(
        json!({"all":strings(),"any":strings(),"none":strings()}),
        &[],
    );
    defs["condition"] = condition();
    let mut field = Vec::new();
    let mut table = Vec::new();
    for entry in catalog::entries() {
        let rule = entry.rule;
        let mut props = json!({});
        let mut required = Vec::new();
        for p in COMMON.iter().chain(rule.parameters) {
            props[p.name] = parameter(p);
            if p.required {
                required.push(p.name);
            }
        }
        props["kind"] = json!({"type":"string","const":rule.kind,"enum":[rule.kind],"description":rule.summary});
        let mut schema = object(props, &required);
        schema["title"] = json!(rule.kind);
        schema["description"] = json!(rule.summary);
        let (_, body) = entry
            .example
            .split_once('\n')
            .expect("catalog declaration and body");
        let example: toml::Table = toml::from_str(body).expect("tested catalog TOML");
        schema["examples"] = json!([example]);
        constraints(rule.kind, &mut schema);
        defs[rule.kind] = schema;
        if entry.scope == "field" {
            field.push(reference(rule.kind));
        } else {
            table.push(reference(rule.kind));
        }
    }
    defs["fieldValidator"] = json!({"oneOf":field});
    defs["tableValidator"] = json!({"oneOf":table});
}

fn parameter(p: &Parameter) -> Value {
    let groups = json!({"type":"array","items":{"type":"string","minLength":1},"minItems":1,"uniqueItems":true});
    let field = json!({"type":"string","minLength":1});
    let mut schema = match p.ty {
        "edges" => object(
            json!({"key":field,"field":field,"group_by":groups,"missing":{"enum":["error","ignore"]}}),
            &["key", "field"],
        ),
        "position" => object(
            json!({"order_by":field,"group_by":groups,"select":{"enum":["first","last","not_first","not_last"]}}),
            &["order_by", "select"],
        ),
        "cases" => cases_schema(),
        "report" => object(
            json!({"title":{"type":"string","minLength":1},"hint":{"type":"string","minLength":1},"explanation":{"type":"string","minLength":1}}),
            &[],
        ),
        "tag condition" => return reference("tags"),
        "row condition" => return reference("condition"),
        "field" | "FK" => json!({"type":"string","minLength":1,"description":p.ty}),
        "field[]" | "FK[]" | "string[]" => strings(),
        "scalar[]" => array(json!({"type":["string","number","boolean"]})),
        "string or string[]" => {
            json!({"oneOf":[{"type":"string"},{"type":"array","items":{"type":"string"},"minItems":1,"uniqueItems":true}]})
        }
        "number or string" => json!({"type":["number","string"]}),
        "non-negative integer" => json!({"type":"integer","minimum":0}),
        "boolean" | "integer" | "number" | "string" => json!({"type":p.ty}),
        other => panic!("missing schema for parameter type {other}"),
    };
    if !p.choices.is_empty() {
        schema["enum"] = json!(p.choices);
    }
    if let Some(default) = p.default {
        schema["default"] = if p.ty == "string" {
            json!(default)
        } else {
            serde_json::from_str(default).expect("typed catalog default")
        };
    }
    match p.name {
        "step" => schema["minimum"] = json!(1),
        "tolerance" | "epsilon" => schema["minimum"] = json!(0),
        "fields" | "translations" | "relations" | "roots" => {
            schema["uniqueItems"] = json!(true);
            schema["minItems"] = json!(if p.name == "fields" { 2 } else { 1 });
        }
        _ => {}
    }
    schema
}

fn present(names: &[&str]) -> Vec<Value> {
    names.iter().map(|key| json!({"required":[key]})).collect()
}

fn constraints(kind: &str, schema: &mut Value) {
    match kind {
        "compare" => {
            schema["allOf"] = json!([
            {"if":{"required":["mode"],"properties":{"mode":{"enum":["pairwise","set"]}}},"then":{"not":{"required":["skip_if_either_empty"]}}},
            {"if":{"required":["mode"],"properties":{"mode":{"const":"set"}}},"then":{"properties":{"op":{"enum":["subset","disjoint"]}}},"else":{"properties":{"op":{"not":{"enum":["subset","disjoint"]}}}}}
            ])
        }
        "continuous" => {
            schema["properties"]["step"]["minimum"] = json!(1);
            schema["if"] = json!({"required":["relation"]});
            schema["then"] = json!({
                "not":{"required":["group_by"]},
                "allOf":[{"oneOf":present(&["start","start_field"])},{"oneOf":present(&["end","end_field"])}]
            });
            schema["else"] =
                json!({"not":{"anyOf":present(&["parent_when","start_field","end_field"])}});
        }
        "cross_table_compare" => schema["oneOf"] = json!(present(&["relation", "edges"])),
        "foreign_key" => {
            schema["oneOf"] = json!([
            {"required":["target_table"],"not":{"anyOf":present(&["discriminator","cases"])}},
            {"required":["discriminator","cases"],"not":{"anyOf":present(&["target_table","target_index","target_when","requires","excludes"])}}
            ])
        }
        "symmetric_relation" | "group_count" | "unique_across_lists" => {
            if kind == "group_count" {
                schema["not"] = json!({"required":["relation","group_by"]});
                schema["dependencies"] = json!({"parent_when":["relation"]});
                schema["properties"]["relation"]["minLength"] = json!(1);
                schema["anyOf"] = json!(present(&["min", "max"]));
            }
            schema["properties"]["group_by"]["minItems"] = json!(1);
            schema["properties"]["group_by"]["uniqueItems"] = json!(true);
        }
        "fragment_presence" => schema["anyOf"] = json!(present(&["requires", "excludes"])),
        "arithmetic" | "range" | "list_length" => schema["anyOf"] = json!(present(&["min", "max"])),
        "color" => schema["anyOf"] = json!(present(&["min", "max", "alpha_min", "alpha_max"])),
        "vector" => {
            schema["anyOf"] = json!(present(&["min", "max", "magnitude_min", "magnitude_max"]))
        }
        "sum" | "string_length" => {
            let single = if kind == "sum" { "equals" } else { "exact" };
            // The alternatives overlap when both forms are supplied, so oneOf rejects that case.
            schema["oneOf"] = json!([{"required":[single]},{"anyOf":present(&["min","max"])}]);
        }
        "interval_coverage" => {
            let limits = |ty: &str| json!({"properties":{"min":{"type":ty},"max":{"type":ty}}});
            schema["if"] = json!({"required":["mode"],"properties":{"mode":{"const":"datetime"}}});
            schema["then"] = limits("string");
            schema["else"] = json!({"if":{"required":["mode"],"properties":{"mode":{"enum":["unix_seconds","unix_millis"]}}},"then":limits("integer"),"else":limits("number")});
        }
        _ => {}
    }
}

fn condition() -> Value {
    let scalar = json!({"type":["number","string","boolean"]});
    let mut leaf = object(
        json!({
        "field":{"type":"string","minLength":1},"equals":scalar,"not_equals":scalar,
        "in":array(scalar.clone()),"not_in":array(scalar.clone()),"is_empty":{"type":"boolean"},"not_empty":{"type":"boolean"}
        }),
        &["field"],
    );
    leaf["oneOf"] = json!(present(&[
        "equals",
        "not_equals",
        "in",
        "not_in",
        "is_empty",
        "not_empty"
    ]));
    let mut alternatives = vec![leaf];
    for op in ["all", "any", "none"] {
        alternatives.push(object(
            json!({(op):{"type":"array","minItems":1,"items":reference("condition")}}),
            &[op],
        ));
    }
    json!({"oneOf":alternatives})
}

pub(super) fn cases_schema() -> Value {
    let field = json!({"type":"string","minLength":1});

    let mut a = array(object(
        json!({"value":{"type":["integer","string"]},"target_table":field,"target_index":field,"target_when":reference("condition"),"requires":strings(),"excludes":strings()}),
        &["value", "target_table"],
    ));
    a["minItems"] = json!(1);
    a
}
