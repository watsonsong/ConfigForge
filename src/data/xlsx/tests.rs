// Copyright (c) 2026 ConfigForge contributors
// SPDX-License-Identifier: Apache-2.0

use super::*;
use crate::{
    data::{DataLoader, DataProvider, SourceReadPlan, SourceRole},
    meta::MetaModel,
};

fn fixture_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/xlsx")
}

fn source(sheet: &str) -> DataSourcePlan {
    DataSourcePlan {
        table_name: "items".to_owned(),
        provider: DataProvider::Xlsx,
        path: "sources.xlsx".into(),
        sheet: Some(sheet.to_owned()),
        header_row: 1,
        data_start_row: 3,
        fragments: Vec::new(),
        layout: DataSourceLayout::CollectionRecords,
        fields: Vec::new(),
        role: SourceRole::Base,
        primary_key_fields: Vec::new(),
    }
}

fn diagnostic(error: ConfigForgeError) -> Diagnostic {
    let ConfigForgeError::ValidationReport(report) = error else {
        panic!("expected structured error")
    };
    report.diagnostics.into_iter().next().unwrap()
}

#[test]
fn xlsx_preserves_values_sparse_coordinates_and_cached_formulas() {
    let mut source = source("物品");
    source.header_row = 3;
    source.data_start_row = 5;
    let table = DataLoader::new(fixture_root())
        .load_source(&source)
        .unwrap();
    assert_eq!(table.rows.len(), 2);
    assert_eq!(table.rows[0]["name"], "0012");
    assert_eq!(table.rows[1]["name"], "药水");
    assert_eq!(table.rows[0]["enabled"], "true");
    assert_eq!(table.rows[1]["enabled"], "false");
    assert_eq!(table.rows[0]["amount"], "12.5");
    assert_eq!(table.rows[0]["computed"], "3");
    assert_eq!(table.rows[0]["empty"], "");
    assert_eq!(table.row_sources[1].source_row_number, 7);
    assert!(std::ptr::eq(&*table.row_sources[0], &*table.row_sources[1]));
    let cell = table.cell_source(0, "name").unwrap();
    assert_eq!(cell.source_sheet.as_deref(), Some("物品"));
    assert_eq!(cell.source_column_number, 4);
    assert_eq!(cell.source_row_number, 5);
}

#[test]
fn xlsx_sheet_selection_is_unambiguous() {
    let loader = DataLoader::new(fixture_root());
    let mut source = source("absent");
    assert!(loader.load_source(&source).is_err());
    source.sheet = None;
    assert!(loader.load_source(&source).is_err());
    source.path = "single.xlsx".into();
    let result = loader
        .read_sources(&SourceReadPlan::new(vec![source]))
        .unwrap()
        .into_data_set();
    assert_eq!(result.tables[0].rows[0]["id"], "1");
    assert_eq!(
        result.tables[0].row_sources[0].source_sheet.as_deref(),
        Some("only")
    );
}

#[test]
fn xlsx_parallel_sheets_match_serial_and_preserve_source_order() {
    let mut first = source("override");
    first.table_name = "first".to_owned();
    let mut second = source("settings");
    second.table_name = "second".to_owned();
    second.layout = DataSourceLayout::ObjectKeyValueRows;
    second.header_row = 2;
    second.data_start_row = 4;
    let plan = SourceReadPlan::new(vec![first, second]);
    let loader = DataLoader::new(fixture_root());
    let pool = rayon::ThreadPoolBuilder::new()
        .num_threads(2)
        .build()
        .unwrap();
    let expected = loader.read_sources(&plan).unwrap();
    assert_eq!(
        expected,
        loader.read_sources_with_pool(&plan, &pool).unwrap()
    );
    assert_eq!(
        expected.as_data_set().tables[1]
            .cell_source(0, "title")
            .unwrap()
            .source_row_number,
        6
    );
}

#[test]
fn xlsx_reports_bad_cells_and_headers_at_physical_coordinates() {
    let loader = DataLoader::new(fixture_root());
    for sheet in [
        "missing_cache",
        "error",
        "unknown_error",
        "date",
        "serial_date",
        "duration",
    ] {
        let issue = diagnostic(loader.load_source(&source(sheet)).unwrap_err());
        assert_eq!(issue.code, CF_DATA_SOURCE_SCHEMA_INVALID);
        assert_eq!(issue.location.source_sheet.as_deref(), Some(sheet));
        assert_eq!(issue.location.source_row_number, Some(3));
        assert_eq!(issue.location.source_column_number, Some(1));
    }
    let mut duplicate = source("duplicate");
    duplicate.header_row = 2;
    let issue = diagnostic(loader.load_source(&duplicate).unwrap_err());
    assert_eq!(issue.code, CF_DATA_DUPLICATE_HEADER);
    assert_eq!(issue.location.source_row_number, Some(2));
    assert_eq!(issue.location.source_column_number, Some(4));
    assert!(loader.load_source(&source("empty")).is_err());
    let mut invalid_layout = source("override");
    invalid_layout.header_row = 0;
    assert!(loader.load_source(&invalid_layout).is_err());
    invalid_layout.header_row = 3;
    assert!(loader.load_source(&invalid_layout).is_err());
}

#[test]
fn xlsx_corrupt_missing_and_escaping_paths_fail() {
    let temp = tempfile::tempdir().unwrap();
    let loader = DataLoader::new(temp.path());
    let mut source = source("items");
    assert_eq!(
        diagnostic(loader.load_source(&source).unwrap_err()).code,
        CF_DATA_SOURCE_READ_FAILED
    );
    std::fs::write(temp.path().join("sources.xlsx"), "not a workbook").unwrap();
    assert_eq!(
        diagnostic(loader.load_source(&source).unwrap_err()).code,
        CF_DATA_SOURCE_READ_FAILED
    );
    source.path = "../sources.xlsx".into();
    assert_eq!(
        diagnostic(loader.load_source(&source).unwrap_err()).code,
        crate::diagnostic::code::CF_DATA_SOURCE_PATH_ESCAPE
    );
}

#[test]
fn xlsx_object_merge_override_and_parallel_reads_share_existing_semantics() {
    let temp = tempfile::tempdir().unwrap();
    std::fs::copy(
        fixture_root().join("sources.xlsx"),
        temp.path().join("sources.xlsx"),
    )
    .unwrap();
    std::fs::write(temp.path().join("base.csv"), "key,value\nother,7\n").unwrap();
    std::fs::write(temp.path().join("override.csv"), "key,value\nlimit,99\n").unwrap();
    let mut xlsx = source("settings");
    xlsx.layout = DataSourceLayout::ObjectKeyValueRows;
    xlsx.header_row = 2;
    xlsx.data_start_row = 4;
    let mut csv = xlsx.clone();
    csv.provider = DataProvider::Csv;
    csv.path = "base.csv".into();
    csv.sheet = None;
    csv.header_row = 1;
    csv.data_start_row = 2;
    let mut patch = csv.clone();
    patch.role = SourceRole::Override;
    patch.path = "override.csv".into();
    let plan = SourceReadPlan::new(vec![csv, xlsx, patch]);
    let loader = DataLoader::new(temp.path());
    let serial = loader.read_sources(&plan).unwrap().into_data_set();
    let pool = rayon::ThreadPoolBuilder::new()
        .num_threads(3)
        .build()
        .unwrap();
    assert_eq!(
        serial,
        loader
            .read_sources_with_pool(&plan, &pool)
            .unwrap()
            .into_data_set()
    );
    assert_eq!(serial.tables[0].rows[0]["other"], "7");
    assert_eq!(serial.tables[0].rows[0]["limit"], "99");
    assert_eq!(
        serial.tables[0]
            .cell_source(0, "limit")
            .unwrap()
            .source_sheet,
        None
    );
    assert_eq!(
        serial.tables[0]
            .cell_source(0, "title")
            .unwrap()
            .source_sheet
            .as_deref(),
        Some("settings")
    );
    let mut bad = source("object_duplicate");
    bad.layout = DataSourceLayout::ObjectKeyValueRows;
    bad.data_start_row = 2;
    assert!(loader.load_source(&bad).is_err());
    bad.sheet = Some("override".to_owned());
    assert!(loader.load_source(&bad).is_err());
    bad.sheet = Some("empty_key".to_owned());
    assert!(loader.load_source(&bad).is_err());
    bad.sheet = Some("titled_object".to_owned());
    let table = loader.load_source(&bad).unwrap();
    assert_eq!(table.rows[0]["x"], "10");
    assert_eq!(table.cell_source(0, "x").unwrap().source_column_number, 6);
}

#[test]
fn xlsx_collection_override_keeps_replaced_sheet_trace_and_cache_is_scoped() {
    let temp = tempfile::tempdir().unwrap();
    std::fs::copy(
        fixture_root().join("sources.xlsx"),
        temp.path().join("sources.xlsx"),
    )
    .unwrap();
    std::fs::write(temp.path().join("patch.csv"), "id,name\nID,Name\n1,csv\n").unwrap();
    let mut base = source("override");
    base.primary_key_fields = vec!["id".to_owned()];
    let mut patch = base.clone();
    patch.provider = DataProvider::Csv;
    patch.sheet = None;
    patch.path = "patch.csv".into();
    patch.role = SourceRole::Override;
    let plan = SourceReadPlan::new(vec![base.clone(), patch]);
    let loader = DataLoader::new(temp.path());
    let result = loader.read_sources(&plan).unwrap().into_data_set();
    assert_eq!(result.tables[0].rows[0]["name"], "csv");
    assert_eq!(
        result.tables[0].row_sources[0]
            .replaces
            .as_ref()
            .unwrap()
            .source_sheet
            .as_deref(),
        Some("override")
    );
    let mut xlsx_patch = base.clone();
    xlsx_patch.role = SourceRole::Override;
    let plan = SourceReadPlan::new(vec![plan.sources()[1].clone(), xlsx_patch]);
    let mut sources = plan.sources().to_vec();
    sources[0].role = SourceRole::Base;
    let result = loader
        .read_sources(&SourceReadPlan::new(sources))
        .unwrap()
        .into_data_set();
    assert_eq!(result.tables[0].rows[0]["name"], "updated");
    assert_eq!(
        result.tables[0].row_sources[0].source_sheet.as_deref(),
        Some("override")
    );
    loader
        .read_sources(&SourceReadPlan::new(vec![base.clone()]))
        .unwrap();
    std::fs::write(
        temp.path().join("sources.xlsx"),
        "changed after previous build",
    )
    .unwrap();
    assert!(
        loader
            .read_sources(&SourceReadPlan::new(vec![base]))
            .is_err()
    );
}

#[test]
fn xlsx_meta_accepts_sheet_and_rejects_invalid_declarations() {
    for declaration in [
        r#"provider = "xlsx", sheet = "items""#,
        r#"provider = "xlsx""#,
    ] {
        let text = format!(
            r#"[[tables]]
name = "items"
sources = [{{ path = "data.xlsx", {declaration} }}]
[[tables.fields]]
name = "id"
type = "int"
"#
        );
        let model = MetaModel::from_toml_str(&text).unwrap();
        let plans = SourceReadPlan::from_meta_model(&model).unwrap();
        assert_eq!(plans.sources()[0].provider, DataProvider::Xlsx);
        assert_eq!(
            plans.sources()[0].sheet,
            model.tables[0].sources.first().unwrap().sheet
        );
    }
    for declaration in [
        r#"provider = "xlsx", sheet = " ""#,
        r#"provider = "csv", sheet = "items""#,
    ] {
        let text = format!(
            r#"[[tables]]
name = "items"
sources = [{{ path = "data.xlsx", {declaration} }}]
[[tables.fields]]
name = "id"
type = "int"
"#
        );
        assert!(MetaModel::from_toml_str(&text).is_err());
    }
}

#[test]
fn xlsx_decodes_utf16_escapes_and_space_padded_numbers() {
    let table = DataLoader::new(fixture_root())
        .load_source(&source("escaped"))
        .unwrap();
    assert_eq!(table.rows[0]["name"], "药水🧪");
    assert_eq!(table.rows[0]["number"], "42");
}

#[test]
fn unordered_cells_keep_last_value_and_physical_locations() {
    let mut plan = source("items");
    plan.path = "unordered.xlsx".into();
    let loader = DataLoader::new(fixture_root());
    for table in [
        loader.load_source(&plan).unwrap(),
        loader.load_snapshot(&plan, 65536, |_| false).unwrap(),
    ] {
        assert_eq!(table.rows.len(), 2);
        assert_eq!(table.rows[0]["id"], "1");
        assert_eq!(table.rows[0]["name"], "first");
        assert_eq!(table.rows[1]["id"], "2");
        assert_eq!(table.rows[1]["name"], "");
        assert_eq!(table.row_sources[0].source_row_number, 3);
        assert_eq!(table.row_sources[1].source_row_number, 7);
        assert_eq!(
            table.cell_source(0, "name").unwrap().source_column_number,
            3
        );
    }
    let table = loader
        .load_snapshot(&plan, 1, |_| panic!("oversized snapshot"))
        .unwrap();
    assert_eq!(table.rows.len(), 2);
}

#[test]
fn numeric_text_preserves_sign_fractions_and_out_of_range_values() {
    for value in [
        0.0,
        -0.0,
        -42.0,
        1.25,
        1e-15,
        1e25,
        2147483647.0,
        -2147483649.0,
    ] {
        let cell = SheetCell {
            value: Data::Float(value),
            formula: false,
        };
        let actual = cell_text(
            &source("items"),
            Path::new("input.xlsx"),
            "items",
            3,
            0,
            cell,
        )
        .unwrap();
        assert_eq!(actual, value.to_string());
    }
}

fn integer_book(body: &str) -> Vec<u8> {
    book_with_strings(body, None)
}

fn book_with_strings(body: &str, shared: Option<&str>) -> Vec<u8> {
    use std::io::{Cursor, Write};
    let mut zip = zip::ZipWriter::new(Cursor::new(Vec::new()));
    let mut entry = |name: &str, xml: &str| {
        zip.start_file(name, zip::write::SimpleFileOptions::default())
            .unwrap();
        zip.write_all(xml.as_bytes()).unwrap();
    };
    entry(
        "_rels/.rels",
        r#"<Relationships><Relationship Id="a" Type="x/relationships/officeDocument" Target="xl/workbook.xml"/></Relationships>"#,
    );
    entry(
        "xl/workbook.xml",
        r#"<workbook><sheets><sheet name="items" r:id="b"/></sheets></workbook>"#,
    );
    entry(
        "xl/_rels/workbook.xml.rels",
        r#"<Relationships><Relationship Id="b" Type="x/worksheet" Target="/xl/worksheets/custom.xml"/></Relationships>"#,
    );
    entry(
        "xl/worksheets/custom.xml",
        &format!(
            r#"<worksheet><sheetData><row r="1"><c r="A1" t="inlineStr"><is><t>id</t></is></c><c r="AA1" t="inlineStr"><is><t>val</t></is></c></row><row r="3"><c r="A3"><v>-42</v></c><c r="AA3" t="n"><v>999999999999999</v></c></row>{body}</sheetData></worksheet>"#
        ),
    );
    if let Some(xml) = shared {
        entry("xl/sharedStrings.xml", xml);
    }
    zip.finish().unwrap().into_inner()
}

#[test]
fn numeric_snapshot_matches_calamine_including_sparse_locations() {
    let source = source("items");
    let bytes = integer_book(r#"<row r="9"><c r="A9"><v>0</v></c></row>"#);
    let mut book = Xlsx::new(std::io::Cursor::new(bytes.as_slice())).unwrap();
    let table = numeric::try_read(&mut book, &source, &source.path, &bytes).unwrap();
    assert_eq!(table, read_sheet(&mut book, &source, &source.path).unwrap());
    assert_eq!(table.rows[1]["val"], "");
    assert_eq!(table.rows[0]["val"], "999999999999999");
    assert_eq!(
        table.cell_source(1, "val").unwrap().source_column_number,
        27
    );
    assert_eq!(table.row_sources[1].source_row_number, 9);
}

#[test]
fn late_unexpected_tokens_restart_the_whole_workbook_including_errors() {
    let source = source("items");
    for body in [
        r#"<row r="4"><c r="A4"><f>1+2</f></c></row>"#,
        r#"<row r="4"><c r="A4"><f t="shared" si="0">1+2</f><v>3</v></c></row>"#,
        r#"<row r="4"><c r="A4" s="1"><v>3</v></c></row>"#,
        r#"<row r="4"><c r="A4"><v>-0</v></c></row>"#,
        r#"<row r="4"><c r="A4" t="s"><v>90</v></c></row>"#,
        r#"<row r="4"><c r="A4"><v>9007199254740993</v></c></row>"#,
        r#"<row r="4"><c r="A4"><v>12</v></c><c r="A4"><v>14</v></c></row>"#,
        r#"<row r="3"><c r="A3"><v>0</v></c></row>"#,
        r#"<row r="4"><c r="A6"><v>0</v></c></row>"#,
        r#"<row r="4"><c r="A4" t="inlineStr"><is><t>_x0041_</t></is></c></row>"#,
        r#"<row r="4"><c r="A4"><v>1</v>"#,
    ] {
        let bytes = integer_book(body);
        let mut book = Xlsx::new(std::io::Cursor::new(bytes.as_slice())).unwrap();
        assert!(
            numeric::try_read(&mut book, &source, &source.path, &bytes).is_none(),
            "{body}"
        );
        let expected = read_sheet(&mut book, &source, &source.path).map_err(|e| e.to_string());
        assert_eq!(
            snapshot(&source, &source.path, &bytes).map_err(|e| e.to_string()),
            expected,
            "{body}"
        );
    }
}

#[test]
fn mixed_cells_and_saved_results_match_calamine() {
    let source = source("items");
    let bytes = book_with_strings(
        concat!(
            r#"<row r="4"><c r="A4"><f>1+2</f><v>3</v></c><c r="AA4" t="s"><v>0</v></c></row>"#,
            r#"<row r="5"><c r="A5" t="b"><v>1</v></c><c r="AA5"><v>1.25</v></c></row>"#,
            r#"<row r="6"><c r="A6" t="str"><v>001</v></c><c r="AA6" t="inlineStr"><is><t> 测试  </t></is></c></row>"#,
            r#"<row r="7"><c r="A7" t="b"><v>0</v></c><c r="AA7" t="s"><v>1</v></c></row>"#,
            r#"<row r="8"><c r="A8" t="n"><v>-0.0</v></c><c r="AA8"><v>1.23e-9</v></c></row>"#,
            r#"<row r="9"><c r="A9" t="str"><v> 001 </v></c><c r="AA9" t="s"><v>2</v></c></row>"#,
        ),
        Some(
            r#"<sst><si><t>奖励</t></si><si><t>  text  </t></si><si><t xml:space="preserve">  keep  </t></si></sst>"#,
        ),
    );
    let mut book = Xlsx::new(std::io::Cursor::new(bytes.as_slice())).unwrap();
    let table = numeric::try_read(&mut book, &source, &source.path, &bytes).unwrap();
    assert_eq!(table, read_sheet(&mut book, &source, &source.path).unwrap());
    assert_eq!(table.rows[1]["val"], "奖励");
    assert_eq!(table.rows[3]["id"], "001");
    assert_eq!(table.rows[3]["val"], "测试");
    assert_eq!(table.rows[4]["val"], "text");
    assert_eq!(table.rows[6]["id"], " 001 ");
    assert_eq!(table.rows[6]["val"], "  keep  ");
}

#[test]
fn nontrivial_shared_strings_restart_with_calamine() {
    let source = source("items");
    for xml in [
        "<sst><si><r><t>rich</t></r></si></sst>",
        "<sst><si><t>A&amp;B</t></si></sst>",
        "<sst><si><t>_x0041_</t></si></sst>",
    ] {
        let bytes = book_with_strings(
            r#"<row r="4"><c r="A4" t="s"><v>0</v></c></row>"#,
            Some(xml),
        );
        let mut book = Xlsx::new(std::io::Cursor::new(bytes.as_slice())).unwrap();
        assert!(numeric::try_read(&mut book, &source, &source.path, &bytes).is_none());
        assert_eq!(
            snapshot(&source, &source.path, &bytes).unwrap(),
            read_sheet(&mut book, &source, &source.path).unwrap()
        );
    }
}

#[test]
fn fragment_index_restores_sparse_locations_and_rejects_bad_spans() {
    let mut source = source("物品");
    source.header_row = 3;
    source.data_start_row = 5;
    let path = fixture_root().join(&source.path);
    let reader = WorkbookSnapshot::new(path.clone(), std::fs::read(&path).unwrap());
    let xml = reader.fragment_xml().unwrap();
    let table = reader.read(&source).unwrap();
    // The workbook stores booleans as numbers. Never silently coerce
    // non-verbatim values while building a positional index.
    assert!(WorkbookSnapshot::index_fragment(&xml, &table).is_none());
    let mut dictionary = String::new();
    let mut columns = table.cell_sources[0].values().collect::<Vec<_>>();
    columns.sort_by_key(|c| c.column_index);
    for column in &columns {
        dictionary.push_str(&column.source_column_name);
    }
    for row in &table.rows {
        for column in &columns {
            dictionary.push_str(&row[column.source_column_name.as_str()]);
        }
    }
    let index = WorkbookSnapshot::index_fragment(&dictionary, &table).unwrap();
    assert_eq!(
        reader.read_fragment(&source, &dictionary, &index).unwrap(),
        table
    );
    assert!(reader.read_fragment(&source, "", &index).is_none());
    let mut value: serde_json::Value = serde_json::from_str(&index).unwrap();
    value["spans"][0][1] = usize::MAX.into();
    assert!(
        reader
            .read_fragment(&source, &dictionary, &value.to_string())
            .is_none()
    );
}

#[cfg(unix)]
#[test]
fn snapshot_batch_resolves_each_alias_and_honors_budget() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path().join("data");
    std::fs::create_dir(&root).unwrap();
    let file = root.join("sources.xlsx");
    let loader = DataLoader::new(&root);
    let snapshot = loader.snapshot_batch(3).unwrap();
    let source = source("only");
    assert!(snapshot(&source).is_none());
    std::fs::write(&file, b"abc").unwrap();
    assert_eq!(snapshot(&source), Some((file.clone(), b"abc".to_vec())));
    std::fs::write(&file, b"abcd").unwrap();
    assert!(snapshot(&source).is_none());
    let outside = tmp.path().join("outside.xlsx");
    std::fs::write(&outside, b"abc").unwrap();
    std::fs::remove_file(&file).unwrap();
    std::os::unix::fs::symlink(outside, &file).unwrap();
    assert!(snapshot(&source).is_none());
}
