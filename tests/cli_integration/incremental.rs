// Copyright (c) 2026 ConfigForge contributors
// SPDX-License-Identifier: Apache-2.0

use assert_cmd::Command;
use serde_json::Value;
use std::{fs, path::Path};

fn project(root: &Path) {
    let mut cfg = "[project]\ninput = \".\"\n[[targets]]\nname = \"client\"\n".to_owned();
    for format in ["json", "messagepack", "bin"] {
        cfg.push_str(&format!(
            "[[targets.exports]]\ntype = \"{format}\"\noutput = \"out/{format}\"\n"
        ));
    }
    for name in ["first", "second"] {
        cfg.push_str(&format!(
            r#"
[[tables]]
name = "{name}"
sources = [{{path = "{name}.csv"}}]
fields = [{{name = "id", type = "int", required = true}}]
"#
        ));
        fs::write(root.join(format!("{name}.csv")), "id\nID\n1\n").unwrap();
    }
    fs::write(root.join("project.toml"), cfg).unwrap();
}

fn command(root: &Path) -> Command {
    let mut cmd = Command::cargo_bin("config-forge").unwrap();
    cmd.current_dir(root).args([
        "--project",
        "project.toml",
        "--target",
        "client",
        "--trace-tasks",
        "trace.json",
        "--jobs",
        "4",
    ]);
    cmd
}

fn build(root: &Path, args: &[&str]) -> usize {
    command(root).args(args).assert().success();
    let trace: Value = serde_json::from_slice(&fs::read(root.join("trace.json")).unwrap()).unwrap();
    let finish = trace["stages"]
        .as_array()
        .unwrap()
        .iter()
        .find(|stage| stage["name"] == "finish_artifacts")
        .unwrap();
    finish["detail"].as_str().map_or(0, |detail| {
        detail
            .strip_prefix("reused_runtime_files=")
            .unwrap()
            .parse()
            .unwrap()
    })
}

#[test]
fn reuse_depends_on_bytes_schema_tags_and_all_formats() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path();
    project(root);
    assert_eq!(build(root, &[]), 0);
    assert_eq!(build(root, &[]), 6);
    let source = root.join("first.csv");
    let time = fs::metadata(&source).unwrap().modified().unwrap();
    fs::write(&source, "id\nID\n2\n").unwrap();
    fs::File::options()
        .write(true)
        .open(&source)
        .unwrap()
        .set_modified(time)
        .unwrap();
    assert_eq!(build(root, &[]), 3);
    let json = root.join("out/json/first.json");
    let before = fs::read(&json).unwrap();
    assert_eq!(
        serde_json::from_slice::<Value>(&before).unwrap()["rows"][0]["id"],
        "2"
    );
    fs::write(&source, "id\nID\nx\n").unwrap();
    command(root).assert().failure();
    assert_eq!(fs::read(&json).unwrap(), before);
    fs::write(&source, "id\nID\n2\n").unwrap();
    assert_eq!(build(root, &[]), 6);
    fs::remove_file(root.join("out/bin/first.bin")).unwrap();
    assert_eq!(build(root, &[]), 3);
    assert!(root.join("out/bin/first.bin").is_file());
    assert_eq!(build(root, &["--tag", "test"]), 0);
    assert_eq!(build(root, &["--tag", "test"]), 6);
    let path = root.join("project.toml");
    let config = fs::read_to_string(&path)
        .unwrap()
        .replace("type = \"int\"", "type = \"bool\"");
    fs::write(path, config).unwrap();
    command(root).args(["--tag", "test"]).assert().failure();
    assert_eq!(fs::read(&json).unwrap(), before);
}

#[test]
fn hints_are_optional_and_cannot_hide_a_modified_output() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path();
    project(root);
    assert_eq!(build(root, &["--dry-run"]), 0);
    assert!(!root.join(".configforge").exists());
    assert_eq!(build(root, &[]), 0);
    let hint = fs::read_dir(root.join(".configforge"))
        .unwrap()
        .map(|e| e.unwrap().path())
        .find(|p| {
            p.file_name()
                .unwrap()
                .to_string_lossy()
                .starts_with("reuse-")
        })
        .unwrap();
    let hints = fs::read(&hint).unwrap();
    fs::write(&hint, b"ConfigForge reuse v1\ncorrupt").unwrap();
    assert_eq!(build(root, &[]), 0);
    assert_eq!(fs::read(&hint).unwrap(), hints);
    assert_eq!(build(root, &["--dry-run"]), 0);
    assert_eq!(build(root, &["--write-mode", "direct"]), 0);
    let output = root.join("out/json/first.json");
    fs::write(&output, "manual").unwrap();
    command(root).assert().failure();
    assert_eq!(fs::read(&output).unwrap(), b"manual");
    fs::remove_file(&output).unwrap();
    assert_eq!(build(root, &[]), 3);
    fs::write(&hint, b"unrelated file").unwrap();
    assert_eq!(build(root, &[]), 0);
    assert_eq!(fs::read(hint).unwrap(), b"unrelated file");
}

#[test]
fn range_reuse_revalidates_changes_and_preserves_reports() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path();
    project(root);
    let path = root.join("project.toml");
    let cfg = fs::read_to_string(&path).unwrap().replace(
        "required = true",
        "required = true, validators = [{kind = \"range\", min = 1}]",
    );
    fs::write(&path, cfg).unwrap();
    assert_eq!(build(root, &[]), 0);
    assert_eq!(build(root, &[]), 6);
    fs::write(root.join("first.csv"), "id\nID\n0\n").unwrap();
    command(root).assert().failure();
    command(root)
        .args(["--report", "json", "--report-output", "report.json"])
        .assert()
        .failure();
    let report: Value =
        serde_json::from_slice(&fs::read(root.join("report.json")).unwrap()).unwrap();
    assert_eq!(report["summary"]["error_count"], 1);
}

#[test]
fn damaged_workbook_does_not_reuse_or_replace_the_last_good_export() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path();
    project(root);
    let path = root.join("project.toml");
    let source = r#"{provider = "xlsx", path = "input.xlsx", sheet = "only"}"#;
    let cfg = fs::read_to_string(&path)
        .unwrap()
        .replace(r#"{path = "first.csv"}"#, source);
    fs::write(&path, &cfg).unwrap();
    let workbook = root.join("input.xlsx");
    let bytes = include_bytes!("../fixtures/xlsx/single.xlsx");
    fs::write(&workbook, bytes).unwrap();
    assert_eq!(build(root, &[]), 0);
    assert_eq!(build(root, &[]), 6);
    let output = root.join("out/json/first.json");
    let before = fs::read(&output).unwrap();
    fs::write(&workbook, vec![0; bytes.len()]).unwrap();
    command(root).assert().failure();
    assert_eq!(fs::read(output).unwrap(), before);
    fs::write(&workbook, bytes).unwrap();
    assert_eq!(build(root, &[]), 6);

    // A shared path must keep the normal workbook cache and full row loading.
    fs::write(path, cfg.replace(r#"{path = "second.csv"}"#, source)).unwrap();
    assert_eq!(build(root, &[]), 0);
    assert_eq!(build(root, &[]), 0);
}

fn relations(root: &Path, cycle: bool) {
    let mut config = String::from(
        r#"
[project]
input = "."
[[targets]]
name = "client"
[[targets.exports]]
type = "json"
output = "out"
"#,
    );
    for (name, parent) in [
        ("root", cycle.then_some("child")),
        ("child", Some("root")),
        ("leaf", Some("child")),
        ("other", None),
    ] {
        config.push_str(&format!(
            r#"
[[tables]]
name="{name}"
sources=[{{path="{name}.csv"}}]
primary_index="pk"
indexes=[{{name="pk",fields=["id"],unique=true,primary=true}}]
validators=[{{kind="sum",field="amount",min=1}}]
[[tables.fields]]
name="id"
type="int"
required=true
[[tables.fields]]
name="amount"
type="int"
[[tables.fields]]
name="parent"
type="int"
"#
        ));
        if let Some(parent) = parent {
            config.push_str(&format!(
                "foreign_key={{target_table=\"{parent}\",target_index=\"pk\"}}\n"
            ));
        }
        fs::write(
            root.join(format!("{name}.csv")),
            "id,amount,parent\nID,A,P\n1,2,1\n",
        )
        .unwrap();
    }
    fs::write(root.join("project.toml"), config).unwrap();
}

#[test]
fn relational_misses_validate_against_real_rows_and_preserve_last_success() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    relations(root, false);
    assert_eq!(build(root, &[]), 0);
    assert_eq!(build(root, &[]), 4);
    let write = |name: &str, rows: &str| {
        fs::write(
            root.join(format!("{name}.csv")),
            format!("id,amount,parent\nID,A,P\n{rows}\n"),
        )
        .unwrap()
    };
    write("leaf", "1,3,1");
    assert_eq!(build(root, &[]), 3);
    write("child", "1,4,1");
    assert_eq!(build(root, &[]), 2);
    let snapshot = || {
        ["root", "child", "leaf", "other"]
            .map(|name| fs::read(root.join(format!("out/{name}.json"))).unwrap())
    };
    let good = snapshot();
    for (name, bad, valid) in [
        ("root", "2,2,1", "1,2,1"),
        ("child", "1,4,8", "1,4,1"),
        ("leaf", "1,3,9", "1,3,1"),
        ("other", "1,0,1", "1,2,1"),
        ("other", "1,2,1\n1,3,1", "1,2,1"),
    ] {
        write(name, bad);
        command(root).assert().failure();
        assert_eq!(snapshot(), good);
        write(name, valid);
        assert_eq!(build(root, &[]), 4);
    }
    fs::remove_file(root.join("out/root.json")).unwrap();
    assert_eq!(build(root, &[]), 3);
    assert_eq!(snapshot(), good);
}

#[test]
fn cyclic_dependencies_terminate_and_do_not_mask_missing_keys() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    relations(root, true);
    assert_eq!(build(root, &[]), 0);
    assert_eq!(build(root, &[]), 4);
    fs::write(root.join("leaf.csv"), "id,amount,parent\nID,A,P\n2,2,1\n").unwrap();
    assert_eq!(build(root, &[]), 3);
    fs::write(root.join("root.csv"), "id,amount,parent\nID,A,P\n1,3,8\n").unwrap();
    command(root).assert().failure();
}

#[test]
fn warnings_are_never_silenced_by_reuse() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    project(root);
    let path = root.join("project.toml");
    let cfg = fs::read_to_string(&path).unwrap().replace(
        "required = true",
        r#"required = true, validators = [{kind = "range", min = 2, severity = "warning"}]"#,
    );
    fs::write(path, cfg).unwrap();
    assert_eq!(build(root, &[]), 0);
    assert_eq!(build(root, &[]), 0);
}

#[test]
fn mixed_targets_share_inputs_but_never_outputs_or_time_dependent_headers() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path();
    let mut config = String::from("[project]\ninput = \".\"\n");
    for name in ["server", "client"] {
        config.push_str(&format!(
            r#"
[[targets]]
name = "{name}"
[[targets.exports]]
type = "json"
output = "{name}"
[[targets.exports]]
type = "rust"
output = "{name}"
file_name = "tables"
"#
        ));
        if name == "client" {
            config.push_str("file_header = '// {{datetime}}'\n");
        }
    }
    for name in ["items", "other"] {
        config.push_str(&format!(
            r#"
[[tables]]
name = "{name}"
sources = [{{path = "{name}.csv"}}]
fields = [{{name = "id", type = "int", required = true}}]
"#
        ));
        fs::write(root.join(format!("{name}.csv")), "id\nID\n1\n").unwrap();
    }
    fs::write(root.join("project.toml"), &config).unwrap();
    let run = || {
        let mut cmd = Command::cargo_bin("config-forge").unwrap();
        cmd.current_dir(root).args([
            "--project",
            "project.toml",
            "--all-targets",
            "--jobs",
            "4",
            "--trace-tasks",
            "trace.json",
        ]);
        cmd
    };
    let hits = || {
        run().assert().success();
        let trace: Value =
            serde_json::from_slice(&fs::read(root.join("trace.json")).unwrap()).unwrap();
        trace["stages"].as_array().unwrap().last().unwrap()["detail"]
            .as_str()
            .map_or(0, |s| {
                s.strip_prefix("reused_files=")
                    .unwrap()
                    .parse::<usize>()
                    .unwrap()
            })
    };
    assert_eq!(hits(), 0);
    assert_eq!(hits(), 5);
    fs::write(root.join("items.csv"), "id\nID\n2\n").unwrap();
    assert_eq!(hits(), 3);
    for target in ["server", "client"] {
        let data: Value =
            serde_json::from_slice(&fs::read(root.join(target).join("items.json")).unwrap())
                .unwrap();
        assert_eq!(data["rows"][0]["id"], "2");
    }
    let code = root.join("server/tables.rs");
    let good = fs::read(&code).unwrap();
    fs::remove_file(&code).unwrap();
    assert_eq!(hits(), 4);
    assert_eq!(fs::read(&code).unwrap(), good);
    fs::write(&code, "external").unwrap();
    run().assert().failure();
    assert_eq!(fs::read_to_string(&code).unwrap(), "external");
    fs::write(&code, &good).unwrap();
    fs::write(root.join("items.csv"), "id\nID\ninvalid\n").unwrap();
    run().assert().failure();
    fs::write(root.join("items.csv"), "id\nID\n2\n").unwrap();
    assert_eq!(hits(), 5);
    fs::write(
        root.join("project.toml"),
        config.replace("required = true", "required = false"),
    )
    .unwrap();
    assert_eq!(hits(), 0);
}
