// Copyright (c) 2026 ConfigForge contributors
// SPDX-License-Identifier: Apache-2.0

use assert_cmd::Command;
use std::fs;

fn failed_build(csv: &str, kind: &str, range: &str) -> (serde_json::Value, usize, usize) {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    fs::create_dir(root.join("data")).unwrap();
    fs::write(
        root.join("data/items.csv"),
        format!("id,value\nID,Value\n{csv}"),
    )
    .unwrap();
    fs::write(
        root.join("project.toml"),
        format!(
            r#"
[project]
input = "data"
[[tables]]
name = "items"
sources = [{{ path = "items.csv" }}]
[[tables.fields]]
name = "id"
type = "int"
[[tables.fields]]
name = "value"
type = "{kind}"
{range}
[[tables.validators]]
kind = "sum"
field = "value"
equals = 9007199254740992
skip_empty = false
[[targets]]
name = "client"
[[targets.exports]]
type = "json"
output = "out"
"#
        ),
    )
    .unwrap();
    let output = Command::cargo_bin("config-forge")
        .unwrap()
        .current_dir(root)
        .args([
            "--project",
            "project.toml",
            "--target",
            "client",
            "--report",
            "json",
            "--report-output",
            "report.json",
        ])
        .output()
        .unwrap();
    assert!(!output.status.success());
    assert!(!root.join("out/items.json").exists());
    let bytes = fs::read(root.join("report.json")).unwrap();
    (
        serde_json::from_slice(&bytes).unwrap(),
        bytes.len(),
        output.stderr.len(),
    )
}

#[test]
fn adjacent_large_integers_fail_both_checks_before_export() {
    let (report, _, _) = failed_build(
        "1,9007199254740993\n",
        "int",
        r#"
[[tables.fields.validators]]
kind = "range"
max = 9007199254740992
"#,
    );
    let issues = report["issues"].as_array().unwrap();
    for code in [
        "CF_VALIDATION_SUM_MISMATCH",
        "CF_VALIDATION_RANGE_VIOLATION",
    ] {
        let issue = issues.iter().find(|i| i["code"] == code).unwrap();
        assert_eq!(issue["current_value"], "9007199254740993");
    }
}

#[test]
fn overflow_skips_group_comparison_and_keeps_collecting_cell_errors() {
    for (kind, csv) in [
        ("int", "1,9223372036854775807\n2,1\n3,\n"),
        ("float", "1,1e308\n2,1e308\n3,\n"),
    ] {
        let (report, _, _) = failed_build(csv, kind, "");
        let issues = report["issues"].as_array().unwrap();
        assert_eq!(issues.len(), 2, "{issues:?}");
        assert!(
            issues
                .iter()
                .all(|i| i["code"] == "CF_VALIDATION_SUM_INPUT")
        );
        assert_eq!(issues[0]["source_row_number"], 4);
        assert_eq!(issues[1]["source_row_number"], 5);
    }
}

#[test]
fn sum_input_errors_scale_linearly() {
    fn measure(count: usize) -> (usize, usize) {
        let (report, json, stderr) = failed_build(&"1,\n".repeat(count), "int", "");
        let issues = report["issues"].as_array().unwrap();
        assert_eq!(issues.len(), count);
        for issue in issues {
            assert_eq!(issue["code"], "CF_VALIDATION_SUM_INPUT");
            assert_eq!(issue["source_column"], "value");
            assert!(
                issue["related_locations"]
                    .as_array()
                    .is_none_or(Vec::is_empty)
            );
        }
        (json, stderr)
    }
    // Catch repeated group locations before allocating a large report.
    measure(10);
    let small = measure(1_000);
    let large = measure(10_000);
    assert!(
        large.0 <= 12 * small.0 && large.1 <= 12 * small.1,
        "{small:?} {large:?}"
    );
}

#[test]
fn bad_numeric_cell_keeps_original_type_error_without_partial_sum() {
    let (report, _, _) = failed_build("1,x\n2,\n", "int", "");
    let issues = report["issues"].as_array().unwrap();
    assert_eq!(issues.len(), 2);
    assert_eq!(issues[0]["code"], "CF_DATA_INVALID_TYPE");
    assert_eq!(issues[1]["code"], "CF_VALIDATION_SUM_INPUT");
}
