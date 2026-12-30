// Copyright (c) 2026 ConfigForge contributors
// SPDX-License-Identifier: Apache-2.0

use assert_cmd::Command;
use std::{fs, path::Path};

const PROJECT: &str = r#"
[project]
input = "."
[[tables]]
name = "items"
sources = [{ path = "items.csv" }]
primary_index = "by_id"
override_sources = [{provider="csv",path="override.csv",export_when={any=["server"]}}]
[[tables.fields]]
name="id"
type="int"
required=true
[[tables.fields]]
name="title"
type="string"
required=true
[[tables.fields]]
name="secret"
type="int"
required=true
export_when={any=["server"]}
[[tables.indexes]]
name="by_id"
fields=["id"]
unique=true
primary=true
[[targets]]
name="client"
tags=["client"]
[[targets.exports]]
type="json"
output="client"
[[targets]]
name="server"
tags=["server"]
[[targets.exports]]
type="json"
output="server"
"#;

fn fixture() -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    fs::write(root.join("project.toml"), PROJECT).unwrap();
    fs::write(
        root.join("items.csv"),
        "id,title,secret\nID,Title,Secret\n1,base,3\n",
    )
    .unwrap();
    fs::write(
        root.join("override.csv"),
        "id,title,secret\nID,Title,Secret\n1,override,7\n",
    )
    .unwrap();
    dir
}

fn run(root: &Path) -> Command {
    let mut cmd = Command::cargo_bin("config-forge").unwrap();
    cmd.current_dir(root).args(["--project", "project.toml"]);
    cmd
}

#[test]
fn target_views_overrides_and_manifests_are_independent() {
    let tmp = fixture();
    let root = tmp.path();
    run(root)
        .args(["--target", "client", "--target", "server", "--dry-run"])
        .assert()
        .success();
    assert!(!root.join("client").exists() && !root.join("server").exists());
    run(root)
        .args(["--all-targets", "--serial", "--trace-tasks", "trace.json"])
        .assert()
        .success();
    let read = |path: &str| {
        serde_json::from_slice::<serde_json::Value>(&fs::read(root.join(path)).unwrap()).unwrap()
    };
    let client = read("client/items.json");
    let server = read("server/items.json");
    assert_eq!(client["rows"][0]["title"], "base");
    assert!(client["rows"][0].get("secret").is_none());
    assert_eq!(server["rows"][0]["title"], "override");
    assert_eq!(server["rows"][0]["secret"], "7");
    assert_eq!(read("trace.json")["target"], "client, server");
    assert_eq!(
        fs::read_dir(root.join(".configforge/manifests"))
            .unwrap()
            .count(),
        2
    );
    run(root)
        .args(["--target", "server", "--target", "client"])
        .assert()
        .success();
    fs::write(
        root.join("project.toml"),
        PROJECT.replace("output=\"client\"", "output=\"new\""),
    )
    .unwrap();
    run(root).args(["--target", "client"]).assert().success();
    assert!(!root.join("client/items.json").exists());
    assert_eq!(read("server/items.json"), server);
}

#[test]
fn late_validation_failure_preserves_both_targets() {
    let tmp = fixture();
    let root = tmp.path();
    run(root).arg("--all-targets").assert().success();
    let snapshot =
        || ["client", "server"].map(|name| fs::read(root.join(name).join("items.json")).unwrap());
    let before = snapshot();
    fs::write(
        root.join("items.csv"),
        "id,title,secret\nID,Title,Secret\n1,changed,3\n",
    )
    .unwrap();
    fs::write(
        root.join("override.csv"),
        "id,title,secret\nID,Title,Secret\n1,override,\n",
    )
    .unwrap();
    run(root)
        .args(["--target", "client", "--target", "server"])
        .assert()
        .failure();
    assert_eq!(snapshot(), before);
    run(root).args(["--target", "client"]).assert().success();
    assert_ne!(snapshot()[0], before[0]);
}

#[test]
fn rejects_invalid_selections_and_cross_target_collisions_before_writes() {
    let tmp = fixture();
    let root = tmp.path();
    for args in [
        &["--target", "client", "--target", "client"][..],
        &["--target", "client", "--all-targets"],
        &["--target", "client", "--target", "missing"],
        &[
            "--all-targets",
            "--report",
            "json",
            "--report-output",
            "r.json",
        ],
    ] {
        run(root).args(args).assert().failure();
    }
    fs::write(
        root.join("project.toml"),
        PROJECT.replace("output=\"server\"", "output=\"client\""),
    )
    .unwrap();
    for args in [&["--dry-run"][..], &["--write-mode", "direct"], &[]] {
        run(root).arg("--all-targets").args(args).assert().failure();
    }
    assert!(!root.join("client").exists());
}

#[test]
fn identical_plans_share_normalization_but_only_equivalent_tags_share_validation() {
    let dir = fixture();
    let root = dir.path();
    let base = PROJECT
        .lines()
        .filter(|line| !line.starts_with("override_sources"))
        .collect::<Vec<_>>()
        .join("\n");
    let trace = |config: &str| {
        fs::write(root.join("project.toml"), config).unwrap();
        run(root)
            .args([
                "--all-targets",
                "--trace-tasks",
                "trace.json",
                "--jobs",
                "4",
            ])
            .assert()
            .success();
        let trace: serde_json::Value =
            serde_json::from_slice(&fs::read(root.join("trace.json")).unwrap()).unwrap();
        trace["stages"]
            .as_array()
            .unwrap()
            .iter()
            .map(|s| s["name"].as_str().unwrap().to_owned())
            .collect::<Vec<_>>()
    };
    let both = base.replace(r#"tags=["client"]"#, r#"tags=["server"]"#);
    let stages = trace(&both);
    assert_eq!(stages.iter().filter(|s| *s == "validate_data").count(), 1);
    assert!(stages.iter().any(|s| s == "reuse_validated_data"));
    let read = |name: &str| fs::read(root.join(format!("{name}/items.json"))).unwrap();
    assert_eq!(read("client"), read("server"));
    let stages = trace(&base);
    assert_eq!(stages.iter().filter(|s| *s == "validate_data").count(), 2);
    assert!(stages.iter().any(|s| s == "reuse_normalized_data"));
    let before = [read("client"), read("server")];
    assert_ne!(before[0], before[1]);
    fs::write(
        root.join("items.csv"),
        "id,title,secret\nID,Title,Secret\n1,changed,\n",
    )
    .unwrap();
    run(root).arg("--all-targets").assert().failure();
    assert_eq!(before, [read("client"), read("server")]);
}
