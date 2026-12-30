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

    // Both tables now read the same sheet. Bind all six outputs to the
    // package and verify that even a same-size edit invalidates both.
    fs::write(path, cfg.replace(r#"{path = "second.csv"}"#, source)).unwrap();
    assert_eq!(build(root, &[]), 0);
    let snapshot = || {
        ["first", "second"]
            .map(|name| fs::read(root.join(format!("out/json/{name}.json"))).unwrap())
    };
    let good = snapshot();
    assert_eq!(good[0], before);
    assert_eq!(build(root, &[]), 6);
    assert_eq!(snapshot(), good);
    fs::write(&workbook, vec![0; bytes.len()]).unwrap();
    command(root).assert().failure();
    assert_eq!(snapshot(), good);
    fs::write(&workbook, bytes).unwrap();
    assert_eq!(build(root, &[]), 6);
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
    write("root", "1,0,1");
    command(root).assert().failure();
    write("root", "1,2,1");
    assert_eq!(build(root, &[]), 4);
    write("child", "1,4,1");
    // A changed amount does not change the key observed by leaf.
    assert_eq!(build(root, &[]), 3);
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

#[test]
fn shared_structs_reuse_only_matching_consumers_and_keep_last_good_outputs() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path();
    let mut config = String::from("[project]\ninput = \".\"\n");
    for target in ["server", "client"] {
        config.push_str(&format!(
            r#"
[[targets]]
name = "{target}"
tags = ["{target}"]
[[targets.exports]]
type = "json"
output = "{target}"
[[targets.exports]]
type = "bin"
output = "{target}"
"#
        ));
    }
    config.push_str(r#"
[[structs]]
name = "Stats"
fields = [{name = "id", type = "int", required = true}, {name = "extras", type = "int[]",export_when = {any = ["server"]}}]
"#);
    let input = "stats\nStats\n\"{\"\"id\"\":1,\"\"extras\"\":[3,4]}\"\n";
    for name in ["items", "other"] {
        config.push_str(&format!(
            r#"
[[tables]]
name = "{name}"
sources = [{{path = "{name}.csv"}}]
fields = [{{name = "stats", type = "Stats"}}]
"#
        ));
        fs::write(root.join(format!("{name}.csv")), input).unwrap();
    }
    let project = root.join("project.toml");
    fs::write(&project, &config).unwrap();
    let run = || {
        let mut cmd = Command::cargo_bin("config-forge").unwrap();
        cmd.current_dir(root).args([
            "--project",
            "project.toml",
            "--all-targets",
            "--trace-tasks",
            "trace.json",
        ]);
        cmd
    };
    let hits = |args: &[&str]| {
        run().args(args).assert().success();
        let trace: Value =
            serde_json::from_slice(&fs::read(root.join("trace.json")).unwrap()).unwrap();
        let stages = trace["stages"].as_array().unwrap();
        let finish = stages.last().unwrap();
        assert_eq!(finish["name"], "finish_artifacts");
        if args.is_empty() {
            assert!(stages.iter().any(|s| s["name"] == "publication_diff"));
        }
        finish["detail"].as_str().map_or(0, |s| {
            s.strip_prefix("reused_files=")
                .unwrap()
                .parse::<usize>()
                .unwrap()
        })
    };
    assert_eq!(hits(&[]), 0);
    assert_eq!(hits(&["--serial"]), 8);
    assert_eq!(hits(&["--dry-run"]), 0);
    let server = root.join("server/items.json");
    let client = root.join("client/items.json");
    let original = fs::read(&server).unwrap();
    assert_ne!(original, fs::read(&client).unwrap());
    fs::remove_file(&server).unwrap();
    assert_eq!(hits(&[]), 6);
    assert_eq!(fs::read(&server).unwrap(), original);
    let csv = root.join("items.csv");
    fs::write(&csv, input.replace(":1", ":2")).unwrap();
    assert_eq!(hits(&[]), 4);
    let good = fs::read(&server).unwrap();
    assert_ne!(good, original);
    fs::write(&csv, input.replace(":1", ":nullxxx")).unwrap();
    run().assert().failure();
    assert_eq!(fs::read(&server).unwrap(), good);
    fs::write(&csv, input.replace(":1", ":2")).unwrap();
    assert_eq!(hits(&[]), 8);
    fs::write(&server, "external").unwrap();
    run().assert().failure();
    assert_eq!(fs::read_to_string(&server).unwrap(), "external");
    fs::write(&server, &good).unwrap();
    assert_eq!(hits(&["--write-mode", "direct"]), 0);
    assert_eq!(fs::read(&server).unwrap(), good);
    fs::write(
        project,
        config.replace("required = true", "required = false"),
    )
    .unwrap();
    assert_eq!(hits(&[]), 0);
}

#[test]
fn nested_struct_links_invalidate_every_consumer_and_preserve_good_files() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path();
    let project = root.join("project.toml");
    let config = r#"
[project]
input="."
[[targets]]
name="client"
[[targets.exports]]
type="json"
output="client"
[[targets]]
name="server"
[[targets.exports]]
type="json"
output="server"
[[structs]]
name="Part"
fields=[{name="id",type="int",foreign_key={target_table="catalog"}}]
[[structs]]
name="Bundle"
fields=[{name="parts",type="Part[]"}]
[[tables]]
name="items"
sources=[{path="items.csv"}]
fields=[{name="bundle",type="Bundle"}]
[[tables]]
name="catalog"
sources=[{path="catalog.csv"}]
primary_index="pk"
indexes=[{name="pk",fields=["id"],unique=true}]
fields=[{name="id",type="int"}]
[[tables]]
name="other"
sources=[{path="other.csv"}]
fields=[{name="id",type="int"}]
"#;
    fs::write(&project, config).unwrap();
    let valid = "bundle\nBundle\n\"{\"\"parts\"\":[{\"\"id\"\":1}]}\"\n";
    let items = root.join("items.csv");
    let catalog = root.join("catalog.csv");
    fs::write(&items, valid).unwrap();
    fs::write(&catalog, "id\nID\n1\n").unwrap();
    fs::write(root.join("other.csv"), "id\nID\n3\n").unwrap();
    assert_eq!(build(root, &[]), 0);
    assert_eq!(build(root, &[]), 3);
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
    assert_eq!(hits(), 6);
    let path = root.join("server/items.json");
    let saved = fs::read(&path).unwrap();
    fs::remove_file(&path).unwrap();
    assert_eq!(hits(), 5);
    assert_eq!(fs::read(&path).unwrap(), saved);
    fs::write(&catalog, "id\nID\n2\n").unwrap();
    run().assert().failure();
    assert_eq!(fs::read(&path).unwrap(), saved);
    fs::write(&catalog, "id\nID\n1\n2\n").unwrap();
    assert_eq!(hits(), 2);
    fs::write(&items, valid.replace(":1", ":2")).unwrap();
    assert_eq!(hits(), 4);
    assert_ne!(fs::read(&path).unwrap(), saved);
    fs::write(&items, valid.replace(":1", ":9")).unwrap();
    run().assert().failure();
    fs::write(&items, valid).unwrap();
    let labelled = config.replacen(
        r#"fields=[{name="id",type="int"}]"#,
        r#"fields=[{name="id",type="int"},{name="label",type="string"}]"#,
        1,
    );
    fs::write(&project, labelled).unwrap();
    fs::write(&catalog, "id,label\nID,Label\n1,first\n").unwrap();
    assert_eq!(hits(), 0);
    fs::write(&catalog, "id,label\nID,Label\n1,other\n").unwrap();
    assert_eq!(hits(), 4);
    let good = fs::read(root.join("server/catalog.json")).unwrap();
    fs::write(&catalog, "id,label\nID,Label\n2,other\n").unwrap();
    run().assert().failure();
    assert_eq!(fs::read(root.join("server/catalog.json")).unwrap(), good);
    assert_eq!(fs::read(&path).unwrap(), saved);
    let composite = config
        .replace(
            r#"fields=[{name="id",type="int",foreign_key={target_table="catalog"}}]"#,
            r#"fields=[{name="id",type="int"},{name="level",type="int"}]
[[structs.foreign_keys]]
name="ref"
fields=["id","level"]
target_table="catalog"
target_index="pk""#,
        )
        .replace(
            r#"indexes=[{name="pk",fields=["id"],unique=true}]
fields=[{name="id",type="int"}]"#,
            r#"indexes=[{name="pk",fields=["id","level"],unique=true}]
fields=[{name="id",type="int"},{name="level",type="int"}]"#,
        );
    fs::write(&project, composite).unwrap();
    fs::write(&items, valid.replace(":1", ":1,\"\"level\"\":5")).unwrap();
    fs::write(&catalog, "id,level\nID,Level\n1,5\n").unwrap();
    assert_eq!(build(root, &[]), 0);
    assert_eq!(build(root, &[]), 3);
    fs::write(&catalog, "id,level\nID,Level\n1,6\n").unwrap();
    command(root).assert().failure();
}

#[test]
fn multi_sheet_rebuild_checks_the_package_and_recovers_missing_outputs() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path();
    let book = root.join("sources.xlsx");
    let bytes = include_bytes!("../fixtures/xlsx/sources.xlsx");
    fs::write(&book, bytes).unwrap();
    fs::write(root.join("project.toml"),r#"
[project]
input="."
[[targets]]
name="client"
[[targets.exports]]
type="json"
output="out"
[[tables]]
name="items"
sources=[{provider="xlsx",path="sources.xlsx",sheet="物品",header_row=3,data_start_row=5}]
fields=[{name="id",type="int"},{name="name",type="string"},{name="enabled",type="bool"},{name="amount",type="float"},{name="computed",type="int"},{name="empty",type="string"}]
[[tables]]
name="other"
sources=[{provider="xlsx",path="sources.xlsx",sheet="override"}]
fields=[{name="id",type="int"},{name="name",type="string"}]
"#).unwrap();
    assert_eq!(build(root, &[]), 0);
    assert_eq!(build(root, &[]), 2);
    let output = root.join("out/other.json");
    let good = fs::read(&output).unwrap();
    assert!(String::from_utf8_lossy(&good).contains("updated"));
    fs::remove_file(&output).unwrap();
    assert_eq!(build(root, &[]), 1);
    assert_eq!(fs::read(&output).unwrap(), good);
    fs::write(&book, &bytes[..bytes.len() / 2]).unwrap();
    command(root).assert().failure();
    assert_eq!(fs::read(&output).unwrap(), good);
    fs::write(&book, bytes).unwrap();
    assert_eq!(build(root, &[]), 2);
}

#[test]
fn each_consumer_observes_its_own_index_and_invalid_changes_do_not_publish() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path();
    fs::write(
        root.join("project.toml"),
        r#"
[project]
input="."
[[targets]]
name="client"
[[targets.exports]]
type="json"
output="out"
[[tables]]
name="catalog"
sources=[{path="catalog.csv"}]
primary_index="by_id"
indexes=[{name="by_id", fields=["id"],unique=true},{name="by_code",fields=["code"],unique=true}]
fields=[{name="id",type="int"},{name="code",type="int"}]
[[tables]]
name="ids"
sources=[{path="ids.csv"}]
fields=[{name="id",type="int",foreign_key={target_table="catalog"}}]
[[tables]]
name="codes"
sources=[{path="codes.csv"}]
fields=[{name="code",type="int",foreign_key={target_table="catalog",target_index="by_code"}}]
"#,
    )
    .unwrap();
    let write =
        |s: &str| fs::write(root.join("catalog.csv"), format!("id,code\nID,C\n{s}\n")).unwrap();
    fs::write(root.join("ids.csv"), "id\nID\n1\n").unwrap();
    fs::write(root.join("codes.csv"), "code\nC\n10\n").unwrap();
    write("1,10\n2,20");
    assert_eq!(build(root, &[]), 0);
    assert_eq!(build(root, &[]), 3);
    write("1,10\n2,21");
    assert_eq!(build(root, &[]), 1);
    write("1,10\n3,21");
    assert_eq!(build(root, &[]), 1);
    let snapshot = || {
        ["catalog", "ids", "codes"].map(|n| fs::read(root.join(format!("out/{n}.json"))).unwrap())
    };
    let good = snapshot();
    for values in ["1,11\n3,21", "2,10\n3,21", "1,10\n3,10"] {
        write(values);
        command(root).assert().failure();
        assert_eq!(snapshot(), good);
    }
    write("1,10\n3,21");
    assert_eq!(build(root, &[]), 3);
}

#[test]
fn document_editions_refresh_on_table_changes_and_protect_external_edits() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path();
    let project = root.join("project.toml");
    let config = r#"[project]
name = "sample"
[[targets]]
name = "client"
[[targets.exports]]
type = "schema_doc"
format = "html"
output = "html"
[[targets.exports]]
type = "schema_doc"
name = "markdown_docs"
format = "markdown"
output = "md"
[[tables]]
name = "items"
sources = [{path = "items.csv"}]
fields = [{name = "id", type = "int", desc = "2026-12-30T00:00:00Z"}]
"#;
    fs::write(&project, config).unwrap();
    let run = |args: &[&str]| {
        command(root).args(args).assert().success();
        let trace: Value =
            serde_json::from_slice(&fs::read(root.join("trace.json")).unwrap()).unwrap();
        let stages = trace["stages"].as_array().unwrap();
        (
            stages.last().unwrap()["detail"].as_str().map(str::to_owned),
            stages.iter().any(|s| s["name"] == "publication_journal"),
        )
    };
    assert_eq!(run(&[]), (None, true));
    let index = root.join("html/index.html");
    let initial = fs::read(&index).unwrap();
    assert_eq!(run(&[]), (Some("reused_files=2".into()), false));
    assert_eq!(fs::read(&index).unwrap(), initial);
    assert_eq!(run(&["--dry-run"]), (None, false));
    fs::write(
        &project,
        config.replace("2026-12-30T00:00:00Z", "updated description"),
    )
    .unwrap();
    assert_eq!(run(&[]), (None, true));
    for path in ["md/items.md", "html/items.html"] {
        assert!(
            fs::read_to_string(root.join(path))
                .unwrap()
                .contains("updated description")
        );
    }
    fs::remove_file(&index).unwrap();
    assert_eq!(run(&[]), (Some("reused_files=1".into()), true));
    fs::write(&index, b"external").unwrap();
    command(root).assert().failure();
    assert_eq!(fs::read(&index).unwrap(), b"external");
}

// A mixed build may omit a table only when neither target needs its rows.
#[test]
fn workbook_hits_follow_foreign_keys_and_each_consumer() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path();
    let mut config = String::from("[project]\ninput=\".\"\n");
    for name in ["client", "server"] {
        config.push_str(&format!(
            r#"
[[targets]]
name="{name}"
[[targets.exports]]
type="json"
output="{name}"
[[targets.exports]]
type="rust"
output="{name}"
file_name="tables"
"#
        ));
    }
    let bytes = include_bytes!("../fixtures/xlsx/single.xlsx");
    for (name, parent) in [
        ("parents", None),
        ("children", Some("parents")),
        ("leaves", Some("children")),
        ("others", None),
    ] {
        config.push_str(&format!(
            r#"
[[tables]]
name="{name}"
sources=[{{provider="xlsx",path="{name}.xlsx",sheet="only"}}]
primary_index="pk"
indexes=[{{name="pk",fields=["id"],unique=true,primary=true}}]
[[tables.fields]]
name="id"
type="int"
required=true
"#
        ));
        if let Some(key) = parent {
            config.push_str(&format!(
                "foreign_key={{target_table=\"{key}\",target_index=\"pk\"}}\n"
            ));
        }
        fs::write(root.join(format!("{name}.xlsx")), bytes).unwrap();
    }
    let project = root.join("project.toml");
    fs::write(&project, &config).unwrap();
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
    let check = |n| {
        run().assert().success();
        let trace: Value =
            serde_json::from_slice(&fs::read(root.join("trace.json")).unwrap()).unwrap();
        let stage = trace["stages"]
            .as_array()
            .unwrap()
            .iter()
            .find(|s| s["name"] == "load_shared_sources")
            .unwrap();
        assert_eq!(stage["detail"], format!("workbooks=4, skipped_tables={n}"));
    };
    check(0);
    check(4);
    let output = root.join("server/leaves.json");
    let original = fs::read(&output).unwrap();
    fs::remove_file(&output).unwrap();
    check(1);
    assert_eq!(fs::read(&output).unwrap(), original);
    // Changing just the package comment invalidates the parent and direct
    // consumer. The leaf reads only the unchanged child table.
    let parent = root.join("parents.xlsx");
    let mut changed = bytes.to_vec();
    let n = changed.len();
    changed[n - 2] = 1;
    changed.push(b'x');
    fs::write(&parent, &changed).unwrap();
    check(2);
    check(4);
    let mtime = fs::metadata(&parent).unwrap().modified().unwrap();
    fs::write(&parent, vec![0; changed.len()]).unwrap();
    fs::File::options()
        .write(true)
        .open(&parent)
        .unwrap()
        .set_modified(mtime)
        .unwrap();
    run().assert().failure();
    assert_eq!(fs::read(&output).unwrap(), original);
    // A valid replacement workbook with a different key must still reject
    // the unchanged referencing sheet, without installing the new parent.
    let published = root.join("server/parents.json");
    let before = fs::read(&published).unwrap();
    write_single(&parent, 2);
    run()
        .assert()
        .failure()
        .stderr(predicates::str::contains("children"));
    assert_eq!(fs::read(published).unwrap(), before);
    fs::write(&parent, changed).unwrap();
    check(4);
    fs::write(
        &project,
        config.replacen(
            "required=true",
            "required=true\nvalidators=[{kind=\"range\",min=2}]",
            1,
        ),
    )
    .unwrap();
    run().assert().failure();
    assert_eq!(fs::read(&output).unwrap(), original);
    fs::write(&project,config.replacen(
        "required=true","required=true\nvalidators=[{kind=\"range\",min=2,severity=\"warning\",message=\"keep warning\"}]",1)).unwrap();
    check(0);
    check(3);
    run()
        .assert()
        .success()
        .stderr(predicates::str::contains("keep warning"));
    fs::write(&project, config).unwrap();
    check(0);
    check(4);
    fs::write(&output, vec![b'x'; original.len()]).unwrap();
    run().assert().failure();
    assert_eq!(fs::read(output).unwrap(), vec![b'x'; original.len()]);
}

fn write_single(parent: &Path, id: u32) {
    use std::io::{Cursor, Read, Write};
    let mut input =
        zip::ZipArchive::new(Cursor::new(include_bytes!("../fixtures/xlsx/single.xlsx"))).unwrap();
    let mut out = zip::ZipWriter::new(fs::File::create(parent).unwrap());
    for i in 0..input.len() {
        let mut item = input.by_index(i).unwrap();
        out.start_file(
            item.name().unwrap().as_ref(),
            zip::write::SimpleFileOptions::default(),
        )
        .unwrap();
        if item.name().unwrap().as_ref() == "xl/worksheets/sheet1.xml" {
            let mut sheet = String::new();
            item.read_to_string(&mut sheet).unwrap();
            out.write_all(
                sheet
                    .replace("<v>1</v>", &format!("<v>{id}</v>"))
                    .as_bytes(),
            )
            .unwrap();
        } else {
            std::io::copy(&mut item, &mut out).unwrap();
        }
    }
    out.finish().unwrap();
}

#[test]
fn indexed_fragments_keep_merge_validation_and_publication_in_sync() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path();
    let mut project = String::from(
        r#"
[project]
input="."
[[tables]]
name="items"
polymorphic=true
primary_index="pk"
indexes=[{name="pk",fields=["id"],unique=true,primary=true}]
sources=[{provider="xlsx",path="a.xlsx",sheet="only",fragments=[]},
{provider="xlsx",path="b.xlsx",sheet="only",fragments=["extra"]}]
fields=[{name="id",type="int",required=true}]
[[tables.fragments]]
name="extra"
fields=[{name="comment",type="string"}]
[[tables]]
name="links"
sources=[{provider="xlsx",path="links.xlsx",sheet="only"}]
fields=[{name="id",type="int",required=true,foreign_key={target_table="items",target_index="pk"}}]
"#,
    );
    for target in ["client", "server"] {
        project.push_str(&format!(
            r#"
[[targets]]
name="{target}"
[[targets.exports]]
type="json"
output="{target}"
[[targets.exports]]
type="rust"
output="{target}"
file_name="tables"
"#
        ));
    }
    fs::write(root.join("project.toml"), project).unwrap();
    let first = root.join("a.xlsx");
    let second = root.join("b.xlsx");
    write_single(&root.join("links.xlsx"), 2);
    write_single(&first, 1);
    write_single(&second, 2);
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
    let check = |hits| {
        run().assert().success();
        let trace: Value =
            serde_json::from_slice(&fs::read(root.join("trace.json")).unwrap()).unwrap();
        let total = trace["total_duration_us"].as_u64().unwrap();
        assert_eq!(trace["total_duration_ms"], total / 1000);
        let stages = trace["stages"].as_array().unwrap();
        for s in stages {
            let start = s["started_at_us"].as_u64().unwrap();
            let duration = s["duration_us"].as_u64().unwrap();
            assert_eq!(s["started_at_ms"], start / 1000);
            assert_eq!(s["duration_ms"], duration / 1000);
            assert!(start + duration <= total);
        }
        let duration = |name: &str| {
            stages.iter().find(|s| s["name"] == name).unwrap()["duration_us"]
                .as_u64()
                .unwrap()
        };
        let children = duration("publication_inputs")
            + duration("publication_inspect")
            + duration("publication_records");
        assert!(duration("publication_diff") >= children);
        assert!(duration("finish_artifacts") >= duration("publication_diff"));
        let load = stages
            .iter()
            .find(|s| s["name"] == "load_shared_sources")
            .unwrap();
        if hits == 1 {
            assert!(
                load["detail"]
                    .as_str()
                    .unwrap()
                    .contains("reused_dependencies=1"),
                "{load}"
            );
        }
        assert!(
            load["detail"]
                .as_str()
                .unwrap()
                .ends_with(&format!("reused_fragments={hits}")),
            "{load}"
        );
    };
    check(0);
    write_single(&first, 3);
    check(1);
    let path = root.join("client/items.json");
    let expected = fs::read(&path).unwrap();
    assert_eq!(expected, fs::read(root.join("server/items.json")).unwrap());
    write_single(&first, 2);
    run()
        .assert()
        .failure()
        .stderr(predicates::str::contains("duplicate"));
    assert_eq!(fs::read(&path).unwrap(), expected);
    // Changing the indexed input must invalidate it even when the old rows
    // would have hidden the duplicate.
    write_single(&first, 3);
    write_single(&second, 3);
    run().assert().failure();
    assert_eq!(fs::read(&path).unwrap(), expected);
    // Changing a key must revalidate a consumer even when its raw rows
    // were reconstructed from a previously successful source index.
    write_single(&second, 4);
    run()
        .assert()
        .failure()
        .stderr(predicates::str::contains("links"));
    assert_eq!(fs::read(&path).unwrap(), expected);
    write_single(&second, 2);
    let hint = fs::read_dir(root.join(".configforge"))
        .unwrap()
        .flatten()
        .find(|e| {
            e.file_name().to_string_lossy().starts_with("reuse-")
                && fs::read_to_string(e.path()).unwrap().contains("XLSX1 ")
        })
        .unwrap()
        .path();
    let text = fs::read_to_string(&hint).unwrap();
    assert!(text.contains("spans"));
    fs::write(&hint, text.replace("spans", "other")).unwrap();
    fs::remove_file(&path).unwrap();
    check(0);
    assert_eq!(fs::read(&path).unwrap(), expected);
}
