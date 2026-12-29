// Copyright (c) 2026 ConfigForge contributors
// SPDX-License-Identifier: Apache-2.0

use config_forge::{
    CfsFrontend, ConfigFrontend, MetaModel, ProjectConfig, SourceFile, YamlFrontend,
};
use std::{fs, path::Path};

fn parse(input: &str) -> Result<ProjectConfig, Box<config_forge::ConfigForgeError>> {
    Ok(CfsFrontend
        .parse(&SourceFile::new(Path::new("test.cfs"), input))?
        .config)
}

#[test]
fn all_nine_format_pairs_allow_mutual_visibility() {
    for a in ["toml", "yaml", "cfs"] {
        for b in ["toml", "yml", "CFS"] {
            let temp = tempfile::tempdir().unwrap();
            let root = temp.path().join(format!("a.{a}"));
            let child = temp.path().join(format!("b.{b}"));
            let main = match a {
                "toml" => format!(
                    "imports=['b.{b}']\n[[enums]]\nname='Mode'\nvalues=[{{name='Ready'}}]\n[[structs]]\nname='Wrapper'\nfields=[{{name='child',type='Child'}}]"
                ),
                "yaml" => format!(
                    "imports: [b.{b}]\nenums: {{Mode: [Ready]}}\nstructs: {{Wrapper: {{fields: {{child: Child}}}}}}"
                ),
                _ => format!(
                    "import \"b.{b}\"; enum Mode {{ Ready }} struct Wrapper {{ child: Child; }}"
                ),
            };
            let part = match b {
                "toml" => format!(
                    "imports=['a.{a}']\n[[structs]]\nname='Child'\nfields=[{{name='mode',type='Mode'}}]"
                ),
                "yml" => {
                    format!("imports: [a.{a}]\nstructs: {{Child: {{fields: {{mode: Mode}}}}}}")
                }
                _ => format!("import \"a.{a}\"; struct Child {{ mode: Mode; }}"),
            };
            fs::write(&root, main).unwrap();
            fs::write(&child, part).unwrap();
            let config = ProjectConfig::from_path(&root).unwrap();
            assert_eq!(config.structs.len(), 2);
            assert_eq!(config.enums.len(), 1);
            // Project roots append inline declarations last. Standalone roots are explicit inputs.
            let meta = MetaModel::from_path(&root).unwrap();
            assert_eq!(config.structs[0].name, "Child");
            assert_eq!(meta.structs[0].name, "Wrapper");
            assert_eq!(meta.structs[0], config.structs[1]);
            assert_eq!(meta.structs[1], config.structs[0]);
        }
    }
}

#[test]
fn three_language_cycle_keeps_direct_visibility_and_utf8_locations() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join("root.toml");
    let child = dir.path().join("items.cfs");
    fs::write(
        &root,
        "imports=['types.yaml']\n[[enums]]\nname='Mode'\nvalues=[{name='Ready'}]",
    )
    .unwrap();
    fs::write(dir.path().join("types.yaml"), "imports: [items.cfs]").unwrap();
    let input = "import \"types.yaml\";\r\nstruct Stats {\r\n  /// 状态\r\n  mode: Mode[];\r\n}";
    fs::write(&child, input).unwrap();
    let err = MetaModel::from_path(&root).unwrap_err();
    let d = &err.diagnostics()[0];
    assert_eq!(d.location.source_row_number, Some(4));
    assert_eq!(d.location.source_column_number, Some(9));
    assert!(d.hint.as_ref().unwrap().contains("root.toml"));
    assert_eq!(
        d.related_locations[0].source_path,
        Some(root.canonicalize().unwrap())
    );
    fs::write(child, format!("import \"root.toml\";{input}")).unwrap();
    let model = MetaModel::from_path(root).unwrap();
    assert_eq!(model.structs[0].fields[0].desc.as_deref(), Some("状态"));
}

#[test]
fn workbook_rules_and_annotations_match_yaml() {
    let mut cfs = parse(
        r#"
defaults { required = true; xlsx(header_row = 6, data_start_row = 7); }
enum Kind { Ready, Busy, }
polymorphic collection items {
    source xlsx("Items.xlsm", "Items") with [weapon];
    /// 编号
    @range(1, 4294967295) id: uint32 @ref(items, excludes = [weapon]);
    primary unique index by_id(id);
    fragment stats: Stats;
    fragment weapon { level: int @required(false) = 0; }
    rules {
        weapon requires stats;
        weapon.level <= id;
        a * b + c <= 4294967295;
        a + b >= 0;
        validate custom(amount = 2);
    }
}"#,
    )
    .unwrap();
    let mut yaml=YamlFrontend.parse(&SourceFile::new(Path::new("items.yaml"),r#"
defaults: {required: true, source: {provider: xlsx, header_row: 6, data_start_row: 7}}
enums: {Kind: [Ready, Busy]}
tables:
  items:
    kind: collection
    polymorphic: true
    sources: [{path: Items.xlsm, sheet: Items, fragments: [weapon]}]
    fields:
      id: {type: uint32, desc: 编号, range: [1, 4294967295], ref: {table: items, excludes: [weapon]}}
    primary_index: by_id
    indexes: {by_id: {fields: [id], unique: true, primary: true}}
    fragments:
      stats: Stats
      weapon: {fields: {level: {type: int, required: false, default: 0}}}
    rules:
      - {fragment: weapon, requires: [stats]}
      - compare: [weapon.level, "<=", id]
      - {product: [a, b], add: c, max: 4294967295}
      - {sum: [a, b], min: 0}
      - {kind: custom, amount: 2}
"#)).unwrap().config;
    cfs.declaration_sources.clear();
    yaml.declaration_sources.clear();
    assert_eq!(cfs, yaml);
}

#[test]
fn settings_and_extension_options_are_not_rewritten() {
    let input = r#"
project { name = "工程"; input = "Data"; }
assets { root = "Art"; }
target server {
    tags = [server];
    export custom { output = "Out"; options = { ref = 9007199254740993, range = [1, 2] }; }
}
struct Price {
    value: int @validate(first()) @range(1, 9) @validate(last(check = true));
}"#;
    let config = parse(input).unwrap();
    assert_eq!(
        config.targets[0].exports[0].options["options"]["ref"].as_integer(),
        Some(9007199254740993)
    );
    let kinds = config.structs[0].fields[0]
        .validators
        .iter()
        .map(|v| v.kind.as_str())
        .collect::<Vec<_>>();
    assert_eq!(kinds, ["first", "range", "last"]);
    assert!(
        CfsFrontend
            .parse_meta_document(&SourceFile::new(Path::new("test.cfs"), input))
            .is_err()
    );
}

#[test]
fn malformed_input_and_unsupported_formulas_are_rejected() {
    for text in [
        "collection t { rules { a + b * c <= 10; } }",
        "collection t { rules { a * b + c + d <= 10; } }",
        "collection t { rules { a + b <= 1.25; } }",
        "collection t { rules { a + b <= 9223372036854775808; } }",
        "struct S { x: int @range(0,9) @validate(range(min=0)); }",
        "struct S { x: int; x: int; }",
        "import \"broken;",
        "project { name = [1, 2};",
        "enum E { A, A }",
        "project { name = \"a\"; name = \"b\"; }",
        "struct S { x: int @unknown(true); }",
    ] {
        let e = parse(text).unwrap_err();
        assert!(
            e.diagnostics()[0].location.source_column_number.is_some(),
            "{text}"
        );
    }
    let e = parse("struct A { x: ; }\nstruct B { y: ; }").unwrap_err();
    assert_eq!(e.diagnostics().len(), 2);
    assert_eq!(e.diagnostics()[1].location.source_row_number, Some(2));
}
