// Copyright (c) 2026 ConfigForge contributors
// SPDX-License-Identifier: Apache-2.0

use super::{Value, array, choices, json, object, reference, strings};

fn string() -> Value {
    json!({"type": "string"})
}
fn boolean() -> Value {
    json!({"type": "boolean"})
}
fn records(name: &str) -> Value {
    array(reference(name))
}

pub(super) fn root(defs: &mut Value, project: bool) -> Value {
    let mut props = json!({
        "tables": records("table"),
        "structs": records("struct"),
        "enums": records("enum"),
        "asset_kinds": records("assetKind")
    });
    if project {
        props["imports"] = strings();
        props["project"] = object(
            json!({
                "name": string(),
                "input": string(),
                "desc": string(),
                "copyright": string()
            }),
            &[],
        );
        props["assets"] = object(
            json!({
                "root": string(),
                "case_sensitive": boolean(),
                "require_existing": boolean(),
                "search_paths": records("searchPath")
            }),
            &[],
        );
        defs["searchPath"] = object(
            json!({
                "name": string(),
                "root": string(),
                "kind": string(),
                "mount": string()
            }),
            &["name", "root"],
        );
        props["targets"] = records("target");
        defs["target"] = object(
            json!({
                "name": string(),
                "tags": strings(),
                "exports": records("export")
            }),
            &["name"],
        );
        // TargetExportConfig flattens options owned by each generator.
        let names = crate::generator::GeneratorRegistry::with_builtin_generators().type_names();
        defs["export"] = object(
            json!({
                "name": string(),
                "type": choices(&names),
                "output": string()
            }),
            &["type", "output"],
        );
        defs["export"]["additionalProperties"] = json!(true);
    }
    assets(defs);
    defs["enumValue"] = object(json!({"name": string(), "desc": string()}), &["name"]);
    defs["enum"] = object(
        json!({
            "name": string(),
            "desc": string(),
            "values": records("enumValue")
        }),
        &["name"],
    );
    defs["struct"] = object(
        json!({
            "foreign_keys":records("structForeignKey"),
            "name": string(),
            "desc": string(),
            "fields": records("field")
        }),
        &["name"],
    );
    defs["source"] = object(
        json!({
            "provider": choices(&["csv", "xlsx"]),
            "path": string(),
            "sheet": string(),
            "fragments": strings(),
            "header_row": {"type": "integer", "minimum": 1},
            "data_start_row": {"type": "integer", "minimum": 1},
            "export_when": reference("tags")
        }),
        &["path"],
    );
    defs["rowExport"] = object(
        json!({
            "required_tags_field": string(),
            "excluded_tags_field": string(),
            "match": choices(&["any", "all"])
        }),
        &[],
    );
    defs["index"] = exportable(
        json!({
            "fields": strings(),
            "unique": boolean(),
            "primary": boolean(),
            "ordered": boolean(),
            "storage": choices(&["dense","prefix_sum"]),
            "order_by": array(json!({"oneOf":[string(), object(json!({
                "field":string(), "direction":choices(&["asc","desc"])
            }), &["field","direction"])]})),
            "kind": choices(&["weighted","interval","inverted"]),
            "start":string(), "end":string(),
            "bounds":choices(&["closed","left_closed"]),
            "overlap":choices(&["allow","forbid"]),
            "where":{"type":"object","additionalProperties":{"type":["string","integer","boolean"]}},
            "distinct_by":strings(),
            "weight": string()
        }),
        &["name"],
    );
    defs["index"]["allOf"] = json!([{"if":{"properties":{"kind":{"const":"interval"}},"required":["kind"]},"then":{"required":["start","end"]},"else":{"required":["fields"]}}]);
    let mut fk = json!({
        "target_table": string(),
        "target_index": string(),
        "allow_empty": boolean(),
        "reverse_field": string(), "linked_field": string()
    });
    defs["fieldForeignKey"] = exportable(fk.clone(), &["target_table"]);
    fk["fields"] = strings();
    defs["foreignKey"] = exportable(fk.clone(), &["name", "fields", "target_table"]);
    fk.as_object_mut().unwrap().remove("reverse_field");
    fk["fields"]["minItems"] = json!(2);
    fk["fields"]["uniqueItems"] = json!(true);
    fk["discriminator"] = string();
    fk["cases"] = super::validators::cases_schema();
    let mut relation = exportable(fk, &["name", "fields"]);
    relation["oneOf"] = json!([
        {"required":["target_table"],"not":{"anyOf":[{"required":["discriminator"]},{"required":["cases"]}]}},
        {"required":["discriminator","cases"],"not":{"anyOf":[{"required":["target_table"]},{"required":["target_index"]}]}}
    ]);
    defs["structForeignKey"] = relation;
    defs["field"] = field();
    defs["fragment"] = exportable(
        json!({
            "type": string(),
            "fields": records("field")
        }),
        &["name"],
    );
    defs["table"] = exportable(
        json!({
            "kind": choices(&["collection", "object"]),
            "row_export": reference("rowExport"),
            "validators": records("tableValidator"),
            "source": {"oneOf":[string(), reference("source")]},
            "sources": records("source"),
            "override_sources": records("source"),
            "fields": records("field"),
            "fragments": records("fragment"),
            "indexes": records("index"),
            "foreign_keys": records("foreignKey"),
            "primary_index": string(),
            "preserve_source_order": boolean(),
            "polymorphic": boolean()
        }),
        &["name"],
    );
    defs["table"]["not"] = json!({
        "required": ["source", "sources"],
        "properties": {"sources": {"minItems":1}}
    });
    object(props, &[])
}

fn exportable(mut props: Value, required: &[&str]) -> Value {
    props["name"] = string();
    props["desc"] = string();
    props["export"] = boolean();
    props["export_when"] = reference("tags");
    object(props, required)
}

fn field() -> Value {
    // Suggest common primitive spellings, while accepting project-defined types.
    let primitives = choices(&[
        "int",
        "int32",
        "uint32",
        "int64",
        "uint64",
        "uint",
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
        "int[]",
        "string[]",
    ]);
    exportable(
        json!({
            "type": {
                "description": "Primitive, enum, struct or list type, e.g. int, text, FixedReward, int[].",
                "anyOf": [primitives, {"type": "string", "minLength": 1}]
            },
            "asset_kind": string(),
            "required": boolean(),
            "default": {},
            "layout": choices(&["scalar_cell", "json_cell", "expanded_value"]),
            "validators": records("fieldValidator"),
            "tool_only": boolean(),
            "filter_field": boolean(),
            "validator_only": boolean(),
            "field_number": {"type": "integer", "minimum": 0, "maximum": u32::MAX},
            "unique": boolean(),
            "foreign_key": reference("fieldForeignKey"),
            "color_format": choices(&["hex_rgb", "hex_rgba", "rgb_tuple", "rgba_tuple", "object"]),
            "color_channel": choices(&["byte", "normalized"]),
            "color_space": choices(&["srgb", "linear"]),
            "alpha": choices(&["required", "default_opaque"]),
            "vector_format": choices(&["tuple", "array", "object", "expanded"]),
            "vector_components": strings(),
            "unit": string()
        }),
        &["name", "type"],
    )
}

fn assets(defs: &mut Value) {
    defs["assetRegex"] = object(
        json!({
            "name": string(),
            "target": choices(&["raw_input", "logical_ref", "search_path_relative", "file_name", "stem", "object_name", "export_ref"]),
            "pattern": string(),
            "severity": choices(&["error", "warning"]),
            "message": string(),
            "when_tags": strings(),
            "invert": boolean(),
            "case_sensitive": boolean()
        }),
        &["name", "pattern"],
    );
    defs["assetKind"] = object(
        json!({
            "name": string(),
            "extends": string(),
            "search_paths": strings(),
            "base_dirs": strings(),
            "extensions": strings(),
            "input": choices(&["path", "string"]),
            "path_style": choices(&["relative", "mounted", "mounted_object"]),
            "extension_policy": choices(&["required", "forbidden", "optional"]),
            "strip_wrappers": strings(),
            "object_separator": string(),
            "object_name": string(),
            "case_sensitive": boolean(),
            "require_existing": boolean(),
            "require_sidecars": strings(),
            "allow_path_prefixes": strings(),
            "deny_path_prefixes": strings(),
            "deny_when_tags": strings(),
            "name_prefixes": strings(),
            "name_suffixes": strings(),
            "allow_patterns": strings(),
            "deny_patterns": strings(),
            "regex_rules": records("assetRegex"),
            "allow_auto_complete": boolean()
        }),
        &["name"],
    );
}
