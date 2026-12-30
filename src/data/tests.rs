// Copyright (c) 2026 ConfigForge contributors
// SPDX-License-Identifier: Apache-2.0

use std::{
    fs,
    path::PathBuf,
    sync::{
        Arc, Barrier, Mutex,
        atomic::{AtomicUsize, Ordering},
    },
    thread,
    time::Duration,
};

use tempfile::tempdir;

use crate::{
    ConfigForgeError, Diagnostic,
    diagnostic::code::{
        CF_DATA_DUPLICATE_HEADER, CF_DATA_DUPLICATE_KEY, CF_DATA_INVALID_TYPE,
        CF_DATA_SOURCE_PATH_ESCAPE, CF_DATA_SOURCE_READ_FAILED, CF_DATA_SOURCE_SCHEMA_INVALID,
    },
    meta::MetaModel,
};

use super::*;

fn fragment_row_source(source_row_number: usize, fragments: &[&str]) -> RowSourceInfo {
    RowSourceInfo {
        source_sheet: None,
        source_index: 0,
        source_path: PathBuf::from("weapons.csv"),
        source_row_number,
        fragments: fragments
            .iter()
            .map(|fragment| (*fragment).to_owned())
            .collect(),
        source_role: SourceRole::Base,
        replaces: None,
    }
}

fn plan_source(table_name: &str, path: &str) -> DataSourcePlan {
    DataSourcePlan {
        sheet: None,
        table_name: table_name.to_owned(),
        provider: DataProvider::Csv,
        path: PathBuf::from(path),
        header_row: 1,
        data_start_row: 3,
        fragments: Vec::new(),
        layout: DataSourceLayout::CollectionRecords,
        fields: Vec::new(),
        role: SourceRole::Base,
        primary_key_fields: Vec::new(),
    }
}

fn object_plan_source(table_name: &str, path: &str) -> DataSourcePlan {
    DataSourcePlan {
        layout: DataSourceLayout::ObjectKeyValueRows,
        data_start_row: 2,
        fields: vec!["max_level".to_owned(), "gold_multiplier".to_owned()],
        ..plan_source(table_name, path)
    }
}

fn expect_single_diagnostic(error: ConfigForgeError) -> Diagnostic {
    let ConfigForgeError::ValidationReport(report) = error else {
        panic!("expected structured diagnostic report");
    };
    assert_eq!(report.diagnostics.len(), 1);
    report.diagnostics.into_iter().next().unwrap()
}

#[test]
fn data_provider_parses_supported_values() {
    assert_eq!(DataProvider::parse("csv"), Some(DataProvider::Csv));
    assert_eq!(DataProvider::parse("xlsx"), Some(DataProvider::Xlsx));
    assert_eq!(DataProvider::Csv.as_str(), "csv");
}

#[test]
fn csv_reader_reads_header_and_records() {
    let dir = tempdir().expect("temp dir should exist");
    let csv_path = dir.path().join("items.csv");
    fs::write(&csv_path, "id,name\nID,Name\n1,Sword\n2,Shield\n").expect("csv should be written");

    let table = CsvDataReader::read_table("items", &csv_path).expect("csv should load");

    assert_eq!(table.name, "items");
    assert_eq!(table.row_count(), 2);
    assert!(!table.is_empty());
    assert_eq!(table.rows[0].get("id").map(String::as_str), Some("1"));
    assert_eq!(
        table.rows[1].get("name").map(String::as_str),
        Some("Shield")
    );
    let name_source = table
        .cell_source(1, "name")
        .expect("name cell source should be tracked");
    assert_eq!(name_source.source_path, csv_path);
    assert_eq!(name_source.source_row_number, 4);
    assert_eq!(name_source.source_column_number, 2);
    assert_eq!(name_source.column_index, 1);
    assert_eq!(name_source.source_column_name, "name");
}

#[test]
fn csv_reader_supports_custom_1_based_source_row_layout() {
    let dir = tempdir().expect("temp dir should exist");
    let csv_path = dir.path().join("items.csv");
    fs::write(&csv_path, "sheet,title\nid,name\nID,Name\n1,Sword\n")
        .expect("csv should be written");

    let table =
        CsvDataReader::read_table_with_layout("items", &csv_path, 2, 4).expect("csv should load");

    assert_eq!(table.row_count(), 1);
    assert_eq!(table.rows[0].get("id").map(String::as_str), Some("1"));
    assert_eq!(table.row_sources[0].source_row_number, 4);
}

#[test]
fn csv_reader_reports_parse_errors() {
    let error = CsvDataReader::read_table("items", &PathBuf::from("missing.csv")).unwrap_err();

    let diagnostic = expect_single_diagnostic(error);
    assert_eq!(diagnostic.code, CF_DATA_SOURCE_READ_FAILED);
    assert_eq!(diagnostic.source.as_deref(), Some("data.csv"));
    assert_eq!(diagnostic.domain.as_deref(), Some("data"));
}

#[test]
fn csv_reader_rejects_duplicate_headers_but_allows_empty_header() {
    let dir = tempdir().expect("temp dir should exist");
    let duplicate_path = dir.path().join("duplicate.csv");
    fs::write(&duplicate_path, "id,id\nID,ID\n1,2\n").expect("csv should be written");

    let error = CsvDataReader::read_table("items", &duplicate_path).unwrap_err();
    let diagnostic = expect_single_diagnostic(error);
    assert_eq!(diagnostic.code, CF_DATA_DUPLICATE_HEADER);
    assert!(diagnostic.message.contains("duplicate header `id`"));
    assert_eq!(diagnostic.source.as_deref(), Some("data.csv"));
    assert_eq!(diagnostic.domain.as_deref(), Some("data"));
    assert_eq!(diagnostic.current_value.as_deref(), Some("id"));
    assert_eq!(
        diagnostic.expected.as_deref(),
        Some("unique CSV header name")
    );

    let empty_header_path = dir.path().join("empty_header.csv");
    fs::write(&empty_header_path, ",name\nRaw,Name\nraw,Sword\n").expect("csv should be written");
    let table = CsvDataReader::read_table("items", &empty_header_path).expect("csv should load");

    assert_eq!(table.rows[0].get("").map(String::as_str), Some("raw"));
    assert_eq!(table.rows[0].get("name").map(String::as_str), Some("Sword"));
}

#[test]
fn csv_reader_handles_common_csv_boundaries() {
    let dir = tempdir().expect("temp dir should exist");

    let only_header_path = dir.path().join("only_header.csv");
    fs::write(&only_header_path, "id,name\nID,Name\n").expect("csv should be written");
    let table = CsvDataReader::read_table("items", &only_header_path).expect("csv should load");
    assert!(table.is_empty());

    let quoted_path = dir.path().join("quoted.csv");
    fs::write(
        &quoted_path,
        "id,desc\nID,Description\n1,\"hello, world\"\n2,\"line1\nline2\"\n",
    )
    .expect("csv should be written");
    let table = CsvDataReader::read_table("items", &quoted_path).expect("csv should load");
    assert_eq!(
        table.rows[0].get("desc").map(String::as_str),
        Some("hello, world")
    );
    assert_eq!(
        table.rows[1].get("desc").map(String::as_str),
        Some("line1\nline2")
    );

    let windows_bom_path = dir.path().join("windows_bom.csv");
    fs::write(
        &windows_bom_path,
        "\u{feff}id,name\r\nID,Name\r\n1,Sword\r\n",
    )
    .expect("csv should be written");
    let table = CsvDataReader::read_table("items", &windows_bom_path).expect("csv should load");
    assert_eq!(table.rows[0].get("id").map(String::as_str), Some("1"));
    assert_eq!(table.rows[0].get("name").map(String::as_str), Some("Sword"));
}

#[test]
fn csv_reader_reports_empty_file_and_ragged_rows() {
    let dir = tempdir().expect("temp dir should exist");

    let empty_path = dir.path().join("empty.csv");
    fs::write(&empty_path, "").expect("csv should be written");
    let diagnostic =
        expect_single_diagnostic(CsvDataReader::read_table("items", &empty_path).unwrap_err());
    assert_eq!(diagnostic.code, CF_DATA_SOURCE_SCHEMA_INVALID);
    assert!(diagnostic.message.contains("no header row"));
    assert_eq!(diagnostic.source.as_deref(), Some("data.csv"));

    let missing_path = dir.path().join("missing.csv");
    fs::write(&missing_path, "id,name\nID,Name\n1\n").expect("csv should be written");
    let diagnostic =
        expect_single_diagnostic(CsvDataReader::read_table("items", &missing_path).unwrap_err());
    assert_eq!(diagnostic.code, CF_DATA_SOURCE_READ_FAILED);

    let extra_path = dir.path().join("extra.csv");
    fs::write(&extra_path, "id,name\nID,Name\n1,Sword,extra\n").expect("csv should be written");
    let diagnostic =
        expect_single_diagnostic(CsvDataReader::read_table("items", &extra_path).unwrap_err());
    assert_eq!(diagnostic.code, CF_DATA_SOURCE_READ_FAILED);
}

#[test]
fn data_load_plan_reads_implicit_and_explicit_csv_providers() {
    let meta = MetaModel::from_toml_str(
        r#"
            [[tables]]
            name = "plain_items"
            sources = [{ path = "plain_items.csv" }]

            [[tables.fields]]
            name = "id"
            type = "int"

            [[tables]]
            name = "items"
            sources = [{ provider = "csv", path = "items.csv" }]

            [[tables.fields]]
            name = "id"
            type = "int"
        "#,
    )
    .expect("meta should load");

    let plan = DataLoadPlan::from_meta_model(&meta).expect("plan should build");

    assert_eq!(plan.sources().len(), 2);
    assert_eq!(plan.sources()[0].table_name, "plain_items");
    assert_eq!(plan.sources()[0].provider, DataProvider::Csv);
    assert_eq!(plan.sources()[0].path, PathBuf::from("plain_items.csv"));
    assert_eq!(plan.sources()[0].header_row, 1);
    assert_eq!(plan.sources()[0].data_start_row, 3);
    assert_eq!(
        plan.sources()[0].layout,
        DataSourceLayout::CollectionRecords
    );
    assert_eq!(plan.sources()[1].table_name, "items");
    assert_eq!(plan.sources()[1].path, PathBuf::from("items.csv"));
    assert_eq!(plan.sources()[1].header_row, 1);
    assert_eq!(plan.sources()[1].data_start_row, 3);
    assert_eq!(
        plan.sources()[1].layout,
        DataSourceLayout::CollectionRecords
    );
}

#[test]
fn data_load_plan_reads_source_level_row_layout() {
    let meta = MetaModel::from_toml_str(
        r#"
            [[tables]]
            name = "items"
            sources = [{ path = "items.csv", header_row = 2, data_start_row = 4 }]

            [[tables.fields]]
            name = "id"
            type = "int"

            [[tables]]
            name = "weapons"
            sources = [{ provider = "csv", path = "weapons.csv", header_row = 3, data_start_row = 5 }]

            [[tables.fields]]
            name = "id"
            type = "int"
        "#,
    )
    .expect("meta should load");

    let plan = DataLoadPlan::from_meta_model(&meta).expect("plan should build");

    assert_eq!(plan.sources()[0].path, PathBuf::from("items.csv"));
    assert_eq!(plan.sources()[0].header_row, 2);
    assert_eq!(plan.sources()[0].data_start_row, 4);
    assert_eq!(plan.sources()[1].path, PathBuf::from("weapons.csv"));
    assert_eq!(plan.sources()[1].header_row, 3);
    assert_eq!(plan.sources()[1].data_start_row, 5);
}

#[test]
fn data_load_plan_marks_object_tables_as_key_value_rows() {
    let meta = MetaModel::from_toml_str(
        r#"
            [[tables]]
            name = "game_config"
            kind = "object"
            sources = [{ path = "game_config.csv" }]

            [[tables.fields]]
            name = "max_level"
            type = "int"

            [[tables.fields]]
            name = "start_gold"
            type = "int"
        "#,
    )
    .expect("meta should load");

    let plan = DataLoadPlan::from_meta_model(&meta).expect("plan should build");

    assert_eq!(plan.sources().len(), 1);
    assert_eq!(plan.sources()[0].table_name, "game_config");
    assert_eq!(
        plan.sources()[0].layout,
        DataSourceLayout::ObjectKeyValueRows
    );
    assert_eq!(
        plan.sources()[0].fields,
        vec!["max_level".to_owned(), "start_gold".to_owned()]
    );
    assert_eq!(plan.sources()[0].header_row, 1);
    assert_eq!(plan.sources()[0].data_start_row, 2);
}

#[test]
fn csv_reader_reads_object_key_value_rows_as_one_logical_row() {
    let dir = tempdir().expect("temp dir should exist");
    let csv_path = dir.path().join("game_config.csv");
    fs::write(
        &csv_path,
        "key,title,value\nmax_level,最大等级,100\nstart_gold,初始金币,500\n",
    )
    .expect("csv should be written");

    let table = CsvDataReader::read_object_table(
        "game_config",
        &csv_path,
        &["max_level".to_owned(), "start_gold".to_owned()],
    )
    .expect("object csv should load");

    assert_eq!(table.name, "game_config");
    assert_eq!(table.rows.len(), 1);
    assert_eq!(
        table.rows[0].get("max_level").map(String::as_str),
        Some("100")
    );
    assert_eq!(
        table.rows[0].get("start_gold").map(String::as_str),
        Some("500")
    );
    assert_eq!(table.row_sources[0].source_row_number, 2);
    let start_gold_source = table
        .cell_source(0, "start_gold")
        .expect("object table field source should be tracked");
    assert_eq!(start_gold_source.source_path, csv_path);
    assert_eq!(start_gold_source.source_row_number, 3);
    assert_eq!(start_gold_source.source_column_number, 3);
    assert_eq!(start_gold_source.column_index, 2);
    assert_eq!(start_gold_source.source_column_name, "value");

    let only_header_path = dir.path().join("empty_config.csv");
    fs::write(&only_header_path, "key,title,value\n").expect("csv should be written");
    let table = CsvDataReader::read_object_table("game_config", &only_header_path, &[])
        .expect("only-header object csv should load");
    assert_eq!(table.rows.len(), 1);
    assert!(table.rows[0].is_empty());

    let whitespace_header_path = dir.path().join("whitespace_header.csv");
    fs::write(
        &whitespace_header_path,
        " key , title , value \nmax_level,最大等级,100\n",
    )
    .expect("csv should be written");
    let table = CsvDataReader::read_object_table(
        "game_config",
        &whitespace_header_path,
        &["max_level".to_owned()],
    )
    .expect("whitespace around object csv header names should be accepted");
    assert_eq!(
        table.rows[0].get("max_level").map(String::as_str),
        Some("100")
    );
}

#[test]
fn csv_reader_rejects_invalid_object_key_value_rows() {
    let dir = tempdir().expect("temp dir should exist");
    let cases = [
        (
            "bad_header.csv",
            "field,title,value\nmax_level,最大等级,100\n",
            "object table header must contain",
        ),
        (
            "missing_value_header.csv",
            "key\nmax_level\n",
            "object table header must contain",
        ),
        (
            "extra_header.csv",
            "key,title,value,extra\nmax_level,最大等级,100,ignored\n",
            "object table header must contain",
        ),
        ("empty_key.csv", "key,title,value\n,空键,100\n", "empty key"),
        (
            "duplicate_key.csv",
            "key,title,value\nmax_level,最大等级,100\nmax_level,最大等级覆盖,101\n",
            "duplicates key",
        ),
    ];

    for (file_name, content, expected_message) in cases {
        let path = dir.path().join(file_name);
        fs::write(&path, content).expect("csv should be written");
        let error =
            CsvDataReader::read_object_table("game_config", &path, &["max_level".to_owned()])
                .unwrap_err();
        let diagnostic = expect_single_diagnostic(error);
        assert_eq!(diagnostic.code, CF_DATA_SOURCE_SCHEMA_INVALID);
        assert!(
            diagnostic.message.contains(expected_message),
            "expected message containing `{expected_message}`"
        );
    }
}

#[test]
fn csv_reader_reports_object_table_ragged_rows() {
    let dir = tempdir().expect("temp dir should exist");
    let missing_path = dir.path().join("missing_value.csv");
    fs::write(&missing_path, "key,title,value\nmax_level\n").expect("csv should be written");
    let diagnostic = expect_single_diagnostic(
        CsvDataReader::read_object_table("game_config", &missing_path, &["max_level".to_owned()])
            .unwrap_err(),
    );
    assert_eq!(diagnostic.code, CF_DATA_SOURCE_READ_FAILED);

    let extra_path = dir.path().join("extra_value.csv");
    fs::write(
        &extra_path,
        "key,title,value\nmax_level,最大等级,100,extra\n",
    )
    .expect("csv should be written");
    let diagnostic = expect_single_diagnostic(
        CsvDataReader::read_object_table("game_config", &extra_path, &["max_level".to_owned()])
            .unwrap_err(),
    );
    assert_eq!(diagnostic.code, CF_DATA_SOURCE_READ_FAILED);
}

#[test]
fn data_resolver_resolves_expanded_structs_with_typed_scalars_and_defaults() {
    let meta = MetaModel::from_toml_str(
        r#"
            [[structs]]
            name = "Attributes"

            [[structs.fields]]
            name = "attack"
            type = "int"
            default = 1

            [[structs.fields]]
            name = "max_health"
            type = "int"

            [[tables]]
            name = "characters"
            sources = [{ path = "characters.csv" }]

            [[tables.fields]]
            name = "id"
            type = "string"

            [[tables.fields]]
            name = "attributes"
            type = "Attributes"
        "#,
    )
    .expect("meta should load");
    let linked = meta.link().expect("meta should link");
    let table = DataTable::new(
        "characters",
        vec![
            DataRow::from([
                ("id".to_owned(), "hero".to_owned()),
                ("attributes.attack".to_owned(), "10".to_owned()),
                ("attributes.max_health".to_owned(), "120".to_owned()),
            ]),
            DataRow::from([
                ("id".to_owned(), "mage".to_owned()),
                ("attributes.attack".to_owned(), "".to_owned()),
                ("attributes.max_health".to_owned(), "80".to_owned()),
            ]),
        ],
    );
    let data_set = DataSet::new(vec![table]);

    let resolved = DataResolver::new(&linked)
        .resolve_required_tables(&data_set)
        .expect("data should resolve");
    let table = resolved.table("characters").expect("table should exist");

    let DataValue::Struct(attributes) = &table.rows[0]["attributes"].value else {
        panic!("attributes should resolve as struct");
    };
    assert_eq!(
        attributes["attack"].value,
        DataValue::Scalar(ScalarValue::Int(10))
    );
    assert_eq!(
        attributes["max_health"].value,
        DataValue::Scalar(ScalarValue::Int(120))
    );
    assert_eq!(
        attributes["attack"].source.kind,
        ValueSourceKind::ExplicitCell
    );
    assert_eq!(
        attributes["attack"].source.raw_field_path.as_ref(),
        "attributes.attack"
    );
    assert_eq!(attributes["attack"].source.raw_value.as_deref(), Some("10"));

    let DataValue::Struct(attributes_with_default) = &table.rows[1]["attributes"].value else {
        panic!("attributes should resolve as struct");
    };
    assert_eq!(
        attributes_with_default["attack"].value,
        DataValue::Scalar(ScalarValue::Int(1))
    );
    assert_eq!(
        attributes_with_default["attack"].source.kind,
        ValueSourceKind::DefaultValue
    );
    assert_eq!(
        attributes_with_default["attack"]
            .source
            .raw_field_path
            .as_ref(),
        "attributes.attack"
    );
    assert_eq!(
        attributes_with_default["attack"]
            .source
            .raw_value
            .as_deref(),
        Some("1")
    );
}

#[test]
fn data_resolver_resolves_color_and_vector_builtin_values() {
    let meta = MetaModel::from_toml_str(
        r##"
            [[tables]]
            name = "effects"
            sources = [{ path = "effects.csv" }]

            [[tables.fields]]
            name = "id"
            type = "int"

            [[tables.fields]]
            name = "tint"
            type = "color"
            color_format = "hex_rgb"
            color_channel = "byte"
            color_space = "srgb"
            alpha = "default_opaque"

            [[tables.fields]]
            name = "spawn_position"
            type = "vector3"
            vector_format = "expanded"
            vector_components = ["x", "y", "z"]
            unit = "cm"

            [[tables.fields]]
            name = "grid"
            type = "vector2_int"
            vector_format = "array"
            default = "[4,5]"
        "##,
    )
    .expect("meta should load");
    let linked = meta.link().expect("meta should link");
    let table = DataTable::new(
        "effects",
        vec![DataRow::from([
            ("id".to_owned(), "1".to_owned()),
            ("tint".to_owned(), "#336699".to_owned()),
            ("spawn_position.x".to_owned(), "1.5".to_owned()),
            ("spawn_position.y".to_owned(), "2.5".to_owned()),
            ("spawn_position.z".to_owned(), "3.5".to_owned()),
        ])],
    );
    let data_set = DataSet::new(vec![table]);

    let resolved = DataResolver::new(&linked)
        .resolve_required_tables(&data_set)
        .expect("data should resolve");
    let row = &resolved.table("effects").expect("table should exist").rows[0];

    let DataValue::Color(tint) = &row["tint"].value else {
        panic!("tint should resolve as color");
    };
    assert_eq!(tint.r, 0x33 as f64);
    assert_eq!(tint.g, 0x66 as f64);
    assert_eq!(tint.b, 0x99 as f64);
    assert_eq!(tint.a, 255.0);
    assert_eq!(tint.channel, crate::meta::ColorChannel::Byte);
    assert_eq!(tint.color_space, crate::meta::ColorSpace::Srgb);
    assert_eq!(row["tint"].source.raw_value.as_deref(), Some("#336699"));

    assert_eq!(
        row["spawn_position"].value,
        DataValue::Vector(VectorValue::Float(vec![1.5, 2.5, 3.5]))
    );
    assert_eq!(
        row["spawn_position"].source.raw_value.as_deref(),
        Some("spawn_position.x,spawn_position.y,spawn_position.z")
    );
    assert_eq!(
        row["grid"].value,
        DataValue::Vector(VectorValue::Int(vec![4, 5]))
    );
    assert_eq!(row["grid"].source.kind, ValueSourceKind::DefaultValue);
}

#[test]
fn data_resolver_rejects_invalid_builtin_value_layouts() {
    let meta = MetaModel::from_toml_str(
        r#"
            [[tables]]
            name = "effects"
            sources = [{ path = "effects.csv" }]

            [[tables.fields]]
            name = "spawn_position"
            type = "vector3"
            vector_format = "expanded"
        "#,
    )
    .expect("meta should load");
    let linked = meta.link().expect("meta should link");

    let incomplete = DataSet::new(vec![DataTable::new(
        "effects",
        vec![DataRow::from([
            ("spawn_position.x".to_owned(), "1".to_owned()),
            ("spawn_position.z".to_owned(), "3".to_owned()),
        ])],
    )]);
    let error = DataResolver::new(&linked)
        .resolve_required_tables(&incomplete)
        .unwrap_err();
    let diagnostic = expect_single_diagnostic(error);
    assert_eq!(diagnostic.code, CF_DATA_INVALID_TYPE);
    assert!(diagnostic.message.contains("incomplete expanded vector"));

    let mixed = DataSet::new(vec![DataTable::new(
        "effects",
        vec![DataRow::from([
            ("spawn_position".to_owned(), "1,2,3".to_owned()),
            ("spawn_position.x".to_owned(), "1".to_owned()),
        ])],
    )]);
    let error = DataResolver::new(&linked)
        .resolve_required_tables(&mixed)
        .unwrap_err();
    let diagnostic = expect_single_diagnostic(error);
    assert_eq!(diagnostic.code, CF_DATA_SOURCE_SCHEMA_INVALID);
    assert!(diagnostic.message.contains("mixes vector cell"));
}

#[test]
fn data_resolver_resolves_object_table_json_and_expanded_structs() {
    let meta = MetaModel::from_toml_str(
        r#"
            [[structs]]
            name = "Attributes"

            [[structs.fields]]
            name = "attack"
            type = "int"

            [[structs.fields]]
            name = "max_health"
            type = "int"

            [[tables]]
            name = "game_rules"
            kind = "object"
            sources = [{ path = "game_rules.csv" }]

            [[tables.fields]]
            name = "default_attributes"
            type = "Attributes"

            [[tables.fields]]
            name = "boss_attributes"
            type = "Attributes"
        "#,
    )
    .expect("meta should load");
    let linked = meta.link().expect("meta should link");
    let table = DataTable::new(
        "game_rules",
        vec![DataRow::from([
            ("default_attributes.attack".to_owned(), "5".to_owned()),
            ("default_attributes.max_health".to_owned(), "80".to_owned()),
            (
                "boss_attributes".to_owned(),
                r#"{"attack":20,"max_health":500}"#.to_owned(),
            ),
        ])],
    );
    let data_set = DataSet::new(vec![table]);

    let resolved = DataResolver::new(&linked)
        .resolve_required_tables(&data_set)
        .expect("data should resolve");
    let row = &resolved
        .table("game_rules")
        .expect("table should exist")
        .rows[0];

    let DataValue::Struct(default_attributes) = &row["default_attributes"].value else {
        panic!("default attributes should resolve as struct");
    };
    assert_eq!(
        default_attributes["attack"].value,
        DataValue::Scalar(ScalarValue::Int(5))
    );

    let DataValue::Struct(boss_attributes) = &row["boss_attributes"].value else {
        panic!("boss attributes should resolve as struct");
    };
    assert_eq!(
        boss_attributes["max_health"].value,
        DataValue::Scalar(ScalarValue::Int(500))
    );
    assert_eq!(
        row["boss_attributes"].source.kind,
        ValueSourceKind::ExplicitCell
    );
}

#[test]
fn data_resolver_rejects_schema_errors_and_target_filters_hidden_children() {
    let meta = MetaModel::from_toml_str(
        r#"
            [[structs]]
            name = "Attributes"

            [[structs.fields]]
            name = "attack"
            type = "int"

            [[structs.fields]]
            name = "server_only"
            type = "int"
            [structs.fields.export_when]
            any = ["server"]

            [[tables]]
            name = "characters"
            sources = [{ path = "characters.csv" }]

            [[tables.fields]]
            name = "attributes"
            type = "Attributes"
        "#,
    )
    .expect("meta should load");
    let linked = meta.link().expect("meta should link");

    let mixed = DataSet::new(vec![DataTable::new(
        "characters",
        vec![DataRow::from([
            ("attributes".to_owned(), r#"{"attack":1}"#.to_owned()),
            ("attributes.attack".to_owned(), "2".to_owned()),
        ])],
    )]);
    let error = DataResolver::new(&linked)
        .resolve_required_tables(&mixed)
        .unwrap_err();
    let diagnostic = expect_single_diagnostic(error);
    assert_eq!(diagnostic.code, CF_DATA_SOURCE_SCHEMA_INVALID);
    assert_eq!(diagnostic.source.as_deref(), Some("data.resolver"));
    assert!(diagnostic.message.contains("mixes struct JSON cell"));
    assert_eq!(diagnostic.location.table.as_deref(), Some("characters"));
    assert_eq!(diagnostic.location.field.as_deref(), Some("attributes"));

    let hidden_only = DataSet::new(vec![DataTable::new(
        "characters",
        vec![DataRow::from([(
            "attributes.server_only".to_owned(),
            "7".to_owned(),
        )])],
    )]);
    let resolved = DataResolver::for_target(&linked, &crate::meta::TargetTags::new(["client"]))
        .resolve_required_tables(&hidden_only)
        .expect("hidden target child should not create visible occurrence");
    assert!(resolved.table("characters").unwrap().rows[0].is_empty());
}

#[test]
fn data_resolver_full_mode_includes_active_fragments() {
    let meta = MetaModel::from_toml_str(
        r#"
            [[tables]]
            name = "items"
            polymorphic = true
            sources = [
                { provider = "csv", path = "weapons.csv", fragments = ["weapon"] },
            ]

            [[tables.fields]]
            name = "id"
            type = "int"

            [[tables.fragments]]
            name = "weapon"

            [[tables.fragments.fields]]
            name = "power"
            type = "int"
        "#,
    )
    .expect("meta should load");
    let linked = meta.link().expect("meta should link");
    let table = DataTable::new_with_sources(
        "items",
        vec![DataRow::from([
            ("id".to_owned(), "1".to_owned()),
            ("weapon.power".to_owned(), "10".to_owned()),
        ])],
        vec![RowSourceInfo {
            source_sheet: None,
            source_index: 0,
            source_path: PathBuf::from("weapons.csv"),
            source_row_number: 1,
            fragments: vec!["weapon".to_owned()],
            source_role: SourceRole::Base,
            replaces: None,
        }],
    )
    .expect("table should build");
    let data_set = DataSet::new(vec![table]);

    let resolved = DataResolver::new(&linked)
        .resolve_required_tables(&data_set)
        .expect("data should resolve");
    let row = &resolved.table("items").expect("table should exist").rows[0];
    let DataValue::Struct(weapon) = &row["weapon"].value else {
        panic!("active fragment should resolve as struct");
    };
    assert_eq!(
        weapon["power"].value,
        DataValue::Scalar(ScalarValue::Int(10))
    );
}

#[test]
fn data_resolver_resolves_typed_fragment_payload_as_struct_occurrence() {
    let meta = MetaModel::from_toml_str(
        r#"
            [[structs]]
            name = "AttributeSet"

            [[structs.fields]]
            name = "attack"
            type = "int"

            [[structs.fields]]
            name = "defence"
            type = "int"
            default = 0

            [[tables]]
            name = "items"
            polymorphic = true
            sources = [{ provider = "csv", path = "weapons.csv", fragments = ["attributes"] }]

            [[tables.fields]]
            name = "id"
            type = "int"

            [[tables.fragments]]
            name = "attributes"
            type = "AttributeSet"
        "#,
    )
    .expect("meta should load");
    let linked = meta.link().expect("meta should link");
    let table = DataTable::new_with_sources(
        "items",
        vec![DataRow::from([
            ("id".to_owned(), "1".to_owned()),
            ("attributes.attack".to_owned(), "10".to_owned()),
        ])],
        vec![RowSourceInfo {
            source_sheet: None,
            source_index: 0,
            source_path: PathBuf::from("weapons.csv"),
            source_row_number: 1,
            fragments: vec!["attributes".to_owned()],
            source_role: SourceRole::Base,
            replaces: None,
        }],
    )
    .expect("table should build");
    let data_set = DataSet::new(vec![table]);

    let resolved = DataResolver::new(&linked)
        .resolve_required_tables(&data_set)
        .expect("data should resolve");
    let row = &resolved.table("items").expect("table should exist").rows[0];
    let DataValue::Struct(attributes) = &row["attributes"].value else {
        panic!("typed fragment payload should resolve as struct");
    };
    assert_eq!(
        attributes["attack"].value,
        DataValue::Scalar(ScalarValue::Int(10))
    );
    assert_eq!(
        attributes["defence"].value,
        DataValue::Scalar(ScalarValue::Int(0))
    );
}

#[test]
fn data_resolver_preserves_empty_active_typed_fragment_presence() {
    let meta = MetaModel::from_toml_str(
        r#"
            [[structs]]
            name = "AttributeSet"

            [[structs.fields]]
            name = "attack"
            type = "int"

            [[tables]]
            name = "items"
            polymorphic = true
            sources = [{ provider = "csv", path = "weapons.csv", fragments = ["attributes"] }]

            [[tables.fields]]
            name = "id"
            type = "int"

            [[tables.fragments]]
            name = "attributes"
            type = "AttributeSet"
        "#,
    )
    .expect("meta should load");
    let linked = meta.link().expect("meta should link");
    let table = DataTable::new_with_sources(
        "items",
        vec![DataRow::from([("id".to_owned(), "1".to_owned())])],
        vec![RowSourceInfo {
            source_sheet: None,
            source_index: 0,
            source_path: PathBuf::from("weapons.csv"),
            source_row_number: 1,
            fragments: vec!["attributes".to_owned()],
            source_role: SourceRole::Base,
            replaces: None,
        }],
    )
    .expect("table should build");
    let data_set = DataSet::new(vec![table]);

    let resolved = DataResolver::new(&linked)
        .resolve_required_tables(&data_set)
        .expect("empty typed fragment should preserve active presence");
    let row = &resolved.table("items").expect("table should exist").rows[0];
    let DataValue::Struct(attributes) = &row["attributes"].value else {
        panic!("empty typed fragment payload should resolve as struct");
    };
    assert!(attributes.is_empty());
}

#[test]
fn data_resolver_rejects_typed_fragment_layout_mixing_and_invalid_nested_paths() {
    let meta = MetaModel::from_toml_str(
        r#"
            [[structs]]
            name = "Offense"

            [[structs.fields]]
            name = "attack"
            type = "int"

            [[structs]]
            name = "AttributeSet"

            [[structs.fields]]
            name = "offense"
            type = "Offense"

            [[structs.fields]]
            name = "scalar"
            type = "int"

            [[tables]]
            name = "items"
            polymorphic = true
            sources = [{ provider = "csv", path = "weapons.csv", fragments = ["attributes"] }]

            [[tables.fields]]
            name = "id"
            type = "int"

            [[tables.fragments]]
            name = "attributes"
            type = "AttributeSet"
        "#,
    )
    .expect("meta should load");
    let linked = meta.link().expect("meta should link");

    let valid_nested = DataTable::new_with_sources(
        "items",
        vec![DataRow::from([
            ("id".to_owned(), "1".to_owned()),
            ("attributes.offense.attack".to_owned(), "10".to_owned()),
        ])],
        vec![fragment_row_source(1, &["attributes"])],
    )
    .expect("table should build");
    DataResolver::new(&linked)
        .resolve_required_tables(&DataSet::new(vec![valid_nested]))
        .expect("nested typed fragment path should resolve");

    let mixed = DataTable::new_with_sources(
        "items",
        vec![DataRow::from([
            ("id".to_owned(), "1".to_owned()),
            (
                "attributes".to_owned(),
                r#"{"offense":{"attack":1}}"#.to_owned(),
            ),
            ("attributes.offense.attack".to_owned(), "10".to_owned()),
        ])],
        vec![fragment_row_source(1, &["attributes"])],
    )
    .expect("table should build");
    let error = DataResolver::new(&linked)
        .resolve_required_tables(&DataSet::new(vec![mixed]))
        .unwrap_err();
    let diagnostic = expect_single_diagnostic(error);
    assert_eq!(diagnostic.code, CF_DATA_SOURCE_SCHEMA_INVALID);
    assert_eq!(diagnostic.source.as_deref(), Some("data.resolver"));
    assert!(diagnostic.message.contains("mixes struct JSON cell"));
    assert_eq!(diagnostic.location.table.as_deref(), Some("items"));
    assert_eq!(diagnostic.location.field.as_deref(), Some("attributes"));

    let invalid_nested = DataTable::new_with_sources(
        "items",
        vec![DataRow::from([
            ("id".to_owned(), "1".to_owned()),
            ("attributes.scalar.attack".to_owned(), "10".to_owned()),
        ])],
        vec![fragment_row_source(1, &["attributes"])],
    )
    .expect("table should build");
    let error = DataResolver::new(&linked)
        .resolve_required_tables(&DataSet::new(vec![invalid_nested]))
        .unwrap_err();
    let diagnostic = expect_single_diagnostic(error);
    assert_eq!(diagnostic.code, CF_DATA_SOURCE_SCHEMA_INVALID);
    assert!(diagnostic.message.contains("uses child path"));
    assert!(diagnostic.message.contains("scalar"));
    assert_eq!(diagnostic.current_value.as_deref(), Some("scalar"));
}

#[test]
fn data_load_plan_reads_polymorphic_source_fragments() {
    let meta = MetaModel::from_toml_str(
        r#"
            [[tables]]
            name = "items"
            polymorphic = true
            sources = [
                { provider = "csv", path = "weapons.csv", fragments = ["weapon"] },
                { provider = "csv", path = "armors.csv", fragments = ["armor"] },
            ]

            [[tables.fields]]
            name = "id"
            type = "int"

            [[tables.fragments]]
            name = "weapon"

            [[tables.fragments.fields]]
            name = "power"
            type = "int"

            [[tables.fragments]]
            name = "armor"

            [[tables.fragments.fields]]
            name = "power"
            type = "int"
        "#,
    )
    .expect("meta should load");

    let plan = DataLoadPlan::from_meta_model(&meta).expect("plan should build");

    assert_eq!(plan.sources().len(), 2);
    assert_eq!(plan.sources()[0].table_name, "items");
    assert_eq!(plan.sources()[0].path, PathBuf::from("weapons.csv"));
    assert_eq!(plan.sources()[0].fragments, vec!["weapon".to_owned()]);
    assert_eq!(plan.sources()[1].path, PathBuf::from("armors.csv"));
    assert_eq!(plan.sources()[1].fragments, vec!["armor".to_owned()]);
}

#[test]
fn data_load_plan_filters_override_sources_by_target_tags() {
    let meta = MetaModel::from_toml_str(
        r#"
            [[tables]]
            name = "items"
            sources = [{ path = "materials.csv" }]
            override_sources = [
                { provider = "csv", path = "materials_s1.csv", export_when = { any = ["s1"] } },
                { provider = "csv", path = "materials_base_patch.csv", export_when = { none = ["s1"] } },
            ]
            primary_index = "by_id"

            [[tables.fields]]
            name = "id"
            type = "int"

            [[tables.indexes]]
            name = "by_id"
            fields = ["id"]
            unique = true
            primary = true
        "#,
    )
    .expect("meta should load");

    let s1_tags = crate::meta::TargetTags::new(["s1"]);
    let s1_plan =
        DataLoadPlan::from_tables(&meta.tables, Some(&s1_tags)).expect("s1 plan should build");
    assert_eq!(s1_plan.sources().len(), 2);
    assert_eq!(s1_plan.sources()[0].path, PathBuf::from("materials.csv"));
    assert_eq!(s1_plan.sources()[0].role, SourceRole::Base);
    assert_eq!(s1_plan.sources()[1].path, PathBuf::from("materials_s1.csv"));
    assert_eq!(s1_plan.sources()[1].role, SourceRole::Override);
    assert_eq!(s1_plan.sources()[1].primary_key_fields, vec!["id"]);

    let base_tags = crate::meta::TargetTags::empty();
    let base_plan =
        DataLoadPlan::from_tables(&meta.tables, Some(&base_tags)).expect("base plan should build");
    assert_eq!(base_plan.sources().len(), 2);
    assert_eq!(
        base_plan.sources()[1].path,
        PathBuf::from("materials_base_patch.csv")
    );
}

#[test]
fn source_read_plan_filters_override_sources_without_linked_meta() {
    let meta = MetaModel::from_toml_str(
        r#"
            [[tables]]
            name = "items"
            sources = [{ path = "materials.csv" }]
            override_sources = [
                { provider = "csv", path = "materials_s1.csv", export_when = { any = ["s1"] } },
                { provider = "csv", path = "materials_dev.csv", export_when = { any = ["dev"] } },
            ]
            primary_index = "by_id"

            [[tables.fields]]
            name = "id"
            type = "int"

            [[tables.indexes]]
            name = "by_id"
            fields = ["id"]
            unique = true
            primary = true
        "#,
    )
    .expect("meta should load");
    let linked = meta.link().expect("meta should still link separately");
    let s1_tags = crate::meta::TargetTags::new(["s1"]);

    let plan = SourceReadPlan::from_tables(&meta.tables, Some(&s1_tags))
        .expect("source discovery should build from raw meta");

    assert_eq!(linked.tables.len(), 1);
    assert_eq!(plan.sources().len(), 2);
    assert_eq!(plan.sources()[0].path, PathBuf::from("materials.csv"));
    assert_eq!(plan.sources()[0].role, SourceRole::Base);
    assert_eq!(plan.sources()[1].path, PathBuf::from("materials_s1.csv"));
    assert_eq!(plan.sources()[1].role, SourceRole::Override);
    assert_eq!(plan.sources()[1].primary_key_fields, vec!["id"]);
}

#[test]
fn data_load_plan_builds_object_table_sources_and_overrides() {
    let meta = MetaModel::from_toml_str(
        r#"
            [[tables]]
            name = "game_config"
            kind = "object"
            sources = [
                { provider = "csv", path = "gameplay.csv" },
                { provider = "csv", path = "economy.csv", header_row = 2, data_start_row = 4 },
            ]
            override_sources = [
                { provider = "csv", path = "game_config_s1.csv", export_when = { any = ["s1"] } },
                { provider = "csv", path = "game_config_dev.csv", export_when = { any = ["dev"] } },
            ]

            [[tables.fields]]
            name = "max_level"
            type = "int"

            [[tables.fields]]
            name = "gold_multiplier"
            type = "float"
        "#,
    )
    .expect("meta should load");
    let s1_tags = crate::meta::TargetTags::new(["s1"]);

    let plan = DataLoadPlan::from_tables(&meta.tables, Some(&s1_tags))
        .expect("ObjectTable source plan should build");

    assert_eq!(plan.sources().len(), 3);
    assert_eq!(plan.sources()[0].path, PathBuf::from("gameplay.csv"));
    assert_eq!(
        plan.sources()[0].layout,
        DataSourceLayout::ObjectKeyValueRows
    );
    assert_eq!(plan.sources()[0].data_start_row, 2);
    assert_eq!(
        plan.sources()[0].fields,
        vec!["max_level", "gold_multiplier"]
    );
    assert_eq!(plan.sources()[0].role, SourceRole::Base);
    assert!(plan.sources()[0].primary_key_fields.is_empty());
    assert_eq!(plan.sources()[1].path, PathBuf::from("economy.csv"));
    assert_eq!(plan.sources()[1].header_row, 2);
    assert_eq!(plan.sources()[1].data_start_row, 4);
    assert_eq!(
        plan.sources()[1].layout,
        DataSourceLayout::ObjectKeyValueRows
    );
    assert_eq!(plan.sources()[2].path, PathBuf::from("game_config_s1.csv"));
    assert_eq!(plan.sources()[2].role, SourceRole::Override);
    assert_eq!(
        plan.sources()[2].layout,
        DataSourceLayout::ObjectKeyValueRows
    );
    assert!(plan.sources()[2].primary_key_fields.is_empty());
}

#[test]
fn data_loader_read_sources_returns_raw_source_data_before_normalize() {
    let dir = tempdir().expect("temp dir should exist");
    fs::write(dir.path().join("items.csv"), "id,name\nID,Name\n1,Sword\n").expect("items csv");
    let source_read_plan = SourceReadPlan::new(vec![plan_source("items", "items.csv")]);

    let raw_sources = DataLoader::new(dir.path())
        .read_sources(&source_read_plan)
        .expect("raw sources should load");

    assert_eq!(raw_sources.as_data_set().tables().len(), 1);
    assert_eq!(raw_sources.as_data_set().tables()[0].name, "items");
    assert_eq!(
        raw_sources.as_data_set().tables()[0].rows[0]
            .get("name")
            .map(String::as_str),
        Some("Sword")
    );
    assert_eq!(
        raw_sources.as_data_set().tables()[0].row_sources[0].source_path,
        PathBuf::from("items.csv")
    );
}

#[test]
fn data_loader_rejects_absolute_source_escape() {
    let dir = tempdir().expect("temp dir should exist");
    let data_root = dir.path().join("data");
    let outside = dir.path().join("outside.csv");
    fs::create_dir_all(&data_root).expect("data root should be created");
    fs::write(&outside, "id\nID\n1\n").expect("outside csv should be written");

    let error = DataLoader::new(&data_root)
        .load_source(&plan_source("items", &outside.display().to_string()))
        .unwrap_err();

    let diagnostic = expect_single_diagnostic(error);
    assert_eq!(diagnostic.code, CF_DATA_SOURCE_PATH_ESCAPE);
    assert!(diagnostic.message.contains("escapes data root"));
    assert_eq!(diagnostic.source.as_deref(), Some("data.loader"));
    assert_eq!(diagnostic.domain.as_deref(), Some("data"));
    assert_eq!(diagnostic.location.table.as_deref(), Some("items"));
}

#[test]
fn data_loader_rejects_parent_source_escape() {
    let dir = tempdir().expect("temp dir should exist");
    let data_root = dir.path().join("data");
    fs::create_dir_all(&data_root).expect("data root should be created");

    let error = DataLoader::new(&data_root)
        .load_source(&plan_source("items", "../outside.csv"))
        .unwrap_err();

    let diagnostic = expect_single_diagnostic(error);
    assert_eq!(diagnostic.code, CF_DATA_SOURCE_PATH_ESCAPE);
    assert!(diagnostic.message.contains("escapes data root"));
    assert_eq!(diagnostic.source.as_deref(), Some("data.loader"));
    assert_eq!(diagnostic.domain.as_deref(), Some("data"));
    assert_eq!(diagnostic.location.table.as_deref(), Some("items"));
}

#[cfg(unix)]
#[test]
fn data_loader_rejects_symlink_source_escape() {
    let dir = tempdir().expect("temp dir should exist");
    let data_root = dir.path().join("data");
    let outside_dir = dir.path().join("outside");
    let outside = outside_dir.join("items.csv");
    let source_link = data_root.join("linked_items.csv");
    fs::create_dir_all(&data_root).expect("data root should be created");
    fs::create_dir_all(&outside_dir).expect("outside dir should be created");
    fs::write(&outside, "id\nID\n1\n").expect("outside csv should be written");
    std::os::unix::fs::symlink(&outside, &source_link).expect("source symlink should be created");

    let error = DataLoader::new(&data_root)
        .load_source(&plan_source("items", "linked_items.csv"))
        .unwrap_err();

    let diagnostic = expect_single_diagnostic(error);
    assert_eq!(diagnostic.code, CF_DATA_SOURCE_PATH_ESCAPE);
    assert!(diagnostic.message.contains("filesystem alias"));
    assert_eq!(diagnostic.source.as_deref(), Some("data.loader"));
    assert_eq!(diagnostic.domain.as_deref(), Some("data"));
    assert_eq!(diagnostic.location.table.as_deref(), Some("items"));
}

#[test]
fn data_load_plan_rejects_missing_source() {
    let meta: MetaModel = toml::from_str(
        r#"
            [[tables]]
            name = "items"

            [[tables.fields]]
            name = "id"
            type = "int"
        "#,
    )
    .expect("raw meta should deserialize");

    let error = DataLoadPlan::from_meta_model(&meta).unwrap_err();

    let diagnostic = expect_single_diagnostic(error);
    assert_eq!(diagnostic.code, CF_DATA_SOURCE_SCHEMA_INVALID);
    assert!(diagnostic.message.contains("does not declare a source"));
    assert_eq!(diagnostic.source.as_deref(), Some("data.source_plan"));
    assert_eq!(diagnostic.domain.as_deref(), Some("data"));
    assert_eq!(diagnostic.location.table.as_deref(), Some("items"));
    assert_eq!(diagnostic.current_value.as_deref(), Some("<missing>"));
}

#[test]
fn data_load_plan_rejects_unsupported_source_features() {
    let cases = [
        (
            r#"
                [[tables]]
                name = "items"
                sources = [
                    { provider = "csv", path = "items.csv" },
                    { provider = "csv", path = "items-extra.csv" },
                ]

                [[tables.fields]]
                name = "id"
                type = "int"
            "#,
            "multiple sources",
        ),
        (
            r#"
                [[tables]]
                name = "items"
                polymorphic = true
                sources = [
                    { provider = "csv", path = "items.csv" },
                    { provider = "csv", path = "items-extra.csv" },
                ]

                [[tables.fields]]
                name = "id"
                type = "int"

                [[tables.fragments]]
                name = "weapon"

                [[tables.fragments.fields]]
                name = "power"
                type = "int"
            "#,
            "variant source mode",
        ),
        (
            r#"
                [[tables]]
                name = "items"
                polymorphic = true
                sources = [
                    { provider = "csv", path = "items.csv" },
                    { provider = "csv", path = "items-extra.csv" },
                ]

                [[tables.fields]]
                name = "id"
                type = "int"
            "#,
            "variant source mode",
        ),
        (
            r#"
                [[tables]]
                name = "items"
                sources = [{ path = "items.csv" }]
                override_sources = [{ provider = "csv", path = "override.csv" }]

                [[tables.fields]]
                name = "id"
                type = "int"
            "#,
            "override_sources",
        ),
        (
            r#"
                [[tables]]
                name = "items"
                sources = [{ provider = "ods", path = "items.ods" }]

                [[tables.fields]]
                name = "id"
                type = "int"
            "#,
            "unsupported provider",
        ),
        (
            r#"
                [[tables]]
                name = "items"
                sources = [{ provider = "csv", path = "items.csv", export_when = { any = ["s1"] } }]

                [[tables.fields]]
                name = "id"
                type = "int"
            "#,
            "base source",
        ),
    ];

    for (input, expected_message) in cases {
        let meta: MetaModel = toml::from_str(input).expect("raw meta should deserialize");
        let error = DataLoadPlan::from_meta_model(&meta).unwrap_err();
        let diagnostic = expect_single_diagnostic(error);
        assert_eq!(diagnostic.code, CF_DATA_SOURCE_SCHEMA_INVALID);
        assert_eq!(diagnostic.source.as_deref(), Some("data.source_plan"));
        assert_eq!(diagnostic.domain.as_deref(), Some("data"));
        assert_eq!(diagnostic.location.table.as_deref(), Some("items"));
        assert!(
            diagnostic.message.contains(expected_message),
            "expected error containing `{expected_message}`"
        );
    }
}

#[test]
fn data_loader_loads_multiple_tables_into_data_set() {
    let dir = tempdir().expect("temp dir should exist");
    fs::write(dir.path().join("items.csv"), "id,name\nID,Name\n1,Sword\n").expect("items csv");
    fs::write(
        dir.path().join("levels.csv"),
        "id,name\nID,Name\n1,Forest\n",
    )
    .expect("levels csv");
    let source_read_plan = SourceReadPlan::new(vec![
        plan_source("items", "items.csv"),
        plan_source("levels", "levels.csv"),
    ]);
    let plan = DataLoadPlan::new(source_read_plan.clone());

    assert_eq!(plan.source_read_plan(), &source_read_plan);

    let data_set = DataLoader::new(dir.path())
        .load(&plan)
        .expect("data should load");

    assert_eq!(data_set.tables().len(), 2);
    assert_eq!(data_set.tables()[0].name, "items");
    assert_eq!(data_set.tables()[1].name, "levels");
    assert_eq!(
        data_set.table("items").unwrap().rows[0]
            .get("name")
            .map(String::as_str),
        Some("Sword")
    );
    assert!(data_set.table("missing").is_none());
}

#[test]
fn data_loader_load_with_pool_preserves_plan_order() {
    let dir = tempdir().expect("temp dir should exist");
    fs::write(dir.path().join("items.csv"), "id,name\nID,Name\n1,Sword\n").expect("items csv");
    fs::write(
        dir.path().join("levels.csv"),
        "id,name\nID,Name\n1,Forest\n",
    )
    .expect("levels csv");
    let source_read_plan = SourceReadPlan::new(vec![
        plan_source("items", "items.csv"),
        plan_source("levels", "levels.csv"),
    ]);
    let plan = DataLoadPlan::new(source_read_plan);
    let pool = rayon::ThreadPoolBuilder::new()
        .num_threads(2)
        .build()
        .expect("test thread pool should build");

    let data_set = DataLoader::new(dir.path())
        .load_with_pool(&plan, &pool)
        .expect("data should load");

    assert_eq!(data_set.tables()[0].name, "items");
    assert_eq!(data_set.tables()[1].name, "levels");
}

#[test]
fn data_loader_read_sources_with_pool_merges_by_plan_order_not_completion_order() {
    let plan = SourceReadPlan::new(vec![
        plan_source("items", "slow.csv"),
        plan_source("levels", "fast.csv"),
        plan_source("quests", "medium.csv"),
    ]);
    let pool = rayon::ThreadPoolBuilder::new()
        .num_threads(3)
        .build()
        .expect("test thread pool should build");
    let completion_order = Arc::new(Mutex::new(Vec::new()));

    let data_set = DataLoader::new(".")
        .read_sources_with_reader_and_pool(&plan, &pool, |source| {
            match source.path.to_string_lossy().as_ref() {
                "slow.csv" => thread::sleep(Duration::from_millis(30)),
                "medium.csv" => thread::sleep(Duration::from_millis(10)),
                _ => {}
            }
            completion_order
                .lock()
                .expect("completion order should be lockable")
                .push(source.table_name.clone());
            Ok(DataTable::new(
                source.table_name.clone(),
                vec![DataRow::from([(
                    "source".to_owned(),
                    source.path.display().to_string(),
                )])],
            ))
        })
        .expect("raw sources should load")
        .into_data_set();

    assert_ne!(
        *completion_order
            .lock()
            .expect("completion order should be lockable"),
        vec!["items".to_owned(), "levels".to_owned(), "quests".to_owned()]
    );
    assert_eq!(
        data_set
            .tables()
            .iter()
            .map(|table| table.name.as_str())
            .collect::<Vec<_>>(),
        vec!["items", "levels", "quests"]
    );
    assert_eq!(data_set.tables()[0].row_sources[0].source_index, 0);
    assert_eq!(data_set.tables()[1].row_sources[0].source_index, 1);
    assert_eq!(data_set.tables()[2].row_sources[0].source_index, 2);
}

#[test]
fn data_loader_read_sources_with_pool_reports_first_plan_error() {
    let plan = SourceReadPlan::new(vec![
        plan_source("items", "first.csv"),
        plan_source("levels", "second.csv"),
    ]);
    let pool = rayon::ThreadPoolBuilder::new()
        .num_threads(2)
        .build()
        .expect("test thread pool should build");

    let error = DataLoader::new(".")
        .read_sources_with_reader_and_pool(&plan, &pool, |source| {
            if source.path == std::path::Path::new("first.csv") {
                thread::sleep(Duration::from_millis(20));
                return Err(data_diagnostic_error(
                    CF_DATA_SOURCE_READ_FAILED,
                    "data.test",
                    "first failed",
                    "first.csv",
                    "readable source",
                    "test failure",
                ));
            }
            Err(data_diagnostic_error(
                CF_DATA_SOURCE_READ_FAILED,
                "data.test",
                "second failed",
                "second.csv",
                "readable source",
                "test failure",
            ))
        })
        .unwrap_err();
    let diagnostic = expect_single_diagnostic(error);

    assert_eq!(diagnostic.code, CF_DATA_SOURCE_READ_FAILED);
    assert_eq!(diagnostic.message, "first failed");
}

#[test]
fn data_loader_read_sources_with_pool_uses_configured_worker_limit() {
    let plan = SourceReadPlan::new(vec![
        plan_source("items", "items.csv"),
        plan_source("levels", "levels.csv"),
    ]);
    let pool = rayon::ThreadPoolBuilder::new()
        .num_threads(2)
        .build()
        .expect("test thread pool should build");
    let barrier = Arc::new(Barrier::new(2));
    let active = Arc::new(AtomicUsize::new(0));
    let max_active = Arc::new(AtomicUsize::new(0));

    let data_set = DataLoader::new(".")
        .read_sources_with_reader_and_pool(&plan, &pool, |source| {
            let active_now = active.fetch_add(1, Ordering::SeqCst) + 1;
            max_active.fetch_max(active_now, Ordering::SeqCst);
            barrier.wait();
            active.fetch_sub(1, Ordering::SeqCst);
            Ok(DataTable::new(
                source.table_name.clone(),
                Vec::<crate::data::DataRow>::new(),
            ))
        })
        .expect("raw sources should load")
        .into_data_set();

    assert_eq!(data_set.tables().len(), 2);
    assert_eq!(max_active.load(Ordering::SeqCst), 2);
}

#[test]
fn data_loader_read_sources_is_serial() {
    let plan = SourceReadPlan::new(vec![
        plan_source("items", "items.csv"),
        plan_source("levels", "levels.csv"),
    ]);
    let active = Arc::new(AtomicUsize::new(0));
    let max_active = Arc::new(AtomicUsize::new(0));

    DataLoader::new(".")
        .read_sources_with_reader(&plan, |source| {
            let active_now = active.fetch_add(1, Ordering::SeqCst) + 1;
            max_active.fetch_max(active_now, Ordering::SeqCst);
            thread::sleep(Duration::from_millis(1));
            active.fetch_sub(1, Ordering::SeqCst);
            Ok(DataTable::new(
                source.table_name.clone(),
                Vec::<crate::data::DataRow>::new(),
            ))
        })
        .expect("raw sources should load");

    assert_eq!(max_active.load(Ordering::SeqCst), 1);
}

#[test]
fn data_loader_reads_both_layouts_with_source_positions() {
    let dir = tempdir().unwrap();
    fs::write(dir.path().join("items.csv"), "id,name\n1,Sword\n").unwrap();
    fs::write(
        dir.path().join("settings.csv"),
        "key,title,value\nmax_level,Level,60\n",
    )
    .unwrap();
    let loader = DataLoader::new(dir.path());
    let collection = DataSourcePlan {
        data_start_row: 2,
        ..plan_source("items", "items.csv")
    };
    let table = loader.load_source(&collection).unwrap();
    assert_eq!(table.rows[0].get("name").map(String::as_str), Some("Sword"));
    assert_eq!(table.row_sources[0].source_row_number, 2);

    let object = object_plan_source("settings", "settings.csv");
    let table = loader.load_source(&object).unwrap();
    assert_eq!(
        table.rows[0].get("max_level").map(String::as_str),
        Some("60")
    );
}

#[test]
fn data_loader_rejects_sources_outside_its_root() {
    let dir = tempdir().unwrap();
    let root = dir.path().join("data");
    fs::create_dir(&root).unwrap();
    fs::write(dir.path().join("outside.csv"), "id\n1\n").unwrap();
    let loader = DataLoader::new(&root);
    for path in [
        PathBuf::from("../outside.csv"),
        dir.path().join("outside.csv"),
    ] {
        let source = DataSourcePlan {
            path,
            ..plan_source("items", "unused.csv")
        };
        let diagnostic = expect_single_diagnostic(loader.load_source(&source).unwrap_err());
        assert_eq!(diagnostic.code, CF_DATA_SOURCE_PATH_ESCAPE);
    }
}

#[test]
fn data_set_try_new_rejects_duplicate_table_names() {
    let tables = vec![
        DataTable::new("items", Vec::<crate::data::DataRow>::new()),
        DataTable::new("items", Vec::<crate::data::DataRow>::new()),
    ];

    assert!(DataSet::has_duplicate_table_names(&tables));
    let error = DataSet::try_new(tables).unwrap_err();
    let diagnostic = expect_single_diagnostic(error);

    assert_eq!(diagnostic.code, CF_DATA_SOURCE_SCHEMA_INVALID);
    assert!(diagnostic.message.contains("duplicate table `items`"));
}

#[test]
fn data_loader_merges_multiple_sources_for_one_table() {
    let dir = tempdir().expect("temp dir should exist");
    fs::write(
        dir.path().join("weapons.csv"),
        "id,name\nID,Name\n1,Sword\n",
    )
    .expect("weapons csv");
    fs::write(
        dir.path().join("armors.csv"),
        "id,name\nID,Name\n2,Shield\n",
    )
    .expect("armors csv");
    let plan = DataLoadPlan::new(SourceReadPlan::new(vec![
        DataSourcePlan {
            fragments: vec!["weapon".to_owned()],
            ..plan_source("items", "weapons.csv")
        },
        DataSourcePlan {
            fragments: vec!["armor".to_owned()],
            ..plan_source("items", "armors.csv")
        },
    ]));

    let data_set = DataLoader::new(dir.path()).load(&plan).unwrap();
    let table = data_set.table("items").unwrap();

    assert_eq!(data_set.tables().len(), 1);
    assert_eq!(table.rows.len(), 2);
    assert_eq!(table.rows[0].get("name").map(String::as_str), Some("Sword"));
    assert_eq!(
        table.rows[1].get("name").map(String::as_str),
        Some("Shield")
    );
    assert_eq!(table.row_sources[0].source_index, 0);
    assert_eq!(
        table.row_sources[0].source_path,
        PathBuf::from("weapons.csv")
    );
    assert_eq!(table.row_sources[0].fragments, vec!["weapon".to_owned()]);
    assert_eq!(table.row_sources[1].source_index, 1);
    assert_eq!(
        table.row_sources[1].source_path,
        PathBuf::from("armors.csv")
    );
    assert_eq!(table.row_sources[1].fragments, vec!["armor".to_owned()]);
}

#[test]
fn data_loader_applies_override_rows_by_primary_key() {
    let dir = tempdir().expect("temp dir should exist");
    fs::write(
        dir.path().join("materials.csv"),
        "id,name,price,stack.max_stack\nID,Name,Price,Max Stack\n2001,Iron Ore,5,999\n2002,Oak Wood,3,999\n",
    )
    .expect("materials csv");
    fs::write(
        dir.path().join("materials_s1.csv"),
        "id,name,price,stack.max_stack\nID,Name,Price,Max Stack\n2002,Oak Wood,5,999\n",
    )
    .expect("override csv");
    let primary_key_fields = vec!["id".to_owned()];
    let plan = DataLoadPlan::new(SourceReadPlan::new(vec![
        DataSourcePlan {
            fragments: vec!["stack".to_owned()],
            primary_key_fields: primary_key_fields.clone(),
            ..plan_source("items", "materials.csv")
        },
        DataSourcePlan {
            fragments: vec!["stack".to_owned()],
            role: SourceRole::Override,
            primary_key_fields,
            ..plan_source("items", "materials_s1.csv")
        },
    ]));

    let data_set = DataLoader::new(dir.path())
        .load(&plan)
        .expect("data should load");
    let table = data_set.table("items").expect("items table should exist");

    assert_eq!(table.rows.len(), 2);
    assert_eq!(
        table.rows[1].get("name").map(String::as_str),
        Some("Oak Wood")
    );
    assert_eq!(table.rows[1].get("price").map(String::as_str), Some("5"));
    assert_eq!(table.row_sources[1].source_role, SourceRole::Override);
    assert_eq!(table.row_sources[1].source_index, 1);
    assert_eq!(
        table.row_sources[1].source_path,
        PathBuf::from("materials_s1.csv")
    );
    let replaced = table.row_sources[1]
        .replaces
        .as_ref()
        .expect("override should record replaced base row");
    assert_eq!(replaced.source_index, 0);
    assert_eq!(replaced.source_path, PathBuf::from("materials.csv"));
    assert_eq!(replaced.source_row_number, 4);
}

#[test]
fn data_loader_merges_object_table_base_sources() {
    let dir = tempdir().expect("temp dir should exist");
    fs::write(
        dir.path().join("gameplay.csv"),
        "key,title,value\nmax_level,Max Level,60\n",
    )
    .expect("gameplay csv");
    fs::write(
        dir.path().join("economy.csv"),
        "key,title,value\ngold_multiplier,Gold Multiplier,1.5\n",
    )
    .expect("economy csv");
    let plan = DataLoadPlan::new(SourceReadPlan::new(vec![
        object_plan_source("game_config", "gameplay.csv"),
        object_plan_source("game_config", "economy.csv"),
    ]));

    let data_set = DataLoader::new(dir.path())
        .load(&plan)
        .expect("object sources should merge");
    let table = data_set
        .table("game_config")
        .expect("game_config table should exist");

    assert_eq!(table.rows.len(), 1);
    assert_eq!(
        table.rows[0].get("max_level").map(String::as_str),
        Some("60")
    );
    assert_eq!(
        table.rows[0].get("gold_multiplier").map(String::as_str),
        Some("1.5")
    );
    assert_eq!(
        table.row_sources[0].source_path,
        PathBuf::from("gameplay.csv")
    );
    assert_eq!(
        table
            .cell_source(0, "gold_multiplier")
            .expect("cell source should exist")
            .source_row_number,
        2
    );
}

#[test]
fn data_loader_applies_object_table_override_field_patch() {
    let dir = tempdir().expect("temp dir should exist");
    fs::write(
        dir.path().join("gameplay.csv"),
        "key,title,value\nmax_level,Max Level,60\nfeature_flags[0],Feature A,a\nfeature_flags[1],Feature B,b\n",
    )
    .expect("gameplay csv");
    fs::write(
        dir.path().join("game_s1.csv"),
        "key,title,value\nmax_level,Max Level,70\n",
    )
    .expect("override csv");
    let plan = DataLoadPlan::new(SourceReadPlan::new(vec![
        object_plan_source("game_config", "gameplay.csv"),
        DataSourcePlan {
            role: SourceRole::Override,
            ..object_plan_source("game_config", "game_s1.csv")
        },
    ]));

    let data_set = DataLoader::new(dir.path())
        .load(&plan)
        .expect("object override should patch");
    let table = data_set
        .table("game_config")
        .expect("game_config table should exist");

    assert_eq!(table.rows.len(), 1);
    assert_eq!(
        table.rows[0].get("max_level").map(String::as_str),
        Some("70")
    );
    assert_eq!(
        table.rows[0].get("feature_flags[0]").map(String::as_str),
        Some("a")
    );
    assert_eq!(
        table
            .cell_source(0, "max_level")
            .expect("override cell source should exist")
            .source_path,
        PathBuf::from("game_s1.csv")
    );
    assert_eq!(
        table
            .cell_source(0, "max_level")
            .expect("override cell source should exist")
            .source_row_number,
        2
    );
}

#[test]
fn data_loader_applies_later_object_table_override_last() {
    let dir = tempdir().expect("temp dir should exist");
    fs::write(
        dir.path().join("gameplay.csv"),
        "key,title,value\nmax_level,Max Level,60\n",
    )
    .expect("gameplay csv");
    fs::write(
        dir.path().join("game_s1.csv"),
        "key,title,value\nmax_level,Max Level,70\n",
    )
    .expect("first override csv");
    fs::write(
        dir.path().join("game_hotfix.csv"),
        "key,title,value\nmax_level,Max Level,80\n",
    )
    .expect("second override csv");
    let plan = DataLoadPlan::new(SourceReadPlan::new(vec![
        object_plan_source("game_config", "gameplay.csv"),
        DataSourcePlan {
            role: SourceRole::Override,
            ..object_plan_source("game_config", "game_s1.csv")
        },
        DataSourcePlan {
            role: SourceRole::Override,
            ..object_plan_source("game_config", "game_hotfix.csv")
        },
    ]));

    let data_set = DataLoader::new(dir.path())
        .load(&plan)
        .expect("later object override should win");
    let table = data_set.table("game_config").unwrap();

    assert_eq!(
        table.rows[0].get("max_level").map(String::as_str),
        Some("80")
    );
    assert_eq!(
        table.cell_source(0, "max_level").unwrap().source_row_number,
        2
    );
}

#[test]
fn data_loader_keeps_empty_object_table_singleton_row() {
    let dir = tempdir().expect("temp dir should exist");
    fs::write(dir.path().join("empty.csv"), "key,title,value\n").expect("empty csv");
    let plan = DataLoadPlan::new(SourceReadPlan::new(vec![object_plan_source(
        "game_config",
        "empty.csv",
    )]));

    let data_set = DataLoader::new(dir.path())
        .load(&plan)
        .expect("empty object table should load");
    let table = data_set.table("game_config").unwrap();

    assert_eq!(table.rows.len(), 1);
    assert!(table.rows[0].is_empty());
}

#[test]
fn data_loader_rejects_invalid_object_table_merge_sources() {
    let cases = [
        (
            "base_a.csv",
            "key,title,value\nmax_level,Max Level,60\n",
            "base_b.csv",
            "key,title,value\nmax_level,Max Level,70\n",
            SourceRole::Base,
            CF_DATA_DUPLICATE_KEY,
            "duplicates ObjectTable field path",
        ),
        (
            "base.csv",
            "key,title,value\nmax_level,Max Level,60\n",
            "override.csv",
            "key,title,value\ngold_multiplier,Gold Multiplier,1.5\n",
            SourceRole::Override,
            CF_DATA_SOURCE_SCHEMA_INVALID,
            "does not contain that field path",
        ),
    ];

    for (base_path, base_content, patch_path, patch_content, role, code, expected_message) in cases
    {
        let dir = tempdir().expect("temp dir should exist");
        fs::write(dir.path().join(base_path), base_content).expect("base csv");
        fs::write(dir.path().join(patch_path), patch_content).expect("patch csv");
        let plan = DataLoadPlan::new(SourceReadPlan::new(vec![
            object_plan_source("game_config", base_path),
            DataSourcePlan {
                role,
                ..object_plan_source("game_config", patch_path)
            },
        ]));

        let error = DataLoader::new(dir.path()).load(&plan).unwrap_err();
        let diagnostic = expect_single_diagnostic(error);
        assert_eq!(diagnostic.code, code);
        assert_eq!(diagnostic.source.as_deref(), Some("data.loader"));
        assert_eq!(diagnostic.domain.as_deref(), Some("data"));
        assert!(diagnostic.message.contains(expected_message));
        assert_eq!(diagnostic.location.table.as_deref(), Some("game_config"));
        assert_eq!(diagnostic.location.source_row_number, Some(2));
    }
}

#[test]
fn data_loader_rejects_invalid_override_rows() {
    let cases = [
        (
            "base.csv",
            "id,name\nID,Name\n1,Sword\n1,Shield\n",
            "override.csv",
            "id,name\nID,Name\n1,Axe\n",
            "duplicates primary key",
        ),
        (
            "base.csv",
            "id,name\nID,Name\n1,Sword\n",
            "override.csv",
            "id,name\nID,Name\n2,Axe\n",
            "references missing base primary key",
        ),
        (
            "base.csv",
            "id,name\nID,Name\n1,Sword\n",
            "override.csv",
            "id,name\nID,Name\n,Axe\n",
            "empty primary index field",
        ),
    ];

    for (base_path, base_content, override_path, override_content, expected_message) in cases {
        let dir = tempdir().expect("temp dir should exist");
        fs::write(dir.path().join(base_path), base_content).expect("base csv");
        fs::write(dir.path().join(override_path), override_content).expect("override csv");
        let primary_key_fields = vec!["id".to_owned()];
        let plan = DataLoadPlan::new(SourceReadPlan::new(vec![
            DataSourcePlan {
                primary_key_fields: primary_key_fields.clone(),
                ..plan_source("items", base_path)
            },
            DataSourcePlan {
                role: SourceRole::Override,
                primary_key_fields,
                ..plan_source("items", override_path)
            },
        ]));

        let error = DataLoader::new(dir.path()).load(&plan).unwrap_err();
        let diagnostic = expect_single_diagnostic(error);
        assert!(
            diagnostic.code == CF_DATA_DUPLICATE_KEY
                || diagnostic.code == CF_DATA_SOURCE_SCHEMA_INVALID
        );
        assert_eq!(diagnostic.source.as_deref(), Some("data.loader"));
        assert_eq!(diagnostic.domain.as_deref(), Some("data"));
        assert_eq!(diagnostic.location.table.as_deref(), Some("items"));
        assert!(
            diagnostic.message.contains(expected_message),
            "expected message containing `{expected_message}`"
        );
    }
}

#[test]
fn integer_vectors_check_original_digits_in_all_layouts() {
    let schema = r#"
        [[structs]]
        name = "Point"
        [[structs.fields]]
        name = "xy"
        type = "vector2_int"
        vector_format = "array"
        [[structs]]
        name = "Shape"
        [[structs.fields]]
        name = "origin"
        type = "Point"
        [[tables]]
        name = "items"
        sources = [{ path = "items.csv" }]
        [[tables.fields]]
        name = "id"
        type = "int"
        [[tables.fields]]
        name = "shape"
        type = "Shape"
        [[tables.fields]]
        name = "grid"
        type = "vector2_int"
        vector_format = "FORMAT"
    "#;
    for (format, key, raw) in [
        ("tuple", "grid", "N,2"),
        ("array", "grid", "[N,2]"),
        ("object", "grid", r#"{"x":N,"y":2}"#),
        ("expanded", "grid.x", "N"),
        ("array", "shape", r#"{"origin":{"xy":[N,2]}}"#),
        ("array", "default", "[N,2]"),
    ] {
        for (n, valid) in [
            ("1.00000000000000001", false),
            ("4503599627370496.5", false),
            ("1e-500", false),
            ("1.0", true),
            ("1e3", true),
            ("-90071992547409910e-1", true),
        ] {
            let mut text = schema.replace("FORMAT", format);
            let mut row = DataRow::from([("id".into(), "1".into())]);
            let value = raw.replace('N', n);
            if key == "default" {
                text.push_str(&format!("default = '{value}'\n"));
            } else {
                row.insert(key.into(), value);
                if key == "grid.x" {
                    row.insert("grid.y".into(), "2".into());
                }
            }
            let meta = MetaModel::from_toml_str(&text).unwrap();
            let linked = meta.link().unwrap();
            let data = DataSet::new(vec![DataTable::new("items", vec![row])]);
            let result = DataResolver::new(&linked).resolve_required_tables(&data);
            assert_eq!(result.is_ok(), valid, "{format} {key} {n}: {result:?}");
        }
    }
    let mut text = schema.replace("FORMAT", "array");
    text.push_str("default = [1.00000000000000001, 2]\n");
    assert!(MetaModel::from_toml_str(&text).is_err());
}

#[test]
fn shared_reads_reuse_only_identical_source_plans() {
    let base = plan_source("items", "items.csv");
    let mut shifted = base.clone();
    shifted.data_start_row += 1;
    let plan = |s| Some(SourceReadPlan::new(vec![s]));
    let pool = rayon::ThreadPoolBuilder::new()
        .num_threads(2)
        .build()
        .unwrap();
    let reads = std::sync::atomic::AtomicUsize::new(0);
    let results = DataLoader::read_shared_with_reader(
        vec![plan(base.clone()), None, plan(base), plan(shifted)],
        &pool,
        &|s| {
            reads.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
            Ok(DataTable::new(
                s.table_name.clone(),
                vec![DataRow::from([("id".into(), s.data_start_row.to_string())])],
            ))
        },
    )
    .unwrap()
    .collect::<crate::Result<Vec<_>>>()
    .unwrap();
    assert_eq!(reads.into_inner(), 2);
    assert!(results[1].is_none());
    assert_eq!(results[0], results[2]);
    assert_ne!(results[0], results[3]);
}

#[test]
fn compact_rows_keep_key_order_and_report_errors_in_declaration_order() {
    let meta = MetaModel::from_toml_str(
        r#"
        [[tables]]
        name="items"
        sources = [{ path = "items.csv" }]
        [[tables.fields]]
        name="z"
        type="int"
        [[tables.fields]]
        name="m"
        type="int"
        [[tables.fields]]
        name="a"
        type="int"
    "#,
    )
    .unwrap();
    let linked = meta.link().unwrap();
    let mut table = DataTable::new(
        "items",
        vec![
            DataRow::from([("a".into(), "01".into()), ("z".into(), "3".into())]),
            DataRow::from([
                ("a".into(), "bad".into()),
                ("m".into(), "2".into()),
                ("z".into(), "bad".into()),
            ]),
            DataRow::new(),
            DataRow::from([("a".into(), "4".into())]),
        ],
    );
    let mut errors = Vec::new();
    let resolved = DataResolver::resolve_table_rows(
        linked.table("items").unwrap(),
        &table,
        None,
        0..4,
        |index, name, _| {
            errors.push((index, name.to_owned()));
            Ok(())
        },
    )
    .unwrap();
    assert_eq!(errors, [(1, "z".to_owned()), (1, "a".to_owned())]);
    let row = &resolved.rows[0];
    assert_eq!(row.keys().collect::<Vec<_>>(), ["a", "z"]);
    assert_eq!(row.len(), 2);
    assert!(!row.contains_key("m"));
    assert!(Arc::ptr_eq(
        &row["a"].source.raw_field_path,
        &resolved.rows[3]["a"].source.raw_field_path
    ));
    let trace = row["a"].source.raw_value.as_deref().unwrap();
    assert!(std::ptr::eq(trace, table.rows[0]["a"].as_str()));
    table.rows[0].insert("a".into(), "02".into());
    drop(table);
    assert_eq!(trace, "01");
    assert_eq!(row["a"].scalar_export_string().as_deref(), Some("01"));
    assert_eq!(row["a"].value, DataValue::Scalar(ScalarValue::Int(1)));
    assert!(
        row.iter()
            .all(|(key, v)| std::ptr::eq(key, v.source.raw_field_path.as_str()))
    );
    assert_eq!(
        resolved.rows[1]["m"].value,
        DataValue::Scalar(ScalarValue::Int(2))
    );
    assert!(resolved.rows[2].is_empty());
}

#[test]
fn expanded_struct_presence_follows_resolved_children_and_explicit_objects() {
    let meta = MetaModel::from_toml_str(
        r#"
        [[structs]]
        name = "Bundle"
        fields = [
            { name = "ids", type = "int[]" },
            { name = "weight", type = "int", default = 0, export_when = { any = ["server"] } }
        ]
        [[structs]]
        name = "Reward"
        fields = [{ name = "bundle", type = "Bundle" }]
        [[tables]]
        name = "items"
        sources = [{ path = "items.csv" }]
        fields = [{ name = "reward", type = "Reward" }]
    "#,
    )
    .unwrap();
    let linked = meta.link().unwrap();
    let data = DataSet::new(vec![DataTable::new(
        "items",
        vec![
            DataRow::from([("reward.bundle.ids".into(), "  ".into())]),
            DataRow::from([("reward.bundle".into(), "{}".into())]),
            DataRow::from([("reward.bundle.ids[0]".into(), "42".into())]),
        ],
    )]);
    let resolve = |tag| {
        DataResolver::for_target(&linked, &crate::meta::TargetTags::new([tag]))
            .resolve_required_tables(&data)
            .unwrap()
    };
    let client = resolve("client");
    let rows = &client.table("items").unwrap().rows;
    assert!(!rows[0].contains_key("reward"));
    let DataValue::Struct(reward) = &rows[1]["reward"].value else {
        panic!("missing explicit child")
    };
    assert_eq!(reward["bundle"].source.kind, ValueSourceKind::ExplicitCell);
    assert!(matches!(&reward["bundle"].value, DataValue::Struct(values) if values.is_empty()));
    assert!(rows[2].contains_key("reward"));

    let server = resolve("server");
    let DataValue::Struct(reward) = &server.table("items").unwrap().rows[0]["reward"].value else {
        panic!("missing defaulted child")
    };
    let DataValue::Struct(bundle) = &reward["bundle"].value else {
        panic!("missing bundle")
    };
    assert_eq!(
        bundle["weight"].value,
        DataValue::Scalar(ScalarValue::Int(0))
    );
    assert_eq!(bundle["weight"].source.kind, ValueSourceKind::DefaultValue);
}

#[test]
fn first_collection_source_reuses_buffers_and_preserves_csv_locations() {
    let dir = tempdir().unwrap();
    let path = dir.path().join("items.csv");
    fs::write(&path, "sheet,title\nid,name\nID,Name\n1,\"A\nB\"\n2,Oak\n").unwrap();
    let source = DataSourcePlan {
        header_row: 2,
        data_start_row: 4,
        fragments: vec!["item".to_owned()],
        ..plan_source("items", "items.csv")
    };
    let loader = DataLoader::new(dir.path());
    let table = loader.load_source(&source).unwrap();
    assert_eq!(table.row_sources[0].source_path, path);
    assert!(std::ptr::eq(&*table.row_sources[0], &*table.row_sources[1]));
    assert_eq!(
        table.cell_source(0, "id").unwrap().source_path.as_path(),
        &path
    );
    let buffers = (
        table.rows.as_ptr(),
        table.row_sources.as_ptr(),
        table.cell_sources.as_ptr(),
    );
    let merged = loader::merge_loaded_sources(vec![(7, &source, table)]).unwrap();
    let table = merged.table("items").unwrap();
    assert_eq!(
        buffers,
        (
            table.rows.as_ptr(),
            table.row_sources.as_ptr(),
            table.cell_sources.as_ptr()
        )
    );
    let planned = loader
        .read_sources(&SourceReadPlan::new(vec![source.clone()]))
        .unwrap();
    let direct = planned.as_data_set().table("items").unwrap();
    assert!(std::ptr::eq(
        &*direct.row_sources[0],
        &*direct.row_sources[1]
    ));
    for (i, info) in table.row_sources.iter().enumerate() {
        assert_eq!(info.source_index, 7);
        assert_eq!(info.fragments, source.fragments);
        assert_eq!(info.source_path, source.path);
        assert_eq!(info.source_row_number, 4 + i);
        assert_eq!(direct.row_sources[i].source_row_number, 4 + i);
        assert_eq!(direct.row_sources[i].source_path, source.path);
        assert_eq!(table.cell_source(i, "id"), direct.cell_source(i, "id"));
        assert_eq!(
            table.cell_source(i, "id").unwrap().source_path.as_path(),
            &source.path
        );
    }
}

#[test]
fn appended_base_rows_keep_global_override_indices_and_missing_source_fallbacks() {
    let mut a = plan_source("items", "a.csv");
    a.primary_key_fields = vec!["id".into()];
    let b = DataSourcePlan {
        path: "b.csv".into(),
        ..a.clone()
    };
    let patch = DataSourcePlan {
        path: "patch.csv".into(),
        role: SourceRole::Override,
        ..a.clone()
    };
    let row = |id: &str| DataRow::from([("id".to_owned(), id.to_owned())]);
    let first = DataTable::new("items", vec![row("1")]);
    let mut second = DataTable::new("items", vec![row("2"), row("3")]);
    second.row_sources.clear();
    second.cell_sources.clear();
    let update = DataTable::new("items", vec![row("3")]);
    let merged =
        loader::merge_loaded_sources(vec![(0, &a, first), (1, &b, second), (2, &patch, update)])
            .unwrap();
    let table = merged.table("items").unwrap();
    assert_eq!(table.rows.len(), 3);
    assert_eq!(table.cell_sources.len(), 3);
    assert_eq!(table.row_sources[0].source_path, a.path);
    assert_eq!(table.row_sources[1].source_path, b.path);
    assert_eq!(table.row_sources[2].source_path, patch.path);
    let replaced = table.row_sources[2].replaces.as_ref().unwrap();
    assert_eq!(replaced.source_row_number, 2);
    assert_eq!(replaced.source_path, b.path);
}

#[test]
fn resolved_paths_share_each_occurrence_across_layouts_and_respect_target_visibility() {
    let meta = MetaModel::from_toml_str(
        r#"
        [[structs]]
        name = "Stats"
        [[structs.fields]]
        name = "hidden"
        type = "int"
        [structs.fields.export_when]
        any = ["server"]
        [[structs.fields]]
        name = "hp"
        type = "int"

        [[tables]]
        name = "items"
        polymorphic = true
        sources = [{provider="csv", path="weapons.csv", fragments=["bonus"]}]
        [[tables.fields]]
        name = "id"
        type = "int"
        [[tables.fields]]
        name = "base"
        type = "Stats"
        [[tables.fragments]]
        name = "bonus"
        type = "Stats"
    "#,
    )
    .unwrap();
    let linked = meta.link().unwrap();
    let table = DataTable::new_with_sources(
        "items",
        vec![
            DataRow::from([
                ("id".into(), "1".into()),
                ("base.hp".into(), "01".into()),
                ("bonus".into(), r#"{"hp":2}"#.into()),
            ]),
            DataRow::from([
                ("id".into(), "2".into()),
                ("base".into(), r#"{"hp":3,"hidden":5}"#.into()),
                ("bonus.hp".into(), "4".into()),
            ]),
        ],
        vec![
            fragment_row_source(1, &["bonus"]),
            fragment_row_source(2, &["bonus"]),
        ],
    )
    .unwrap();
    let resolve = |tag| {
        DataResolver::resolve_table(
            linked.table("items").unwrap(),
            &table,
            Some(&crate::meta::TargetTags::new([tag])),
        )
        .unwrap()
    };
    let client = resolve("client");
    let server = resolve("server");
    for prefix in ["base", "bonus"] {
        let children = |index: usize| {
            let DataValue::Struct(fields) = &client.rows[index][prefix].value else {
                panic!("missing struct")
            };
            fields
        };
        let path = &children(0)["hp"].source.raw_field_path;
        assert_eq!(path.as_str(), format!("{prefix}.hp"));
        assert!(Arc::ptr_eq(path, &children(1)["hp"].source.raw_field_path));
        assert!(!children(1).contains_key("hidden"));
    }
    let DataValue::Struct(fields) = &server.rows[1]["base"].value else {
        panic!("missing base")
    };
    assert_eq!(
        fields["hidden"].source.raw_field_path.as_str(),
        "base.hidden"
    );
    let DataValue::Struct(fields) = &client.rows[0]["base"].value else {
        panic!("missing base")
    };
    assert_eq!(fields["hp"].source.raw_value.as_deref(), Some("01"));
}

#[test]
#[cfg(target_pointer_width = "64")]
fn resolved_value_keeps_three_scalar_cells_within_256_bytes() {
    eprintln!(
        "ResolvedValue={} DataValue={} ValueSourceTrace={} three cells={}",
        size_of::<ResolvedValue>(),
        size_of::<DataValue>(),
        size_of::<ValueSourceTrace>(),
        size_of::<[ResolvedValue; 3]>()
    );
    assert!(size_of::<ValueSourceTrace>() <= 40);
    assert!(size_of::<[ResolvedValue; 3]>() <= 256);
}

#[test]
fn struct_list_paths_keep_indices_and_sparse_members_across_rows_and_layouts() {
    let model = MetaModel::from_toml_str(
        r#"
        [[structs]]
        name = "Entry"
        fields = [{ name = "z", type = "int" }, { name = "a", type = "string" }]
        [[tables]]
        name = "items"
        sources = [{ path = "items.csv" }]
        fields = [{ name = "entries", type = "Entry[]" }]
    "#,
    )
    .unwrap();
    let linked = model.link().unwrap();
    let json = (0..19)
        .map(|i| serde_json::json!({"z": i, "a": "道具"}))
        .collect::<Vec<_>>();
    let mut expanded = DataRow::default();
    for i in 0..19 {
        expanded.insert(format!("entries[{i}].z"), format!("{i:03}"));
    }
    let table = DataTable::new(
        "items",
        vec![
            DataRow::from([("entries".into(), serde_json::to_string(&json).unwrap())]),
            expanded,
        ],
    );
    let resolved = DataResolver::resolve_table(&linked.tables[0], &table, None).unwrap();
    for i in 0..19 {
        let member = |row: usize| {
            let DataValue::Array(elements) = &resolved.rows[row]["entries"].value else {
                panic!("missing list")
            };
            let DataValue::Struct(fields) = &elements[i].value else {
                panic!("missing struct")
            };
            assert_eq!(fields.contains_key("a"), row == 0);
            &fields["z"].source
        };
        let expected = format!("entries[{i}].z");
        assert_eq!(member(0).raw_field_path.as_str(), expected);
        assert_eq!(member(1).raw_field_path.as_str(), expected);
        assert_eq!(member(1).raw_value.as_deref().unwrap(), format!("{i:03}"));
        if i == 0 {
            assert!(Arc::ptr_eq(
                &member(0).raw_field_path,
                &member(1).raw_field_path
            ));
        }
    }
}

#[test]
fn csv_snapshot_and_stream_keep_identical_values_and_locations() {
    let root = tempdir().unwrap();
    let pool = rayon::ThreadPoolBuilder::new()
        .num_threads(2)
        .build()
        .unwrap();
    let loader = DataLoader::new(root.path());
    let mut source = plan_source("items", "items.csv");
    source.header_row = 2;
    source.data_start_row = 4;
    let plan = SourceReadPlan::new(vec![source]);
    fs::write(
        root.path().join("items.csv"),
        "a,b\r\nname,id\r\nName,ID\r\n\"a,\nb\",007\r\n中文,8\r\n",
    )
    .unwrap();
    let expected = loader.read_sources(&plan).unwrap();
    for limit in [1, 4096] {
        let actual = loader
            .read_independent(&plan, &pool, limit, |_, _| false)
            .unwrap();
        assert_eq!(actual, expected);
        let table = &actual.as_data_set().tables[0];
        assert_eq!(table.rows[0]["name"], "a,\nb");
        assert_eq!(table.rows[0]["id"], "007");
        assert_eq!(table.row_sources[1].source_row_number, 5);
        assert_eq!(
            table.cell_source(1, "id").unwrap().source_path,
            PathBuf::from("items.csv")
        );
    }
}

#[test]
fn parsed_inline_arrays_keep_traces_required_checks_and_diagnostics() {
    let model = MetaModel::from_toml_str(
        r#"
        [[structs]]
        name="Member"
        fields=[{name="id",type="int",required=true},{name="note",type="string"}]
        [[structs]]
        name="Bundle"
        fields=[{name="list",type="Member[]"},{name="ids",type="int[]"}]
        [[tables]]
        name="items"
        sources=[{path="items.csv"}]
        fields=[{name="bundle",type="Bundle"}]
    "#,
    )
    .unwrap();
    let linked = model.link().unwrap();
    let resolve = |json: &str| {
        let data = DataTable::new(
            "items",
            vec![DataRow::from([("bundle".into(), json.into())])],
        );
        DataResolver::resolve_table(&linked.tables[0], &data, None)
    };
    let list = r#"[ {"id":1,"id":2,"note":"a\"b"}, {"id":"003"} ]"#;
    let data = resolve(&format!(r#"{{"ids":[1,"002"],"list":{list}}}"#)).unwrap();
    let DataValue::Struct(bundle) = &data.rows[0]["bundle"].value else {
        panic!()
    };
    assert_eq!(bundle["list"].source.raw_value.as_deref(), Some(list));
    let DataValue::Array(entries) = &bundle["list"].value else {
        panic!()
    };
    for (i, id) in ["2", "003"].into_iter().enumerate() {
        let DataValue::Struct(member) = &entries[i].value else {
            panic!()
        };
        assert_eq!(member["id"].source.raw_value.as_deref(), Some(id));
        assert_eq!(
            member["id"].source.raw_field_path.as_str(),
            format!("bundle.list[{i}].id")
        );
    }
    let quoted = resolve(r#"{"ids":"[1,\"002\"]"}"#).unwrap();
    let DataValue::Struct(other) = &quoted.rows[0]["bundle"].value else {
        panic!()
    };
    assert_eq!(bundle["ids"], other["ids"]);
    let error = resolve(r#"{"list":[{},{"id":1,"wrong":0},null]}"#).unwrap_err();
    let diagnostics = error.diagnostics();
    assert_eq!(diagnostics.len(), 3);
    for (i, d) in diagnostics.iter().enumerate() {
        assert!(d.message.contains(&format!("bundle.list[{i}]")));
    }
}

#[test]
fn repeated_struct_cells_match_independent_resolution_and_keep_row_sources() {
    let model = MetaModel::from_toml_str(
        r#"
        [[structs]]
        name = "Entry"
        fields = [{ name = "id", type = "int" }, { name = "items", type = "int[]" }]
        [[tables]]
        name = "items"
        sources = [{ path = "items.csv" }]
        fields = [{ name = "value", type = "Entry" }]
    "#,
    )
    .unwrap();
    let linked = model.link().unwrap();
    let meta = &linked.tables[0];
    let cell = |text: &str| DataRow::from([("value".into(), text.to_owned())]);
    let json = r#"{"id":1,"items":[2,3]}"#;
    let table = DataTable::new(
        "items",
        vec![
            cell(json),
            cell(json),
            cell(r#"{ "id":1,"items":[2,3]}"#),
            DataRow::from([("value.id".into(), "4".into())]),
            cell("{}"),
            cell("{}"),
            cell("{"),
            cell("{"),
            cell(json),
        ],
    );
    let mut errors = Vec::new();
    let all =
        DataResolver::resolve_table_rows(meta, &table, None, 0..table.rows.len(), |i, name, _| {
            errors.push((i, name.to_owned()));
            Ok(())
        })
        .unwrap();
    assert_eq!(errors, [(6, "value".into()), (7, "value".into())]);
    for (i, row) in all.rows.iter().enumerate() {
        let single =
            DataResolver::resolve_table_rows(meta, &table, None, [i], |_, _, _| Ok(())).unwrap();
        assert_eq!(row, &single.rows[0]);
    }
    assert!(std::ptr::eq(
        all.rows[1]["value"].source.raw_value.as_deref().unwrap(),
        table.rows[1]["value"].as_str()
    ));
}

#[test]
fn varied_struct_cells_keep_exact_arrays_and_decoded_scalar_sources() {
    let model = MetaModel::from_toml_str(
        r#"
[[structs]]
name="Entry"
fields=[{name="id",type="int",required=true},{name="label",type="string"}]
[[structs]]
name="Bundle"
fields=[{name="id",type="int"},{name="list",type="Entry[]"}]
[[tables]]
name="items"
sources=[{path="items.csv"}]
fields=[{name="bundle",type="Bundle"}]
"#,
    )
    .unwrap();
    let linked = model.link().unwrap();
    let meta = &linked.tables[0];
    let rows = [
        r#"{"id":1,"list":[{"id":-3,"label":"\u91d1"}]}"#,
        r#"{"id":2,"list":[{"id":-3,"label":"\u91d1"}]}"#,
        r#"{"id":3,"list":[],"l\u0069st":[ {"id":9,"label":"a long name with 23+ bytes"} ]}"#,
        r#"{"id":4,"list":[{}]}"#,
    ]
    .map(|raw| DataRow::from([("bundle".into(), raw.to_owned())]));
    let data = DataTable::new("items", Vec::from(rows));
    let mut errors = Vec::new();
    let all = DataResolver::resolve_table_rows(meta, &data, None, 0..4, |i, _, _| {
        errors.push(i);
        Ok(())
    })
    .unwrap();
    assert_eq!(errors, [3]);
    for (i, row) in all.rows.iter().enumerate().take(3) {
        let single =
            DataResolver::resolve_table_rows(meta, &data, None, [i], |_, _, _| Ok(())).unwrap();
        assert_eq!(row, &single.rows[0]);
        let DataValue::Struct(bundle) = &row["bundle"].value else {
            panic!()
        };
        let list = &bundle["list"];
        let DataValue::Array(values) = &list.value else {
            panic!()
        };
        let DataValue::Struct(entry) = &values[0].value else {
            panic!()
        };
        if i == 2 {
            assert_eq!(
                list.source.raw_value.as_deref(),
                Some(r#"[ {"id":9,"label":"a long name with 23+ bytes"} ]"#)
            );
            assert_eq!(
                entry["label"].source.raw_value.as_deref(),
                Some("a long name with 23+ bytes")
            );
        } else {
            assert_eq!(entry["label"].source.raw_value.as_deref(), Some("金"));
            assert_eq!(entry["id"].source.raw_value.as_deref(), Some("-3"));
        }
    }
}
