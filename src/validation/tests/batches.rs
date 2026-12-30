// Copyright (c) 2026 ConfigForge contributors
// SPDX-License-Identifier: Apache-2.0

use super::*;
use crate::data::DataRow;

const MODEL: &str = r#"
[[tables]]
name = "items"
sources = [{path = "items.csv"}]
primary_index = "by_id"
indexes = [{ name = "by_id", fields = ["id"], unique = true, primary = true }]
[[tables.fields]]
name = "id"
type = "int"

[[tables]]
name = "drops"
sources = [{path = "drops.csv"}]
indexes = [{ name = "by_pair", fields = ["id","category"], unique = true }]
[[tables.validators]]
kind = "sum"
field = "weight"
group_by = ["category"]
equals = 2050
severity = "warning"
[[tables.validators]]
kind = "sum"
field = "large"
equals = "18446744073709551615"
[[tables.fields]]
name = "id"
type = "int"
foreign_key = { target_table = "items" }
[[tables.fields]]
name = "category"
type = "int"
[[tables.fields]]
name = "weight"
type = "int"
required = true
[[tables.fields]]
name = "large"
type = "uint64"
"#;

fn data() -> DataSet {
    let mut items = Vec::new();
    let mut drops = Vec::new();
    for n in 1..=4100 {
        let id = format!("{n:05}");
        items.push(DataRow::from([("id".into(), id.clone())]));
        drops.push(DataRow::from([
            ("id".into(), id),
            ("category".into(), (n % 2).to_string()),
            ("weight".into(), "1".into()),
            (
                "large".into(),
                if n == 1 { u64::MAX } else { 0 }.to_string(),
            ),
        ]));
    }
    DataSet::new(vec![
        DataTable::new("items", items),
        DataTable::new("drops", drops),
    ])
}

fn compare(data: &DataSet) -> ValidationReport {
    let model = MetaModel::from_toml_str(MODEL).unwrap();
    let linked = model.link().unwrap();
    let tags = TargetTags::empty();
    let assets = AssetsConfig::default();
    let pool = rayon::ThreadPoolBuilder::new()
        .num_threads(4)
        .build()
        .unwrap();
    let full = validate_target_for_export(&linked, &assets, &tags, data, &pool).unwrap();
    let candidate = validate_batched_export(&linked, &assets, &tags, data, &pool).unwrap();
    match (full, candidate) {
        (TargetValidation::Valid(expected), TargetValidation::Valid(actual)) => {
            assert!(
                actual
                    .view()
                    .tables
                    .iter()
                    .all(|t| t.has_verified_scalars())
            );
            assert_eq!(actual.report(), expected.report());
            actual.report().clone()
        }
        (TargetValidation::Rejected(expected), TargetValidation::Rejected(actual)) => {
            assert_eq!(actual, expected);
            actual
        }
        _ => panic!("batch validation changed the result"),
    }
}

#[test]
fn sums_preserve_unsigned_limits_and_warning_locations_across_batches() {
    let mut data = data();
    assert!(compare(&data).issues.is_empty());
    let last = data.tables[1].rows.last_mut().unwrap();
    last.insert("weight".into(), "2".into());
    let report = compare(&data);
    assert_eq!(report.issues.len(), 1);
    let warning = &report.issues[0];
    assert_eq!(warning.code, "CF_VALIDATION_SUM_MISMATCH");
    assert_eq!(warning.severity, ValidationSeverity::Warning);
    assert_eq!(warning.related_locations.len(), 2050);
    assert_eq!(warning.related_locations[0].row_index, Some(1));
    assert_eq!(
        warning.related_locations.last().unwrap().row_index,
        Some(4099)
    );
}

#[test]
fn grouped_sums_keep_distinct_authored_integer_spellings() {
    let mut data = data();
    data.tables[1].rows[0].insert("category".into(), "01".into());
    let report = compare(&data);
    assert_eq!(report.issues.len(), 2);
    let mut counts = report
        .issues
        .iter()
        .map(|issue| {
            assert_eq!(issue.code, "CF_VALIDATION_SUM_MISMATCH");
            issue.related_locations.len()
        })
        .collect::<Vec<_>>();
    counts.sort_unstable();
    assert_eq!(counts, [1, 2049]);
}

#[test]
fn late_duplicates_raw_foreign_keys_and_overflow_keep_all_diagnostics() {
    let mut data = data();
    let last = data.tables[0].rows.last_mut().unwrap();
    last.insert("id".into(), "1".into());
    let last = data.tables[1].rows.last_mut().unwrap();
    last.insert("id".into(), "2".into());
    last.insert("large".into(), "1".into());
    let report = compare(&data);
    let codes = report
        .issues
        .iter()
        .map(|i| i.code.as_str())
        .collect::<Vec<_>>();
    assert_eq!(
        codes
            .iter()
            .filter(|&&c| c == CF_DATA_DUPLICATE_KEY)
            .count(),
        2
    );
    assert!(codes.contains(&CF_DATA_INVALID_FOREIGN_KEY));
    assert!(codes.contains(&crate::diagnostic::code::CF_VALIDATION_SUM_INPUT));
}

#[test]
fn missing_required_field_in_tail_rebuilds_full_diagnostics() {
    let mut data = data();
    data.tables[1].rows.last_mut().unwrap().remove("weight");
    let report = compare(&data);
    assert!(report.issues.iter().any(|i| i.code == CF_DATA_MISSING_REQUIRED_FIELD
        && i.location.row_index == Some(4099)));
}

#[test]
fn split_complex_rows_preserve_order_partial_errors_and_first_schema_failure() {
    let model = MetaModel::from_toml_str(
        r#"
        [[structs]]
        name = "Stats"
        fields = [{name = "z", type = "int"}]
        [[tables]]
        name = "items"
        sources = [{path = "items.csv"}]
        fields = [
            {name = "stats", type = "Stats"},
            {name = "points", type = "int[]"},
            {name = "id", type = "int"}
        ]
    "#,
    )
    .unwrap();
    let linked = model.link().unwrap();
    let tags = TargetTags::empty();
    let rows = (0..4101)
        .map(|index| {
            DataRow::from([
                ("id".into(), index.to_string()),
                ("points".into(), format!("[1,{index}]")),
                ("stats.z".into(), format!("{index:06}")),
            ])
        })
        .collect::<Vec<_>>();
    let mut data = DataSet::new(vec![DataTable::new("items", rows)]);
    let pool = rayon::ThreadPoolBuilder::new()
        .num_threads(4)
        .build()
        .unwrap();
    let compare = |data: &DataSet| {
        let expected = ExportValidationView::for_target(&linked, data, &tags).unwrap();
        let actual =
            ExportValidationView::for_target_with_pool(&linked, data, &tags, &pool).unwrap();
        let expected = &expected.tables[0];
        let actual = &actual.tables[0];
        assert_eq!(expected.resolved_table(), actual.resolved_table());
        match (expected.resolved_row_slice(), actual.resolved_row_slice()) {
            (Ok(a), Ok(b)) => {
                assert_eq!(a.len(), 4101);
                assert_eq!(a, b);
                0
            }
            (Err(a), Err(b)) => {
                assert_eq!(a.diagnostics(), b.diagnostics());
                b.diagnostics().len()
            }
            _ => panic!("parallel resolution changed the result"),
        }
    };
    assert_eq!(compare(&data), 0);
    for i in [0, 2047, 2048, 4096, 4100] {
        data.tables[0].rows[i].insert("points".into(), "[1,false]".into());
        data.tables[0].rows[i].insert("stats.z".into(), "oops".into());
    }
    assert_eq!(compare(&data), 10);
    for i in [2048, 4100] {
        data.tables[0].rows[i].insert("stats.unknown".into(), "1".into());
    }
    assert_eq!(compare(&data), 1);
}

#[test]
fn dense_rows_preserve_spelling_and_fall_back_for_invalid_tail_cells() {
    let model=MetaModel::from_toml_str(r#"
[[tables]]
name="values"
sources=[{path="values.csv"}]
fields=[{name="z",type="int32",required=true},{name="flag",type="bool"},{name="a",type="float"},{name="u",type="uint64"}]
"#).unwrap();
    let linked = model.link().unwrap();
    let assets = AssetsConfig::default();
    let tags = TargetTags::empty();
    let pool = rayon::ThreadPoolBuilder::new()
        .num_threads(4)
        .build()
        .unwrap();
    let row = DataRow::from([
        ("flag".into(), "1".into()),
        ("z".into(), "+00042".into()),
        ("a".into(), "-0.0".into()),
        ("u".into(), u64::MAX.to_string()),
    ]);
    let mut data = DataSet::new(vec![DataTable::new("values", vec![row.clone(); 4101])]);
    for (name, text) in [
        ("z", "+00042"),
        ("flag", "yes"),
        ("a", "NaN"),
        ("u", "18446744073709551616"),
        ("z", "2147483648"),
        ("z", ""),
    ] {
        let tail = data.tables[0].rows.last_mut().unwrap();
        *tail = row.clone();
        tail.insert(name.into(), text.into());
        let full = validate_target_for_export(&linked, &assets, &tags, &data, &pool).unwrap();
        let fast = validate_batched_export(&linked, &assets, &tags, &data, &pool).unwrap();
        match (full, fast) {
            (TargetValidation::Valid(a), TargetValidation::Valid(b)) => {
                assert_eq!(text, "+00042");
                assert!(b.view().tables[0].has_verified_scalars());
                assert_eq!(a.report(), b.report());
            }
            (TargetValidation::Rejected(a), TargetValidation::Rejected(b)) => {
                assert_ne!(text, "+00042");
                assert_eq!(a, b);
            }
            _ => panic!("diagnostic mismatch for {name}"),
        }
    }
}

#[test]
fn parallel_raw_fk_probes_and_typed_unique_keys_keep_serial_diagnostics() {
    let model = MetaModel::from_toml_str(
        r#"
[[tables]]
name="items"
sources=[{path="items.csv"}]
primary_index="pk"
indexes=[{name="pk",fields=["id"],unique=true}]
fields=[{name="id",type="int"}]
[[tables]]
name="drops"
sources=[{path="drops.csv"}]
fields=[{name="id",type="int",foreign_key={target_table="items",allow_empty=false}}]
"#,
    )
    .unwrap();
    let linked = model.link().unwrap();
    let tags = TargetTags::empty();
    let assets = AssetsConfig::default();
    let pool = rayon::ThreadPoolBuilder::new()
        .num_threads(4)
        .build()
        .unwrap();
    let serial = rayon::ThreadPoolBuilder::new()
        .num_threads(1)
        .build()
        .unwrap();
    let rows = (0..16384)
        .map(|n| DataRow::from([("id".into(), n.to_string())]))
        .collect::<Vec<_>>();
    let mut data = DataSet::new(vec![
        DataTable::new("items", rows.clone()),
        DataTable::new("drops", rows),
    ]);
    let compare = |data: &DataSet| {
        let full = validate_target_for_export(&linked, &assets, &tags, data, &serial).unwrap();
        let fast = validate_batched_export(&linked, &assets, &tags, data, &pool).unwrap();
        match (full, fast) {
            (TargetValidation::Valid(a), TargetValidation::Valid(b)) => {
                assert_eq!(a.report(), b.report());
                0
            }
            (TargetValidation::Rejected(a), TargetValidation::Rejected(b)) => {
                assert_eq!(a, b);
                a.issues.len()
            }
            _ => panic!("validation mismatch"),
        }
    };
    assert_eq!(compare(&data), 0);
    for (i, bad) in [(0, "+1"), (8192, "01"), (16383, "20000")] {
        data.tables[1].rows[i].insert("id".into(), bad.into());
    }
    assert_eq!(compare(&data), 3);
    data.tables[0].rows[16383].insert("id".into(), "01".into());
    assert_eq!(compare(&data), 3);
    data.tables[0].rows[16383].insert("id".into(), "-1".into());
    assert_eq!(compare(&data), 3);
}
