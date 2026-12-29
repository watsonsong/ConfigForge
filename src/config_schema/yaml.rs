// Copyright (c) 2026 ConfigForge contributors
// SPDX-License-Identifier: Apache-2.0

use super::{Value, json, model, object, reference, strings};

pub(super) fn root(defs: &mut Value, project: bool) -> Value {
    let mut root = model::root(defs, project);
    let source = object(
        json!({"provider":defs["source"]["properties"]["provider"],"header_row":{"type":"integer","minimum":1},"data_start_row":{"type":"integer","minimum":1}}),
        &[],
    );
    root["properties"]["defaults"] =
        object(json!({"required":{"type":"boolean"},"source":source}), &[]);
    for (parent, property, item) in [
        ("", "tables", "table"),
        ("", "structs", "struct"),
        ("", "enums", "enum"),
        ("", "asset_kinds", "assetKind"),
        ("", "targets", "target"),
        ("enum", "values", "enumValue"),
        ("table", "indexes", "index"),
        ("table", "fragments", "fragment"),
        ("table", "fields", "field"),
        ("struct", "fields", "field"),
        ("fragment", "fields", "field"),
    ] {
        if !project && property == "targets" {
            continue;
        }
        let def = &mut defs[item];
        def["properties"].as_object_mut().unwrap().remove("name");
        if let Some(required) = def["required"].as_array_mut() {
            required.retain(|v| v != "name");
        }
        let schema = if item == "enum" {
            json!({"oneOf":[reference(item),{"type":"array","items":{"type":"string"},"uniqueItems":true}]})
        } else if matches!(item, "field" | "fragment") {
            json!({"oneOf":[reference(item),{"type":"string","minLength":1}]})
        } else {
            reference(item)
        };
        let target = if parent.is_empty() {
            &mut root
        } else {
            &mut defs[parent]
        };
        target["properties"][property] =
            json!({"type":"object","propertyNames":{"minLength":1},"additionalProperties":schema});
    }
    let mut length = options(defs, "string_length", &[]);
    let mut foreign = options(defs, "foreign_key", &["cases", "discriminator"]);
    for options in [&mut length, &mut foreign] {
        options["when_any"] = strings();
    }
    foreign["table"] = json!({"type":"string"});
    let mut target = object(foreign, &[]);
    target["oneOf"] = json!([{"required":["table"]},{"required":["target_table"]}]);
    let field = &mut defs["field"];
    field["properties"]["export_any"] = strings();
    field["properties"]["length"] = object(length, &[]);
    field["properties"]["range"] =
        json!({"type":"array","items":{"type":"number"},"minItems":2,"maxItems":2});
    field["properties"]["ref"] = json!({"oneOf":[{"type":"string","minLength":1},target]});
    field["allOf"] = json!([
        {"not":{"required":["ref","foreign_key"]}},
        {"not":{"required":["export_any","export_when"]}},conflict("length","string_length"),conflict("ref","foreign_key"),conflict("range","range")
    ]);
    let mut compare = options(defs, "compare", &["left", "op", "right"]);
    compare["compare"] = json!({"type":"array","items":[{"type":"string"},defs["compare"]["properties"]["op"],{"type":"string"}],"minItems":3,"maxItems":3});
    let mut arithmetic = options(defs, "arithmetic", &["op", "fields"]);
    arithmetic["sum"] = strings();
    arithmetic["product"] = strings();
    arithmetic["add"] = json!({"type":"string"});
    let mut arithmetic = object(arithmetic, &[]);
    arithmetic["oneOf"] = json!([{"required":["sum"]},{"required":["product"]}]);
    arithmetic["anyOf"] = json!([{"required":["min"]},{"required":["max"]}]);
    let mut fragment = object(options(defs, "fragment_presence", &[]), &["fragment"]);
    fragment["anyOf"] = defs["fragment_presence"]["anyOf"].clone();
    let table = &mut defs["table"];
    table["properties"]["rules"] = super::array(
        json!({"oneOf":[reference("tableValidator"),fragment,object(compare,&["compare"]),arithmetic]}),
    );
    table["allOf"] = json!([{"not":{"required":["rules","validators"]}}]);
    root
}

fn conflict(key: &str, kind: &str) -> Value {
    json!({"not":{"required":[key,"validators"],"properties":{"validators":{"contains":{"type":"object","required":["kind"],"properties":{"kind":{"const":kind}}}}}}})
}

fn options(defs: &Value, kind: &str, omit: &[&str]) -> Value {
    let mut props = defs[kind]["properties"].clone();
    props
        .as_object_mut()
        .unwrap()
        .retain(|k, _| k != "kind" && !omit.contains(&k.as_str()));
    props
}
