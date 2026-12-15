// Copyright (c) 2026 ConfigForge contributors
// SPDX-License-Identifier: Apache-2.0

use assert_cmd::Command;
use serde_json::Value;
use std::{fs, path::Path};

const META: &str = r#"
[[tables]]
name = "items"
source = "items.csv"
[[tables.fields]]
name = "id"
type = "int"
required = true
[[tables.indexes]]
name = "by_id"
fields = ["id"]
unique = true
"#;

fn project(root: &Path, meta: &str, rows: &str) {
    fs::write(root.join("items.csv"), rows).unwrap();
    fs::write(root.join("meta.toml"), meta).unwrap();
    fs::write(
        root.join("project.toml"),
        r#"
imports = ["meta.toml"]
[project]
input = "."
[[targets]]
name = "client"
[[targets.exports]]
type = "json"
output = "out"
"#,
    )
    .unwrap();
}

fn run(root: &Path) -> Command {
    let mut cmd = Command::cargo_bin("config-forge").unwrap();
    cmd.current_dir(root).args([
        "--project",
        "project.toml",
        "--target",
        "client",
        "--diagnostic-format",
        "json",
    ]);
    cmd
}

fn failure(cmd: &mut Command) -> Value {
    let output = cmd.output().unwrap();
    assert!(!output.status.success());
    serde_json::from_slice(&output.stderr).unwrap()
}

#[test]
fn rejects_typed_collisions_and_reports_every_duplicate_with_original_location() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path();
    project(root, META, "id\nID\n01\n1\n+1\n2\n2\n");
    let mut cmd = run(root);
    cmd.args(["--report", "json", "--report-output", "issues.json"]);
    let errors = failure(&mut cmd);
    let issues = errors["diagnostics"].as_array().unwrap();
    assert_eq!(issues.len(), 3, "{errors}");
    for (issue, (row, first)) in issues.iter().zip([(4, 3), (5, 3), (7, 6)]) {
        assert_eq!(issue["code"], "CF_DATA_DUPLICATE_KEY");
        assert_eq!(issue["location"]["source_row_number"], row);
        assert_eq!(issue["related_locations"][0]["source_row_number"], first);
    }
    let report: Value =
        serde_json::from_slice(&fs::read(root.join("issues.json")).unwrap()).unwrap();
    assert_eq!(report["summary"]["error_count"], 3);
    assert!(!root.join("out/items.json").exists());
    project(
        root,
        &META.replace("\"int\"", "\"string\""),
        "id\nID\n01\n1\n",
    );
    run(root).assert().success();
}

#[test]
fn rejects_unsafe_integer_vectors_and_collects_bad_cells() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path();
    let meta = META
        .split("[[tables.indexes]]")
        .next()
        .unwrap()
        .replace("\"int\"", "\"vector2_int\"\nvector_format = \"array\"");
    project(
        root,
        &meta,
        "id\nID\n\"[9007199254740993,2]\"\n\"[-9007199254740992,0]\"\n",
    );
    let errors = failure(&mut run(root));
    assert_eq!(
        errors["diagnostics"].as_array().unwrap().len(),
        2,
        "{errors}"
    );
    assert!(!root.join("out/items.json").exists());
    project(
        root,
        &meta,
        "id\nID\n\"[9007199254740991,-9007199254740991]\"\n",
    );
    run(root).assert().success();
}

#[test]
fn reports_all_invalid_and_empty_cells_without_duplicate_resolution_errors() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path();
    project(
        root,
        META.split("[[tables.indexes]]").next().unwrap(),
        "id,note\nID,Title\nx,row\n,row\ny,row\n,row\n",
    );
    let serial = failure(run(root).arg("--serial"));
    let parallel = failure(run(root).args(["--jobs", "2"]));
    assert_eq!(serial, parallel);
    let issues = serial["diagnostics"].as_array().unwrap();
    assert_eq!(issues.len(), 4, "{serial}");
    for (i, issue) in issues.iter().enumerate() {
        assert_eq!(issue["location"]["source_row_number"], i + 3);
        assert_eq!(issue["location"]["source_column_name"], "id");
    }
}
