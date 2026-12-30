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
    assert_eq!(warning.code, "validator.sum_mismatch");
    assert_eq!(warning.severity, ValidationSeverity::Warning);
    assert_eq!(warning.related_locations.len(), 2050);
    assert_eq!(warning.related_locations[0].row_index, Some(1));
    assert_eq!(
        warning.related_locations.last().unwrap().row_index,
        Some(4099)
    );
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
