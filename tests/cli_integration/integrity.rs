// Copyright (c) 2026 ConfigForge contributors
// SPDX-License-Identifier: Apache-2.0

use assert_cmd::Command;
use serde_json::Value;
use std::{fs, path::Path};

const META: &str = r#"
[[tables]]
name = "items"
sources = [{ path = "items.csv" }]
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
fn protects_inputs_and_trace_in_all_write_modes() {
    for mode in [
        &["--write-mode", "direct"][..],
        &["--write-mode", "temp-commit"],
        &["--dry-run"],
    ] {
        for path in ["items.csv", "meta.toml", "project.toml", "out/items.json"] {
            for trace in [false, true] {
                let tmp = tempfile::tempdir().unwrap();
                let root = tmp.path();
                project(root, META, "id\nID\n1\n");
                fs::create_dir(root.join("out")).unwrap();
                fs::write(root.join("out/items.json"), "previous").unwrap();
                let before = fs::read(root.join(path)).unwrap();
                let mut cmd = run(root);
                cmd.args(mode);
                if trace {
                    cmd.args(["--trace-tasks", path]);
                } else {
                    cmd.args(["--report", "json", "--report-output", path]);
                }
                let error = failure(&mut cmd);
                assert!(
                    error["diagnostics"][0]["code"]
                        .as_str()
                        .unwrap()
                        .contains("COLLISION"),
                    "{error}"
                );
                assert_eq!(fs::read(root.join(path)).unwrap(), before);
                assert_eq!(
                    fs::read_to_string(root.join("out/items.json")).unwrap(),
                    "previous"
                );
            }
        }
    }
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
fn protects_inactive_sources_imports_and_aliased_inputs() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path();
    let meta = META
        .replace(
            "sources = [{ path = \"items.csv\" }]",
            r#"sources = [{ path = "items.csv" }]
        override_sources = [{path="patch.csv", export_when={any=["server"]}}]"#,
        )
        .replace("unique = true", "unique = true\nprimary = true");
    project(root, &meta, "id\nID\n1\n");
    fs::write(root.join("patch.csv"), "preserve").unwrap();
    fs::hard_link(root.join("items.csv"), root.join("alias.csv")).unwrap();
    let mut paths = vec!["patch.csv"];
    if cfg!(unix) {
        paths.push("alias.csv");
    }
    #[cfg(unix)]
    {
        std::os::unix::fs::symlink("items.csv", root.join("linked.csv")).unwrap();
        paths.push("linked.csv");
    }
    for path in paths {
        let errors = failure(run(root).args(["--report", "json", "--report-output", path]));
        assert!(
            errors["diagnostics"][0]["code"]
                .as_str()
                .unwrap()
                .contains("COLLISION"),
            "{errors}"
        );
    }
    assert_eq!(
        fs::read_to_string(root.join("patch.csv")).unwrap(),
        "preserve"
    );
    assert_eq!(
        fs::read_to_string(root.join("items.csv")).unwrap(),
        "id\nID\n1\n"
    );
    assert!(!root.join("out").exists());
}

#[test]
fn early_failure_trace_never_truncates_project() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path();
    fs::write(root.join("project.toml"), "broken = [").unwrap();
    failure(run(root).args(["--trace-tasks", "project.toml"]));
    assert_eq!(
        fs::read_to_string(root.join("project.toml")).unwrap(),
        "broken = ["
    );
}

#[test]
fn trace_must_not_occupy_a_planned_output_directory() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path();
    project(root, META, "id\nID\n1\n");
    let errors = failure(run(root).args(["--trace-tasks", "out"]));
    assert_eq!(
        errors["diagnostics"][0]["code"],
        "CF_ARTIFACT_PATH_COLLISION"
    );
    assert!(!root.join("out").exists());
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

#[test]
fn meta_failure_before_reservation_can_still_create_an_independent_trace() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path();
    project(
        root,
        &META.replace("\"int\"", "\"UnknownType\""),
        "id\nID\n1\n",
    );
    failure(run(root).args(["--trace-tasks", "trace.json"]));
    let trace: Value = serde_json::from_slice(&fs::read(root.join("trace.json")).unwrap()).unwrap();
    assert_eq!(trace["target"], "client");
    assert_eq!(
        trace["stages"].as_array().unwrap().last().unwrap()["status"],
        "failed"
    );
}

#[test]
fn default_publication_is_isolated_incremental_and_prunes_only_owned_files() {
    use std::time::{Duration, UNIX_EPOCH};
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path();
    project(root, META, "id\nID\n1\n");
    run(root).arg("--dry-run").assert().success();
    assert!(!root.join(".configforge").exists());

    let staging = root.join(".configforge/staging");
    fs::create_dir_all(staging.join("build-unrelated/files/out")).unwrap();
    let unrelated = staging.join("build-unrelated/files/out/residue.json");
    fs::write(&unrelated, "unrelated").unwrap();
    let old = root.join("out/items.json");
    let custom = root.join("out/notes.txt");
    run(root)
        .assert()
        .success()
        .stdout(predicates::str::contains("temp-commit added=1"));
    assert!(!root.join("out/residue.json").exists());
    fs::write(&custom, "notes").unwrap();
    fs::File::options()
        .write(true)
        .open(&old)
        .unwrap()
        .set_modified(UNIX_EPOCH + Duration::from_secs(1_600_000_000))
        .unwrap();
    let time = old.metadata().unwrap().modified().unwrap();
    run(root)
        .assert()
        .success()
        .stdout(predicates::str::contains("unchanged=1"));
    assert_eq!(old.metadata().unwrap().modified().unwrap(), time);

    let before = fs::read(&old).unwrap();
    project(root, META, "id\nID\n2\n");
    run(root)
        .assert()
        .success()
        .stdout(predicates::str::contains("updated=1"));
    assert_ne!(fs::read(&old).unwrap(), before);
    fs::remove_file(&old).unwrap();
    run(root)
        .assert()
        .success()
        .stdout(predicates::str::contains("added=1"));

    let extra = META.replacen("items", "bonus", 1);
    project(root, &format!("{META}\n{extra}"), "id\nID\n2\n");
    run(root)
        .assert()
        .success()
        .stdout(predicates::str::contains("added=1 updated=0 unchanged=1"));
    project(root, &extra, "id\nID\n2\n");
    run(root)
        .assert()
        .success()
        .stdout(predicates::str::contains("removed=1"));
    assert!(!old.exists());
    assert!(root.join("out/bonus.json").is_file());
    assert_eq!(fs::read_to_string(custom).unwrap(), "notes");
    assert_eq!(fs::read_to_string(unrelated).unwrap(), "unrelated");
    assert_eq!(fs::read_dir(staging).unwrap().count(), 1);
}

#[test]
fn publication_conflicts_preserve_entire_target_and_explicit_direct_can_adopt() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path();
    let old = root.join("out/items.json");
    project(root, META, "id\nID\n1\n");
    fs::create_dir(root.join("out")).unwrap();
    fs::write(&old, "manual").unwrap();
    assert!(
        failure(&mut run(root))["message"]
            .as_str()
            .unwrap()
            .contains("unmanaged")
    );
    assert_eq!(fs::read_to_string(&old).unwrap(), "manual");
    run(root)
        .args(["--write-mode", "direct"])
        .assert()
        .success();
    assert_ne!(fs::read_to_string(&old).unwrap(), "manual");
    let generated = fs::read(&old).unwrap();
    fs::write(&old, "edited").unwrap();
    let renamed = META.replacen("items", "bonus", 1);
    for meta in [META, &renamed] {
        project(root, meta, "id\nID\n2\n");
        failure(&mut run(root));
        assert_eq!(fs::read_to_string(&old).unwrap(), "edited");
        assert!(!root.join("out/bonus.json").exists());
    }
    fs::write(&old, &generated).unwrap();
    for args in [
        &["--trace-tasks", "out/items.json"][..],
        &["--report", "json", "--report-output", "out/items.json"],
        &["--trace-tasks", ".configforge/pending.json"],
        &[
            "--report",
            "json",
            "--report-output",
            ".configforge/publish.lock",
        ],
    ] {
        failure(run(root).args(args));
        assert_eq!(fs::read(&old).unwrap(), generated);
    }
    project(root, META, "id\nID\n1\n");
    let config = root.join("project.toml");
    fs::write(
        &config,
        fs::read_to_string(&config)
            .unwrap()
            .replace("client", "server"),
    )
    .unwrap();
    let mut cmd = Command::cargo_bin("config-forge").unwrap();
    cmd.current_dir(root)
        .args(["--project", "project.toml", "--target", "server"])
        .assert()
        .failure();
    assert_eq!(fs::read(old).unwrap(), generated);
}

#[test]
fn invalid_rebuild_updates_only_diagnostics_and_keeps_manifest() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path();
    project(root, META, "id\nID\n1\n");
    let args = [
        "--report",
        "json",
        "--report-output",
        "report.json",
        "--trace-tasks",
        "trace.json",
    ];
    run(root).args(args).assert().success();
    let manifest = fs::read_dir(root.join(".configforge/manifests"))
        .unwrap()
        .next()
        .unwrap()
        .unwrap()
        .path();
    let output = root.join("out/items.json");
    let before = (fs::read(&manifest).unwrap(), fs::read(&output).unwrap());
    project(root, META, "id\nID\n1\n1\n1\n");
    failure(run(root).args(args));
    let report: Value =
        serde_json::from_slice(&fs::read(root.join("report.json")).unwrap()).unwrap();
    assert_eq!(report["summary"]["error_count"], 2);
    assert_eq!(
        before,
        (fs::read(&manifest).unwrap(), fs::read(&output).unwrap())
    );
    assert_eq!(
        fs::read_dir(root.join(".configforge/staging"))
            .unwrap()
            .count(),
        0
    );
    fs::write(&manifest, b"broken").unwrap();
    project(root, META, "id\nID\n2\n");
    failure(&mut run(root));
    assert_eq!(fs::read(output).unwrap(), before.1);
}

#[test]
fn early_failure_cannot_create_a_false_recovery_journal() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path();
    fs::create_dir(root.join(".configforge")).unwrap();
    failure(run(root).args(["--trace-tasks", ".configforge/pending.json"]));
    assert!(!root.join(".configforge/pending.json").exists());
}

#[test]
fn trace_separates_normalization_validation_and_data_generation() {
    for (value, valid) in [("1", true), ("bad", false)] {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path();
        project(root, META, &format!("id\nID\n{value}\n"));
        let output = run(root)
            .args(["--trace-tasks", "trace.json"])
            .output()
            .unwrap();
        assert_eq!(output.status.success(), valid);
        let trace: Value =
            serde_json::from_slice(&fs::read(root.join("trace.json")).unwrap()).unwrap();
        let stages = trace["stages"].as_array().unwrap();
        let status = |name: &str| {
            stages
                .iter()
                .find(|s| s["name"] == name)
                .and_then(|s| s["status"].as_str())
        };
        let result = if valid { "succeeded" } else { "failed" };
        assert_eq!(status("run_exporters"), Some(result));
        assert_eq!(status("prepare_export_branches"), Some("succeeded"));
        assert_eq!(status("normalize_data"), Some("succeeded"));
        assert_eq!(status("validate_data"), Some(result));
        assert_eq!(
            status("generate_data_artifacts"),
            valid.then_some("succeeded")
        );
    }
}

#[test]
fn publication_conflicts_are_stable_across_worker_counts() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path();
    let other = META.replacen("items", "bonus", 1);
    project(root, &format!("{META}\n{other}"), "id\nID\n1\n");
    run(root).args(["--jobs", "4"]).assert().success();
    for name in ["items", "bonus"] {
        fs::write(root.join(format!("out/{name}.json")), "external").unwrap();
    }
    let serial = failure(run(root).arg("--serial"));
    let parallel = failure(run(root).args(["--jobs", "4"]));
    assert_eq!(serial, parallel);
    assert!(serial.to_string().contains("bonus.json"), "{serial}");
    for name in ["items", "bonus"] {
        assert_eq!(
            fs::read_to_string(root.join(format!("out/{name}.json"))).unwrap(),
            "external"
        );
    }
    assert!(!root.join(".configforge/pending.json").exists());
}
