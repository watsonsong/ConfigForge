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

fn generator_options(export: &mut Value) {
    let props = &mut export["properties"];
    let handling = choices(&["skip", "warn", "error"]);
    props["policies"] = object(
        json!({"unsupported_index":handling,"unsupported_relation":handling}),
        &[],
    );
    let mappings = object(
        json!({
            "color":string(), "vector2":string(), "vector3":string(), "vector4":string(),
            "vector2_int":string(), "vector3_int":string(), "vector4_int":string()
        }),
        &[],
    );
    let interface = choices(&["inline", "external"]);
    let emit = choices(&["copy", "none", "reference"]);
    props["rust"] = object(
        json!({
            "derive_serde":boolean(),"runtime_interface":interface,"runtime_interface_emit":emit,
            "runtime_core_path":string(),"embedded_json_dir":string()
        }),
        &[],
    );
    props["cpp"] = object(
        json!({
            "namespace":string(),"runtime_interface":interface,"runtime_interface_emit":emit,
            "runtime_core_header":string(),"runtime_core_namespace":string(),"type_mappings":mappings
        }),
        &[],
    );
    props["java"] = object(
        json!({
            "package":string(),"root_class_name":string(),"game_data_class_name":string(),
            "lazy_class_name":string(),"access_modifier":string(),"emit_final":boolean(),
            "runtime_interface":interface,"runtime_interface_emit":choices(&["none","copy"]),"runtime_package":string(),
            "emit_runtime_adapters":boolean(),"type_mappings":mappings,
            "runtime_adapter_formats":{"type":"array","minItems":1,"uniqueItems":true,
                "items":choices(&["json","messagepack","bin"])}
        }),
        &[],
    );
    props["java"]["dependencies"] = json!({
        "runtime_adapter_formats":{"required":["emit_runtime_adapters"],
            "properties":{"emit_runtime_adapters":{"const":true}}}
    });
    props["csharp"] = object(
        json!({
            "profile":choices(&["dotnet","unity","godot"]),"namespace":string(),"nullable":boolean(),
            "access_modifier":string(),"class_name":string(),"lazy_class_name":string(),"emit_partial":boolean(),
            "runtime_interface":interface,"runtime_interface_emit":choices(&["copy","none"]),
            "runtime_namespace":string(),"emit_runtime_adapters":boolean(),"type_mappings":mappings,"using":strings()
        }),
        &[],
    );
    props["angelscript_unreal"] = object(
        json!({"profile":choices(&["unreal","sdk"]), "type_name_prefix":string()}),
        &[],
    );
    props["cpp_unreal"] = object(
        json!({
            "support":choices(&["containers","blueprint"]),"api_macro":string(),"blueprint_category":string(),
            "namespace":string(),"type_name_prefix":string(),"blueprint_unsigned_policy":choices(&["native","error"])
        }),
        &[],
    );
    props["cpp_unreal"]["dependencies"] = json!({"blueprint_unsigned_policy":{
        "required":["support"],"properties":{"support":{"const":"blueprint"}}
    }});
    props["typescript"] = object(
        json!({
            "profile":choices(&["standard","cocos_creator"]),"readonly_fields":boolean(),
            "runtime_interface_emit":choices(&["copy","none"]),"cocos_import":string(),"uint_policy":choices(&["number","bigint"])
        }),
        &[],
    );
    props["gdscript"] = object(
        json!({
            "unsigned_64_policy":choices(&["string","int"]),"enum_policy":choices(&["integer","string"]),
            "builtin_policy":choices(&["native","components"]),"optional_policy":choices(&["presence_flag","nullable"])
        }),
        &[],
    );
    props["lua"] = object(
        json!({
            "file_header":string(),"module_name":string(),"root_file":string(),
            "table_file_naming":choices(&["snake_case","preserve"]),"row_layout":choices(&["array_with_metatable"]),
            "object_layout":choices(&["keyed_table"]),"index_key":choices(&["nested_table"]),
            "lazy_require":boolean(),"emit_schema":boolean(),"readonly":boolean(),
            "wide_integer_policy":choices(&["string","int"]),"i18n":{"type":"object"}
        }),
        &[],
    );
    let mut dependencies =
        json!({"policies":{"properties":{"type":choices(crate::generator::POLICY_TARGETS)}}});
    for &language in crate::generator::POLICY_TARGETS {
        let group = if language == "lua_table" {
            "lua"
        } else {
            language
        };
        if !matches!(language, "go" | "python") {
            dependencies[group] = json!({"properties":{"type":{"const":language}}});
        }
    }
    // The Lua exporter also accepts flat options, but never mixes the two forms.
    for (name, schema) in props["lua"]["properties"].as_object().unwrap().clone() {
        if !matches!(name.as_str(), "file_header" | "module_name" | "i18n") {
            props[&name] = schema;
            dependencies[&name] = json!({"properties":{"type":{"const":"lua_table"}}});
        }
        dependencies["lua"]["properties"][&name] = json!(false);
    }
    // Keep unrelated data exporters open for their own format-specific keys.
    let mut keys = props
        .as_object()
        .unwrap()
        .keys()
        .cloned()
        .collect::<Vec<_>>();
    keys.extend(
        [
            "file_name",
            "data",
            "module_name",
            "namespace",
            "file_header",
            "i18n",
            "naming",
            "formatting",
        ]
        .map(String::from),
    );
    let mut lua_keys = vec!["name", "type", "output", "policies", "lua"];
    lua_keys.extend(
        props["lua"]["properties"]
            .as_object()
            .unwrap()
            .keys()
            .map(String::as_str),
    );
    let lua_names = json!(lua_keys);
    export["dependencies"] = dependencies;
    export["if"] = json!({"properties":{"type":choices(crate::generator::POLICY_TARGETS)}});
    export["then"] = json!({
        "if":{"properties":{"type":{"const":"lua_table"}}},
        "then":{"propertyNames":{"enum":lua_names}},
        "else":{"propertyNames":{"enum":keys}}
    });
}

pub(super) fn root(defs: &mut Value, project: bool) -> Value {
    let mut props = json!({
        "tables": records("table"),
        "structs": records("struct"),
        "enums": records("enum"),
        "asset_kinds": records("assetKind")
    });
    props["imports"] = strings();
    if project {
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
                "keyword_conflict":choices(&["suffix_underscore","raw_identifier","error"]),
                "output": string()
            }),
            &["type", "output"],
        );
        defs["export"]["additionalProperties"] = json!(true);
        generator_options(&mut defs["export"]);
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
