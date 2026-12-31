// SPDX-License-Identifier: Apache-2.0
use std::{
    fs,
    path::Path,
    process::{Command, Output},
};

const PROJECT: &str = include_str!("fixtures/angelscript/ConfigForge.toml");

fn run(root: &Path, project: &str, args: &[&str]) -> Output {
    fs::write(root.join("ConfigForge.toml"), project).unwrap();
    Command::new(env!("CARGO_BIN_EXE_config-forge"))
        .current_dir(root)
        .args(["--project", "ConfigForge.toml"])
        .args(args)
        .output()
        .unwrap()
}

#[test]
fn profiles_need_no_source_files_or_engine() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path();
    let args = ["--target", "script", "--target", "sdk"];
    let preview = run(root, PROJECT, &[&args[..], &["--dry-run"]].concat());
    assert!(preview.status.success(), "{preview:?}");
    assert!(!root.join("Script/Tables.as").exists());
    let built = run(root, PROJECT, &args);
    assert!(built.status.success(), "{built:?}");
    for (dir, record, container) in [
        ("Script", "struct FItemsRow", "TArray<FItemsRow>"),
        ("Sdk", "class FItemsRow", "array<FItemsRow>"),
    ] {
        let text = fs::read_to_string(root.join(dir).join("Tables.as")).unwrap();
        assert_eq!(text.contains("bool LoadJson("), dir == "Sdk");
        for piece in [
            record,
            container,
            "uint Id;",
            "int64 Price;",
            "TryGetById(uint Key0, FItemsRow&out Item)",
        ] {
            assert!(text.contains(piece), "{text}");
        }
    }
    assert!(!root.join("Content").exists());
    let again = run(root, PROJECT, &args);
    assert!(
        again.status.success() && String::from_utf8_lossy(&again.stdout).contains("unchanged=2"),
        "{again:?}"
    );
}

#[test]
fn rejects_unknown_profiles_and_symbol_collisions_before_publication() {
    let tmp = tempfile::tempdir().unwrap();
    for project in [
        PROJECT.replace("profile = \"sdk\"", "profile = \"typo\""),
        format!("{PROJECT}\ntype_name_prefix='bad-prefix'"),
        format!("{PROJECT}\nunknown=true"),
        PROJECT.replace("name = \"price\"", "name = \"Name\""),
        PROJECT.replace("file_name = \"Tables\"", "file_name = \"Tables.cpp\""),
    ] {
        let output = run(
            tmp.path(),
            &project,
            &["--target", "sdk", "--diagnostic-format", "json"],
        );
        assert!(
            !output.status.success()
                && String::from_utf8_lossy(&output.stderr).contains("CF_GENERATOR_INVALID_OPTION"),
            "{output:?}"
        );
        assert!(!tmp.path().join("Sdk/Tables.as").exists());
    }
}

#[test]
fn projects_fields_and_uses_presence_for_optional_keys() {
    let tmp = tempfile::tempdir().unwrap();
    let project = format!("{PROJECT}\ntype_name_prefix='Demo'").replace(
        "[[tables.indexes]]",
        r#"[[tables.fields]]
name = "secret"
type = "string"
export_when = {any=["server"]}
[[tables.fields]]
name = "code"
type = "uint64"
required = false
[[tables.indexes]]
name = "by_pair"
fields = ["id","code"]
unique = true
[[tables.indexes]]"#,
    );
    let out = run(tmp.path(), &project, &["--target", "sdk"]);
    assert!(out.status.success(), "{out:?}");
    let text = fs::read_to_string(tmp.path().join("Sdk/Tables.as")).unwrap();
    assert!(!text.contains("Secret"));
    assert!(text.contains("class FDemoGameData"));
    assert!(text.contains("namespace CFDemoJson"));
    assert!(text.contains("class FDemoItemsRow"));
    assert!(text.contains("TryGetByPair(uint Key0, uint64 Key1"));
    assert!(text.contains("FindByPair(HashByPair(Key0, Key1), Key0, Key1)"));
    assert!(text.contains("bool UseByPair = Row.HasCode"));
}

#[test]
fn doctor_uses_the_selected_backend_profile() {
    let tmp = tempfile::tempdir().unwrap();
    fs::write(tmp.path().join("ConfigForge.toml"), PROJECT).unwrap();
    for (target, scope, expected) in [
        ("sdk", "runtime", "asrun"),
        ("script", "runtime", "Unreal AngelScript"),
        ("script", "export", "0 failed"),
    ] {
        let result = Command::new(env!("CARGO_BIN_EXE_config-forge"))
            .current_dir(tmp.path())
            .args([
                "doctor",
                "--project",
                "ConfigForge.toml",
                "--target",
                target,
                "--scope",
                scope,
            ])
            .output()
            .unwrap();
        let report = format!(
            "{}{}",
            String::from_utf8_lossy(&result.stdout),
            String::from_utf8_lossy(&result.stderr)
        );
        assert!(report.contains(expected), "{report}");
        if scope == "export" {
            assert!(result.status.success());
        }
    }
}

#[test]
fn sdk_supports_plain_groups_and_forward_relations_under_strict_policy() {
    let tmp = tempfile::tempdir().unwrap();
    let project = PROJECT
        .replace(
            "[[tables.indexes]]",
            r#"[[tables.fields]]
name = "parent"
type = "uint32"
required = false
foreign_key = { name = "parent", target_table = "items", allow_empty = true }
[[tables.indexes]]
name = "by_price"
fields = ["price"]
[[tables.indexes]]"#,
        )
        .replace(
            "file_name = \"Tables\"",
            r#"file_name = "Tables"
policies = { unsupported_index = "error", unsupported_relation = "error" }"#,
        );
    let out = run(tmp.path(), &project, &["--target", "sdk"]);
    assert!(out.status.success(), "{out:?}");
    let text = fs::read_to_string(tmp.path().join("Sdk/Tables.as")).unwrap();
    assert!(text.contains("GetByPrice(int64 Key0)"));
    assert!(text.contains("TryResolveItemsParent"));
    let out = run(tmp.path(), &project, &["--target", "script"]);
    assert!(!out.status.success());
}
