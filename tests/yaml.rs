// Copyright (c) 2026 ConfigForge contributors
// SPDX-License-Identifier: Apache-2.0

use config_forge::{ConfigFrontend, MetaModel, ProjectConfig, SourceFile, YamlFrontend};
use std::{fs, path::Path};

fn parse(text: &str) -> Result<ProjectConfig, Box<config_forge::ConfigForgeError>> {
    Ok(YamlFrontend
        .parse(&SourceFile::new(Path::new("test.yaml"), text))?
        .config)
}

#[test]
fn ordered_domain_syntax_matches_explicit_toml() {
    let mut yaml = parse(
        r#"
tables:
  items:
    fields:
      z:
        type: uint32
        range: [1, 4294967295]
        validators: [{kind: foreign_key, target_table: items, excludes: [equipment]}]
      a: {type: int, required: false, ref: items, range: [1, 9]}
    fragments:
      attrs: Stats
    rules: [{kind: compare, left: a, op: "<=", right: z}]
defaults: {required: true}
"#,
    )
    .unwrap();
    let toml:ProjectConfig=toml::from_str(r#"
[[tables]]
name="items"
fields=[
{name="z",type="uint32",required=true,validators=[{kind="range",min=1,max=4294967295},{kind="foreign_key",target_table="items",excludes=["equipment"]}]},
{name="a",type="int",required=false,validators=[{kind="foreign_key",target_table="items"},{kind="range",min=1,max=9}]}]
fragments=[{name="attrs",type="Stats"}]
validators=[{kind="compare",left="a",op="<=",right="z"}]
"#).unwrap();
    assert_eq!(
        yaml.declaration_sources["tables/items/fields/z/validators/0"][0].source_row_number,
        Some(7)
    );
    yaml.declaration_sources.clear();
    assert_eq!(yaml, toml);
}

#[test]
fn mixed_cycles_and_direct_visibility_share_the_same_linker() {
    let dir = tempfile::tempdir().unwrap();
    let a = dir.path().join("a.YML");
    let b = dir.path().join("b.toml");
    let c = dir.path().join("c.yaml");
    fs::write(&a,"imports: [b.toml]\ndefaults: {required: true}\nstructs:\n  Stats:\n    fields:\n      mode: Mode\n      tier: Tier\n").unwrap();
    fs::write(&b,"imports=['a.YML','c.yaml']\n[[enums]]\nname='Tier'\nvalues=[{name='Low'}]\n[[structs]]\nname='Other'\nfields=[{name='stats',type='Stats'}]").unwrap();
    fs::write(&c, "enums: {Mode: {values: {Ready: {}}}}").unwrap();
    for e in [
        ProjectConfig::from_path(&b).unwrap_err(),
        MetaModel::from_path(&a).unwrap_err(),
    ] {
        let d = &e.diagnostics()[0];
        assert_eq!(d.location.source_row_number, Some(6));
        assert_eq!(
            d.related_locations[0].source_path,
            Some(c.canonicalize().unwrap())
        );
    }
    fs::write(
        &a,
        fs::read_to_string(&a)
            .unwrap()
            .replace("[b.toml]", "[b.toml, c.yaml]"),
    )
    .unwrap();
    let model = MetaModel::from_path(&b).unwrap();
    assert_eq!(model.structs.len(), 2);
    for s in model.structs {
        assert_eq!(s.fields[0].required, s.name == "Stats")
    }
    assert_eq!(ProjectConfig::from_path(&a).unwrap().enums.len(), 2);
}

#[test]
fn rejects_ambiguous_inputs_and_reports_both_locations() {
    for text in [
        "project: {}\nproject: {}",
        "tables: {t: {rules: [], validators: []}}",
        "structs: {A: {fields: {x: {type: int, range: [1,2], validators: [{kind: range, min: 1}]}}}}",
        "tables: {t: {fields: {id: {type: int, ref: t, foreign_key: {target_table: t}}}}}",
    ] {
        assert_eq!(
            parse(text).unwrap_err().diagnostics()[0]
                .related_locations
                .len(),
            1,
            "{text}"
        );
    }
    for text in [
        "project: !bad {}",
        "project: &base {}",
        "project: {<<: {}}",
        "project: {name: 2026-01-01}",
        "project: {name: null}",
        "project: {}\n---\nproject: {}",
        "defaults: {required: 1}",
        "tables: {x: {name: z}}",
        "tables: []",
        "project: {desc: 9223372036854775808}",
        "project: {name: }",
    ] {
        assert!(parse(text).is_err(), "{text}");
    }
}

#[test]
fn yaml_root_options_do_not_expand_domain_keys_inside_generator_options() {
    let text = "project: {name: '2026-01-01'}\ntargets:\n  server:\n    exports:\n      - {type: custom, output: Out, fields: {range: [1, 2]}, ref: 9007199254740993}";
    let c = parse(text).unwrap();
    let opts = &c.targets[0].exports[0].options;
    assert_eq!(opts["ref"].as_integer(), Some(9007199254740993));
    assert!(opts["fields"]["range"].is_array());
    assert!(
        YamlFrontend
            .parse_meta(&SourceFile::new(Path::new("root.yml"), text))
            .is_err()
    );
}

#[test]
fn workbook_defaults_and_structured_rules_expand_to_existing_metadata() {
    let mut yaml = parse(
        r#"
defaults:
  source: {provider: xlsx, header_row: 6, data_start_row: 7}
enums:
  Effect: [Recovery, Trap]
tables:
  items:
    sources:
      - {path: Items.xlsm, sheet: Items}
      - {path: Other.xlsm, sheet: Other, data_start_row: 9}
    fields:
      label:
        type: string
        length: {min: 1, trim_before_count: true, when_any: [client]}
        export_any: [client]
      id: {type: int, ref: {table: items, excludes: [equipment]}}
    rules:
      - {fragment: weapon, requires: [equipment]}
      - compare: [first, "<=", last]
      - product: [a, b]
        add: c
        max: 4294967295
      - {sum: [a, b], max: 10}
"#,
    )
    .unwrap();
    let explicit:ProjectConfig=toml::from_str(r#"
[[enums]]
name="Effect"
values=[{name="Recovery"},{name="Trap"}]
[[tables]]
name="items"
sources=[
{provider="xlsx",path="Items.xlsm",sheet="Items",header_row=6,data_start_row=7},
{provider="xlsx",path="Other.xlsm",sheet="Other",header_row=6,data_start_row=9}]
fields=[
{name="label",type="string",export_when={any=["client"]},validators=[{kind="string_length",min=1,trim_before_count=true,export_when={any=["client"]}}]},
{name="id",type="int",validators=[{kind="foreign_key",target_table="items",excludes=["equipment"]}]}]
validators=[
{kind="fragment_presence",fragment="weapon",requires=["equipment"]},
{kind="compare",left="first",op="<=",right="last"},
{kind="arithmetic",op="product",fields=["a","b"],add_field="c",max=4294967295},
{kind="arithmetic",fields=["a","b"],max=10}]
"#).unwrap();
    yaml.declaration_sources.clear();
    assert_eq!(yaml, explicit);
}

#[test]
fn invalid_domain_shorthand_cannot_silently_override_explicit_parameters() {
    for input in [
        "enums: {State: [Ready, Ready]}",
        "defaults: {source: {header_row: 0}}",
        "tables: {t: {rules: [{compare: [a,b]}]}}",
        "tables: {t: {rules: [{product: [a,b], op: sum, max: 10}]}}",
        "tables: {t: {fields: {id: {type: int, ref: {table: t, target_table: u}}}}}",
        "tables: {t: {fields: {id: {type: int, export_any: [a], export_when: {any: [b]}}}}}",
        "tables: {t: {fields: {id: {type: int, length: {min: 1}, validators: [{kind: string_length, min: 1}]}}}}",
    ] {
        assert!(parse(input).is_err(), "{input}");
    }
}

#[test]
fn editor_schemas_match_the_cli() {
    for kind in ["yaml-project", "yaml-meta"] {
        let output = std::process::Command::new(env!("CARGO_BIN_EXE_config-forge"))
            .args(["schema", kind])
            .output()
            .unwrap();
        assert!(output.status.success());
        assert_eq!(
            output.stdout,
            fs::read(format!("schemas/configforge-{kind}.schema.json")).unwrap()
        );
    }
}
