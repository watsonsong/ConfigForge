// Copyright (c) 2026 ConfigForge contributors
// SPDX-License-Identifier: Apache-2.0

use config_forge::{
    ArtifactWriteMode, BuildOptions, ConfigFrontend, ConfigValue, FrontendDescriptor,
    FrontendRegistry, MetaModel, ProjectConfig, ProjectFragment, Result, SourceFile,
    build_target_with_registry,
};
use std::{
    fs,
    path::Path,
    sync::{
        Arc,
        atomic::{AtomicUsize, Ordering},
    },
};

/// A deliberately non-TOML file containing just a list of import paths.
#[derive(Default)]
struct Paths(Arc<AtomicUsize>);

impl ConfigFrontend for Paths {
    fn descriptor(&self) -> FrontendDescriptor {
        FrontendDescriptor {
            id: "paths",
            extensions: &["paths", "includes"],
        }
    }
    fn parse(&self, source: &SourceFile<'_>) -> Result<ProjectFragment> {
        self.0.fetch_add(1, Ordering::Relaxed);
        let mut result = ProjectFragment::default();
        result.config.imports = source.text().lines().map(Into::into).collect();
        Ok(result)
    }
    fn parse_meta(&self, source: &SourceFile<'_>) -> Result<MetaModel> {
        self.0.fetch_add(1, Ordering::Relaxed);
        Ok(MetaModel {
            enums: vec![config_forge::EnumMeta {
                name: source.text().to_owned(),
                desc: None,
                values: vec![config_forge::EnumValueMeta {
                    name: "Ready".into(),
                    desc: None,
                }],
            }],
            ..Default::default()
        })
    }
}

#[test]
fn external_frontend_loads_nested_project_and_builds_with_the_same_registry() {
    let temp = tempfile::tempdir().unwrap();
    let dir = temp.path();
    fs::create_dir(dir.join("parts")).unwrap();
    let root = dir.join("project.PATHS");
    fs::write(&root, "parts/settings.toml\nparts/shared.includes").unwrap();
    fs::write(
        dir.join("parts/settings.toml"),
        r#"
        imports = ["shared.includes"]
        [project]
        name = "mixed"
        [[targets]]
        name = "server"
        [[targets.exports]]
        type = "rust"
        output = "generated"
        file_name = "tables"
    "#,
    )
    .unwrap();
    fs::write(dir.join("parts/shared.includes"), "types.toml").unwrap();
    fs::write(
        dir.join("parts/types.toml"),
        "[[enums]]\nname='Mode'\n[[enums.values]]\nname='Ready'",
    )
    .unwrap();
    let mut registry = FrontendRegistry::default();
    let count = Arc::new(AtomicUsize::new(0));
    registry.register(Paths(count.clone())).unwrap();
    let project = ProjectConfig::from_path_with_registry(&root, &registry).unwrap();
    assert_eq!(count.load(Ordering::Relaxed), 2);
    assert_eq!(project.enums.len(), 1);
    assert_eq!(
        project.targets[0].exports[0].output,
        dir.canonicalize().unwrap().join("parts/generated")
    );
    build_target_with_registry(
        BuildOptions {
            project_path: &root,
            target_name: "server",
            extra_tags: &[],
            execution: Default::default(),
            artifact_write_mode: ArtifactWriteMode::TempCommit,
            validation_report: None,
        },
        &registry,
    )
    .unwrap();
    assert_eq!(count.load(Ordering::Relaxed), 4);
    assert!(
        fs::read_to_string(dir.join("parts/generated/tables.rs"))
            .unwrap()
            .contains("Mode")
    );
}

#[test]
fn standalone_meta_uses_registered_parser_and_retains_strict_toml_contract() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("file.includes");
    fs::write(&path, "Mode").unwrap();
    let mut registry = FrontendRegistry::default();
    registry.register(Paths::default()).unwrap();
    assert!(registry.register(Paths::default()).is_err());
    assert_eq!(
        MetaModel::from_paths_with_registry([&path], &registry)
            .unwrap()
            .enums[0]
            .name,
        "Mode"
    );
    let invalid = dir.path().join("bad.toml");
    fs::write(&invalid, "[project]").unwrap();
    assert!(matches!(
        MetaModel::from_path(invalid),
        Err(config_forge::ConfigForgeError::ParseMeta { .. })
    ));
}

#[test]
fn unknown_format_does_not_guess_from_content() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("file.unknown");
    fs::write(&path, "[project]").unwrap();
    let error =
        ProjectConfig::from_path_with_registry(&path, &FrontendRegistry::default()).unwrap_err();
    assert!(
        error
            .to_string()
            .contains("registered extensions: cfs, toml, yaml, yml")
    );
    assert_eq!(
        error.diagnostics()[0].location.source_path,
        Some(path.canonicalize().unwrap())
    );
}

#[test]
fn spans_count_characters_and_values_keep_toml_precision() {
    let text = "中文\r\n项 = 7";
    let source = SourceFile::new(Path::new("sample"), text);
    let pos = text.find('7').unwrap();
    let location = source.location(pos..pos + 1);
    assert_eq!(
        (location.source_row_number, location.source_column_number),
        (Some(2), Some(5))
    );
    assert_eq!(source.location(1..2).source_row_number, None);
    let meta = MetaModel::from_toml_str(
        r#"
        [[tables]]
        name = "rules"
        kind = "object"
        source = "data.csv"

        [[tables.fields]]
        name = "size"
        type = "int"
        default = 9007199254740993
        "#,
    )
    .unwrap();
    assert_eq!(
        meta.tables[0].fields[0].default,
        Some(ConfigValue::Integer(9007199254740993))
    );
}

#[test]
fn conflict_is_atomic_even_when_the_first_extension_is_available() {
    struct Conflict;
    impl ConfigFrontend for Conflict {
        fn descriptor(&self) -> FrontendDescriptor {
            FrontendDescriptor {
                id: "other",
                extensions: &["paths", "TOML"],
            }
        }
        fn parse(&self, _: &SourceFile<'_>) -> Result<ProjectFragment> {
            unreachable!()
        }
        fn parse_meta(&self, _: &SourceFile<'_>) -> Result<MetaModel> {
            unreachable!()
        }
    }
    let mut registry = FrontendRegistry::default();
    assert!(registry.register(Conflict).is_err());
    registry.register(Paths::default()).unwrap();
}

#[test]
fn arbitrary_filenames_require_opt_in() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join("root");
    let child = dir.path().join("schema.config");
    fs::write(&root, "imports = ['schema.config']").unwrap();
    fs::write(
        &child,
        "[[enums]]\nname='Mode'\n[[enums.values]]\nname='Ready'",
    )
    .unwrap();
    assert!(ProjectConfig::from_path(&root).is_err());
    assert!(MetaModel::from_path(&child).is_err());
    let registry = FrontendRegistry::default();
    let policy = config_forge::ProjectLoadPolicy {
        format: config_forge::FormatPolicy::AllowLegacyToml,
        ..Default::default()
    };
    let project = config_forge::ProjectLoader::new(&registry)
        .with_policy(policy)
        .load(root)
        .unwrap();
    let meta = MetaModel::from_paths_with_policy([child], &registry, policy).unwrap();
    assert_eq!(project.enums, meta.enums);
    assert_eq!(project.declaration_sources, meta.declaration_sources);
}

#[test]
fn legacy_export_options_preserve_nested_values_and_datetime() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("root.toml");
    fs::write(
        &path,
        r#"
        [[targets]]
        name = "test"
        [[targets.exports]]
        type = "custom"
        output = "out"
        settings = { date = 2026-01-01, nested = [false, 9007199254740993] }
    "#,
    )
    .unwrap();
    let project = ProjectConfig::from_path(&path).unwrap();
    let settings = &project.targets[0].exports[0].options["settings"];
    assert!(settings["date"].is_datetime());
    assert_eq!(settings["nested"][1].as_integer(), Some(9007199254740993));
}

#[test]
fn entry_order_is_independent_of_imports_and_deduplication() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join("root.toml");
    fs::write(
        &root,
        "imports=['a.toml','b.toml','./shared.toml']\n[project]\nname='root'",
    )
    .unwrap();
    fs::write(
        dir.path().join("shared.toml"),
        "[[enums]]\nname='Shared'\n[[enums.values]]\nname='Ready'",
    )
    .unwrap();
    fs::write(
        dir.path().join("a.toml"),
        r#"
        imports = ["shared.toml","b.toml"]
        [project]
        name = "a"
        [[tables]]
        name = "rules"
        kind = "object"
        source = "rules.csv"
        [[tables.fields]]
        name = "mode"
        type = "Mode"
    "#,
    )
    .unwrap();
    fs::write(
        dir.path().join("b.toml"),
        "imports=['shared.toml']\n[[enums]]\nname='Mode'\n[[enums.values]]\nname='Ready'",
    )
    .unwrap();
    let project = ProjectConfig::from_path(root).unwrap();
    assert_eq!(project.project.name.as_deref(), Some("root"));
    assert_eq!(
        project
            .enums
            .iter()
            .map(|e| e.name.as_str())
            .collect::<Vec<_>>(),
        ["Mode", "Shared"]
    );
    MetaModel {
        enums: project.enums,
        tables: project.tables,
        ..Default::default()
    }
    .finish_loading()
    .unwrap();
}

#[test]
fn fourth_format_cycle_works_in_every_project_command() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path();
    let root = dir.join("entry.paths");
    fs::write(&root, "settings.toml").unwrap();
    fs::write(
        dir.join("settings.toml"),
        r#"
imports=["types.yaml"]
[project]
input="data"
[[tables]]
name="items"
source="items.csv"
primary_index="by_id"
fields=[{name="id",type="int"}]
indexes=[{name="by_id",fields=["id"],unique=true}]
[[targets]]
name="server"
exports=[{type="json",output="out"}]
"#,
    )
    .unwrap();
    fs::create_dir(dir.join("data")).unwrap();
    fs::write(dir.join("data/items.csv"), "id\nID\n1\n").unwrap();
    fs::write(dir.join("types.yaml"), "imports: [other.cfs]").unwrap();
    fs::write(dir.join("other.cfs"), r#"import "entry.paths";"#).unwrap();
    let count = Arc::new(AtomicUsize::new(0));
    let mut registry = FrontendRegistry::default();
    registry.register(Paths(count.clone())).unwrap();
    assert!(registry.descriptors().any(|d| d.id == "paths"));
    for command in ["", "doctor", "snapshot", "refs"] {
        let mut args = vec!["config-forge"];
        match command {
            "" => {}
            "doctor" => args.extend(["doctor", "--scope", "export"]),
            "refs" => args.extend(["refs", "--table", "items", "--key", "1"]),
            _ => args.push(command),
        }
        args.extend([
            "--restrict-imports",
            "--target",
            "server",
            "--project",
            root.to_str().unwrap(),
        ]);
        assert!(
            config_forge::run_with_registry(
                &args.into_iter().map(Into::into).collect::<Vec<_>>(),
                &registry
            )
            .unwrap(),
            "{command}"
        );
    }
    assert_eq!(count.load(Ordering::Relaxed), 4);
}

#[test]
fn opaque_options_have_identical_keys_and_values() {
    let dir = tempfile::tempdir().unwrap();
    let mut targets = Vec::new();
    for (file, text) in [
        (
            "a.toml",
            r#"targets=[{name="server",exports=[{type="custom",output="Out","opt-1"=2,options={"x-y"=1,"a.b"=[true,"two"]}}]}]"#,
        ),
        (
            "a.yaml",
            r#"targets: {server: {exports: [{type: custom, output: Out, "opt-1": 2, options: {"x-y": 1, "a.b": [true, "two"]}}]}}"#,
        ),
        (
            "a.cfs",
            r#"target server { export custom { output = "Out"; "opt-1" = 2; options = { "x-y" = 1, "a.b" = [true, "two"] }; } }"#,
        ),
    ] {
        let path = dir.path().join(file);
        fs::write(&path, text).unwrap();
        targets.push(ProjectConfig::from_path(path).unwrap().targets);
    }
    assert_eq!(targets[0], targets[1]);
    assert_eq!(targets[0], targets[2]);
}

#[test]
fn reject_positional_objects() {
    let dir = tempfile::tempdir().unwrap();
    for (file, text) in [
        ("a.toml", r#"project=["a","Data","desc","copyright"]"#),
        ("a.yaml", "project: [a, Data, desc, copyright]"),
        (
            "a.yaml",
            "structs: {S: {fields: {a: {type: int, export_when: [[], [client], []]}}}}",
        ),
        ("a.toml", r#"targets=[["server",[],[]]]"#),
        ("a.cfs", r#"project = ["a","Data","desc","copyright"];"#),
    ] {
        let path = dir.path().join(file);
        fs::write(&path, text).unwrap();
        assert!(ProjectConfig::from_path(path).is_err(), "{text}");
    }
}

#[test]
fn strict_cli_rejects_unregistered_imports_in_all_operations() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path().join("entry.yaml");
    fs::write(&root, "imports: [settings.txt]").unwrap();
    fs::write(tmp.path().join("settings.txt"), "[project]\nname='legacy'").unwrap();
    assert!(ProjectConfig::from_path(&root).is_err());
    assert!(
        std::process::Command::new(env!("CARGO_BIN_EXE_config-forge"))
            .args(["inputs", "--json", "--allow-legacy-toml", "--project"])
            .arg(&root)
            .output()
            .unwrap()
            .status
            .success()
    );
    fs::write(tmp.path().join("settings.txt"), [255]).unwrap();
    for args in [
        vec![],
        vec!["doctor"],
        vec!["snapshot"],
        vec!["refs", "--table", "items", "--key", "1"],
    ] {
        let out = std::process::Command::new(env!("CARGO_BIN_EXE_config-forge"))
            .args(args)
            .args(["--isolate-inputs", "--target", "server", "--project"])
            .arg(&root)
            .output()
            .unwrap();
        let msg = String::from_utf8_lossy(&out.stderr);
        assert!(
            !out.status.success()
                && msg.contains("unknown configuration format")
                && msg.contains("entry.yaml")
                && msg.contains("settings.txt"),
            "{msg}"
        );
    }
}

#[test]
fn legacy_mode_never_retries_a_registered_parser_as_toml() {
    let tmp = tempfile::tempdir().unwrap();
    let registry = FrontendRegistry::default();
    for ext in ["yaml", "cfs"] {
        let path = tmp.path().join(format!("root.{ext}"));
        fs::write(&path, "[project]\nname='legacy'").unwrap();
        assert!(
            config_forge::ProjectLoader::new(&registry)
                .allow_legacy_toml()
                .load(path)
                .is_err()
        );
    }
}

#[test]
fn doctor_and_build_reject_sources_outside_data() {
    let tmp = tempfile::tempdir().unwrap();
    fs::create_dir(tmp.path().join("Data")).unwrap();
    fs::write(tmp.path().join("outside.csv"), "id\nint\n1\n").unwrap();
    let root = tmp.path().join("ConfigForge.toml");
    fs::write(
        &root,
        r#"
[project]
input='Data'
[[tables]]
name='items'
source='../outside.csv'
fields=[{name='id',type='int'}]
[[targets]]
name='server'
exports=[{type='json',output='Out'}]
"#,
    )
    .unwrap();
    for args in [vec![], vec!["doctor", "--scope", "export"]] {
        let out = std::process::Command::new(env!("CARGO_BIN_EXE_config-forge"))
            .args(args)
            .args(["--isolate-inputs", "--target", "server", "--project"])
            .arg(&root)
            .output()
            .unwrap();
        let msg = String::from_utf8_lossy(&out.stderr);
        assert!(
            !out.status.success() && msg.contains("escapes data root"),
            "{msg}"
        );
    }
}
