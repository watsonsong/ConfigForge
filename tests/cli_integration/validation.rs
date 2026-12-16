// Copyright (c) 2026 ConfigForge contributors
// SPDX-License-Identifier: Apache-2.0

use crate::support::toml_path;
use assert_cmd::Command;
use predicates::prelude::*;
use std::fs;

fn stderr_json(output: std::process::Output) -> serde_json::Value {
    assert!(!output.status.success(), "command should fail");
    let stderr = String::from_utf8(output.stderr).expect("stderr should be utf8");
    serde_json::from_str(&stderr).expect("stderr should be diagnostic JSON")
}

#[test]
fn report_option_dependencies_preserve_human_and_json_diagnostics() {
    let cases: &[(&[&str], &str)] = &[
        (&["--report", "json"], "--report-output must be set"),
        (&["--report-output", "report.json"], "require --report"),
        (&["--report-title", "QA report"], "require --report"),
    ];
    for (args, expected) in cases {
        for format in ["human", "json"] {
            let output = Command::cargo_bin("config-forge")
                .expect("binary should build")
                .args(["--project", "unused.toml", "--target", "client"])
                .args(*args)
                .args(["--diagnostic-format", format])
                .output()
                .expect("config-forge should run");
            assert!(!output.status.success());
            if format == "json" {
                let json = stderr_json(output);
                assert_eq!(json["diagnostics"][0]["code"], "CF_BUILD_INVALID_OPTION");
                assert_eq!(json["diagnostics"][0]["source"], "cli.options");
                assert!(json["message"].as_str().unwrap().contains(expected));
            } else {
                let stderr = String::from_utf8(output.stderr).expect("stderr should be utf8");
                assert!(stderr.contains(expected), "{stderr}");
            }
        }
    }
}

#[test]
fn cli_report_formats_respect_write_modes_and_project_output() {
    for format in ["html", "markdown", "json", "csv"] {
        for mode in ["direct", "temp-commit", "dry-run"] {
            let temp_dir = tempfile::tempdir().expect("temp dir should be created");
            let data_dir = temp_dir.path().join("data");
            let project_path = temp_dir.path().join("ConfigForge.toml");
            let report_path = temp_dir.path().join("reports/validation.result");
            let trace_path = temp_dir.path().join("trace.json");
            let data_out_dir = temp_dir.path().join("artifacts");
            fs::create_dir(&data_dir).expect("data dir should be created");
            fs::write(data_dir.join("items.csv"), "level\n等级\n10\n")
                .expect("data should be written");
            fs::write(
                &project_path,
                r#"
                    [project]
                    input = "data"

                    [[tables]]
                    name = "items"
                    source = "items.csv"

                    [[tables.fields]]
                    name = "level"
                    type = "int"

                    [[targets]]
                    name = "client"

                    [[targets.exports]]
                    type = "json"
                    output = "artifacts"
                "#,
            )
            .expect("project config should be written");
            let mut cmd = Command::cargo_bin("config-forge").expect("binary should build");
            cmd.arg("--project")
                .arg(&project_path)
                .args(["--target", "client", "--report", format, "--report-output"])
                .arg(&report_path)
                .args(["--report-title", "QA report", "--trace-tasks"])
                .arg(&trace_path);
            if mode == "dry-run" {
                cmd.arg("--dry-run");
            } else {
                cmd.args(["--write-mode", mode]);
            }
            cmd.assert().success();
            assert!(
                trace_path.is_file(),
                "explicit trace must also be written in dry-run"
            );
            if mode == "dry-run" {
                assert!(!report_path.parent().unwrap().exists());
                assert!(!data_out_dir.exists());
            } else {
                assert!(data_out_dir.join("items.json").is_file());
                assert!(!report_path.parent().unwrap().join("items.json").exists());
                let report = fs::read_to_string(&report_path).expect("report should be readable");
                assert!(!report.is_empty());
                if format != "csv" {
                    assert!(report.contains("QA report"));
                }
            }
        }
    }
}

#[test]
fn range_validator_blocks_invalid_data_before_export() {
    let temp_dir = tempfile::tempdir().expect("temp dir should be created");
    let data_dir = temp_dir.path().join("data");
    let data_out_dir = temp_dir.path().join("out/data");
    fs::create_dir_all(&data_dir).expect("data dir should be created");
    fs::write(data_dir.join("items.csv"), "level\n等级\n11\n")
        .expect("items data should be written");

    let project_path = temp_dir.path().join("ConfigForge.toml");
    fs::write(
        &project_path,
        format!(
            r#"
                [project]
                name = "validator_project"
                input = "{}"

                [[tables]]
                name = "items"
                source = "items.csv"

                [[tables.fields]]
                name = "level"
                type = "int"

                [[tables.fields.validators]]
                kind = "range"
                min = 1
                max = 10

                [[targets]]
                name = "client"
                tags = ["client"]

                [[targets.exports]]
                output = "{}"
                type = "json"
            "#,
            toml_path(&data_dir),
            toml_path(&data_out_dir)
        ),
    )
    .expect("project config should be written");

    let mut cmd = Command::cargo_bin("config-forge").expect("binary should build");
    cmd.args([
        "--project",
        project_path.to_str().expect("path should be utf8"),
        "--target",
        "client",
    ]);

    cmd.assert()
        .failure()
        .stderr(predicate::str::contains("exceeds max `10`"));
    assert!(!data_out_dir.join("items.json").exists());
}

#[test]
fn cli_diagnostic_format_json_emits_machine_readable_diagnostics() {
    let temp_dir = tempfile::tempdir().expect("temp dir should be created");
    let data_dir = temp_dir.path().join("data");
    let data_out_dir = temp_dir.path().join("out/data");
    fs::create_dir_all(&data_dir).expect("data dir should be created");
    fs::write(data_dir.join("items.csv"), "level\n等级\nabc\n")
        .expect("items data should be written");

    let project_path = temp_dir.path().join("ConfigForge.toml");
    fs::write(
        &project_path,
        format!(
            r#"
                [project]
                name = "validator_project"
                input = "{}"

                [[tables]]
                name = "items"
                source = "items.csv"

                [[tables.fields]]
                name = "level"
                type = "int"

                [[targets]]
                name = "client"
                tags = ["client"]

                [[targets.exports]]
                output = "{}"
                type = "json"
            "#,
            toml_path(&data_dir),
            toml_path(&data_out_dir)
        ),
    )
    .expect("project config should be written");

    let output = Command::cargo_bin("config-forge")
        .expect("binary should build")
        .args([
            "--project",
            project_path.to_str().expect("path should be utf8"),
            "--target",
            "client",
            "--diagnostic-format",
            "json",
        ])
        .output()
        .expect("config-forge should run");
    assert!(!output.status.success(), "command should fail");

    let stderr = String::from_utf8(output.stderr).expect("stderr should be utf8");
    let diagnostic: serde_json::Value =
        serde_json::from_str(&stderr).expect("stderr should be diagnostic JSON");
    assert_eq!(diagnostic["status"], "error");
    assert_eq!(diagnostic["diagnostics"][0]["code"], "CF_DATA_INVALID_TYPE");
    assert_eq!(diagnostic["diagnostics"][0]["severity"], "error");
    assert!(diagnostic["diagnostics"][0].get("target").is_some());
    assert_eq!(diagnostic["diagnostics"][0]["current_value"], "abc");
    assert_eq!(diagnostic["diagnostics"][0]["expected"], "int");
    assert_eq!(diagnostic["diagnostics"][0]["location"]["table"], "items");
    assert_eq!(diagnostic["diagnostics"][0]["location"]["field"], "level");
    assert_eq!(
        diagnostic["diagnostics"][0]["location"]["source_column_name"],
        "level"
    );
}

#[test]
fn duplicate_csv_header_json_diagnostic_has_stable_code_and_source_context() {
    let temp_dir = tempfile::tempdir().expect("temp dir should be created");
    let data_dir = temp_dir.path().join("data");
    let data_out_dir = temp_dir.path().join("out/data");
    fs::create_dir_all(&data_dir).expect("data dir should be created");
    fs::write(data_dir.join("items.csv"), "id,id\nID,ID\n1,2\n")
        .expect("items data should be written");

    let project_path = temp_dir.path().join("ConfigForge.toml");
    fs::write(
        &project_path,
        format!(
            r#"
                [project]
                input = "{}"

                [[tables]]
                name = "items"
                source = "items.csv"

                [[tables.fields]]
                name = "id"
                type = "int"

                [[targets]]
                name = "client"
                tags = ["client"]

                [[targets.exports]]
                output = "{}"
                type = "json"
            "#,
            toml_path(&data_dir),
            toml_path(&data_out_dir)
        ),
    )
    .expect("project config should be written");

    let output = Command::cargo_bin("config-forge")
        .expect("binary should build")
        .args([
            "--project",
            project_path.to_str().expect("path should be utf8"),
            "--target",
            "client",
            "--diagnostic-format",
            "json",
        ])
        .output()
        .expect("config-forge should run");

    let json = stderr_json(output);
    let issue = &json["diagnostics"][0];
    assert_eq!(issue["code"], "CF_DATA_DUPLICATE_HEADER");
    assert_eq!(issue["severity"], "error");
    assert_eq!(issue["source"], "data.csv");
    assert_eq!(issue["domain"], "data");
    assert_eq!(issue["current_value"], "id");
    assert_eq!(issue["expected"], "unique CSV header name");
    assert_eq!(issue["location"]["source_row_number"], 1);
    assert_eq!(issue["location"]["source_column_name"], "id");
}

#[test]
fn source_path_escape_json_diagnostic_has_stable_code_and_table_context() {
    let temp_dir = tempfile::tempdir().expect("temp dir should be created");
    let data_dir = temp_dir.path().join("data");
    let data_out_dir = temp_dir.path().join("out/data");
    fs::create_dir_all(&data_dir).expect("data dir should be created");
    fs::write(temp_dir.path().join("outside.csv"), "id\nID\n1\n")
        .expect("outside data should be written");

    let project_path = temp_dir.path().join("ConfigForge.toml");
    fs::write(
        &project_path,
        format!(
            r#"
                [project]
                input = "{}"

                [[tables]]
                name = "items"
                source = "../outside.csv"

                [[tables.fields]]
                name = "id"
                type = "int"

                [[targets]]
                name = "client"
                tags = ["client"]

                [[targets.exports]]
                output = "{}"
                type = "json"
            "#,
            toml_path(&data_dir),
            toml_path(&data_out_dir)
        ),
    )
    .expect("project config should be written");

    let output = Command::cargo_bin("config-forge")
        .expect("binary should build")
        .args([
            "--project",
            project_path.to_str().expect("path should be utf8"),
            "--target",
            "client",
            "--diagnostic-format",
            "json",
        ])
        .output()
        .expect("config-forge should run");

    let json = stderr_json(output);
    let issue = &json["diagnostics"][0];
    assert_eq!(issue["code"], "CF_DATA_SOURCE_PATH_ESCAPE");
    assert_eq!(issue["severity"], "error");
    assert_eq!(issue["source"], "data.loader");
    assert_eq!(issue["domain"], "data");
    assert_eq!(issue["current_value"], "../outside.csv");
    assert_eq!(issue["location"]["table"], "items");
}

#[test]
fn asset_missing_json_diagnostic_has_stable_code_and_value_context() {
    let temp_dir = tempfile::tempdir().expect("temp dir should be created");
    let data_dir = temp_dir.path().join("data");
    let asset_dir = temp_dir.path().join("assets");
    let data_out_dir = temp_dir.path().join("out/data");
    fs::create_dir_all(&data_dir).expect("data dir should be created");
    fs::create_dir_all(&asset_dir).expect("asset dir should be created");
    fs::write(
        data_dir.join("items.csv"),
        "id,icon\n编号,图标\n1,Missing.png\n",
    )
    .expect("items data should be written");

    let project_path = temp_dir.path().join("ConfigForge.toml");
    fs::write(
        &project_path,
        format!(
            r#"
                [project]
                name = "asset_project"
                input = "{}"

                [assets]
                require_existing = true

                [[assets.search_paths]]
                name = "game"
                root = "{}"

                [[tables]]
                name = "items"
                source = "items.csv"

                [[tables.fields]]
                name = "id"
                type = "int"
                required = true

                [[tables.fields]]
                name = "icon"
                type = "asset"
                asset_kind = "ui_icon"

                [[asset_kinds]]
                name = "ui_icon"
                search_paths = ["game"]
                extensions = [".png"]

                [[targets]]
                name = "client"
                tags = ["client"]

                [[targets.exports]]
                output = "{}"
                type = "json"
            "#,
            toml_path(&data_dir),
            toml_path(&asset_dir),
            toml_path(&data_out_dir)
        ),
    )
    .expect("project config should be written");

    let output = Command::cargo_bin("config-forge")
        .expect("binary should build")
        .args([
            "--project",
            project_path.to_str().expect("path should be utf8"),
            "--target",
            "client",
            "--diagnostic-format",
            "json",
        ])
        .output()
        .expect("config-forge should run");
    assert!(!output.status.success(), "command should fail");

    let stderr = String::from_utf8(output.stderr).expect("stderr should be utf8");
    let diagnostic: serde_json::Value =
        serde_json::from_str(&stderr).expect("stderr should be diagnostic JSON");
    let issue = &diagnostic["diagnostics"][0];
    assert_eq!(issue["code"], "CF_DATA_INVALID_ASSET_REF");
    assert_eq!(issue["severity"], "error");
    assert_eq!(issue["source"], "asset.resolver");
    assert_eq!(issue["target"], "client");
    assert_eq!(issue["current_value"], "Missing.png");
    assert_eq!(issue["expected"], "existing asset file");
    assert_eq!(issue["domain"], "data");
    assert_eq!(issue["location"]["table"], "items");
    assert_eq!(issue["location"]["field"], "icon");
}

#[test]
fn warning_validator_is_visible_but_does_not_block_export() {
    let temp_dir = tempfile::tempdir().expect("temp dir should be created");
    let data_dir = temp_dir.path().join("data");
    let data_out_dir = temp_dir.path().join("out/data");
    fs::create_dir_all(&data_dir).expect("data dir should be created");
    fs::write(data_dir.join("items.csv"), "level\n等级\n11\n")
        .expect("items data should be written");

    let project_path = temp_dir.path().join("ConfigForge.toml");
    fs::write(
        &project_path,
        format!(
            r#"
                [project]
                name = "validator_project"
                input = "{}"

                [[tables]]
                name = "items"
                source = "items.csv"

                [[tables.fields]]
                name = "level"
                type = "int"

                [[tables.fields.validators]]
                kind = "range"
                name = "recommended_level"
                severity = "warning"
                min = 1
                max = 10

                [[targets]]
                name = "client"
                tags = ["client"]

                [[targets.exports]]
                output = "{}"
                type = "json"
            "#,
            toml_path(&data_dir),
            toml_path(&data_out_dir)
        ),
    )
    .expect("project config should be written");

    let mut cmd = Command::cargo_bin("config-forge").expect("binary should build");
    cmd.args([
        "--project",
        project_path.to_str().expect("path should be utf8"),
        "--target",
        "client",
    ]);

    cmd.assert()
        .success()
        .stderr(predicate::str::contains("warning: recommended_level"))
        .stdout(predicate::str::contains("target `client` built"));
    assert!(data_out_dir.join("items.json").exists());
}

#[test]
fn cli_report_json_is_written_when_validation_fails() {
    let temp_dir = tempfile::tempdir().expect("temp dir should be created");
    let data_dir = temp_dir.path().join("data");
    let data_out_dir = temp_dir.path().join("out/data");
    let report_path = temp_dir.path().join("out/report/validation.json");
    fs::create_dir_all(&data_dir).expect("data dir should be created");
    fs::write(data_dir.join("items.csv"), "level\n等级\n11\n")
        .expect("items data should be written");

    let project_path = temp_dir.path().join("ConfigForge.toml");
    fs::write(
        &project_path,
        format!(
            r#"
                [project]
                name = "validator_project"
                input = "{}"

                [[tables]]
                name = "items"
                source = "items.csv"

                [[tables.fields]]
                name = "level"
                type = "int"

                [[tables.fields.validators]]
                kind = "range"
                min = 1
                max = 10

                [[targets]]
                name = "client"
                tags = ["client"]

                [[targets.exports]]
                output = "{}"
                type = "json"
            "#,
            toml_path(&data_dir),
            toml_path(&data_out_dir)
        ),
    )
    .expect("project config should be written");

    let mut cmd = Command::cargo_bin("config-forge").expect("binary should build");
    cmd.args([
        "--project",
        project_path.to_str().expect("path should be utf8"),
        "--target",
        "client",
        "--report",
        "json",
        "--report-output",
        report_path.to_str().expect("path should be utf8"),
    ]);

    cmd.assert()
        .failure()
        .stderr(predicate::str::contains("exceeds max `10`"));
    assert!(report_path.exists());
    assert!(!data_out_dir.join("items.json").exists());

    let report: serde_json::Value =
        serde_json::from_str(&fs::read_to_string(&report_path).expect("report should be readable"))
            .expect("report should be valid JSON");
    assert_eq!(report["summary"]["error_count"], 1);
    assert_eq!(report["issues"][0]["id"], "E0001");
    assert_eq!(report["issues"][0]["friendly_title"], "数值超出允许范围");
    assert_eq!(report["metadata"]["project_name"], "validator_project");
    assert_eq!(report["metadata"]["target"], "client");
}

#[test]
fn cli_report_json_is_written_when_validation_succeeds() {
    let temp_dir = tempfile::tempdir().expect("temp dir should be created");
    let data_dir = temp_dir.path().join("data");
    let data_out_dir = temp_dir.path().join("out/data");
    let report_path = temp_dir.path().join("out/report/validation.json");
    fs::create_dir_all(&data_dir).expect("data dir should be created");
    fs::write(data_dir.join("items.csv"), "level\n等级\n10\n")
        .expect("items data should be written");

    let project_path = temp_dir.path().join("ConfigForge.toml");
    fs::write(
        &project_path,
        format!(
            r#"
                [project]
                name = "validator_project"
                input = "{}"

                [[tables]]
                name = "items"
                source = "items.csv"

                [[tables.fields]]
                name = "level"
                type = "int"

                [[tables.fields.validators]]
                kind = "range"
                min = 1
                max = 10

                [[targets]]
                name = "client"
                tags = ["client"]

                [[targets.exports]]
                output = "{}"
                type = "json"
            "#,
            toml_path(&data_dir),
            toml_path(&data_out_dir)
        ),
    )
    .expect("project config should be written");

    let mut cmd = Command::cargo_bin("config-forge").expect("binary should build");
    cmd.args([
        "--project",
        project_path.to_str().expect("path should be utf8"),
        "--target",
        "client",
        "--report",
        "json",
        "--report-output",
        report_path.to_str().expect("path should be utf8"),
    ]);

    cmd.assert()
        .success()
        .stdout(predicate::str::contains("target `client` built"));
    assert!(data_out_dir.join("items.json").exists());
    assert!(report_path.exists());

    let report: serde_json::Value =
        serde_json::from_str(&fs::read_to_string(&report_path).expect("report should be readable"))
            .expect("report should be valid JSON");
    assert_eq!(report["summary"]["error_count"], 0);
    assert_eq!(report["metadata"]["project_name"], "validator_project");
    assert_eq!(report["metadata"]["target"], "client");
}

#[test]
fn build_validation_report_export_writes_html_artifact() {
    let temp_dir = tempfile::tempdir().expect("temp dir should be created");
    let data_dir = temp_dir.path().join("data");
    let data_out_dir = temp_dir.path().join("out/data");
    let report_dir = temp_dir.path().join("out/report");
    fs::create_dir_all(&data_dir).expect("data dir should be created");
    fs::write(data_dir.join("items.csv"), "level\n等级\n11\n")
        .expect("items data should be written");

    let project_path = temp_dir.path().join("ConfigForge.toml");
    fs::write(
        &project_path,
        format!(
            r#"
                [project]
                name = "validator_project"
                input = "{}"

                [[tables]]
                name = "items"
                source = "items.csv"

                [[tables.fields]]
                name = "level"
                type = "int"

                [[tables.fields.validators]]
                kind = "range"
                name = "recommended_level"
                severity = "warning"
                min = 1
                max = 10

                [[targets]]
                name = "client"
                tags = ["client"]

                [[targets.exports]]
                output = "{}"
                type = "json"

                [[targets.exports]]
                name = "designer-report"
                output = "{}"
                type = "validation_report"
                format = "html"
                file_name = "client-validation.html"
                title = "Client Validation"
            "#,
            toml_path(&data_dir),
            toml_path(&data_out_dir),
            toml_path(&report_dir)
        ),
    )
    .expect("project config should be written");

    let mut cmd = Command::cargo_bin("config-forge").expect("binary should build");
    cmd.args([
        "--project",
        project_path.to_str().expect("path should be utf8"),
        "--target",
        "client",
    ]);

    cmd.assert()
        .success()
        .stdout(predicate::str::contains("target `client` built"));
    assert!(data_out_dir.join("items.json").exists());
    let report_path = report_dir.join("client-validation.html");
    let html = fs::read_to_string(report_path).expect("HTML report should be readable");
    assert!(html.contains("Client Validation"));
    assert!(html.contains("PASS WITH WARNINGS"));
    assert!(html.contains("field.range_violation"));
}

#[test]
fn build_validation_report_export_writes_json_artifact_when_validation_fails() {
    let temp_dir = tempfile::tempdir().expect("temp dir should be created");
    let data_dir = temp_dir.path().join("data");
    let data_out_dir = temp_dir.path().join("out/data");
    let report_dir = temp_dir.path().join("out/report");
    fs::create_dir_all(&data_dir).expect("data dir should be created");
    fs::write(data_dir.join("items.csv"), "level\n等级\n11\n")
        .expect("items data should be written");

    let project_path = temp_dir.path().join("ConfigForge.toml");
    fs::write(
        &project_path,
        format!(
            r#"
                [project]
                name = "validator_project"
                input = "{}"

                [[tables]]
                name = "items"
                source = "items.csv"

                [[tables.fields]]
                name = "level"
                type = "int"

                [[tables.fields.validators]]
                kind = "range"
                min = 1
                max = 10

                [[targets]]
                name = "client"
                tags = ["client"]

                [[targets.exports]]
                output = "{}"
                type = "json"

                [[targets.exports]]
                name = "designer-report"
                output = "{}"
                type = "validation_report"
                format = "json"
                file_name = "client-validation.json"
            "#,
            toml_path(&data_dir),
            toml_path(&data_out_dir),
            toml_path(&report_dir)
        ),
    )
    .expect("project config should be written");

    let mut cmd = Command::cargo_bin("config-forge").expect("binary should build");
    cmd.args([
        "--project",
        project_path.to_str().expect("path should be utf8"),
        "--target",
        "client",
    ]);

    cmd.assert()
        .failure()
        .stderr(predicate::str::contains("exceeds max `10`"));
    assert!(!data_out_dir.join("items.json").exists());
    let report_path = report_dir.join("client-validation.json");
    assert!(report_path.exists());
    let report: serde_json::Value =
        serde_json::from_str(&fs::read_to_string(report_path).expect("report should be readable"))
            .expect("report should be valid JSON");
    assert_eq!(report["summary"]["error_count"], 1);
    assert_eq!(report["metadata"]["project_name"], "validator_project");
    assert_eq!(report["metadata"]["target"], "client");
}

#[test]
fn cycle_and_struct_issues_block_export_and_identify_source_fields() {
    let dir = tempfile::tempdir().unwrap();
    fs::write(
        dir.path().join("items.csv"),
        "id,parent,reward.count\n编号,前置,数量\n1,2,0\n2,1,5\n",
    )
    .unwrap();
    let project = dir.path().join("ConfigForge.toml");
    fs::write(
        &project,
        r#"
        [project]
        input="."
        [[structs]]
        name="Reward"
        [[structs.fields]]
        name="count"
        type="int"
        [[structs.fields.validators]]
        kind="range"
        min=1
        [[tables]]
        name="items"
        source="items.csv"
        primary_index="by_id"
        [[tables.fields]]
        name="id"
        type="int"
        required=true
        [[tables.fields]]
        name="parent"
        type="int"
        foreign_key={name="requires",target_table="items"}
        [[tables.fields]]
        name="reward"
        type="Reward"
        [[tables.indexes]]
        name="by_id"
        unique=true
        fields=["id"]
        [[tables.validators]]
        kind="no_cycle"
        relations=["requires"]
        [[targets]]
        name="client"
        [[targets.exports]]
        type="json"
        output="artifacts"
    "#,
    )
    .unwrap();
    let json = stderr_json(
        Command::cargo_bin("config-forge")
            .unwrap()
            .arg("--project")
            .arg(project)
            .args(["--target", "client", "--diagnostic-format", "json"])
            .output()
            .unwrap(),
    );
    let issues = json["diagnostics"].as_array().unwrap();
    assert!(
        issues.iter().any(|i| i["code"] == "validator.no_cycle"
            && i["message"].as_str().unwrap().contains("1 → 2 → 1")),
        "{json}"
    );
    assert!(
        issues
            .iter()
            .any(|i| i["location"]["field"] == "reward.count"),
        "{json}"
    );
    assert!(!dir.path().join("artifacts/items.json").exists());
}

#[test]
fn designer_constraints_keep_list_sources_and_group_context_in_reports() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let project = root.join("ConfigForge.toml");
    fs::write(
        &project,
        r#"
        [project]
        input="."
        [[tables]]
        name="items"
        source="items.csv"
        [[tables.fields]]
        name="level"
        type="int"
        [[tables.fields]]
        name="coins"
        type="int"
        [[tables.fields]]
        name="ids"
        type="int[]"
        [[tables.fields.validators]]
        kind="unique_within_list"
        [[tables.fields.validators]]
        kind="list_length"
        max=1
        severity="warning"
        message="too many rewards"
        [[tables.validators]]
        kind="exactly_one"
        fields=["coins","ids"]
        [[tables.validators]]
        kind="continuous"
        field="level"
        [[targets]]
        name="client"
        tags=["client"]
        [[targets.exports]]
        type="json"
        output="out"
    "#,
    )
    .unwrap();
    let csv = root.join("items.csv");
    fs::write(
        &csv,
        "level,coins,ids[0],ids[1]\nLevel,Coins,First,Second\n1,0,7,7\n3,,8,9\n",
    )
    .unwrap();
    let report = root.join("issues.json");
    let mut previous = None;
    for args in [&["--serial"][..], &["--jobs", "2"][..]] {
        let mut cmd = Command::cargo_bin("config-forge").unwrap();
        cmd.arg("--project")
            .arg(&project)
            .args(["--target", "client", "--report", "json", "--report-output"])
            .arg(&report)
            .args(args);
        cmd.assert().failure();
        assert!(!root.join("out/items.json").exists());
        let json: serde_json::Value = serde_json::from_slice(&fs::read(&report).unwrap()).unwrap();
        let issues = json["issues"].as_array().unwrap();
        assert_eq!(issues.len(), 5, "{issues:?}");
        let find = |code: &str| issues.iter().find(|i| i["code"] == code).unwrap();
        let duplicate = find("CF_VALIDATION_DUPLICATE_LIST_ELEMENT");
        assert_eq!(duplicate["field"], "ids[1]");
        assert_eq!(duplicate["source_row_number"], 3);
        assert_eq!(duplicate["source_column"], "ids[1]");
        assert_eq!(duplicate["export_visibility"], "visible");
        assert_eq!(
            duplicate["related_locations"][0]["source_column_name"],
            "ids[0]"
        );
        assert_eq!(
            find("CF_VALIDATION_LIST_LENGTH")["message"],
            "too many rewards"
        );
        assert_eq!(find("CF_VALIDATION_LIST_LENGTH")["severity"], "warning");
        assert_eq!(find("CF_VALIDATION_EXACTLY_ONE")["blocking"], true);
        assert_eq!(
            find("CF_VALIDATION_CONTINUOUS")["related_locations"][0]["source_row_number"],
            3
        );
        if let Some(first) = previous {
            assert_eq!(first, *issues);
        }
        previous = Some(issues.clone());
    }
    fs::write(
        &csv,
        "level,coins,ids[0],ids[1]\nLevel,Coins,First,Second\n1,,7,8\n2,,8,9\n",
    )
    .unwrap();
    Command::cargo_bin("config-forge")
        .unwrap()
        .arg("--project")
        .arg(project)
        .args(["--target", "client"])
        .assert()
        .success();
    assert!(root.join("out/items.json").exists());
}

#[test]
fn interval_report_preserves_conflicts_and_blocks_invalid_export() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let project = root.join("ConfigForge.toml");
    fs::write(
        &project,
        r#"
[project]
input="."
[[tables]]
name="events"
source="events.csv"
[[tables.fields]]
name="lo"
type="int"
[[tables.fields]]
name="hi"
type="int"
[[tables.fields]]
name="begin"
type="string"
[[tables.fields]]
name="finish"
type="string"
[[tables.validators]]
kind="date_range"
start="begin"
end="finish"
[[tables.validators]]
kind="no_overlap"
start="lo"
end="hi"
bounds="closed"
[[tables.validators]]
kind="no_gap"
start="lo"
end="hi"
bounds="closed"
severity="warning"
message="missing ranks"
[[tables.validators]]
kind="interval_coverage"
start="lo"
end="hi"
bounds="closed"
min=1
max=200
[[targets]]
name="client"
tags=["client"]
[[targets.exports]]
type="json"
output="out"
"#,
    )
    .unwrap();
    let csv = root.join("events.csv");
    let header = "lo,hi,begin,finish\nLow,High,Begin,Finish\n";
    fs::write(
        &csv,
        format!("{header}1,10,bad,2026-01-01T00:00:00Z\n10,20,,\n25,100,,\n"),
    )
    .unwrap();
    let report = root.join("report.json");
    let mut previous = None;
    for args in [&["--serial"][..], &["--jobs", "2"][..]] {
        let mut cmd = Command::cargo_bin("config-forge").unwrap();
        cmd.arg("--project")
            .arg(&project)
            .args(["--target", "client", "--report", "json", "--report-output"])
            .arg(&report)
            .args(args);
        cmd.assert().failure();
        assert!(!root.join("out/events.json").exists());
        let json: serde_json::Value = serde_json::from_slice(&fs::read(&report).unwrap()).unwrap();
        let issues = json["issues"].as_array().unwrap();
        assert_eq!(issues.len(), 5, "{issues:?}");
        let find = |code: &str| issues.iter().find(|i| i["code"] == code).unwrap();
        let conflict = find("CF_VALIDATION_INTERVAL_OVERLAP");
        assert_eq!(conflict["source_row_number"], 4);
        assert_eq!(conflict["related_locations"][0]["source_row_number"], 3);
        assert_eq!(find("CF_VALIDATION_DATE_RANGE")["field"], "begin");
        let gap = find("CF_VALIDATION_INTERVAL_GAP");
        assert_eq!(gap["severity"], "warning");
        assert_eq!(gap["message"], "missing ranks");
        assert_eq!(
            issues
                .iter()
                .filter(|i| i["code"] == "CF_VALIDATION_INTERVAL_COVERAGE")
                .count(),
            2
        );
        if let Some(first) = previous {
            assert_eq!(first, *issues);
        }
        previous = Some(issues.clone());
    }
    fs::write(
        csv,
        format!("{header}1,10,2025-12-31T23:00:00Z,2026-01-01T00:00:00Z\n11,200,,\n"),
    )
    .unwrap();
    Command::cargo_bin("config-forge")
        .unwrap()
        .arg("--project")
        .arg(project)
        .args(["--target", "client"])
        .assert()
        .success();
    assert!(root.join("out/events.json").exists());
}

#[test]
fn business_validators_report_both_tables_and_recover_after_csv_fix() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let project = root.join("ConfigForge.toml");
    fs::write(
        &project,
        r#"
[project]
input="."
[[tables]]
name="items"
source="items.csv"
primary_index="by_id"
[[tables.fields]]
name="id"
type="int"
required=true
[[tables.fields]]
name="max_stack"
type="int"
[[tables.indexes]]
name="by_id"
fields=["id"]
unique=true
[[tables]]
name="shop"
source="shop.csv"
[[tables.fields]]
name="item_id"
type="int"
foreign_key={name="item",target_table="items",allow_empty=true}
[[tables.fields]]
name="amount"
type="int"
[[tables.fields]]
name="weight"
type="int"
[[tables.fields]]
name="zh"
type="text"
[[tables.fields]]
name="en"
type="string"
[[tables.validators]]
kind="placeholder"
source="zh"
translations=["en"]
[[tables.validators]]
kind="cross_table_compare"
relation="item"
left="amount"
op="<="
right="max_stack"
[[tables.validators]]
kind="weighted_sum"
value="amount"
weight="weight"
equals=340
severity="warning"
message="review pool"
[[targets]]
name="client"
tags=["client"]
[[targets.exports]]
type="json"
output="out"
"#,
    )
    .unwrap();
    fs::write(root.join("items.csv"), "id,max_stack\nId,Max\n1,100\n2,4\n").unwrap();
    let csv = root.join("shop.csv");
    let header = "item_id,amount,weight,zh,en\nItem,Amount,Weight,Chinese,English\n";
    fs::write(
        &csv,
        format!("{header}2,5,70,获得 {{n}},Get {{N}}\n1,2,30,道具,Item\n"),
    )
    .unwrap();
    let report = root.join("report.json");
    let mut previous = None;
    for args in [&["--serial"][..], &["--jobs", "2"][..]] {
        Command::cargo_bin("config-forge")
            .unwrap()
            .arg("--project")
            .arg(&project)
            .args(["--target", "client", "--report", "json", "--report-output"])
            .arg(&report)
            .args(args)
            .assert()
            .failure();
        assert!(!root.join("out/shop.json").exists());
        let json: serde_json::Value = serde_json::from_slice(&fs::read(&report).unwrap()).unwrap();
        let issues = json["issues"].as_array().unwrap();
        assert_eq!(issues.len(), 3, "{issues:?}");
        let find = |code: &str| issues.iter().find(|i| i["code"] == code).unwrap();
        let cross = find("CF_VALIDATION_CROSS_TABLE_COMPARE");
        assert_eq!(cross["source_row_number"], 3);
        let related = &cross["related_locations"][0];
        assert_eq!(related["table"], "items", "{related}");
        assert_eq!(related["source_row_number"], 4);
        assert_eq!(related["source_column_name"], "max_stack");
        assert!(
            related["source_path"]
                .as_str()
                .is_some_and(|path| path.ends_with("items.csv")),
            "{related}"
        );
        let text = find("CF_VALIDATION_PLACEHOLDER");
        assert_eq!(text["field"], "en");
        assert_eq!(text["related_locations"][0]["source_column_name"], "zh");
        let sum = find("CF_VALIDATION_WEIGHTED_SUM");
        assert_eq!(sum["severity"], "warning");
        assert_eq!(sum["message"], "review pool");
        assert_eq!(sum["current_value"], "410");
        if let Some(first) = previous {
            assert_eq!(first, *issues);
        }
        previous = Some(issues.clone());
    }
    fs::write(
        csv,
        format!("{header}2,4,70,获得 {{n}},Get {{n}}\n1,2,30,道具,Item\n"),
    )
    .unwrap();
    Command::cargo_bin("config-forge")
        .unwrap()
        .arg("--project")
        .arg(project)
        .args(["--target", "client"])
        .assert()
        .success();
    assert!(root.join("out/shop.json").exists());
}
