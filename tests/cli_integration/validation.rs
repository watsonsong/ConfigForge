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
                    sources = [{ path = "items.csv" }]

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
                sources = [{{ path = "items.csv" }}]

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
                sources = [{{ path = "items.csv" }}]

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
                sources = [{{ path = "items.csv" }}]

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
                sources = [{{ path = "../outside.csv" }}]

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
                sources = [{{ path = "items.csv" }}]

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
                sources = [{{ path = "items.csv" }}]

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
                sources = [{{ path = "items.csv" }}]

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
                sources = [{{ path = "items.csv" }}]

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
                sources = [{{ path = "items.csv" }}]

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
    assert!(html.contains("CF_VALIDATION_RANGE_VIOLATION"));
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
                sources = [{{ path = "items.csv" }}]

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
        sources = [{ path = "items.csv" }]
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
        issues.iter().any(|i| i["code"] == "CF_VALIDATION_NO_CYCLE"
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
        sources = [{ path = "items.csv" }]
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
sources = [{ path = "events.csv" }]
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
sources = [{ path = "items.csv" }]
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
sources = [{ path = "shop.csv" }]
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

#[test]
fn p0_reports_use_templates_and_recover_after_fix() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let project = root.join("ConfigForge.toml");
    fs::write(&project,r#"
[project]
input="."
[[tables]]
name="goods"
sources = [{ path = "goods.csv" }]
primary_index="by_id"
[[tables.indexes]]
name="by_id"
fields=["id"]
unique=true
[[tables.fields]]
name="id"
type="int"
required=true
[[tables.fields.validators]]
kind="range"
min=2
severity="warning"
message="literal {actual}"
report={title="编号检查",hint="调整 {actual}，保留 {{id}}"}
[[tables.fields]]
name="items"
type="int[]"
[[tables.fields]]
name="prices"
type="int[]"
[[tables.validators]]
kind="list_contains"
field="items"
value_field="id"
expected=false
[[tables.validators]]
kind="same_length"
fields=["items","prices"]
[[tables.validators]]
kind="compare"
mode="pairwise"
left="prices"
op="<="
right="items"
report={title="价格 <异常>",explanation="第 {row} 行第 {index} 件 {left_value} > {right_value}",hint="核对商品 {record_key}"}
[[tables.validators]]
kind="unique_across_lists"
field="items"
report={hint="对照第 {related_row} 行的 {element}"}
[[targets]]
name="client"
tags=["client"]
[[targets.exports]]
type="json"
output="out"
"#).unwrap();
    let csv = root.join("goods.csv");
    let header = "id,items[0],items[1],prices[0],prices[1]\nID,A,B,C,D\n";
    fs::write(&csv, format!("{header}1,1,5,1,6\n2,5,7,1,\n")).unwrap();
    let run = |format: &str| {
        let mut cmd = Command::cargo_bin("config-forge").unwrap();
        cmd.arg("--project")
            .arg(&project)
            .args(["--target", "client", "--report", format, "--report-output"])
            .arg(root.join(format!("issues.{format}")));
        cmd
    };
    run("json")
        .assert()
        .failure()
        .stderr(predicate::str::contains("价格 <异常>"));
    let report: serde_json::Value =
        serde_json::from_slice(&fs::read(root.join("issues.json")).unwrap()).unwrap();
    let issues = report["issues"].as_array().unwrap();
    assert_eq!(issues.len(), 5, "{issues:?}");
    let get = |kind: &str| issues.iter().find(|i| i["validator"] == kind).unwrap();
    assert_eq!(get("compare")["friendly_title"], "价格 <异常>");
    assert_eq!(get("compare")["explanation"], "第 3 行第 2 件 6 > 5");
    assert!(
        get("compare")["hint"]
            .as_str()
            .unwrap()
            .starts_with("核对商品 ")
    );
    assert_eq!(get("unique_across_lists")["hint"], "对照第 3 行的 5");
    assert_eq!(get("range")["message"], "literal {actual}");
    assert_eq!(get("range")["hint"], "调整 1，保留 {id}");
    assert!(!root.join("out/goods.json").exists());
    for format in ["html", "markdown"] {
        run(format).assert().failure();
        let report = fs::read_to_string(root.join(format!("issues.{format}"))).unwrap();
        assert!(report.contains("价格 &lt;异常&gt;"));
        assert!(report.contains("核对商品"));
    }
    fs::write(&csv, format!("{header}2,4,5,1,5\n3,6,7,1,2\n")).unwrap();
    run("json").assert().success();
    assert!(root.join("out/goods.json").exists());
}

#[test]
fn p1_group_graph_and_reward_reports_block_then_recover() {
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
sources = [{ path = "events.csv" }]
[[tables.fields]]
name="tag"
type="int"
[[tables.fields]]
name="priority"
type="int"
[[tables.fields]]
name="level"
type="int"
[[tables.fields]]
name="cost"
type="int"
[[tables.fields.validators]]
kind="range"
min=1
position={order_by="level",select="not_last"}
report={hint="修正等级 {order_value}"}
[[tables.fields]]
name="disabled"
type="int[]"
[[tables.fields]]
name="allowed"
type="int[]"
[[tables.fields]]
name="rewardType"
type="string"
required=true
[[tables.fields]]
name="rewardId"
type="int"
[[tables.fields.validators]]
kind="foreign_key"
discriminator="rewardType"
cases=[{value="Item",target_table="items"},{value="Currency",target_table="currencies"}]
report={title="在 {target_table} 核对 {discriminator} 编号 {actual}"}
[[tables.validators]]
kind="compare"
mode="set"
op="disjoint"
left="disabled"
right="allowed"
report={hint="移除 {conflicts}"}
[[tables.validators]]
kind="group_count"
when={field="priority",equals=1}
min=1
max=1
[[tables.validators]]
kind="symmetric_relation"
key="tag"
field="disabled"
report={hint="补齐 {target_key} → {source_key}"}
[[tables.validators]]
kind="cross_table_compare"
edges={key="tag",field="disabled"}
left="priority"
right="priority"
op="!="
[[tables]]
name="items"
sources = [{ path = "items.csv" }]
primary_index="pk"
[[tables.indexes]]
name="pk"
fields=["id"]
unique=true
[[tables.fields]]
name="id"
type="int"
required=true
[[tables]]
name="currencies"
sources = [{ path = "currencies.csv" }]
primary_index="pk"
[[tables.indexes]]
name="pk"
fields=["id"]
unique=true
[[tables.fields]]
name="id"
type="int"
required=true
[[targets]]
name="client"
tags=["client"]
[[targets.exports]]
type="json"
output="out"
"#,
    )
    .unwrap();
    fs::write(root.join("items.csv"), "id\nID\n8\n").unwrap();
    fs::write(root.join("currencies.csv"), "id\nID\n7\n").unwrap();
    let header = "tag,priority,level,cost,disabled[0],allowed[0],rewardType,rewardId\nTag,Priority,Level,Cost,Disabled,Allowed,Type,Reward\n";
    let csv = root.join("events.csv");
    fs::write(
        &csv,
        format!("{header}1,2,1,0,2,2,Item,7\n2,2,2,0,2,1,Currency,7\n"),
    )
    .unwrap();
    let report = root.join("issues.json");
    let run = || {
        let mut cmd = Command::cargo_bin("config-forge").unwrap();
        cmd.arg("--project")
            .arg(&project)
            .args(["--target", "client", "--report", "json", "--report-output"])
            .arg(&report);
        cmd
    };
    let mut prior = None;
    for args in [&["--serial"][..], &["--jobs", "2"][..]] {
        run().args(args).assert().failure();
        let json: serde_json::Value = serde_json::from_slice(&fs::read(&report).unwrap()).unwrap();
        let issues = json["issues"].as_array().unwrap();
        assert_eq!(issues.len(), 7, "{issues:#?}");
        let get = |k: &str| issues.iter().find(|i| i["validator"] == k).unwrap();
        assert_eq!(
            get("foreign_key")["friendly_title"],
            "在 items 核对 Item 编号 7"
        );
        assert_eq!(get("compare")["hint"], "移除 2");
        assert_eq!(get("group_count")["current_value"], "0");
        assert_eq!(get("range")["hint"], "修正等级 1");
        assert_eq!(get("symmetric_relation")["hint"], "补齐 2 → 1");
        assert_eq!(
            get("cross_table_compare")["related_locations"][0]["source_row_number"],
            4
        );
        assert!(!root.join("out/events.json").exists());
        if let Some(previous) = prior {
            assert_eq!(*issues, previous);
        }
        prior = Some(issues.clone());
    }
    fs::write(
        csv,
        format!("{header}1,1,1,10,2,1,Item,8\n2,2,2,0,1,2,Currency,7\n"),
    )
    .unwrap();
    run().assert().success();
    assert!(root.join("out/events.json").exists());
}

#[test]
fn struct_lists_report_source_cells_and_export_matching_layouts() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let project = root.join("ConfigForge.toml");
    fs::write(
        &project,
        r#"[project]
input="."
[[structs]]
name="Cost"
[[structs.fields]]
name="kind"
type="string"
required=true
[[structs.fields]]
name="item"
type="int"
required=true
[[structs.fields.validators]]
kind="foreign_key"
discriminator="kind"
cases=[{value="Item",target_table="items"}]
[[structs.fields]]
name="amount"
type="int"
default=1
[[structs.fields.validators]]
kind="range"
min=1
report={hint="修正 {field} 的数量 {actual}"}
[[structs.fields]]
name="server"
type="string"
export=false
[[tables]]
name="items"
sources = [{ path = "items.csv" }]
primary_index="pk"
[[tables.indexes]]
name="pk"
fields=["id"]
unique=true
[[tables.fields]]
name="id"
type="int"
required=true
[[tables.fields]]
name="costs"
type="Cost[]"
[[tables.fields.validators]]
kind="list_length"
max=2
[[targets]]
name="client"
tags=["client"]
[[targets.exports]]
type="json"
output="out/json"
[[targets.exports]]
type="messagepack"
output="out/messagepack"
[[targets.exports]]
type="bin"
output="out/bin"
[[targets.exports]]
type="rust"
output="out/rust"
file_name="game"
module_name="game"
[[targets.exports]]
type="lua_table"
output="out/lua_table"
module_name="game"
root_file="init.lua"
[[targets.exports]]
type="schema_doc"
output="out/schema_doc"
format="markdown""#,
    )
    .unwrap();
    let csv = root.join("items.csv");
    let source = r#"id,costs,costs[0].kind,costs[0].item,costs[0].amount,costs[1].kind,costs[1].item,costs[1].amount
ID,Costs,kind,item,amount,kind,item,amount
1,"[{""kind"":""Item"",""item"":1,""server"":""hidden""},{""kind"":""Item"",""item"":2,""amount"":0}]",,,,,,
2,,Item,1,,Item,2,0
"#;
    fs::write(&csv, source).unwrap();
    let report = root.join("issues.json");
    let run = || {
        let mut cmd = Command::cargo_bin("config-forge").unwrap();
        cmd.arg("--project")
            .arg(&project)
            .args(["--target", "client", "--report", "json", "--report-output"])
            .arg(&report);
        cmd
    };
    run().assert().failure();
    let json: serde_json::Value = serde_json::from_slice(&fs::read(&report).unwrap()).unwrap();
    let issues = json["issues"].as_array().unwrap();
    assert_eq!(issues.len(), 2, "{issues:?}");
    for (row, column) in [(3, "costs"), (4, "costs[1].amount")] {
        let entry = issues
            .iter()
            .find(|i| i["source_row_number"] == row)
            .unwrap();
        assert_eq!(entry["field"], "costs[1].amount");
        assert_eq!(entry["source_column"], column, "{entry:?}");
        assert_eq!(entry["hint"], "修正 costs[1].amount 的数量 0");
    }
    assert!(!root.join("out/json/items.json").exists());
    fs::write(
        &csv,
        source.replace(":0}", ":3}").replace(",2,0\n", ",2,3\n"),
    )
    .unwrap();
    run().assert().success();
    let json: serde_json::Value =
        serde_json::from_slice(&fs::read(root.join("out/json/items.json")).unwrap()).unwrap();
    let rows = &json["rows"];
    assert_eq!(rows[0]["costs"], rows[1]["costs"]);
    assert_eq!(rows[0]["costs"][0]["amount"], "1");
    assert_eq!(rows[0]["costs"][1]["amount"], "3");
    assert!(rows[0]["costs"][0].get("server").is_none());
    assert!(
        fs::read_to_string(root.join("out/rust/game.rs"))
            .unwrap()
            .contains("Option<Vec<Cost>>")
    );
    assert!(
        fs::read_to_string(root.join("out/lua_table/game/items.lua"))
            .unwrap()
            .contains("amount = 3")
    );
    for file in [
        "messagepack/items.msgpack",
        "bin/items.bin",
        "schema_doc/items.md",
    ] {
        assert!(root.join("out").join(file).is_file());
    }
}

#[test]
fn struct_list_rules_report_each_layout_and_accept_repairs() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let project = root.join("ConfigForge.toml");
    let rules = include_str!("../fixtures/reward_rules.toml");
    fs::write(
        &project,
        format!(
            r#"[project]
input="."
{rules}
[[targets]]
name="client"
tags=["client"]
[[targets.exports]]
type="json"
output="out"
"#
        ),
    )
    .unwrap();
    let csv = root.join("items.csv");
    let source = r#"id,rewards,rewards[0].item,rewards[1].item,rewards[1].low,rewards[1].high,rewards[2].kind,rewards[2].item,rewards[2].high
ID,Rewards,item,item,low,high,kind,item,high
1,"[{""item"":7},{""item"":7,""low"":9,""high"":3},{""kind"":""Item"",""high"":4}]",,,,,,,
2,,7,007,9,3,Item,,4
"#;
    fs::write(&csv, source).unwrap();
    let report = root.join("issues.json");
    let run = || {
        let mut cmd = Command::cargo_bin("config-forge").unwrap();
        cmd.arg("--project")
            .arg(&project)
            .args(["--target", "client", "--report", "json", "--report-output"])
            .arg(&report);
        cmd
    };
    run().assert().failure();
    let json: serde_json::Value = serde_json::from_slice(&fs::read(&report).unwrap()).unwrap();
    let issues = json["issues"].as_array().unwrap();
    assert_eq!(issues.len(), 6, "{issues:#?}");
    for row in [3, 4] {
        for field in ["rewards[1].item", "rewards[1].low", "rewards[2].item"] {
            let i = issues
                .iter()
                .find(|i| i["source_row_number"] == row && i["field"] == field)
                .unwrap_or_else(|| panic!("{issues:#?}"));
            assert_eq!(
                i["source_column"],
                if row == 3 { "rewards" } else { field },
                "{i}"
            );
            assert!(i["hint"].as_str().unwrap().contains(field));
        }
    }
    fs::write(
        csv,
        source
            .replace("7,007,9,3,Item,,4", "7,8,2,3,Item,9,4")
            .replace("7,\"\"low\"\":9", "8,\"\"low\"\":2")
            .replace("\"\"high\"\":4", "\"\"item\"\":9,\"\"high\"\":4"),
    )
    .unwrap();
    run().assert().success();
}

#[test]
fn struct_list_aggregate_and_composite_reports_match_both_layouts() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let rules = include_str!("../fixtures/drop_rules.toml");
    fs::write(root.join("ConfigForge.toml"),format!("[project]\ninput='.'\n{rules}\n[[targets]]\nname='client'\ntags=['client']\n[[targets.exports]]\ntype='json'\noutput='out'\n")).unwrap();
    let source = r#"id,drops,drops[0].item,drops[0].quality,drops[0].weight,drops[1].item,drops[1].quality,drops[1].weight
ID,Drops,item,quality,weight,item,quality,weight
1,"[{""item"":7,""quality"":""A"",""weight"":40},{""item"":7,""quality"":""A"",""weight"":50}]",,,,,,
2,,7,A,40,007,A,50
"#;
    let csv = root.join("items.csv");
    fs::write(&csv, source).unwrap();
    let run = || {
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
    run().assert().failure();
    let json: serde_json::Value =
        serde_json::from_slice(&fs::read(root.join("issues.json")).unwrap()).unwrap();
    let issues = json["issues"].as_array().unwrap();
    assert_eq!(issues.len(), 4, "{issues:#?}");
    for row in [3, 4] {
        for (field, hint) in [
            ("drops[1].item", "第 2 项重复，请检查 item=7, quality=A"),
            ("drops", "drops 权重合计为 90，请调整至 100"),
        ] {
            assert!(
                issues.iter().any(|i| i["source_row_number"] == row
                    && i["field"] == field
                    && i["hint"] == hint),
                "{issues:#?}"
            );
        }
    }
    fs::write(
        csv,
        source
            .replace("007,A,50", "007,B,60")
            .replace("\"\"A\"\",\"\"weight\"\":50", "\"\"B\"\",\"\"weight\"\":60"),
    )
    .unwrap();
    run().assert().success();
}
