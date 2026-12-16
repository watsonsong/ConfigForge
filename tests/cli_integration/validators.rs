// Copyright (c) 2026 ConfigForge contributors
// SPDX-License-Identifier: Apache-2.0

use assert_cmd::Command;
use serde_json::Value;
use std::path::Path;

fn query(dir: &Path, args: &[&str]) -> Command {
    let mut cmd = Command::cargo_bin("config-forge").unwrap();
    cmd.current_dir(dir).arg("validators").args(args);
    cmd
}

#[test]
fn offline_catalog_is_stable_and_matches_describe() {
    let dir = tempfile::tempdir().unwrap();
    let list = || {
        query(dir.path(), &["list", "--format", "json"])
            .assert()
            .success()
            .get_output()
            .stdout
            .clone()
    };
    let first = list();
    assert_eq!(first, list());
    let report: Value = serde_json::from_slice(&first).unwrap();
    assert_eq!(report["schema_version"], 1);
    let entries = report["validators"].as_array().unwrap();
    assert_eq!(entries.len(), 26);
    let item = entries
        .iter()
        .find(|v| v["kind"] == "cross_table_compare")
        .unwrap();
    assert_eq!(item["scope"], "record");
    assert_eq!(item["declaration"], "tables.validators");
    let output = query(
        dir.path(),
        &["describe", "cross_table_compare", "--format", "json"],
    )
    .assert()
    .success();
    let detail: Value = serde_json::from_slice(&output.get_output().stdout).unwrap();
    assert_eq!(detail["validator"], *item);
    assert_eq!(report["common_parameters"], detail["common_parameters"]);
    let op = item["parameters"]
        .as_array()
        .unwrap()
        .iter()
        .find(|p| p["name"] == "op")
        .unwrap();
    assert_eq!(op["required"], true);
    assert!(op["choices"].as_array().unwrap().iter().any(|v| v == "<="));
    assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 0);
}

#[test]
fn filtered_markdown_and_human_help_show_examples() {
    let dir = tempfile::tempdir().unwrap();
    let result = query(
        dir.path(),
        &["list", "--scope", "field", "--format", "markdown"],
    )
    .assert()
    .success();
    let text = std::str::from_utf8(&result.get_output().stdout).unwrap();
    assert!(text.contains("## `range` (field)"));
    assert_eq!(text.matches("```toml").count(), 7);
    assert!(!text.contains("weighted_sum"));
    let detail = query(dir.path(), &["describe", "interval_coverage"])
        .assert()
        .success();
    let help = std::str::from_utf8(&detail.get_output().stdout).unwrap();
    for part in [
        "[[tables.validators]]",
        "left_closed",
        "min (number or string, required)",
        "max = 100",
    ] {
        assert!(help.contains(part), "{help}");
    }
    query(dir.path(), &["list"])
        .assert()
        .success()
        .stdout(predicates::str::contains("weighted_sum"));
}

#[test]
fn unknown_kinds_and_invalid_scope_have_distinct_failures() {
    let dir = tempfile::tempdir().unwrap();
    for (args, code) in [
        (&["describe", "--format=json"][..], 2),
        (&["describe", "unknown_rule", "--format", "json"][..], 1),
        (
            &["list", "--scope", "bad", "--diagnostic-format", "json"][..],
            2,
        ),
    ] {
        let result = query(dir.path(), args).assert().code(code).stdout("");
        let error: Value = serde_json::from_slice(&result.get_output().stderr).unwrap();
        assert_eq!(error["status"], "error");
        assert_eq!(error["diagnostics"][0]["code"], "CF_BUILD_INVALID_OPTION");
    }
}
