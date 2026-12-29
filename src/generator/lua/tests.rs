// Copyright (c) 2026 ConfigForge contributors
// SPDX-License-Identifier: Apache-2.0

use std::{collections::BTreeMap, fs, path::PathBuf};

use tempfile::tempdir;

use crate::{
    artifact::{ArtifactContent, ArtifactWriteMode, ArtifactWriter},
    code_artifact::{I18nMode, tests::expect_single_diagnostic},
    data::{DataSet, DataTable, TypedExportView},
    data_artifact::TargetDataConfig,
    diagnostic::code::{CF_ARTIFACT_PATH_COLLISION, CF_GENERATOR_UNSUPPORTED_DATA_INPUT},
    meta::{MetaModel, PrimitiveFieldType, TargetTags},
};

use super::{
    FORMAT, LuaTableExporter,
    options::{LuaTableOptions, options_from_task},
    render::{lua_string, render_file_header, render_scalar},
};

fn lua_task() -> TargetDataConfig {
    TargetDataConfig {
        name: Some("lua".to_owned()),
        output: PathBuf::from("out"),
        format: FORMAT.to_owned(),
        options: BTreeMap::from([(
            "module_name".to_owned(),
            toml::Value::String("game.config".to_owned()),
        )]),
    }
}

fn lua_task_with_options(options: BTreeMap<String, toml::Value>) -> TargetDataConfig {
    TargetDataConfig {
        options,
        ..lua_task()
    }
}

#[test]
fn escapes_lua_strings_and_rejects_non_finite_float() {
    assert_eq!(lua_string("a\n\"b\\c"), r#""a\n\"b\\c""#);
    let error = render_scalar("NaN", PrimitiveFieldType::Float).unwrap_err();
    let diagnostic = expect_single_diagnostic(error);

    assert_eq!(diagnostic.code, CF_GENERATOR_UNSUPPORTED_DATA_INPUT);
    assert_eq!(
        diagnostic.source.as_deref(),
        Some("generator.lua_table.symbols")
    );
    assert_eq!(diagnostic.current_value.as_deref(), Some("NaN"));
}

#[test]
fn plans_root_and_table_module_artifacts() {
    let meta = MetaModel::from_toml_str(
        r#"
                [[tables]]
                name = "items"
                sources = [{ path = "items.csv" }]

                [[tables.fields]]
                name = "id"
                type = "int"
            "#,
    )
    .expect("meta should load");
    let linked = meta.link().expect("meta should link");
    let paths = LuaTableExporter
        .plan_paths(
            PathBuf::from("out").as_path(),
            &lua_task(),
            &linked,
            &TargetTags::empty(),
        )
        .expect("paths should plan");
    assert_eq!(
        paths,
        vec![
            PathBuf::from("out/game/config/init.lua"),
            PathBuf::from("out/game/config/items.lua")
        ]
    );
}

#[test]
fn exports_collection_rows_with_metatable_and_indexes() {
    let meta = MetaModel::from_toml_str(
        r#"
                [[structs]]
                name = "Stack"

                [[structs.fields]]
                name = "max_stack"
                type = "int"

                [[tables]]
                name = "items"
                sources = [{ path = "items.csv" }]
                primary_index = "by_id"

                [[tables.fields]]
                name = "id"
                type = "int"
                required = true

                [[tables.fields]]
                name = "name"
                type = "text"
                required = true

                [[tables.fields]]
                name = "stack"
                type = "Stack"

                [[tables.indexes]]
                name = "by_id"
                fields = ["id"]
                unique = true
                primary = true
            "#,
    )
    .expect("meta should load");
    let linked = meta.link().expect("meta should link");
    let data_set = DataSet::new(vec![DataTable::new(
        "items",
        vec![BTreeMap::from([
            ("id".to_owned(), "2001".to_owned()),
            ("name".to_owned(), "Iron Ore".to_owned()),
            ("stack".to_owned(), r#"{"max_stack":999}"#.to_owned()),
        ])],
    )]);
    let artifacts = LuaTableExporter
        .export(
            PathBuf::from("out").as_path(),
            &lua_task(),
            &linked,
            &TargetTags::empty(),
            &TypedExportView::for_target(&linked, &data_set, &TargetTags::empty()).unwrap(),
        )
        .expect("lua should export");
    let items = artifacts
        .iter()
        .find(|artifact| artifact.path.ends_with("items.lua"))
        .expect("items artifact");
    let ArtifactContent::Text(content) = &items.content else {
        panic!("text artifact")
    };
    assert!(content.contains("local FIELD ="));
    assert!(content.contains("name = 2"));
    assert!(content.contains(
        "setmetatable({ [1] = 2001, [2] = \"Iron Ore\", [3] = { max_stack = 999 }, }, ROW_MT)"
    ));
    assert!(content.contains("function T.get_by_id(k1)"));
    assert!(content.contains("return lookup[k1]"));
}

#[test]
fn export_to_sink_writes_root_and_table_files() {
    let meta = MetaModel::from_toml_str(
        r#"
                [[tables]]
                name = "items"
                sources = [{ path = "items.csv" }]

                [[tables.fields]]
                name = "id"
                type = "int"

                [[tables.fields]]
                name = "name"
                type = "text"
            "#,
    )
    .expect("meta should load");
    let linked = meta.link().expect("meta should link");
    let data_set = DataSet::new(vec![DataTable::new(
        "items",
        vec![BTreeMap::from([
            ("id".to_owned(), "2001".to_owned()),
            ("name".to_owned(), "Iron Ore".to_owned()),
        ])],
    )]);
    let temp_dir = tempdir().expect("temp dir");
    let sink = ArtifactWriter::new(ArtifactWriteMode::Direct).open_sink();

    LuaTableExporter
        .export_to_sink(
            temp_dir.path(),
            &lua_task(),
            &linked,
            &TargetTags::empty(),
            &TypedExportView::for_target(&linked, &data_set, &TargetTags::empty()).unwrap(),
            &sink,
        )
        .expect("Lua should export to sink");
    sink.finish().expect("sink should finish");

    let root = fs::read_to_string(temp_dir.path().join("game/config/init.lua"))
        .expect("root Lua file should be written");
    let items = fs::read_to_string(temp_dir.path().join("game/config/items.lua"))
        .expect("table Lua file should be written");
    assert!(root.contains("require(\"game.config.items\")"));
    assert!(items.contains("[2] = \"Iron Ore\""));
}

#[test]
fn emits_standard_file_header_and_supports_custom_header() {
    assert!(render_file_header(&LuaTableOptions::default()).starts_with(
        "-- Copyright (c) 2026 ConfigForge contributors\n-- SPDX-License-Identifier: Apache-2.0\n"
    ));

    let options = LuaTableOptions {
        file_header: Some("-- custom header".to_owned()),
        ..LuaTableOptions::default()
    };
    assert_eq!(render_file_header(&options), "-- custom header\n");
    assert_eq!(
        options.code_artifact_options().file_header.as_deref(),
        Some("-- custom header")
    );
}

#[test]
fn exports_text_helpers_with_global_i18n() {
    let meta = MetaModel::from_toml_str(
        r#"
                [[tables]]
                name = "items"
                sources = [{ path = "items.csv" }]

                [[tables.fields]]
                name = "id"
                type = "int"

                [[tables.fields]]
                name = "name"
                type = "text"
            "#,
    )
    .expect("meta should load");
    let linked = meta.link().expect("meta should link");
    let data_set = DataSet::new(vec![DataTable::new(
        "items",
        vec![BTreeMap::from([
            ("id".to_owned(), "2001".to_owned()),
            ("name".to_owned(), "Iron Ore".to_owned()),
        ])],
    )]);
    let task = lua_task_with_options(BTreeMap::from([
        (
            "module_name".to_owned(),
            toml::Value::String("game.config".to_owned()),
        ),
        (
            "i18n".to_owned(),
            toml::Value::Table(toml::Table::from_iter([
                (
                    "mode".to_owned(),
                    toml::Value::String("global_function".to_owned()),
                ),
                (
                    "function".to_owned(),
                    toml::Value::String("globalTranslate".to_owned()),
                ),
                (
                    "returns".to_owned(),
                    toml::Value::String("optional".to_owned()),
                ),
            ])),
        ),
    ]));

    let artifacts = LuaTableExporter
        .export(
            PathBuf::from("out").as_path(),
            &task,
            &linked,
            &TargetTags::empty(),
            &TypedExportView::for_target(&linked, &data_set, &TargetTags::empty()).unwrap(),
        )
        .expect("lua should export");
    let items = artifacts
        .iter()
        .find(|artifact| artifact.path.ends_with("items.lua"))
        .expect("items artifact");
    let ArtifactContent::Text(content) = &items.content else {
        panic!("text artifact")
    };

    assert!(content.contains("function ROW_METHODS.name_text(row)"));
    assert!(content.contains("globalTranslate(\"items.name\", value)"));
    assert!(content.contains("if translated ~= nil then return translated end"));
    let options = options_from_task(&task).expect("lua options should parse");
    assert_eq!(
        options.code_artifact_options().i18n.mode,
        I18nMode::GlobalFunction
    );
}

#[test]
fn exports_foreign_key_link_helpers() {
    let meta = MetaModel::from_toml_str(
            r#"
                [[tables]]
                name = "items"
                sources = [{ path = "items.csv" }]
                primary_index = "by_id"

                [[tables.fields]]
                name = "id"
                type = "int"

                [[tables.indexes]]
                name = "by_id"
                fields = ["id"]
                unique = true
                primary = true

                [[tables]]
                name = "game_rules"
                kind = "object"
                sources = [{ path = "game_rules.csv" }]

                [[tables.fields]]
                name = "default_item_id"
                type = "int"
                foreign_key = { name = "default_item", target_table = "items", target_index = "by_id", linked_field = "default_item" }

                [[tables.fields]]
                name = "starter_item_ids"
                type = "int[]"
                foreign_key = { name = "starter_item", target_table = "items", target_index = "by_id", linked_field = "starter_items" }
            "#,
        )
        .expect("meta should load");
    let linked = meta.link().expect("meta should link");
    let data_set = DataSet::new(vec![
        DataTable::new(
            "items",
            vec![BTreeMap::from([("id".to_owned(), "2001".to_owned())])],
        ),
        DataTable::new(
            "game_rules",
            vec![BTreeMap::from([
                ("default_item_id".to_owned(), "2001".to_owned()),
                ("starter_item_ids".to_owned(), "[2001]".to_owned()),
            ])],
        ),
    ]);

    let artifacts = LuaTableExporter
        .export(
            PathBuf::from("out").as_path(),
            &lua_task(),
            &linked,
            &TargetTags::empty(),
            &TypedExportView::for_target(&linked, &data_set, &TargetTags::empty()).unwrap(),
        )
        .expect("lua should export");
    let rules = artifacts
        .iter()
        .find(|artifact| artifact.path.ends_with("game_rules.lua"))
        .expect("game rules artifact");
    let ArtifactContent::Text(content) = &rules.content else {
        panic!("text artifact")
    };

    assert!(content.contains("function T.default_item(data)"));
    assert!(content.contains("local target = data.items()"));
    assert!(content.contains("local value = target.get_by_id(T.default_item_id)"));
    assert!(content.contains("function T.starter_items(data)"));
    assert!(content.contains("for _, key in ipairs(keys) do"));
}

#[test]
fn exports_object_table_as_keyed_table() {
    let meta = MetaModel::from_toml_str(
        r#"
                [[tables]]
                name = "game_rules"
                kind = "object"
                sources = [{ path = "game_rules.csv" }]

                [[tables.fields]]
                name = "max_player_level"
                type = "int"

                [[tables.fields]]
                name = "pvp_enabled"
                type = "bool"
            "#,
    )
    .expect("meta should load");
    let linked = meta.link().expect("meta should link");
    let data_set = DataSet::new(vec![DataTable::new(
        "game_rules",
        vec![BTreeMap::from([
            ("max_player_level".to_owned(), "60".to_owned()),
            ("pvp_enabled".to_owned(), "true".to_owned()),
        ])],
    )]);
    let artifacts = LuaTableExporter
        .export(
            PathBuf::from("out").as_path(),
            &lua_task(),
            &linked,
            &TargetTags::empty(),
            &TypedExportView::for_target(&linked, &data_set, &TargetTags::empty()).unwrap(),
        )
        .expect("lua should export");
    let rules = artifacts
        .iter()
        .find(|artifact| artifact.path.ends_with("game_rules.lua"))
        .expect("game rules artifact");
    let ArtifactContent::Text(content) = &rules.content else {
        panic!("text artifact")
    };
    assert!(content.contains("max_player_level = 60"));
    assert!(content.contains("pvp_enabled = true"));
}

#[test]
fn rejects_duplicate_generated_table_files() {
    let meta = MetaModel::from_toml_str(
        r#"
                [[tables]]
                name = "item-types"
                sources = [{ path = "a.csv" }]

                [[tables.fields]]
                name = "id"
                type = "int"

                [[tables]]
                name = "item_types"
                sources = [{ path = "b.csv" }]

                [[tables.fields]]
                name = "id"
                type = "int"
            "#,
    )
    .expect("meta should load");
    let linked = meta.link().expect("meta should link");

    let error = LuaTableExporter
        .plan_paths(
            PathBuf::from("out").as_path(),
            &lua_task(),
            &linked,
            &TargetTags::empty(),
        )
        .unwrap_err();
    let diagnostic = expect_single_diagnostic(error);

    assert_eq!(diagnostic.code, CF_ARTIFACT_PATH_COLLISION);
    assert_eq!(
        diagnostic.source.as_deref(),
        Some("generator.lua_table.symbols")
    );
    assert_eq!(diagnostic.current_value.as_deref(), Some("item_types.lua"));
}

#[test]
fn exports_non_unique_and_composite_indexes() {
    let meta = MetaModel::from_toml_str(
        r#"
                [[tables]]
                name = "class_levels"
                sources = [{ path = "class_levels.csv" }]

                [[tables.fields]]
                name = "class_id"
                type = "int"

                [[tables.fields]]
                name = "level"
                type = "int"

                [[tables.fields]]
                name = "label"
                type = "string"

                [[tables.indexes]]
                name = "by_class_level"
                fields = ["class_id", "level"]
                unique = true

                [[tables.indexes]]
                name = "by_class"
                fields = ["class_id"]
            "#,
    )
    .expect("meta should load");
    let linked = meta.link().expect("meta should link");
    let data_set = DataSet::new(vec![DataTable::new(
        "class_levels",
        vec![
            BTreeMap::from([
                ("class_id".to_owned(), "1".to_owned()),
                ("level".to_owned(), "1".to_owned()),
                ("label".to_owned(), "Warrior 1".to_owned()),
            ]),
            BTreeMap::from([
                ("class_id".to_owned(), "1".to_owned()),
                ("level".to_owned(), "2".to_owned()),
                ("label".to_owned(), "Warrior 2".to_owned()),
            ]),
        ],
    )]);

    let artifacts = LuaTableExporter
        .export(
            PathBuf::from("out").as_path(),
            &lua_task(),
            &linked,
            &TargetTags::empty(),
            &TypedExportView::for_target(&linked, &data_set, &TargetTags::empty()).unwrap(),
        )
        .expect("lua should export");
    let class_levels = artifacts
        .iter()
        .find(|artifact| artifact.path.ends_with("class_levels.lua"))
        .expect("class levels artifact");
    let ArtifactContent::Text(content) = &class_levels.content else {
        panic!("text artifact")
    };
    assert!(content.contains("function T.get_by_class_level(k1, k2)"));
    assert!(content.contains("return level_1[k2]"));
    assert!(content.contains("function T.get_by_class(k1)"));
    assert!(content.contains("bucket[#bucket + 1] = row"));
}

#[test]
fn lua_index_capabilities_preserve_exact_lookups_and_skip_unsupported_indexes() {
    crate::generator::index_tests::check_matrix("lua");
    let meta=MetaModel::from_toml_str(r#"
[[tables]]
name="items"
sources = [{ path = "items.csv" }]
primary_index="by_id"
fields=[
 {name="id",type="int",required=true},
 {name="pool",type="int",required=true},
 {name="weight",type="int",required=true},
 {name="tags",type="int[]",required=true},
 {name="secret",type="int",required=true,export_when={any=["server"]}}
]
indexes=[
 {name="by_id",fields=["id"],unique=true,storage="dense"},
 {name="by_window",kind="interval",start="id",end="weight",overlap="allow"},
 {name="by_period",kind="interval",fields=["pool"],start="id",end="weight"},
 {name="by_tag",kind="inverted",fields=["tags"]},
 {name="by_sale",fields=["pool"],where={id=1}},
 {name="by_pool",fields=["pool"],kind="weighted",weight="weight",storage="prefix_sum",distinct_by=["id"]},
 {name="by_sorted",fields=["pool"],order_by=["id"]},
 {name="by_level",fields=["weight"],ordered=true},
 {name="by_hidden",fields=["secret"]},
 {name="by_chance",fields=["pool"],kind="weighted",weight="secret"},
 {name="by_rank",fields=["pool"],order_by=["secret"]},
 {name="by_distinct",fields=["pool"],kind="weighted",weight="weight",distinct_by=["secret"]},
 {name="by_server",fields=["pool"],export_when={any=["server"]}}
]
"#).unwrap();
    let linked = meta.link().unwrap();
    let rows = [("2", "4"), ("1", "2")].map(|(id, weight)| {
        BTreeMap::from([
            ("id".into(), id.into()),
            ("pool".into(), "7".into()),
            ("weight".into(), weight.into()),
            ("tags".into(), "[1,2]".into()),
            ("secret".into(), id.into()),
        ])
    });
    let data = DataSet::new(vec![DataTable::new("items", rows.into())]);
    for target in ["client", "server"] {
        let tags = TargetTags::new([target]);
        let view = TypedExportView::for_target(&linked, &data, &tags).unwrap();
        let artifacts = LuaTableExporter
            .export(
                std::path::Path::new("out"),
                &lua_task(),
                &linked,
                &tags,
                &view,
            )
            .unwrap();
        let module = artifacts
            .iter()
            .find(|a| a.path.ends_with("items.lua"))
            .unwrap();
        let ArtifactContent::Text(code) = &module.content else {
            panic!("expected Lua source")
        };
        for name in ["window", "period", "tag", "sale"] {
            assert!(!code.contains(&format!("by_{name}")), "{target}: {name}");
        }
        for name in ["hidden", "chance", "rank", "distinct", "server"] {
            assert_eq!(
                code.contains(&format!("function T.get_by_{name}(")),
                target == "server",
                "{target}: {name}"
            );
        }
        for name in ["id", "pool", "sorted", "level"] {
            assert!(code.contains(&format!("function T.get_by_{name}(")));
        }
        if let Some(lua) = ["lua5.4", "lua5.3", "lua", "lua5.5", "luajit"]
            .into_iter()
            .find(|cmd| std::process::Command::new(cmd).arg("-v").output().is_ok())
        {
            let dir = tempdir().unwrap();
            fs::write(dir.path().join("items.lua"), code).unwrap();
            let output = std::process::Command::new(lua)
                .current_dir(dir.path())
                .args([
                    "-e",
                    r#"
local t = dofile('items.lua')
assert(t.get_by_id(1).weight == 2 and t.get_by_id(0) == nil)
assert(t.get_by_level(4)[1].id == 2)
assert(t.get_by_pool(7)[2] == t.get_by_id(1))
assert(t.get_by_sorted(7)[1].id == 2)
assert(t.get_by_window == nil and t.get_by_sale == nil and t.get_by_tag == nil)
"#,
                ])
                .output()
                .unwrap();
            assert!(
                output.status.success(),
                "{}",
                String::from_utf8_lossy(&output.stderr)
            );
        }
    }
}

#[test]
fn lua_rejects_hidden_primary_index_and_key() {
    for (key, index) in [("export=false", ""), ("", "export=false")] {
        let meta = MetaModel::from_toml_str(&format!(
            r#"
[[tables]]
name="items"
sources = [{{ path = "items.csv" }}]
primary_index="by_id"
[[tables.fields]]
name="id"
type="int"
required=true
{key}
[[tables.indexes]]
name="by_id"
fields=["id"]
unique=true
{index}
"#
        ))
        .unwrap();
        let linked = meta.link().unwrap();
        let tags = TargetTags::empty();
        let data = DataSet::new(vec![DataTable::new(
            "items",
            vec![BTreeMap::from([("id".into(), "1".into())])],
        )]);
        let view = TypedExportView::for_target(&linked, &data, &tags).unwrap();
        let error = LuaTableExporter
            .export(
                std::path::Path::new("out"),
                &lua_task(),
                &linked,
                &tags,
                &view,
            )
            .unwrap_err();
        assert_eq!(
            expect_single_diagnostic(error).code,
            CF_GENERATOR_UNSUPPORTED_DATA_INPUT
        );
    }
}

fn export_index_case(indexes: &str) -> crate::Result<String> {
    let meta = MetaModel::from_toml_str(&format!(
        r#"
[[tables]]
name="items"
sources = [{{ path = "items.csv" }}]
fields=[
 {{name="id",type="int",required=true}},
 {{name="code",type="int",required=false}},
 {{name="level_1",type="bool",required=false}}
]
indexes=[{indexes}]
"#
    ))
    .unwrap();
    let linked = meta.link().unwrap();
    let rows = [
        ("1", "", "false"),
        ("2", "0", ""),
        ("3", "7", "false"),
        ("4", "8", "true"),
    ]
    .map(|(id, code, flag)| {
        BTreeMap::from([
            ("id".into(), id.into()),
            ("code".into(), code.into()),
            ("level_1".into(), flag.into()),
        ])
    });
    let data = DataSet::new(vec![DataTable::new("items", rows.into())]);
    let tags = TargetTags::empty();
    let view = TypedExportView::for_target(&linked, &data, &tags).unwrap();
    let files = LuaTableExporter.export(
        std::path::Path::new("out"),
        &lua_task(),
        &linked,
        &tags,
        &view,
    )?;
    let ArtifactContent::Text(code) = &files
        .iter()
        .find(|a| a.path.ends_with("items.lua"))
        .unwrap()
        .content
    else {
        panic!()
    };
    Ok(code.clone())
}

#[test]
fn lua_index_optional_keys_and_private_names() {
    let code = export_index_case(
        r#"
 {name="code",fields=["code"],unique=true},
 {name="rows",fields=["code"]},
 {name="k1",fields=["level_1"]},
 {name="level_1",fields=["code","level_1"]},
 {name="lookup",fields=["level_1","code"],unique=true},
 {name="T",fields=["id"],unique=true,primary=true}
"#,
    )
    .unwrap();
    assert!(code.contains("k1 ~= nil and k2 ~= nil"));
    if let Some(lua) = ["lua5.4", "lua5.3", "lua", "lua5.5", "luajit"]
        .into_iter()
        .find(|cmd| std::process::Command::new(cmd).arg("-v").output().is_ok())
    {
        let dir = tempdir().unwrap();
        fs::write(dir.path().join("items.lua"), code).unwrap();
        let result = std::process::Command::new(lua)
            .current_dir(dir.path())
            .args([
                "-e",
                r#"
local t=dofile("items.lua")
assert(#t.rows==4 and t.get_t(1)==t.rows[1])
assert(t.get_code(nil)==nil and t.get_code(0)==t.rows[2])
assert(t.get_rows(0)[1]==t.rows[2] and t.get_rows(nil)==nil)
assert(#t.get_k1(false)==2 and t.get_k1(false)[1]==t.rows[1])
assert(t.get_level_1(nil,false)==nil and t.get_level_1(0,nil)==nil)
assert(t.get_level_1(7,false)[1]==t.rows[3])
assert(t.get_lookup(true,8)==t.rows[4] and t.get_lookup(false,nil)==nil)
"#,
            ])
            .output()
            .unwrap();
        assert!(
            result.status.success(),
            "{}",
            String::from_utf8_lossy(&result.stderr)
        );
    }
}

#[test]
fn lua_index_rejects_missing_primary_components_and_duplicate_helpers() {
    for (indexes, reason) in [
        (
            r#"{name="pk",fields=["code"],unique=true,primary=true}"#,
            "code",
        ),
        (
            r#"{name="pk",fields=["id","level_1"],unique=true,primary=true}"#,
            "level_1",
        ),
        (
            r#"{name="ByCode",fields=["id"]},{name="bycode",fields=["code"]}"#,
            "get_bycode",
        ),
    ] {
        let err = expect_single_diagnostic(export_index_case(indexes).unwrap_err());
        assert_eq!(err.code, CF_GENERATOR_UNSUPPORTED_DATA_INPUT);
        assert!(err.message.contains(reason), "{err:?}");
    }
}

#[test]
fn lua_linked_helper_rejects_unavailable_target_index() {
    let meta=MetaModel::from_toml_str(r#"
[[tables]]
name="items"
sources = [{ path = "items.csv" }]
fields=[
 {name="id",type="int",required=true},
 {name="code",type="int",required=true},
 {name="parent",type="int",required=true,foreign_key={target_table="items",target_index="by_code",linked_field="owner"}}
]
indexes=[
 {name="by_id",fields=["id"],unique=true,primary=true},
 {name="by_code",fields=["code"],unique=true,export_when={any=["server"]}}
]
"#).unwrap();
    let linked = meta.link().unwrap();
    let data = DataSet::new(vec![DataTable::new(
        "items",
        vec![BTreeMap::from([
            ("id".into(), "1".into()),
            ("code".into(), "2".into()),
            ("parent".into(), "2".into()),
        ])],
    )]);
    for target in ["client", "server"] {
        let tags = TargetTags::new([target]);
        let view = TypedExportView::for_target(&linked, &data, &tags).unwrap();
        let result = LuaTableExporter.export(
            std::path::Path::new("out"),
            &lua_task(),
            &linked,
            &tags,
            &view,
        );
        if target == "client" {
            assert!(
                expect_single_diagnostic(result.unwrap_err())
                    .message
                    .contains("items.by_code")
            );
        } else {
            result.unwrap();
        }
    }
}
