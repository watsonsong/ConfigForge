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
    assert_eq!(entries.len(), 34);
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
    assert_eq!(text.matches("```toml").count(), 8);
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

#[test]
fn checked_in_schemas_match_offline_cli() {
    for kind in ["project", "meta", "validator", "yaml-project", "yaml-meta"] {
        let output = Command::cargo_bin("config-forge")
            .unwrap()
            .args(["schema", kind])
            .assert()
            .success();
        let actual = std::str::from_utf8(&output.get_output().stdout).unwrap();
        let path = format!("schemas/configforge-{kind}.schema.json");
        let expected = std::fs::read_to_string(&path)
            .unwrap()
            .replace("\r\n", "\n");
        assert!(
            actual == expected,
            "regenerate with config-forge schema {kind} > {path}"
        );
    }
}

fn copy_tree(src: &Path, dst: &Path) {
    std::fs::create_dir_all(dst).unwrap();
    for item in std::fs::read_dir(src).unwrap() {
        let item = item.unwrap();
        let to = dst.join(item.file_name());
        if item.file_type().unwrap().is_dir() {
            copy_tree(&item.path(), &to);
        } else {
            std::fs::copy(item.path(), to).unwrap();
        }
    }
}

#[test]
fn standard_examples_reject_invalid_game_data_and_allow_new_levels() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let source = Path::new("tests/fixtures/standard_project");
    for folder in ["meta", "data", "Content", "i18n"] {
        copy_tree(&source.join(folder), &root.join(folder));
    }
    for name in ["ConfigForge.toml", "Validators.toml"] {
        std::fs::copy(source.join(name), root.join(name)).unwrap();
    }
    let run = |target: &str| {
        let project = if target == "showcase" {
            "Validators.toml"
        } else {
            "ConfigForge.toml"
        };
        Command::cargo_bin("config-forge")
            .unwrap()
            .current_dir(root)
            .args(["--project", project, "--target", target, "--dry-run"])
            .assert()
    };
    for target in ["client", "server", "showcase"] {
        run(target).success();
    }
    for (file, from, to, code) in [
        (
            "quests",
            r#""[2001]","[]""#,
            r#""[2001]","[5002]""#,
            "CF_VALIDATION_NO_CYCLE",
        ),
        (
            "quests",
            "[2001]",
            "[2001,2001]",
            "CF_VALIDATION_DUPLICATE_LIST_ELEMENT",
        ),
        (
            "quests",
            ",100,50,",
            ",-100,50,",
            "CF_VALIDATION_RANGE_VIOLATION",
        ),
        (
            "class_levels",
            "1,2,145,45,16,11,100\n",
            "",
            "CF_VALIDATION_CONTINUOUS",
        ),
        (
            "class_levels",
            "1,3,175,50,20,14,300",
            "1,3,175,50,20,14,300\n1,4,210,55,24,17,600",
            "",
        ),
        (
            "events",
            "Claim {item}",
            "Claim {name}",
            "CF_VALIDATION_PLACEHOLDER",
        ),
        (
            "rank_rewards",
            "11,100",
            "12,100",
            "CF_VALIDATION_INTERVAL_COVERAGE",
        ),
        (
            "prize_pool",
            "1,2001,30,2,4",
            "1,2001,30,2,6",
            "CF_VALIDATION_CROSS_TABLE_COMPARE",
        ),
        (
            "prize_pool",
            "1,2002,70,4,2",
            "1,2002,70,5,2",
            "CF_VALIDATION_WEIGHTED_SUM",
        ),
        (
            "events",
            ",2001,,5",
            ",4001,,5",
            "CF_VALIDATION_FOREIGN_KEY",
        ),
        (
            "materials",
            ",5,999",
            ",5,0",
            "CF_VALIDATION_RANGE_VIOLATION",
        ),
        (
            "materials",
            ",5,999",
            ",5,1000000000",
            "CF_VALIDATION_ARITHMETIC",
        ),
        ("talents", "3,[1]", "3,[]", "CF_VALIDATION_UNREACHABLE"),
    ] {
        let path = root.join(format!("data/{file}.csv"));
        let original = std::fs::read_to_string(&path)
            .unwrap()
            .replace("\r\n", "\n");
        assert!(original.contains(from), "missing {from} in {file}");
        std::fs::write(&path, original.replacen(from, to, 1)).unwrap();
        let target = if matches!(file, "quests" | "class_levels") {
            "client"
        } else {
            "showcase"
        };
        if code.is_empty() {
            run(target).success();
        } else {
            run(target)
                .failure()
                .stderr(predicates::str::contains(code));
        }
        std::fs::write(path, original).unwrap();
    }
    assert!(!root.join("out").exists());
}

#[test]
fn pool_counts_report_physical_parent_and_detail_rows_then_publish_after_fix() {
    let dir = tempfile::tempdir().unwrap();
    let coverage = dir.path().join("coverage");
    std::fs::create_dir(&coverage).unwrap();
    let root = coverage.as_path();
    std::fs::write(
        root.join("ConfigForge.toml"),
        include_str!("../fixtures/pool_counts/ConfigForge.toml"),
    )
    .unwrap();
    std::fs::write(
        dir.path().join("pool_counts.toml"),
        include_str!("../fixtures/pool_counts.toml"),
    )
    .unwrap();
    std::fs::write(
        root.join("pools.csv"),
        include_str!("../fixtures/pool_counts/pools.csv"),
    )
    .unwrap();
    let entries = include_str!("../fixtures/pool_counts/entries.csv");
    let (header, valid) = entries.trim_end().rsplit_once('\n').unwrap();
    let run = |rows: &str| {
        std::fs::write(root.join("entries.csv"), format!("{header}\n{rows}")).unwrap();
        let mut cmd = Command::cargo_bin("config-forge").unwrap();
        cmd.current_dir(root).args([
            "--project",
            "ConfigForge.toml",
            "--target",
            "client",
            "--report",
            "json",
            "--report-output",
            "report.json",
        ]);
        cmd
    };
    let read = || {
        serde_json::from_slice::<Value>(&std::fs::read(root.join("report.json")).unwrap()).unwrap()
    };
    run("").assert().failure();
    let report = read();
    let i = &report["issues"][0];
    assert_eq!(i["table"], "pools", "{report}");
    assert_eq!(i["record_key"], "id=9");
    assert_eq!(i["source_row_number"], 4);
    assert_eq!(i["source_column"], "region");
    assert_eq!(i["friendly_title"], "owner_pool region=2,pool=7");
    assert_eq!(i["hint"], "核对 pools → entries，实际 0，要求 1 条");
    run("2,7,true,\n2,7,false,\n2,7,true,\n").assert().failure();
    let report = read();
    let i = &report["issues"][0];
    assert_eq!(i["table"], "entries", "{report}");
    assert_eq!(i["source_row_number"], 5);
    assert_eq!(i["source_column"], "area");
    assert_eq!(i["related_locations"][0]["table"], "pools", "{report}");
    assert_eq!(i["related_locations"][0]["source_row_number"], 4);
    assert!(!root.join("out").exists());
    run(valid).assert().success();
    assert!(root.join("out").exists());
}

#[test]
fn growth_coverage_reports_missing_styles_filtered_levels_and_dynamic_bounds() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let project = format!(
        r#"[project]
input="."
{}
[[targets]]
name="client"
tags=["client"]
[[targets.exports]]
type="json"
output="out"
"#,
        include_str!("../fixtures/growth_coverage.toml")
    );
    std::fs::write(root.join("ConfigForge.toml"), project).unwrap();
    std::fs::write(root.join("styles.csv"),"id,class_id,style_id,enabled,min_level,max_level\nID,Class,Style,Enabled,Min,Max\n11,1,1,true,1,3\n12,1,2,true,3,4\n13,1,3,false,1,2\n").unwrap();
    let run = |rows: &str| {
        std::fs::write(
            root.join("growth.csv"),
            format!("profession,style,level,hide\nClass,Style,Level,Hide\n{rows}"),
        )
        .unwrap();
        let mut cmd = Command::cargo_bin("config-forge").unwrap();
        cmd.current_dir(root).args([
            "--project",
            "ConfigForge.toml",
            "--target",
            "client",
            "--report",
            "json",
            "--report-output",
            "issues.json",
        ]);
        cmd
    };
    let report = || {
        serde_json::from_slice::<Value>(&std::fs::read(root.join("issues.json")).unwrap()).unwrap()
    };
    run("").assert().failure();
    let r = report();
    assert_eq!(r["issues"].as_array().unwrap().len(), 2, "{r}");
    run("1,1,1,\n1,1,2,client\n1,1,3,\n1,2,3,client\n")
        .assert()
        .failure();
    let r = report();
    let issues = r["issues"].as_array().unwrap();
    assert_eq!(issues.len(), 2, "{r}");
    let empty = issues
        .iter()
        .find(|i| i["table"] == "class_styles")
        .unwrap();
    assert_eq!(empty["record_key"], "id=12");
    assert_eq!(empty["source_row_number"], 4);
    assert_eq!(empty["friendly_title"], "progression class_id=1,style_id=2");
    assert_eq!(empty["explanation"], "3–4（步长 1），整组缺失");
    assert_eq!(empty["hint"], "核对 class_styles 与 growth 的等级范围");
    let gap = issues.iter().find(|i| i["table"] == "growth").unwrap();
    assert_eq!(gap["current_value"], "缺少 2");
    assert_eq!(gap["source_row_number"], 5);
    assert_eq!(gap["related_locations"][0]["source_row_number"], 3);
    assert_eq!(gap["related_locations"][1]["table"], "class_styles");
    assert!(!root.join("out").exists());
    run("1,2,4,\n1,1,3,\n1,1,2,\n1,2,3,\n1,1,1,\n")
        .assert()
        .success();
    assert!(root.join("out").exists());
}
