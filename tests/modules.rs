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
    fs::write(&root,"imports=['options.toml']\n[[tables]]\nname='settings'\nkind='object'\nsource='settings.csv'\n[[tables.fields]]\nname='options'\ntype='Options'").unwrap();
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
            "{MODE}\n[[asset_kinds]]\nname='base'\n[[tables]]\nname='items'\nsource='items.csv'"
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
source='shop.csv'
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
        format!("imports=[{imports}]\n[[tables]]\nname='{name}'\nsource='{name}.csv'")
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
