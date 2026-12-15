// Copyright (c) 2026 ConfigForge contributors
// SPDX-License-Identifier: Apache-2.0

use assert_cmd::Command;
use serde_json::Value;
use std::{fs, path::Path};

fn query(root: &Path, table: &str, keys: &[&str], success: bool) -> Value {
    let mut cmd = Command::cargo_bin("config-forge").unwrap();
    cmd.current_dir(root).args([
        "refs",
        "--target",
        "client",
        "--table",
        table,
        "--diagnostic-format",
        "json",
    ]);
    for key in keys {
        cmd.args(["--key", key]);
    }
    let output = cmd.output().unwrap();
    assert_eq!(output.status.success(), success, "{output:?}");
    serde_json::from_slice(if success {
        &output.stdout
    } else {
        &output.stderr
    })
    .unwrap()
}

const PROJECT: &str = r#"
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
name="code"
type="string"
required=true
[[tables.fields]]
name="parts"
type="int[]"
foreign_key={name="ingredients",target_table="items",allow_empty=true}
[[tables.indexes]]
name="by_id"
fields=["id"]
unique=true
[[tables.indexes]]
name="by_code"
fields=["code"]
unique=true
[[tables.validators]]
kind="max_depth"
relations=["ingredients"]
max=0
[[tables.validators]]
kind="reachable"
relations=["ingredients"]
roots=[1]
[[tables.validators]]
kind="no_isolated"
relations=["ingredients"]
[[tables]]
name="quests"
source="quests.csv"
row_export={excluded_tags_field="hide"}
[[tables.fields]]
name="hide"
type="string"
export=false
[[tables.fields]]
name="reward"
type="string"
foreign_key={name="reward_code",target_table="items",target_index="by_code"}
[[tables.fields]]
name="server_reward"
type="int"
foreign_key={name="server_only",target_table="items",export_when={any=["server"]}}
[[targets]]
name="client"
tags=["client"]
[[targets.exports]]
type="json"
output="out"
"#;

fn fixture() -> tempfile::TempDir {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path();
    fs::write(root.join("ConfigForge.toml"), PROJECT).unwrap();
    fs::write(
        root.join("items.csv"),
        "id,code,parts\nID,Code,Parts\n1,A,\"[2,2]\"\n2,B,[]\n3,C,[]\n",
    )
    .unwrap();
    fs::write(
        root.join("quests.csv"),
        "hide,reward,server_reward\nHide,Reward,Other\nclient,B,2\n,B,2\n",
    )
    .unwrap();
    temp
}

#[test]
fn graph_refs_returns_direct_occurrences_in_source_order_without_publishing() {
    let dir = fixture();
    let root = dir.path();
    let json = query(root, "items", &["2"], true);
    let refs = json["references"].as_array().unwrap();
    assert_eq!(refs.len(), 3, "{refs:?}");
    assert_eq!(refs[0]["record_key"], "id=1");
    assert_eq!(refs[0]["location"]["field"], "parts[0]");
    assert_eq!(refs[1]["location"]["field"], "parts[1]");
    assert_eq!(refs[1]["location"]["source_column_name"], "parts");
    assert_eq!(refs[2]["relation"], "reward_code");
    assert_eq!(refs[2]["location"]["table"], "quests");
    assert_eq!(refs[2]["location"]["source_row_number"], 4);
    assert_eq!(
        query(root, "items", &["3"], true)["references"],
        serde_json::json!([])
    );
    for (table, key) in [("items", "99"), ("missing", "2"), ("quests", "2")] {
        let failure = query(root, table, &[key], false);
        assert_eq!(
            failure["diagnostics"][0]["code"],
            "CF_VALIDATION_REFERENCE_QUERY"
        );
    }
    assert!(!root.join(".configforge").exists());
    assert!(!root.join("out").exists());
}

#[test]
fn graph_report_is_stable_and_includes_witnesses() {
    let dir = fixture();
    let root = dir.path();
    let mut previous = None;
    for args in [&["--serial"][..], &["--jobs", "2"][..]] {
        Command::cargo_bin("config-forge")
            .unwrap()
            .current_dir(root)
            .args([
                "--project",
                "ConfigForge.toml",
                "--target",
                "client",
                "--report",
                "json",
                "--report-output",
                "report.json",
            ])
            .args(args)
            .assert()
            .failure();
        let report: Value =
            serde_json::from_slice(&fs::read(root.join("report.json")).unwrap()).unwrap();
        let issues = report["issues"].as_array().unwrap();
        assert_eq!(issues.len(), 3, "{issues:?}");
        let depth = issues
            .iter()
            .find(|i| i["code"] == "CF_VALIDATION_MAX_DEPTH")
            .unwrap();
        assert_eq!(depth["current_value"], "1 → 2");
        assert_eq!(depth["field"], "parts[0]");
        assert_eq!(depth["context"]["depth"], "1");
        if let Some(first) = previous {
            assert_eq!(first, *issues)
        }
        previous = Some(issues.clone());
    }
    assert!(!root.join("out/items.json").exists());
}

#[test]
fn graph_refs_uses_composite_primary_key_order_and_rejects_ambiguous_keys() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    fs::write(
        root.join("ConfigForge.toml"),
        r#"
[project]
input="."
[[tables]]
name="levels"
source="levels.csv"
primary_index="pk"
[[tables.fields]]
name="hero"
type="int"
required=true
[[tables.fields]]
name="level"
type="int"
required=true
[[tables.fields]]
name="owner"
type="int"
[[tables.fields]]
name="prev"
type="int"
[[tables.indexes]]
name="pk"
fields=["hero","level"]
unique=true
[[tables.foreign_keys]]
name="previous"
fields=["owner","prev"]
target_table="levels"
target_index="pk"
allow_empty=true
[[targets]]
name="client"
[[targets.exports]]
type="json"
output="out"
"#,
    )
    .unwrap();
    let csv = root.join("levels.csv");
    let data = "hero,level,owner,prev\nHero,Level,Owner,Previous\n7,1,,\n7,2,7,1\n";
    fs::write(&csv, data).unwrap();
    let refs = query(root, "levels", &["7", "1"], true);
    assert_eq!(refs["references"][0]["record_key"], "hero=7,level=2");
    query(root, "levels", &["7"], false);
    fs::write(csv, format!("{data}7,1,,\n")).unwrap();
    query(root, "levels", &["7", "1"], false);
}
