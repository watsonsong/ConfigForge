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
sources = [{ path = "items.csv" }]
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
sources = [{ path = "quests.csv" }]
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
fn hidden_primary_index_blocks_json_publication_even_with_duplicate_rows() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    fs::write(
        root.join("ConfigForge.toml"),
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
[[tables.indexes]]
name="by_id"
fields=["id"]
unique=true
export=false
[[targets]]
name="client"
tags=["client"]
[[targets.exports]]
type="json"
output="out"
"#,
    )
    .unwrap();
    fs::write(root.join("items.csv"), "id\nID\n1\n1\n").unwrap();
    let output = Command::cargo_bin("config-forge")
        .unwrap()
        .current_dir(root)
        .args(["--project", "ConfigForge.toml", "--target", "client"])
        .output()
        .unwrap();
    assert!(!output.status.success());
    assert!(
        String::from_utf8_lossy(&output.stderr).contains("primary index `by_id` is hidden"),
        "{output:?}"
    );
    assert!(!root.join("out/items.json").exists());
}

#[test]
fn refs_includes_visible_field_validators_and_active_fragment_references() {
    let dir = fixture();
    let root = dir.path();
    let project = PROJECT.replace("[[targets]]", r#"
[[tables]]
name="gear"
polymorphic=true
sources=[{path="plain.csv",fragments=[]},{path="special.csv",fragments=["upgrade"]}]
[[tables.fields]]
name="kind"
type="int"
required=true
[[tables.fields]]
name="item"
type="int"
validators=[{kind="foreign_key",name="gear_item",target_table="items"}]
[[tables.fields]]
name="code"
type="string"
validators=[{kind="foreign_key",target_table="items",target_index="by_code"}]
[[tables.fields]]
name="hidden"
type="int"
validators=[{kind="foreign_key",target_table="items",export_when={any=["server"]}}]
[[tables.fragments]]
name="upgrade"
[[tables.fragments.fields]]
name="cost"
type="int"
validators=[{kind="foreign_key",discriminator="kind",cases=[{value=1,target_table="items"},{value=2,target_table="tokens"}]}]
[[tables.fragments.fields]]
name="reward"
type="int"
foreign_key={name="bonus",target_table="items"}
[[tables]]
name="tokens"
sources = [{ path = "tokens.csv" }]
[[tables.fields]]
name="id"
type="int"
[[tables.indexes]]
name="pk"
fields=["id"]
primary=true
unique=true
[[targets]]"#);
    fs::write(root.join("ConfigForge.toml"), &project).unwrap();
    fs::write(root.join("tokens.csv"), "id\nID\n3\n").unwrap();
    fs::write(
        root.join("plain.csv"),
        "kind,item,code,hidden\nK,I,C,H\n1,3,C,3\n",
    )
    .unwrap();
    fs::write(
        root.join("special.csv"),
        "kind,item,code,hidden,upgrade.cost,upgrade.reward\nK,I,C,H,C,R\n1,1,A,3,3,3\n2,1,A,3,3,\n",
    )
    .unwrap();
    let result = query(root, "items", &["3"], true);
    let hits = result["references"].as_array().unwrap();
    assert_eq!(hits.len(), 4, "{hits:#?}");
    assert_eq!(hits[0]["relation"], "gear_item");
    assert_eq!(hits[1]["relation"], "code");
    assert_eq!(hits[2]["location"]["field"], "upgrade.cost");
    assert_eq!(hits[2]["location"]["source_row_number"], 3);
    assert_eq!(hits[3]["relation"], "bonus");
    let tokens = query(root, "tokens", &["3"], true);
    assert_eq!(tokens["references"].as_array().unwrap().len(), 1);
    assert_eq!(tokens["references"][0]["location"]["source_row_number"], 4);

    let invalid = project.replace("name=\"gear_item\",target_table=\"items\"", "fields=[\"item\",\"kind\"],discriminator=\"kind\",cases=[{value=1,target_table=\"items\"}]");
    fs::write(root.join("ConfigForge.toml"), invalid).unwrap();
    let failure = query(root, "items", &["3"], false);
    assert_eq!(
        failure["diagnostics"][0]["code"],
        "CF_VALIDATION_INVALID_CONFIG"
    );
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
sources = [{ path = "levels.csv" }]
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

#[test]
fn struct_list_refs_follow_typed_branches_shorthand_and_visibility() {
    let temp = fixture();
    let root = temp.path();
    let project = PROJECT.replace(
        "[[targets]]",
        r#"
[[tables.fields]]
name="costs"
type="Cost[]"
[[structs]]
name="Cost"
[[structs.fields]]
name="kind"
type="string"
required=true
[[structs.fields]]
name="item"
type="int"
[[structs.fields.validators]]
kind="foreign_key"
name="cost_item"
discriminator="kind"
cases=[{value="Item",target_table="items"},{value="Token",target_table="tokens"}]
[[structs.fields]]
name="code"
type="string"
foreign_key={name="cost_code",target_table="items",target_index="by_code"}
[[structs.fields]]
name="hidden"
type="int"
foreign_key={name="secret",target_table="items",export=false}
[[tables]]
name="tokens"
sources = [{ path = "tokens.csv" }]
primary_index="pk"
[[tables.fields]]
name="id"
type="int"
required=true
[[tables.indexes]]
name="pk"
fields=["id"]
unique=true
[[targets]]"#,
    );
    fs::write(root.join("ConfigForge.toml"), project).unwrap();
    fs::write(root.join("tokens.csv"), "id\nID\n3\n").unwrap();
    fs::write(
        root.join("quests.csv"),
        r#"hide,reward,server_reward,costs,costs[0].kind,costs[0].item,costs[0].code
Hide,Reward,Other,Costs,Kind,Item,Code
client,,,"[{""kind"":""Item"",""item"":3}]",,,
,,,"[{""kind"":""Token"",""item"":3},{""kind"":""Item"",""item"":3,""hidden"":3}]",,,
,,,,Item,3,C
"#,
    )
    .unwrap();
    let result = query(root, "items", &["3"], true);
    let refs = result["references"].as_array().unwrap();
    assert_eq!(refs.len(), 3, "{refs:#?}");
    assert_eq!(refs[0]["relation"], "cost_item");
    assert_eq!(refs[0]["location"]["field"], "costs[1].item");
    assert_eq!(refs[0]["location"]["source_column_name"], "costs");
    assert_eq!(refs[1]["location"]["source_column_name"], "costs[0].item");
    assert_eq!(refs[2]["relation"], "cost_code");
    let tokens = query(root, "tokens", &["3"], true);
    assert_eq!(tokens["references"].as_array().unwrap().len(), 1);
    assert_eq!(
        tokens["references"][0]["location"]["field"],
        "costs[0].item"
    );
    assert!(!root.join("out").exists());
}

#[test]
fn composite_member_refs_match_whole_keys_and_preserve_repeated_occurrences() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let schema = r#"[project]
input="."
[[structs]]
name="Requirement"
[[structs.fields]]
name="hero"
type="int"
[[structs.fields]]
name="rank"
type="int"
[[structs.fields]]
name="note"
type="string"
[[structs.foreign_keys]]
name="level"
fields=["hero","rank"]
target_table="items"
target_index="pair"
allow_empty=true
[[tables]]
name="items"
sources = [{ path = "items.csv" }]
primary_index="pair"
[[tables.fields]]
name="id"
type="int"
required=true
[[tables.fields]]
name="level"
type="int"
required=true
[[tables.fields]]
name="needs"
type="Requirement[]"
[[tables.indexes]]
name="pair"
fields=["id","level"]
unique=true
[[targets]]
name="client"
tags=["client"]
[[targets.exports]]
type="json"
output="out"
"#;

    let project = root.join("ConfigForge.toml");
    fs::write(&project, schema).unwrap();
    let csv = root.join("items.csv");
    let rows = r#"id,level,needs,needs[0].hero,needs[0].rank
ID,Level,Needs,Hero,Rank
1,10,"[{""hero"":2,""rank"":20},{""hero"":2,""rank"":20},{""hero"":2,""rank"":10}]",,
2,20,,2,20
"#;
    fs::write(&csv, rows).unwrap();
    let refs = query(root, "items", &["2", "20"], true);
    let hits = refs["references"].as_array().unwrap();
    assert_eq!(hits.len(), 3, "{hits:?}");
    assert_eq!(hits[0]["relation"], "level");
    assert_eq!(hits[0]["record_key"], "id=1,level=10");
    assert_eq!(hits[1]["location"]["field"], "needs[1].hero");
    assert_eq!(hits[2]["location"]["source_column_name"], "needs[0].hero");
    assert_eq!(
        query(root, "items", &["1", "10"], true)["references"]
            .as_array()
            .unwrap()
            .len(),
        0
    );
    assert!(!root.join("out").exists());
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
    let report: Value =
        serde_json::from_slice(&fs::read(root.join("issues.json")).unwrap()).unwrap();
    assert_eq!(report["issues"][0]["field"], "needs[2].hero", "{report}");
    assert_eq!(report["issues"][0]["source_column"], "needs");
    fs::write(&csv, rows.replace("\"\"rank\"\":10", "\"\"rank\"\":20")).unwrap();
    run().assert().success();
    fs::write(
        &project,
        schema.replace("name=\"rank\"", "name=\"rank\"\nexport=false"),
    )
    .unwrap();
    assert!(
        query(root, "items", &["2", "20"], true)["references"]
            .as_array()
            .unwrap()
            .is_empty()
    );
}

#[test]
fn composite_dispatch_refs_isolate_identical_keys_by_branch() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    fs::write(
        root.join("ConfigForge.toml"),
        r#"[project]
input="."
[[structs]]
name="Requirement"
[[structs.fields]]
name="hero"
type="int"
[[structs.fields]]
name="rank"
type="int"
[[structs.fields]]
name="note"
required=true
type="string"
[[structs.foreign_keys]]
name="level"
fields=["hero","rank"]
discriminator="note"
cases=[{value="a",target_table="items"},{value="b",target_table="other",target_index="alternate"}]
allow_empty=true
[[tables]]
name="items"
sources = [{ path = "items.csv" }]
primary_index="pair"
[[tables.fields]]
name="id"
type="int"
required=true
[[tables.fields]]
name="level"
type="int"
required=true
[[tables.fields]]
name="needs"
type="Requirement[]"
[[tables.indexes]]
name="pair"
fields=["id","level"]
unique=true
[[tables]]
name="other"
sources = [{ path = "other.csv" }]
primary_index="pk"
[[tables.fields]]
name="id"
type="int"
required=true
[[tables.fields]]
name="level"
type="int"
required=true
[[tables.indexes]]
name="pk"
fields=["id"]
unique=true
[[tables.indexes]]
name="alternate"
fields=["id","level"]
unique=true
[[targets]]
name="client"
tags=["client"]
[[targets.exports]]
type="json"
output="out"
"#,
    )
    .unwrap();
    fs::write(root.join("other.csv"), "id,level\nID,Level\n1,10\n").unwrap();
    fs::write(
        root.join("items.csv"),
        r#"id,level,needs,needs[0].hero,needs[0].rank,needs[0].note
ID,Level,Needs,Hero,Rank,Note
1,10,"[{""note"":""a"",""hero"":1,""rank"":10},{""note"":""b"",""hero"":1,""rank"":10}]",,,
2,20,,1,10,b
"#,
    )
    .unwrap();
    let data = snapshot(root);
    let links = &data["tables"]["items"]["rows"][0]["references"];
    assert_eq!(links.as_array().unwrap().len(), 2);
    assert_eq!(links[0]["target"]["key"], serde_json::json!(["1", "10"]));
    assert_eq!(links[1]["target"]["key"], serde_json::json!(["1"]));
    assert_eq!(links[1]["index"], "alternate");
    for (table, key, expected) in [
        ("items", vec!["1", "10"], vec!["needs[0].hero"]),
        ("other", vec!["1"], vec!["needs[1].hero", "needs[0].hero"]),
    ] {
        let result = query(root, table, &key, true);
        let hits = result["references"].as_array().unwrap();
        assert_eq!(
            hits.iter()
                .map(|h| h["location"]["field"].as_str().unwrap())
                .collect::<Vec<_>>(),
            expected,
            "{result}"
        );
    }
    assert!(!root.join("out").exists());
}

fn review(root: &Path, args: &[&str], code: i32) -> Value {
    let output = Command::cargo_bin("config-forge")
        .unwrap()
        .current_dir(root)
        .args(args)
        .args(["--diagnostic-format", "json"])
        .output()
        .unwrap();
    assert_eq!(output.status.code(), Some(code), "{output:?}");
    serde_json::from_slice(if output.stdout.is_empty() {
        &output.stderr
    } else {
        &output.stdout
    })
    .unwrap()
}

fn snapshot(root: &Path) -> Value {
    review(root, &["snapshot", "--target", "client"], 0)
}

fn review_fixture() -> tempfile::TempDir {
    let dir = fixture();
    let root = dir.path();
    let config = PROJECT
        .replace("row_export=", "primary_index=\"by_reward\"\nrow_export=")
        .replace("name=\"reward\"", "name=\"reward\"\nrequired=true")
        .replace(
            "[[targets]]",
            r#"[[tables.indexes]]
name="by_reward"
fields=["reward"]
unique=true
[[targets]]"#,
        );
    fs::write(root.join("ConfigForge.toml"), config).unwrap();
    fs::write(
        root.join("items.csv"),
        "id,code,parts\nID,Code,Parts\n1,A,\"[2,2]\"\n2,B,[3]\n3,C,[1]\n",
    )
    .unwrap();
    dir
}

#[test]
fn snapshot_keeps_secondary_keys_and_impact_bounds_cycles_without_losing_occurrences() {
    let dir = review_fixture();
    let root = dir.path();
    let data = snapshot(root);
    assert_eq!(
        data,
        review(root, &["snapshot", "--target", "client", "--serial"], 0)
    );
    let quests = &data["tables"]["quests"]["rows"];
    assert_eq!(quests.as_array().unwrap().len(), 1);
    let links = quests[0]["references"].as_array().unwrap();
    assert_eq!(links.len(), 1);
    assert_eq!(links[0]["index"], "by_code");
    assert_eq!(links[0]["target"]["key"], serde_json::json!(["2"]));
    fs::write(root.join("snap.json"), data.to_string()).unwrap();
    let impact = |d| {
        review(
            root,
            &[
                "impact",
                "--current",
                "snap.json",
                "--table",
                "items",
                "--key",
                "2",
                "--depth",
                d,
            ],
            0,
        )
    };
    let short = impact("1");
    assert_eq!(short["impact"]["truncated"], true);
    let full = impact("8");
    let hits = full["impact"]["references"].as_array().unwrap();
    assert_eq!(hits.len(), 5);
    assert_eq!(hits[0]["reference"]["field"], "parts[0]");
    assert_eq!(hits[1]["reference"]["field"], "parts[1]");
    assert_eq!(hits[2]["source"]["row"], 4);
    assert_eq!(hits[4]["depth"], 3);
    assert_eq!(full["impact"]["truncated"], false);
    assert!(!root.join("out").exists());
}

#[test]
fn diff_compares_by_key_and_traces_old_and_new_graphs_separately() {
    let dir = review_fixture();
    let root = dir.path();
    fs::write(root.join("a"), snapshot(root).to_string()).unwrap();
    let args = [
        "diff",
        "--baseline",
        "a",
        "--current",
        "b",
        "--fail-on-change",
    ];
    fs::write(
        root.join("items.csv"),
        "id,code,parts\nID,Code,Parts\n3,C,[1]\n1,A,\"[2,2]\"\n2,B,[3]\n",
    )
    .unwrap();
    fs::write(root.join("b"), snapshot(root).to_string()).unwrap();
    let reordered = review(root, &args, 1);
    assert_eq!(reordered["tables"][0]["kind"], "reordered");
    assert_eq!(reordered["changes"], serde_json::json!([]));
    fs::write(
        root.join("items.csv"),
        "id,code,parts\nID,Code,Parts\n1,A,\"[2,2]\"\n2,B,[4]\n4,D,[1]\n",
    )
    .unwrap();
    fs::write(root.join("b"), snapshot(root).to_string()).unwrap();
    let report = review(root, &args, 1);
    let rows = report["changes"].as_array().unwrap();
    assert_eq!(rows.len(), 3);
    assert_eq!(
        rows[0]["fields"][0],
        serde_json::json!({"path":"parts[0]","kind":"modified","before":"3","after":"4"})
    );
    assert_eq!(rows[1]["kind"], "removed");
    assert_eq!(rows[2]["kind"], "added");
    for (side, key) in [("before", "3"), ("after", "4")] {
        assert!(
            report[side]["references"]
                .as_array()
                .unwrap()
                .iter()
                .any(|hit| hit["reference"]["target"]["key"][0] == key)
        );
    }
    assert_eq!(review(root, &args[..5], 0), report);
}

#[test]
fn diff_rejects_corrupt_or_incompatible_snapshots_and_ignores_line_numbers() {
    let dir = review_fixture();
    let root = dir.path();
    let original = snapshot(root);
    fs::write(root.join("a"), original.to_string()).unwrap();
    let run = |current: &Value, code| {
        fs::write(root.join("b"), current.to_string()).unwrap();
        review(
            root,
            &[
                "diff",
                "--baseline",
                "a",
                "--current",
                "b",
                "--fail-on-change",
            ],
            code,
        )
    };
    let mut moved = original.clone();
    moved["tables"]["items"]["rows"][0]["source"]["row"] = 42.into();
    assert_eq!(run(&moved, 0)["changed"], false);
    for (path, val) in [
        ("/schema_version", 2.into()),
        ("/target", "server".into()),
        ("/tags/0", "qa".into()),
        ("/tables/items/rows/0/key/0", "9".into()),
        (
            "/tables/items/rows/0/references/0/target/key/0",
            "42".into(),
        ),
    ] {
        let mut bad = original.clone();
        *bad.pointer_mut(path).unwrap() = val;
        assert!(run(&bad, 1)["diagnostics"].is_array());
    }
    let mut dup = original.clone();
    dup["tables"]["items"]["rows"][0] = original["tables"]["items"]["rows"][1].clone();
    assert!(run(&dup, 1)["diagnostics"].is_array());
}
