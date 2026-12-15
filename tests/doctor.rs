// Copyright (c) 2026 ConfigForge contributors
// SPDX-License-Identifier: Apache-2.0

use serde_json::Value;
use std::{fs, process::Command};

fn doctor() -> Command {
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_config-forge"));
    cmd.args(["doctor", "--diagnostic-format", "json"])
        .env("PATH", "");
    cmd
}

fn result(cmd: &mut Command, code: i32) -> Value {
    let out = cmd.output().unwrap();
    assert_eq!(out.status.code(), Some(code), "{out:?}");
    serde_json::from_slice(if code == 0 { &out.stdout } else { &out.stderr }).unwrap()
}

#[test]
fn follows_nested_imports_without_probing_unselected_tools() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path();
    fs::write(root.join("项目 文件.toml"), "imports=['sub/targets.toml']").unwrap();
    fs::create_dir(root.join("sub")).unwrap();
    fs::write(
        root.join("sub/targets.toml"),
        r#"
imports=["meta.toml"]
[[targets]]
name="docs"
[[targets.exports]]
type="schema_doc"
output="docs"
[[targets]]
name="game"
[[targets.exports]]
type="lua"
output="lua_out"
"#,
    )
    .unwrap();
    fs::write(
        root.join("sub/meta.toml"),
        r#"
[project]
input="."
[[tables]]
name="items"
kind="collection"
source="items.csv"
primary_index="by_id"
[[tables.fields]]
name="id"
type="int"
[[tables.indexes]]
name="by_id"
fields=["id"]
unique=true
primary=true
"#,
    )
    .unwrap();
    let run = |args: &[&str], code| {
        result(
            doctor()
                .current_dir(root)
                .args(["--project", "项目 文件.toml"])
                .args(args),
            code,
        )
    };
    let docs = run(&["--target", "docs"], 0);
    assert!(!docs.to_string().contains("lua"));
    let missing = run(&["--all-targets", "--scope", "export"], 1);
    assert!(missing.to_string().contains("items.csv"));
    fs::write(root.join("sub/items.csv"), "id\n1\n").unwrap();
    run(&["--all-targets", "--scope", "export"], 0);
    let game = run(&["--target", "game"], 1);
    assert_eq!(game["diagnostics"][0]["source"], "lua");
    assert_eq!(game["diagnostics"].as_array().unwrap().len(), 1);
    assert!(!root.join("sub/lua_out").exists());
    assert!(!root.join("sub/docs").exists());
    fs::write(root.join("sub/meta.toml"), "imports=['targets.toml']").unwrap();
    assert!(
        run(&["--target", "docs"], 1)
            .to_string()
            .contains("Circular import")
    );
    fs::write(root.join("sub/meta.toml"), "imports=['missing.toml']").unwrap();
    assert!(
        run(&["--target", "docs"], 1)
            .to_string()
            .contains("missing.toml")
    );
}

#[test]
fn selects_only_dotnet_and_requires_unambiguous_targets() {
    let mut cmd = doctor();
    cmd.current_dir("tests/fixtures/standard_project");
    let error = result(&mut cmd, 1);
    assert!(error.to_string().contains("server_dotnet"));
    let report = result(cmd.args(["--target", "server_dotnet"]), 1);
    assert_eq!(report["diagnostics"][0]["source"], "dotnet");
    assert!(!report.to_string().contains("lua"));
    result(cmd.arg("--all-targets"), 2);
}

#[test]
fn selects_only_target_without_requiring_input() {
    let tmp = tempfile::tempdir().unwrap();
    fs::write(
        tmp.path().join("ConfigForge.toml"),
        r#"
[[targets]]
name="docs"
[[targets.exports]]
type="schema_doc"
output="out"
"#,
    )
    .unwrap();
    let report = result(
        doctor().current_dir(tmp.path()).args(["--tag", "mobile"]),
        0,
    );
    assert_eq!(report["checks"][1]["target"], "docs");
}

#[test]
fn only_checks_active_override_sources() {
    let mut cmd = doctor();
    cmd.current_dir("tests/fixtures/standard_project")
        .args(["--target", "client", "--scope", "export"]);
    assert!(!result(&mut cmd, 0).to_string().contains("materials_s1.csv"));
    assert!(
        result(cmd.args(["--tag", "s1"]), 0)
            .to_string()
            .contains("materials_s1.csv")
    );
}

#[cfg(unix)]
#[test]
fn checks_selected_sdk_and_runtime_from_the_project_directory() {
    use std::os::unix::fs::PermissionsExt;
    let dir = tempfile::tempdir().unwrap();
    let dotnet = dir.path().join("dotnet");
    let run = |version: &str, runtime: &str, code| {
        fs::write(
            &dotnet,
            format!(
                r#"#!/bin/sh
test -f ConfigForge.toml || exit 2
case "$1" in
  --version) echo '{version}' ;;
  --list-runtimes) echo 'Microsoft.NETCore.App {runtime} [/shared]' ;;
  *) exit 3 ;;
esac
"#
            ),
        )
        .unwrap();
        fs::set_permissions(&dotnet, fs::Permissions::from_mode(0o755)).unwrap();
        result(
            doctor().env("PATH", dir.path()).args([
                "--project",
                "tests/fixtures/standard_project/ConfigForge.toml",
                "--target",
                "server_dotnet",
            ]),
            code,
        )
    };
    assert!(
        run("7.0.102", "8.0.0", 1)
            .to_string()
            .contains("selected SDK 7")
    );
    assert!(
        run("9.0.200", "9.0.0", 1)
            .to_string()
            .contains("missing Microsoft.NETCore.App 8")
    );
    run("8.0.428", "8.0.0", 0);
}
