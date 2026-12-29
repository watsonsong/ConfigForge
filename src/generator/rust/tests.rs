// Copyright (c) 2026 ConfigForge contributors
// SPDX-License-Identifier: Apache-2.0

use std::fs;

use tempfile::tempdir;

use crate::{
    artifact::{ArtifactWriteMode, ArtifactWriter},
    code_artifact::{
        CaseStyle, CodeExportInput, CodeGenerator, RuntimeInterfaceEmit, RuntimeInterfaceMode,
        tests::{
            assert_duplicate_generated_identifier, expect_single_diagnostic,
            indexed_source_order_fixture, input_for, linked_fixture, source_order_fixture,
        },
    },
    meta::{MetaModel, TargetTags},
    runtime_contract::RuntimeDataFile,
};
use serde_json::Value;

use super::{LANGUAGE, RustCodeGenerator, RustCodegenOptions};

#[test]
fn emits_loader_table_and_index_helpers() {
    let meta = linked_fixture();
    let mut input = input_for(&meta, LANGUAGE);
    input.target.options.language_options.insert(
        LANGUAGE.to_owned(),
        toml::Value::try_from(RustCodegenOptions {
            derive_serde: true,
            ..RustCodegenOptions::default()
        })
        .expect("rust options"),
    );

    let files = RustCodeGenerator.generate(&input).expect("rust code");
    let content = &files[0].content;

    assert!(!content.contains("pub use config_forge_runtime_reader_core"));
    assert!(content.contains("pub trait RuntimeDataLoader"));
    assert!(content.contains("pub trait RuntimeDataReader"));
    assert!(content.contains("pub struct RuntimeDataError"));
    assert!(content.contains("pub type RuntimeDataResult<T> = Result<T, RuntimeDataError>;"));
    assert!(content.contains("pub const CONFIG_FORGE_READER_CONTRACT_VERSION: &str = \"1.0\";"));
    assert!(content.contains("pub const REQUIRED_CONFIG_FORGE_READER_CONTRACT: &str = \"^1.0\";"));
    assert!(content.contains("pub const DATA_FILE: &'static str = \"items\";"));
    assert!(!content.contains("RuntimeDataFormat"));
    assert!(!content.contains("RuntimeDataDecoder"));
    assert!(!content.contains("load_bytes"));
    assert!(content.contains("serde::Serialize, serde::Deserialize"));
    assert!(content.contains("#[serde(rename = \"common\")]"));
    assert!(content.contains("#[serde(rename = \"display_name\")]"));
    assert!(content.contains("pub enum ItemRarity"));
    assert!(content.contains("pub struct RewardInfo"));
    assert!(content.contains("pub struct ItemsRow"));
    assert!(content.contains(
        "fn read_from_reader<R: RuntimeDataReader>(reader: &R) -> RuntimeDataResult<Self>"
    ));
    assert!(content.contains("reader.read_list_len()?"));
    assert!(!content.contains("reader.read_array_len()?"));
    assert!(content.contains("pub fn get_by_id"));
    assert!(content.contains("pub fn find_by_rarity"));
    assert!(content.contains("pub struct GameData"));
    assert!(content.contains("pub trait GameDataAccess"));
    assert!(content.contains("impl GameDataAccess for GameData"));
    assert!(content.contains("pub struct LazyGameData<L: RuntimeDataLoader>"));
    assert!(content.contains("items: OnceCell<ItemsTable>"));
    assert!(content.contains("pub fn new(loader: L) -> Self"));
    assert!(content.contains("pub fn preload_all(&self) -> RuntimeDataResult<()>"));
    assert!(content.contains("impl<L: RuntimeDataLoader> GameDataAccess for LazyGameData<L>"));
    assert!(content.contains("let value = ItemsTable::load(&self.loader)?;"));
}

#[test]
fn parses_and_validates_rust_runtime_interface_options() {
    let meta = linked_fixture();
    let mut input = input_for(&meta, LANGUAGE);
    input.target.options.language_options.insert(
        LANGUAGE.to_owned(),
        toml::from_str(
            r#"
                runtime_interface = "external"
                runtime_interface_emit = "reference"
                runtime_core_path = "crate::runtime"
            "#,
        )
        .expect("toml value"),
    );

    let options = input
        .target
        .options
        .language_options::<RustCodegenOptions>(LANGUAGE)
        .expect("rust options");
    assert_eq!(options.runtime_interface, RuntimeInterfaceMode::External);
    assert_eq!(
        options.runtime_interface_emit,
        RuntimeInterfaceEmit::Reference
    );
    assert_eq!(options.runtime_core_path.as_deref(), Some("crate::runtime"));

    RustCodeGenerator
        .generate(&input)
        .expect("external runtime options should generate");
    let external_files = RustCodeGenerator
        .generate(&input)
        .expect("external runtime options should generate");
    assert_eq!(external_files.len(), 2);
    let external_content = &external_files[0].content;
    assert!(external_content.contains("pub use crate::runtime::{"));
    assert!(!external_content.contains("pub trait RuntimeDataReader"));
    assert_eq!(
        external_files[1]
            .path
            .file_name()
            .and_then(|name| name.to_str()),
        Some("config_forge_runtime_interface.json")
    );
    assert_runtime_manifest(
        &external_files[1].content,
        "rust",
        &[("runtime_core_path", "crate::runtime")],
        &[(
            "json",
            "runtime/rust/serde_json_reader",
            "serde_json",
            "stable",
        )],
    );

    input.target.options.language_options.insert(
        LANGUAGE.to_owned(),
        toml::from_str(
            r#"
                runtime_interface_emit = "reference"
            "#,
        )
        .expect("toml value"),
    );
    let error = RustCodeGenerator.generate(&input).unwrap_err();
    let diagnostic = expect_single_diagnostic(error);
    assert!(
        diagnostic
            .message
            .contains("requires runtime_interface=external"),
        "unexpected error: {}",
        diagnostic.message
    );

    input.target.options.language_options.insert(
        LANGUAGE.to_owned(),
        toml::from_str(
            r#"
                runtime_interface = "external"
                runtime_core_path = ""
            "#,
        )
        .expect("toml value"),
    );
    let error = RustCodeGenerator.generate(&input).unwrap_err();
    let diagnostic = expect_single_diagnostic(error);
    assert!(
        diagnostic.message.contains("runtime_core_path"),
        "unexpected error: {}",
        diagnostic.message
    );
}

fn assert_runtime_manifest(
    content: &str,
    language: &str,
    fields: &[(&str, &str)],
    runtime_readers: &[(&str, &str, &str, &str)],
) {
    let manifest: Value = serde_json::from_str(content).expect("runtime manifest should be JSON");
    assert_eq!(
        manifest["contract"],
        crate::code_artifact::runtime_interface::RUNTIME_READER_CONTRACT
    );
    assert_eq!(
        manifest["contract_version"],
        crate::code_artifact::runtime_interface::RUNTIME_READER_CONTRACT_VERSION
    );
    assert_eq!(
        manifest["required_contract"],
        crate::code_artifact::runtime_interface::REQUIRED_RUNTIME_READER_CONTRACT
    );
    assert_eq!(manifest["language"], language);
    assert_eq!(manifest["emit"], "reference");
    assert_eq!(manifest["runtime_interface"], "external");
    for (key, value) in fields {
        assert_eq!(manifest[*key], *value, "manifest field {key}");
    }
    let readers = manifest["runtime_readers"]
        .as_array()
        .expect("runtime_readers should be an array");
    assert_eq!(readers.len(), runtime_readers.len());
    for (reader, (format, adapter, parser_backend, support_level)) in
        readers.iter().zip(runtime_readers)
    {
        assert_eq!(reader["format"], *format);
        assert_eq!(reader["adapter"], *adapter);
        assert_eq!(reader["parser_backend"], *parser_backend);
        assert_eq!(reader["adapter_support_level"], *support_level);
    }
}

#[test]
fn generate_to_sink_matches_legacy_generate_output() {
    let meta = linked_fixture();
    let temp_dir = tempdir().expect("temp dir");
    let mut input = input_for(&meta, LANGUAGE);
    input.target.out_dir = temp_dir.path().join("rust_out");

    let legacy = RustCodeGenerator
        .generate(&input)
        .expect("legacy rust code");
    let sink = ArtifactWriter::new(ArtifactWriteMode::Direct).open_sink();
    RustCodeGenerator
        .generate_to_sink(&input, &sink)
        .expect("streamed rust code");
    let result = sink.finish().expect("sink should finish");

    assert_eq!(legacy.len(), 1);
    assert_eq!(result.entries.len(), 1);
    assert_eq!(result.entries[0].path, legacy[0].path);
    assert_eq!(result.entries[0].bytes, legacy[0].content.len());
    assert_eq!(
        fs::read_to_string(&legacy[0].path).expect("streamed rust file"),
        legacy[0].content
    );
}

#[test]
fn source_order_apis_are_opt_in() {
    let meta = source_order_fixture();
    let input = input_for(&meta, LANGUAGE);

    let files = RustCodeGenerator.generate(&input).expect("rust code");
    let content = &files[0].content;

    assert!(content.contains("pub struct ItemsTable"));
    assert!(!content.contains("pub fn row_at(&self, row_index: usize) -> Option<&ItemsRow>"));
    assert!(!content.contains("pub fn rows(&self) -> &[ItemsRow]"));
    assert!(content.contains("pub struct CharacterSurnamesTable"));
    assert!(content.contains("pub fn len(&self) -> usize { self.rows.len() }"));
    assert!(content.contains("pub fn rows(&self) -> &[CharacterSurnamesRow]"));
    assert!(
        content.contains("pub fn row_at(&self, row_index: usize) -> Option<&CharacterSurnamesRow>")
    );
}

#[test]
fn indexed_source_order_table_emits_indexes_and_ordinal_apis() {
    let meta = indexed_source_order_fixture();
    let input = input_for(&meta, LANGUAGE);

    let files = RustCodeGenerator.generate(&input).expect("rust code");
    let content = &files[0].content;

    assert!(content.contains("pub fn len(&self) -> usize { self.rows.len() }"));
    assert!(content.contains("pub fn is_empty(&self) -> bool { self.rows.is_empty() }"));
    assert!(content.contains("pub fn rows(&self) -> &[ItemsRow]"));
    assert!(content.contains("pub fn row_at(&self, row_index: usize) -> Option<&ItemsRow>"));
    assert!(content.contains("pub fn get_by_id(&self, id: i64) -> Option<&ItemsRow>"));
    assert!(content.contains("pub fn find_by_rarity(&self, rarity: String) -> Vec<&ItemsRow>"));
}

#[test]
fn rejects_source_order_index_collisions() {
    let meta = source_order_index_conflict_fixture("rows");

    assert_duplicate_generated_identifier(
        RustCodeGenerator.generate(&input_for(&meta, LANGUAGE)),
        LANGUAGE,
        "duplicate generated identifier `rows`",
        "table `items` repository fields",
    );
}

#[test]
fn rejects_source_order_relation_and_helper_collisions() {
    let meta = source_order_relation_conflict_fixture("rows_link", "rows");

    assert_duplicate_generated_identifier(
        RustCodeGenerator.generate(&input_for(&meta, LANGUAGE)),
        LANGUAGE,
        "duplicate generated identifier `rows_link`",
        "table `items` row fields",
    );
}

#[test]
fn emits_fragment_structs_and_optional_row_members() {
    let meta = fragment_fixture();

    let rust = RustCodeGenerator
        .generate(&input_for(&meta, LANGUAGE))
        .expect("rust code");
    let rust_content = &rust[0].content;
    assert!(rust_content.contains("pub struct ItemsWeaponFragment"));
    assert!(rust_content.contains("pub weapon: Option<ItemsWeaponFragment>"));
    assert!(!rust_content.contains("pub struct ItemsAttributesFragment"));
    assert!(rust_content.contains("pub attributes: Option<AttributeSet>"));
    assert!(rust_content.contains("pub fn has_weapon(&self) -> bool"));

    let client_rust = RustCodeGenerator
        .generate(&CodeExportInput {
            target_tags: TargetTags::new(["client"]),
            ..input_for(&meta, LANGUAGE)
        })
        .expect("client rust code");
    let client_rust_content = &client_rust[0].content;
    assert!(client_rust_content.contains("pub struct ItemsClientMarkerFragment"));
    assert!(client_rust_content.contains("pub client_marker: Option<ItemsClientMarkerFragment>"));
    assert!(client_rust_content.contains("pub fn has_client_marker(&self) -> bool"));
    assert!(!client_rust_content.contains("server_marker"));
}

#[test]
fn emits_optional_scalar_and_struct_field_types() {
    let meta = optional_field_fixture();
    let mut input = input_for(&meta, LANGUAGE);
    input.runtime_data_files = vec![RuntimeDataFile {
        table_name: "items".to_owned(),
        path: "items.bin".to_owned(),
        format: "bin".to_owned(),
    }];

    let rust = RustCodeGenerator.generate(&input).expect("rust code");
    let content = &rust[0].content;

    assert!(content.contains("pub bonus: Option<i64>,"));
    assert!(content.contains("pub note: Option<String>,"));
    assert!(content.contains("pub payload: Option<RewardInfo>,"));
    assert!(content.contains("bonus: read_optional_i64(reader, \"bonus\")?"));
    assert!(content.contains(
        "payload: with_optional_field(reader, \"payload\", RewardInfo::read_from_reader)?"
    ));
    assert!(!content.contains("read_from_binary_reader"));
}

#[test]
fn sanitizes_gen_keyword_across_api_surface() {
    let meta = MetaModel::from_toml_str(
        r#"
            [[enums]]
            name = "gen_enum"

            [[enums.values]]
            name = "gen"

            [[structs]]
            name = "gen"

            [[structs.fields]]
            name = "gen"
            type = "int"
            required = true

            [[tables]]
            name = "gen"
            sources = [{ path = "gen.csv" }]
            primary_index = "gen"

            [[tables.fields]]
            name = "gen"
            type = "int"
            required = true

            [[tables.fields]]
            name = "kind"
            type = "gen_enum"
            required = true

            [[tables.fields]]
            name = "payload"
            type = "gen"
            required = true

            [[tables.indexes]]
            name = "gen"
            fields = ["gen"]
            unique = true
            primary = true
        "#,
    )
    .expect("meta should load");
    let mut input = input_for(&meta, LANGUAGE);
    input.target.options.naming.enum_value = CaseStyle::Preserve;
    input.runtime_data_files = vec![RuntimeDataFile {
        table_name: "gen".to_owned(),
        path: "gen.json".to_owned(),
        format: "json".to_owned(),
    }];

    let files = RustCodeGenerator.generate(&input).expect("rust code");
    let content = &files[0].content;

    assert!(content.contains("pub enum GenEnum"));
    assert!(content.contains("    gen_,"));
    assert!(content.contains("match reader.read_enum_index(&["));
    assert!(content.contains("            \"gen\","));
    assert!(content.contains("            0 => Ok(Self::gen_),"));
    assert!(content.contains("pub struct Gen"));
    assert!(content.contains("pub gen_: i64,"));
    assert!(content.contains("pub struct GenRow"));
    assert!(content.contains("pub struct GenTable"));
    assert!(content.contains("gen_: HashMap<i64, usize>"));
    assert!(content.contains("pub fn get_by_gen(&self, gen_: i64) -> Option<&GenRow>"));
    assert!(content.contains("pub gen_: GenTable,"));
    assert!(content.contains("gen_: GenTable::load(loader)?"));
}

#[test]
fn emits_object_table_as_typed_object_not_repository() {
    let meta = object_table_fixture();
    let input = input_for(&meta, LANGUAGE);

    let files = RustCodeGenerator.generate(&input).expect("rust code");
    let content = &files[0].content;

    assert!(content.contains("pub trait RuntimeDataReader"));
    assert!(content.contains("pub game_config: GameConfigRow,"));
    assert!(content.contains("game_config: OnceCell<GameConfigRow>"));
    assert!(content.contains("let value = GameConfigRow::load(&self.loader)?;"));
    assert!(content.contains("impl GameConfigRow"));
    assert!(content.contains("let root = loader.open(Self::DATA_FILE)?;"));
    assert!(content.contains("Self::read_from_reader(&root)"));
    assert!(!content.contains("pub struct GameConfigTable"));
    assert!(!content.contains("from_rows"));
    assert!(!content.contains("pub fn rows(&self)"));
}

#[test]
fn rejects_duplicate_generated_field_names() {
    let meta = duplicate_field_fixture();

    assert_duplicate_generated_identifier(
        RustCodeGenerator.generate(&input_for(&meta, LANGUAGE)),
        "rust codegen",
        "duplicate generated identifier `foo_bar`",
        "table `items` row fields",
    );
}

#[test]
fn rejects_duplicate_top_level_generated_types() {
    let meta = duplicate_top_level_fixture();

    assert_duplicate_generated_identifier(
        RustCodeGenerator.generate(&input_for(&meta, LANGUAGE)),
        LANGUAGE,
        "duplicate generated identifier `ItemsRow`",
        "top-level types",
    );
}

#[test]
fn rejects_runtime_reader_trait_name_conflicts() {
    let meta = MetaModel::from_toml_str(
        r#"
            [[structs]]
            name = "runtime_data_reader"

            [[structs.fields]]
            name = "value"
            type = "int"
        "#,
    )
    .expect("meta should load");

    assert_duplicate_generated_identifier(
        RustCodeGenerator.generate(&input_for(&meta, LANGUAGE)),
        "rust codegen",
        "duplicate generated identifier `RuntimeDataReader`",
        "top-level types",
    );
}

#[test]
fn rejects_lazy_game_data_top_level_name_conflicts() {
    let meta = MetaModel::from_toml_str(
        r#"
            [[structs]]
            name = "LazyGameData"

            [[structs.fields]]
            name = "value"
            type = "int"
        "#,
    )
    .expect("meta should load");

    assert_duplicate_generated_identifier(
        RustCodeGenerator.generate(&input_for(&meta, LANGUAGE)),
        "rust codegen",
        "duplicate generated identifier `LazyGameData`",
        "top-level types",
    );
}

fn fragment_fixture() -> MetaModel {
    MetaModel::from_toml_str(
        r#"
            [[structs]]
            name = "AttributeSet"

            [[structs.fields]]
            name = "attack"
            type = "int"

            [[tables]]
            name = "items"
            sources = [{ path = "items.csv" }]
            polymorphic = true

            [[tables.fields]]
            name = "id"
            type = "int"

            [[tables.fragments]]
            name = "weapon"

            [[tables.fragments.fields]]
            name = "power"
            type = "int"

            [[tables.fragments]]
            name = "attributes"
            type = "AttributeSet"

            [[tables.fragments]]
            name = "client_marker"
            export_when = { any = ["client"] }

            [[tables.fragments]]
            name = "server_marker"
            export_when = { any = ["server"] }

            [[tables.fragments.fields]]
            name = "value"
            type = "int"
        "#,
    )
    .expect("meta should load")
}

fn object_table_fixture() -> MetaModel {
    MetaModel::from_toml_str(
        r#"
            [[tables]]
            name = "game_config"
            kind = "object"
            sources = [{ path = "game_config.csv" }]

            [[tables.fields]]
            name = "max_level"
            type = "int"
        "#,
    )
    .expect("meta should load")
}

fn source_order_index_conflict_fixture(index_name: &str) -> MetaModel {
    MetaModel::from_toml_str(&format!(
        r#"
            [[tables]]
            name = "items"
            sources = [{{ path = "items.csv" }}]
            preserve_source_order = true

            [[tables.fields]]
            name = "id"
            type = "int"

            [[tables.indexes]]
            name = "{index_name}"
            fields = ["id"]
            unique = true
        "#
    ))
    .expect("meta should load")
}

fn source_order_relation_conflict_fixture(field_name: &str, linked_field_name: &str) -> MetaModel {
    MetaModel::from_toml_str(&format!(
        r#"
            [[tables]]
            name = "items"
            sources = [{{ path = "items.csv" }}]
            preserve_source_order = true
            primary_index = "by_id"

            [[tables.fields]]
            name = "id"
            type = "int"
            required = true

            [[tables.fields]]
            name = "{field_name}"
            type = "int"
            foreign_key = {{ name = "item", target_table = "items", linked_field = "{linked_field_name}" }}

            [[tables.indexes]]
            name = "by_id"
            fields = ["id"]
            unique = true
            primary = true
        "#
    ))
    .expect("meta should load")
}

fn optional_field_fixture() -> MetaModel {
    MetaModel::from_toml_str(
        r#"
            [[structs]]
            name = "RewardInfo"

            [[structs.fields]]
            name = "amount"
            type = "int"

            [[structs.fields]]
            name = "note"
            type = "string"
            required = false

            [[tables]]
            name = "items"
            sources = [{ path = "items.csv" }]
            primary_index = "by_id"

            [[tables.fields]]
            name = "id"
            type = "int"

            [[tables.fields]]
            name = "bonus"
            type = "int"
            required = false

            [[tables.fields]]
            name = "note"
            type = "string"
            required = false

            [[tables.fields]]
            name = "payload"
            type = "RewardInfo"
            required = false

            [[tables.indexes]]
            name = "by_id"
            fields = ["id"]
            unique = true
            primary = true
        "#,
    )
    .expect("meta should load")
}

fn duplicate_field_fixture() -> MetaModel {
    MetaModel::from_toml_str(
        r#"
            [[tables]]
            name = "items"
            sources = [{ path = "items.csv" }]

            [[tables.fields]]
            name = "foo_bar"
            type = "int"

            [[tables.fields]]
            name = "foo-bar"
            type = "int"
        "#,
    )
    .expect("meta should load")
}

fn duplicate_top_level_fixture() -> MetaModel {
    MetaModel::from_toml_str(
        r#"
            [[structs]]
            name = "items_row"

            [[structs.fields]]
            name = "value"
            type = "int"

            [[tables]]
            name = "items"
            sources = [{ path = "items.csv" }]

            [[tables.fields]]
            name = "id"
            type = "int"
        "#,
    )
    .expect("meta should load")
}

#[test]
fn rust_embedding_is_opt_in_and_rejects_paths_outside_the_output() {
    let meta = indexed_source_order_fixture();
    let mut input = input_for(&meta, LANGUAGE);
    let source = RustCodeGenerator.generate(&input).unwrap();
    assert!(!source[0].content.contains("EMBEDDED_JSON"));
    assert!(!source[0].content.contains("include_str!"));
    for path in [
        "",
        "..",
        "../private",
        "nested/../data",
        "/tmp",
        "C:/data",
        "a\\b",
        "a//b",
        "a\nb",
    ] {
        input.target.options.language_options.insert(
            LANGUAGE.to_owned(),
            toml::Value::try_from(RustCodegenOptions {
                embedded_json_dir: Some(path.to_owned()),
                ..Default::default()
            })
            .unwrap(),
        );
        assert!(RustCodeGenerator.generate(&input).is_err(), "{path:?}");
    }
}

#[test]
fn compiled_embedded_catalog_and_borrowed_indexes_follow_the_target() {
    use std::process::Command;
    let meta = MetaModel::from_toml_str(
        r#"
        [[tables]]
        name="rewards"
        sources = [{ path = "rewards.csv" }]
        primary_index="by_id"
        [[tables.fields]]
        name="id"
        type="int"
        required=true
        [[tables.fields]]
        name="pool"
        type="int"
        required=true
        [[tables.fields]]
        name="label"
        type="string"
        required=true
        [[tables.indexes]]
        name="by_id"
        fields=["id"]
        unique=true
        ordered=true
        [[tables.indexes]]
        name="by_sorted"
        fields=["pool"]
        order_by=["id"]
        [[tables.indexes]]
        name="by_display"
        fields=["pool"]
        order_by=["label",{field="id",direction="desc"}]
        [[tables.indexes]]
        name="by_pool"
        kind="weighted"
        weight="id"
        export_when={any=["server"]}
        fields=["pool"]
        unique=false
        [[tables.indexes]]
        name="by_cached_pair"
        fields=["pool","label"]
        kind="weighted"
        weight="id"
        storage="prefix_sum"
        ordered=true
        [[tables.indexes]]
        name="by_pair"
        fields=["pool","label"]
        ordered=true
        unique=false
        [[tables]]
        name="excluded"
        sources = [{ path = "excluded.csv" }]
        export=false
        [[tables.fields]]
        name="id"
        type="int"
        [[tables]]
        name="base"
        kind="object"
        sources = [{ path = "base.csv" }]
        [[tables.fields]]
        name="level"
        type="int"
        required=true
    "#,
    )
    .unwrap();
    let mut input = input_for(&meta, LANGUAGE);
    input.target_tags = TargetTags::new(["client"]);
    let client = RustCodeGenerator.generate(&input).unwrap();
    assert!(!client[0].content.contains("by_pool"));
    input.target_tags = TargetTags::new(["server"]);
    input.target.options.language_options.insert(
        LANGUAGE.to_owned(),
        toml::Value::try_from(RustCodegenOptions {
            embedded_json_dir: Some("server/data".into()),
            ..Default::default()
        })
        .unwrap(),
    );
    let source = RustCodeGenerator.generate(&input).unwrap();
    let dir = tempdir().unwrap();
    let root = dir.path();
    fs::create_dir_all(root.join("server/data")).unwrap();
    fs::write(root.join("server/data/base.json"), "{}").unwrap();
    fs::write(root.join("server/data/rewards.json"), "[]").unwrap();
    fs::write(root.join("tables.rs"), &source[0].content).unwrap();
    fs::write(
        root.join("main.rs"),
        r#"
        #![allow(dead_code, unused)]
        include!("tables.rs");
        fn main() {
            assert_eq!(GameData::EMBEDDED_JSON, &[("base", "{}"), ("rewards", "[]")]);
            let row = |id, pool| RewardsRow { id, pool, label:"rare".into() };
            let table = RewardsTable::from_rows(vec![row(3,1),row(1,2),row(2,1)]).unwrap();
            assert_eq!(table.first_by_id().unwrap().id,1);
            assert_eq!(table.last_by_id().unwrap().id,3);
            assert_eq!(table.floor_by_id(2).unwrap().id,2);
            assert_eq!(table.ceil_by_id(2).unwrap().id,2);
            assert_eq!(table.prev_by_id(2).unwrap().id,1);
            assert_eq!(table.next_by_id(2).unwrap().id,3);
            assert!(table.floor_by_id(0).is_none());
            assert!(table.ceil_by_id(4).is_none());
            assert_eq!(table.range_by_id(3,1).len(),0);
            assert_eq!(table.range_by_id(1,3).map(|r|r.id).collect::<Vec<_>>(),[1,2]);
            assert_eq!(table.lower_bound_by_pair((1,"rare".into())).len(),3);
            assert_eq!(table.upper_bound_by_pair((1,"rare".into())).len(),1);
            assert_eq!(table.floor_by_pair((1,"rare".into())).unwrap().id,2);
            assert_eq!(table.first_by_sorted(1).unwrap().id,2);
            assert!(table.last_by_sorted(7).is_none());
            assert_eq!(table.range_by_sorted(1,1,3).len(),1);
            assert_eq!(table.find_by_display(1)[0].id,3);
            assert_eq!(table.next_by_display(1,("rare".into(),3)).unwrap().id,2);
            assert_eq!(table.random_by_sorted(1,|n|n-1).unwrap().id,3);
            assert!(table.random_by_sorted(1,|n|n).is_none());
            assert!(table.random_by_sorted(7,|_|panic!()).is_none());
            let mut bounds=vec![];
            let chosen=table.choose_unique_by_pool(1,2,|n|{bounds.push(n);n-1}).unwrap();
            assert_eq!(bounds,[5,3]);
            assert_eq!(chosen.iter().map(|r|r.id).collect::<Vec<_>>(),[2,3]);
            assert!(table.choose_unique_by_pool(1,3,|_|panic!()).is_none());
            assert!(table.choose_unique_by_pool(1,0,|_|panic!()).unwrap().is_empty());
            assert!(table.choose_unique_by_pool(1,2,|n|n).is_none());
            assert_eq!(table.choose_filtered_by_pool(1,|r|r.id!=3,|n|{assert_eq!(n,2);0}).unwrap().id,2);
            assert!(table.choose_filtered_by_pool(1,|_|false,|_|panic!()).is_none());
            assert_eq!(table.total_weight_by_pool(1), Some(5));
            for (ticket, expected) in [3,3,3,2,2].into_iter().enumerate() {
                assert_eq!(table.choose_by_cached_pair(1,"rare".into(), |_|ticket as i64).unwrap().id,expected);
                assert_eq!(table.choose_by_pool(1, |n| {assert_eq!(n,5); ticket as i64}).unwrap().id,expected);
            }
            assert!(table.choose_by_pool(7, |_| panic!()).is_none());
            assert!(table.choose_by_pool(1, |n| n).is_none());
            assert!(table.choose_by_pool(1, |_| -1).is_none());
            for bad in [0,-1,i64::MAX] {
                let invalid = RewardsTable::from_rows(vec![row(1,1),row(bad,1)]).unwrap();
                assert!(invalid.choose_by_cached_pair(1,"rare".into(), |_|panic!()).is_none());
                assert_eq!(invalid.choose_filtered_by_cached_pair(1,"rare".into(),|r|r.id==1, |_|0).unwrap().id,1);
                assert!(invalid.choose_by_pool(1, |_| panic!()).is_none());
                assert!(invalid.choose_unique_by_pool(1,1, |_| panic!()).is_none());
                assert_eq!(invalid.choose_filtered_by_pool(1,|r|r.id==1, |_|0).unwrap().id,1);
            }
            let empty=RewardsTable::from_rows(vec![]).unwrap();
            assert!(empty.first_by_id().is_none());
            assert!(empty.prev_by_id(5).is_none());
            assert_eq!(empty.range_by_id(0,5).len(),0);
            let singleton = RewardsTable::from_rows(vec![row(i64::MAX,1)]).unwrap();
            assert!(singleton.choose_by_pool(1, |n| n-1).is_some());
            let hits = table.iter_by_pool(1);
            assert_eq!(hits.len(), 2);
            assert_eq!(hits.clone().map(|r| r.id).collect::<Vec<_>>(), [3,2]);
            assert!(std::ptr::eq(hits.clone().next().unwrap(),table.get_by_id(3).unwrap()));
            assert_eq!(hits.collect::<Vec<_>>(),table.find_by_pool(1));
            assert_eq!(table.iter_by_pool(7).len(),0);
            assert_eq!(table.find_by_pair(1,"rare".into()), table.find_by_pool(1));
            assert_eq!(table.iter_by_pair(1,"common".into()).count(),0);
        }
    "#,
    )
    .unwrap();
    let bin = root.join(format!("catalog{}", std::env::consts::EXE_SUFFIX));
    let output = Command::new("rustc")
        .current_dir(root)
        .args(["--edition=2021", "main.rs", "-o"])
        .arg(&bin)
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert!(Command::new(bin).status().unwrap().success());
}

#[test]
fn hidden_weight_omits_the_secondary_index() {
    let meta = MetaModel::from_toml_str(
        r#"
        [[tables]]
        name="rewards"
        sources = [{ path = "rewards.csv" }]
        [[tables.fields]]
        name="pool"
        type="int"
        required=true
        [[tables.fields]]
        name="chance"
        type="uint32"
        required=true
        export_when={any=["server"]}
        [[tables.indexes]]
        name="by_pool"
        fields=["pool"]
        kind="weighted"
        weight="chance"
        [[tables.indexes]]
        name="by_rank"
        fields=["pool"]
        order_by=["chance"]
        [[tables.indexes]]
        name="by_available"
        fields=["pool"]
        where={chance=1}
        [[tables.indexes]]
        name="by_exclusive"
        fields=["pool"]
        kind="weighted"
        weight="pool"
        distinct_by=["chance"]
    "#,
    )
    .unwrap();
    let mut input = input_for(&meta, LANGUAGE);
    input.target_tags = TargetTags::new(["client"]);
    let code = RustCodeGenerator.generate(&input).unwrap();
    assert!(!code[0].content.contains("by_pool"));
    assert!(!code[0].content.contains("by_rank"));
    assert!(!code[0].content.contains("by_available"));
    assert!(!code[0].content.contains("by_exclusive"));
    input.target_tags = TargetTags::new(["server"]);
    let code = RustCodeGenerator.generate(&input).unwrap();
    assert!(code[0].content.contains("choose_by_pool"));
    assert!(code[0].content.contains("first_by_rank"));
    assert!(code[0].content.contains("find_by_available"));
    assert!(code[0].content.contains("choose_unique_by_exclusive"));
}

#[test]
fn advanced_indexes_compile_and_query_visible_rows() {
    let meta = MetaModel::from_toml_str(
        r#"
[[tables]]
name="items"
sources = [{ path = "items.csv" }]
primary_index="by_id"
fields=[{name="id",type="int",required=true}]
indexes=[{name="by_id",fields=["id"],unique=true}]
[[tables]]
name="offers"
sources = [{ path = "offers.csv" }]
primary_index="by_id"
fields=[
 {name="id",type="int",required=true},
 {name="category",type="int",required=true},
 {name="item",type="int",required=true, foreign_key={target_table="items",reverse_field="offers"}},
 {name="tags",type="int[]",required=true,foreign_key={target_table="items",reverse_field="tagged_offers"}},
 {name="lo",type="int",required=true},
 {name="hi",type="int",required=true},
 {name="active",type="bool",required=true},
 {name="label",type="string",required=true},
]
indexes=[
 {name="by_id",fields=["id"],unique=true},
 {name="by_tag",kind="inverted",fields=["tags"]},
 {name="by_sale",fields=["item"],ordered=true,where={active=true,category=1,label="yes"}},
 {name="by_level",kind="interval",start="lo",end="hi",bounds="closed",where={active=true}},
 {name="by_event",kind="interval",fields=["item"],start="lo",end="hi",overlap="allow"},
 {name="by_pool",kind="weighted",fields=["item"],weight="id",distinct_by=["category","label"]},
]
"#,
    )
    .unwrap();
    let input = input_for(&meta, LANGUAGE);
    let code = RustCodeGenerator.generate(&input).unwrap();
    let dir = tempdir().unwrap();
    let root = dir.path();
    fs::write(root.join("tables.rs"), &code[0].content).unwrap();
    fs::write(root.join("main.rs"),r#"
#![allow(dead_code,unused)]
include!("tables.rs");
fn main(){
    let make=|id,category,lo,hi,active|OffersRow{id,category,item:7,tags:vec![1,2,1],lo,hi,active,label:"yes".into()};
    let rows=vec![make(1,1,10,20,true),make(2,1,3,15,false),make(3,2,1,5,true)];
    let data=GameData{items:ItemsTable::from_rows(vec![ItemsRow{id:7},ItemsRow{id:9},ItemsRow{id:1},ItemsRow{id:2}]).unwrap(),offers:OffersTable::from_rows(rows).unwrap()};
    let t=&data.offers;
    assert_eq!(t.iter_by_tag(1).map(|r|r.id).collect::<Vec<_>>(),[1,2,3]);
    assert_eq!(t.iter_by_tag(3).len(),0);
    assert_eq!(t.find_by_sale(7).len(),1);
    assert_eq!(t.range_by_sale(0,10).len(),1);
    assert_eq!(t.match_by_level(5).unwrap().id,3);
    assert_eq!(t.match_by_level(10).unwrap().id,1);
    assert!(t.match_by_level(6).is_none());
    assert!(t.match_by_level(0).is_none());
    assert_eq!(t.iter_active_by_event(7,10).map(|r|r.id).collect::<Vec<_>>(),[2,1]);
    assert_eq!(t.iter_active_by_event(7,15).count(),1);
    assert_eq!(t.iter_active_by_event(8,10).count(),0);
    assert_eq!(data.items.get_by_id(1).unwrap().tagged_offers(&data).unwrap().len(),3);
    assert_eq!(data.items.get_by_id(7).unwrap().offers(&data).unwrap().len(),3);
    assert!(data.items.get_by_id(9).unwrap().offers(&data).unwrap().is_empty());
    let mut totals=vec![];
    let picks=t.choose_unique_by_pool(7,2,|n|{totals.push(n);1}).unwrap();
    assert_eq!(totals,[6,3]);
    assert_eq!(picks.iter().map(|r|r.id).collect::<Vec<_>>(),[2,3]);
    assert!(t.choose_unique_by_pool(7,3,|_|panic!()).is_none());
    assert_eq!(t.total_weight_by_pool(7),Some(6));
    assert!(OffersTable::from_rows(vec![make(1,1,1,2,true),make(2,1,2,5,true)]).is_err());
    assert!(OffersTable::from_rows(vec![make(1,1,8,7,true)]).is_err());
}
"#).unwrap();
    let bin = root.join(format!("advanced{}", std::env::consts::EXE_SUFFIX));
    let output = std::process::Command::new("rustc")
        .current_dir(root)
        .args(["--edition=2021", "main.rs", "-o"])
        .arg(&bin)
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert!(std::process::Command::new(bin).status().unwrap().success());
}
