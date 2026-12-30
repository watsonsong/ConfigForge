// Copyright (c) 2026 ConfigForge contributors
// SPDX-License-Identifier: Apache-2.0

use config_forge::{MetaModel, ProjectConfig};
use std::fs;

const MODE: &str = "[[enums]]\nname='Mode'\n[[enums.values]]\nname='On'";
const USE_MODE: &str =
    "[[structs]]\nname='Options'\n[[structs.fields]]\nname='states'\ntype='Mode[]'";

#[test]
fn siblings_and_transitive_imports_are_not_visible_in_either_loader() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path().join("root.toml");
    let a = temp.path().join("a.toml");
    let b = temp.path().join("b.toml");
    let c = temp.path().join("c.toml");
    fs::write(&root, "imports=['a.toml','b.toml','c.toml']").unwrap();
    fs::write(&b, "imports=['a.toml','c.toml']").unwrap();
    fs::write(&c, MODE).unwrap();
    for imports in ["[]", "['b.toml']"] {
        fs::write(&a, format!("imports={imports}\n{USE_MODE}")).unwrap();
        for error in [
            ProjectConfig::from_path(&root).unwrap_err(),
            MetaModel::from_path(&root).unwrap_err(),
            MetaModel::from_paths([&a, &b, &c]).unwrap_err(),
        ] {
            let d = &error.diagnostics()[0];
            assert!(d.message.contains("Mode"));
            assert_eq!(d.location.source_path, Some(a.canonicalize().unwrap()));
            assert_eq!(d.location.source_row_number, Some(6));
            assert!(d.hint.as_ref().unwrap().contains("c.toml"));
            assert_eq!(
                d.related_locations[0].source_path,
                Some(c.canonicalize().unwrap())
            );
        }
    }
    fs::write(&a, format!("imports=['b.toml','./c.toml']\n{USE_MODE}")).unwrap();
    assert_eq!(MetaModel::from_path(&root).unwrap().enums.len(), 1);
    assert_eq!(ProjectConfig::from_path(&root).unwrap().enums.len(), 1);
}

#[test]
fn cyclic_files_can_share_names_but_not_recursive_inline_structures() {
    let temp = tempfile::tempdir().unwrap();
    let a = temp.path().join("a.toml");
    let b = temp.path().join("b.toml");
    fs::write(&a,format!("imports=['b.toml','a.toml']\n{MODE}\n[[structs]]\nname='Wrapper'\n[[structs.fields]]\nname='options'\ntype='Options'")).unwrap();
    fs::write(&b, format!("imports=['a.toml']\n{USE_MODE}")).unwrap();
    assert_eq!(MetaModel::from_path(&a).unwrap().structs.len(), 2);
    fs::write(
        &b,
        format!(
            "imports=['a.toml']\n{}",
            USE_MODE.replace("Mode[]", "Wrapper")
        ),
    )
    .unwrap();
    let err = MetaModel::from_path(a).unwrap_err();
    assert!(matches!(
        err,
        config_forge::ConfigForgeError::MetaValidation(_)
    ));
}

#[test]
fn nested_type_references_belong_to_their_declaring_module() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path().join("root.toml");
    fs::write(temp.path().join("mode.toml"), MODE).unwrap();
    fs::write(
        temp.path().join("options.toml"),
        format!("imports=['mode.toml']\n{USE_MODE}"),
    )
    .unwrap();
    fs::write(&root,"imports=['options.toml']\n[[tables]]\nname='settings'\nkind='object'\nsources=[{path='settings.csv'}]\n[[tables.fields]]\nname='options'\ntype='Options'").unwrap();
    MetaModel::from_path(root).unwrap();
}

#[test]
fn checks_asset_inheritance_fragment_fields_conditional_keys_and_table_rules() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path().join("root.toml");
    fs::write(&root, "imports=['declarations.toml','users.toml']").unwrap();
    fs::write(
        temp.path().join("declarations.toml"),
        format!(
            "{MODE}\n[[asset_kinds]]\nname='base'\n[[tables]]\nname='items'\nsources=[{{path='items.csv'}}]"
        ),
    )
    .unwrap();
    let users = temp.path().join("users.toml");
    let text = r#"
[[asset_kinds]]
name='child'
extends='base'
[[tables]]
name='shop'
sources = [{ path = 'shop.csv' }]
[[tables.fragments]]
name='price'
[[tables.fragments.fields]]
name='mode'
type='Mode'
[[tables.fields]]
name='id'
type='int'
foreign_key={target_table='items'}
[[tables.validators]]
kind='foreign_key'
cases=[{value=1,target_table='items'}]
[[tables.foreign_keys]]
name="product"
fields=['id']
target_table='items'
"#;
    fs::write(&users, text).unwrap();
    let diagnostics = ProjectConfig::from_path(&root).unwrap_err().diagnostics();
    assert_eq!(diagnostics.len(), 5, "{diagnostics:?}");
    assert!(
        diagnostics
            .iter()
            .any(|d| d.message.contains("fragments/price/fields/mode")
                && d.location.source_row_number == Some(12))
    );
    fs::write(&users, format!("imports=['declarations.toml']\n{text}")).unwrap();
    ProjectConfig::from_path(root).unwrap();
}

#[test]
fn explicit_order_wins_over_dependency_order_and_root_is_last() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path().join("root.toml");
    let doc = |name: &str, imports: &str| {
        format!("imports=[{imports}]\n[[tables]]\nname='{name}'\nsources=[{{path='{name}.csv'}}]")
    };
    for (name, imports) in [
        ("root", "'items.toml','avatar.toml','inventory.toml'"),
        ("items", "'inventory.toml','nested.toml'"),
        ("avatar", "'items.toml'"),
        ("inventory", "'root.toml','items.toml'"),
        ("nested", "'inventory.toml'"),
    ] {
        fs::write(temp.path().join(format!("{name}.toml")), doc(name, imports)).unwrap();
    }
    let project = ProjectConfig::from_path(root).unwrap();
    assert_eq!(
        project
            .tables
            .iter()
            .map(|t| t.name.as_str())
            .collect::<Vec<_>>(),
        ["items", "avatar", "inventory", "nested", "root"]
    );
}

#[test]
fn restricted_loader_checks_every_edge_and_preserves_diagnostics() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join("stage");
    fs::create_dir_all(root.join("nested")).unwrap();
    let entry = root.join("entry.toml");
    fs::write(&entry, "imports=['nested/mid.yaml']").unwrap();
    let mid = root.join("nested/mid.yaml");
    let outside = dir.path().join("outside.cfs");
    fs::write(&outside, "").unwrap();
    let registry = config_forge::FrontendRegistry::default();
    let loader = config_forge::ProjectLoader::new(&registry).restrict_imports();
    for path in ["../../outside.cfs", outside.to_str().unwrap()] {
        fs::write(&mid, format!("imports: ['{path}']")).unwrap();
        ProjectConfig::from_path(&entry).unwrap();
        let diagnostic = &loader.load(&entry).unwrap_err().diagnostics()[0];
        for part in [
            "Import chain",
            "entry.toml",
            "mid.yaml",
            "outside.cfs",
            "project directory",
        ] {
            assert!(diagnostic.message.contains(part), "{diagnostic:?}");
        }
    }
    for file in ["bad.yaml", "bad.toml", "bad.cfs"] {
        fs::write(&mid, format!("imports: ['../{file}']")).unwrap();
        let bad = root.join(file);
        fs::write(&bad, "? !").unwrap();
        for err in [
            loader.load(&entry).unwrap_err(),
            MetaModel::from_path(&entry).unwrap_err(),
        ] {
            let d = &err.diagnostics()[0];
            assert!(
                d.message.contains("mid.yaml") && d.message.contains(file),
                "{d:?}"
            );
            assert_eq!(d.location.source_path, Some(bad.canonicalize().unwrap()));
            assert_eq!(
                d.location,
                ProjectConfig::from_path(&bad).unwrap_err().diagnostics()[0].location
            );
        }
    }
    fs::write(&mid, "imports: [../entry.toml]").unwrap();
    loader.load(entry).unwrap();
}

#[test]
fn every_format_pair_accepts_mutual_imports_and_preserves_declarations() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path();
    let mut baseline = None;
    let formats = [
        ("toml", "imports=['FILE']\n", USE_MODE, MODE),
        (
            "yaml",
            "imports: [FILE]\n",
            "structs: {Options: {fields: {states: 'Mode[]'}}}",
            "enums: {Mode: [On]}",
        ),
        (
            "cfs",
            "import \"FILE\";\n",
            "struct Options { states: list<Mode>; }",
            "enum Mode { On }",
        ),
    ];
    for (ext, import, fields, _) in formats {
        for (other, back, _, values) in formats {
            let root = format!("root.{ext}");
            let child = format!("types.{other}");
            fs::write(dir.join(&root), import.replace("FILE", &child) + fields).unwrap();
            fs::write(dir.join(&child), back.replace("FILE", &root) + values).unwrap();
            let mut project = ProjectConfig::from_path(dir.join(&root)).unwrap();
            MetaModel::from_path(dir.join(&root)).unwrap();
            project.declaration_sources.clear();
            assert_eq!(
                &project,
                baseline.get_or_insert_with(|| project.clone()),
                "{root} -> {child}"
            );
        }
    }
}

#[test]
fn asset_search_paths_are_project_settings() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path();
    fs::write(dir.join("entry.toml"), "imports=['paths.yaml','item.cfs']").unwrap();
    fs::write(
        dir.join("paths.yaml"),
        "assets: {search_paths: [{name: local, root: Assets}]}",
    )
    .unwrap();
    fs::write(
        dir.join("item.cfs"),
        "asset_kind Item { search_paths = [local]; }",
    )
    .unwrap();
    let config = ProjectConfig::from_path(dir.join("entry.toml")).unwrap();
    assert_eq!(config.asset_kinds[0].search_paths, ["local"]);
}

#[test]
fn isolated_inputs_check_every_declaring_file_and_all_roots() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path().join("stage");
    fs::create_dir_all(root.join("modules")).unwrap();
    fs::create_dir(root.join("Data")).unwrap();
    fs::create_dir(tmp.path().join("outside")).unwrap();
    let entry = root.join("entry.toml");
    fs::write(
        &entry,
        "imports=['modules/mid.yaml']\n[project]\ninput='Data'",
    )
    .unwrap();
    let mid = root.join("modules/mid.yaml");
    let registry = config_forge::FrontendRegistry::default();
    let loader = config_forge::ProjectLoader::new(&registry).isolate_inputs();
    for path in [
        "../../outside".into(),
        root.join("Data").display().to_string(),
        "../missing".into(),
    ] {
        for setting in [
            format!("project: {{input: '{path}'}}"),
            format!("assets: {{root: '{path}'}}"),
            format!("assets: {{search_paths: [{{name: extra, root: '{path}'}}]}}"),
        ] {
            fs::write(&mid, &setting).unwrap();
            ProjectConfig::from_path(&entry).unwrap();
            let error = loader.load(&entry).unwrap_err();
            assert!(error.to_string().contains("isolated project"), "{error}");
        }
    }
    fs::write(
        &mid,
        "imports: [../entry.toml, local.cfs]\nproject: {input: ../Data}",
    )
    .unwrap();
    fs::write(
        root.join("modules/local.cfs"),
        "assets { root = \"../Data\"; }",
    )
    .unwrap();
    loader.load(&entry).unwrap();
    #[cfg(unix)]
    {
        std::os::unix::fs::symlink(tmp.path().join("outside"), root.join("redirect")).unwrap();
        fs::write(mid, "project: {input: ../redirect}").unwrap();
        assert!(loader.load(&entry).is_err());
    }
}

#[test]
fn import_diagnostics_keep_typed_causes() {
    use config_forge::ConfigForgeError;
    use std::error::Error;
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path().join("root.yaml");
    fs::write(&root, "imports: [child.toml]").unwrap();
    let child = tmp.path().join("child.toml");
    let err = ProjectConfig::from_path(&root).unwrap_err();
    assert!(
        matches!(&err,ConfigForgeError::ReadFile{source,..} if source.kind()==std::io::ErrorKind::NotFound)
    );
    assert!(err.source().unwrap().is::<std::io::Error>());
    assert!(err.diagnostics()[0].message.contains("root.yaml"));
    fs::write(child, "[broken").unwrap();
    for (err, meta) in [
        (ProjectConfig::from_path(&root).unwrap_err(), false),
        (MetaModel::from_path(&root).unwrap_err(), true),
    ] {
        assert!(matches!(
            (&err, meta),
            (ConfigForgeError::ParseProject { .. }, false)
                | (ConfigForgeError::ParseMeta { .. }, true)
        ));
        assert!(err.source().unwrap().is::<toml::de::Error>());
        let d = &err.diagnostics()[0];
        assert!(d.message.contains("root.yaml") && d.message.contains("child.toml"));
        assert!(d.location.source_row_number.is_some());
    }
}
