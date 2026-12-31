// SPDX-License-Identifier: Apache-2.0
#[path = "cli_integration/support/commands.rs"]
#[allow(dead_code)]
mod commands;
fn lua_tool() -> Option<String> {
    if commands::skip_language_or_continue("policy", "lua") {
        return None;
    }
    commands::require_any_tool_or_skip("policy", &["lua5.4", "lua5.3", "lua5.5", "lua"])
        .map(|t| t.command)
}
use std::{
    fs,
    path::Path,
    process::{Command, Output},
};

fn run(dir: &Path, source: &str, args: &[&str]) -> Output {
    fs::write(dir.join("ConfigForge.toml"), source).unwrap();
    Command::new(env!("CARGO_BIN_EXE_config-forge"))
        .current_dir(dir)
        .args(["--project", "ConfigForge.toml", "--target", "client"])
        .args(args)
        .output()
        .unwrap()
}
fn success(output: Output) {
    assert!(output.status.success(), "{:?}", output)
}
fn project(export: &str) -> String {
    let source = include_str!("fixtures/integer_widths/ConfigForge.toml");
    format!(
        "{}[[targets.exports]]\noutput=\"gen\"\n{export}\n",
        source.split_once("[[targets.exports]]").unwrap().0
    )
}
fn fixture() -> tempfile::TempDir {
    let d = tempfile::tempdir().unwrap();
    fs::write(
        d.path().join("widths.csv"),
        include_bytes!("fixtures/integer_widths/widths.csv"),
    )
    .unwrap();
    d
}
#[test]
fn gdscript_escapes_members_but_preserves_wire_names() {
    let dir = fixture();
    let d = dir.path();
    let config = project("type=\"gdscript\"")
        .replace("name=\"id\"", "name=\"func\"")
        .replace("fields=[\"id\"]", "fields=[\"func\"]");
    success(run(d, &config, &[]));
    let code = fs::read_to_string(d.join("gen/game_config.gd")).unwrap();
    assert!(
        code.contains("var func_: int")
            && code.contains("[\"func\", true, [\"UInt32\"], \"func_\"]")
            && code.contains("[\"func_\"]")
    );
    for policy in ["error", "raw_identifier"] {
        assert!(
            !run(
                d,
                &format!("{config}keyword_conflict=\"{policy}\""),
                &["--dry-run"]
            )
            .status
            .success()
        );
    }
    assert!(
        !run(d, &config.replace("name=\"large\"", "name=\"func_\""), &[])
            .status
            .success()
    );
}

#[test]
fn lua_readonly_is_opt_in_and_protects_existing_api_keys() {
    let dir = fixture();
    let d = dir.path();
    let config = project("type=\"lua_table\"\nmodule_name=\"gen\"");
    success(run(d, &config, &[]));
    let original = fs::read(d.join("gen/gen/widths.lua")).unwrap();
    success(run(d, &format!("{config}readonly=false"), &[]));
    assert_eq!(original, fs::read(d.join("gen/gen/widths.lua")).unwrap());
    success(run(d, &format!("{config}readonly=true"), &[]));
    assert_ne!(original, fs::read(d.join("gen/gen/widths.lua")).unwrap());
    if let Some(lua) = lua_tool() {
        success(
            Command::new(lua)
                .current_dir(d)
                .args([
                    "-e",
                    r#"
 package.path="gen/?.lua;gen/?/init.lua;" .. package.path; local api=require('gen')
 assert(api.preload_all()==api)
 local t=api.widths()
 assert(t.get_by_id(4294967295).large=='18446744073709551615')
 assert(not pcall(function() t.rows={} end))
 assert(not pcall(function() api.widths=nil end))
 assert(not pcall(function() t.unknown=true end))
 "#,
                ])
                .output()
                .unwrap(),
        );
    }
}

#[test]
fn capability_diagnostics_are_scoped_and_opt_in() {
    let dir = fixture();
    let d = dir.path();
    let config = project("type=\"typescript\"").replace("unique=true", "unique=true\nordered=true");
    success(run(d, &config, &[]));
    let with =
        |mode: &str| format!("{config}[targets.exports.policies]\nunsupported_index=\"{mode}\"\n");
    let warned = run(d, &with("warn"), &["--diagnostic-format", "json"]);
    assert!(
        warned.status.success() && String::from_utf8_lossy(&warned.stderr).contains("widths.by_id"),
        "{warned:?}"
    );
    let doctor = Command::new(env!("CARGO_BIN_EXE_config-forge"))
        .current_dir(d)
        .args([
            "doctor",
            "--project",
            "ConfigForge.toml",
            "--target",
            "client",
            "--diagnostic-format",
            "json",
        ])
        .output()
        .unwrap();
    assert!(doctor.status.success(), "{doctor:?}");
    let json: serde_json::Value = serde_json::from_slice(&doctor.stdout).unwrap();
    assert_eq!(
        json["diagnostics"][0]["code"], "CF_GENERATOR_UNSUPPORTED_OPTION",
        "{json}"
    );
    assert!(json["message"].as_str().unwrap().ends_with("1 warning"));
    for mode in ["error", "unknown"] {
        assert!(!run(d, &with(mode), &["--dry-run"]).status.success());
    }
    success(run(d, &with("skip"), &[]));
    success(run(
        d,
        &with("error").replace("typescript", "rust"),
        &["--dry-run"],
    ));
    assert!(
        !run(
            d,
            &with("skip").replace("unsupported_index", "unsupported_typo"),
            &[]
        )
        .status
        .success()
    );
}

#[test]
fn lua_native_integers_reject_overflow_and_preserve_signed_min() {
    let dir = fixture();
    let d = dir.path();
    let config = project("type=\"lua_table\"\nmodule_name=\"game\"\nwide_integer_policy=\"int\"");
    let err = run(d, &config, &[]);
    assert!(
        !err.status.success()
            && String::from_utf8_lossy(&err.stderr).contains("18446744073709551615"),
        "{err:?}"
    );
    let csv = d.join("widths.csv");
    fs::write(
        &csv,
        fs::read_to_string(&csv)
            .unwrap()
            .replace("18446744073709551615", "9223372036854775807"),
    )
    .unwrap();
    success(run(d, &config, &[]));
    let script = fs::read_to_string(d.join("gen/game/widths.lua")).unwrap();
    assert!(script.contains("math.mininteger"));
    if let Some(lua) = lua_tool() {
        success(Command::new(lua).current_dir(d.join("gen")).args(["-e",r#"local row=require("game.widths").get_by_id(4294967295)
 assert(row.wide==math.mininteger and row.large==math.maxinteger and math.type(row.numbers[1])=="integer")"#]).output().unwrap());
    }
}

#[test]
fn ts_uint_defaults_to_number_and_bigint_is_task_local() {
    let dir = fixture();
    let d = dir.path();
    let config = project(
        "type=\"typescript\"\nfile_name=\"compat\"\n[[targets.exports]]\nname=\"wide\"\ntype=\"typescript\"\noutput=\"gen\"\nfile_name=\"wide\"\n[targets.exports.typescript]\nuint_policy=\"bigint\"",
    );
    success(run(d, &config, &[]));
    let compat = fs::read_to_string(d.join("gen/compat.ts")).unwrap();
    let wide = fs::read_to_string(d.join("gen/wide.ts")).unwrap();
    assert!(compat.contains("unsignedValue: number") && compat.contains("Number.isSafeInteger(n)"));
    assert!(wide.contains("unsignedValue: bigint") && wide.contains("18446744073709551615n"));
    for wrong in [
        config.replace("uint_policy", "uint_polciy"),
        config.replace("bigint", "wrap"),
        config.replace("uint_policy", "wide_integer_policy"),
    ] {
        assert!(!run(d, &wrong, &["--dry-run"]).status.success());
    }
}

#[test]
fn ts_bigint_roundtrips_wide_index_and_list() {
    if commands::skip_language_or_continue("policy", "typescript")
        || ["node", "tsc"]
            .iter()
            .any(|name| commands::require_tool_or_skip("policy", name).is_none())
    {
        return;
    }
    let dir = fixture();
    let d = dir.path();
    let config=project("type=\"typescript\"\nfile_name=\"wide\"\n[targets.exports.typescript]\nuint_policy=\"bigint\"\n[[targets.exports]]\ntype=\"json\"\noutput=\"data\"\n[[targets.exports]]\ntype=\"bin\"\noutput=\"binary\"")
 .replace("type=\"uint32\"","type=\"uint\"").replace("type=\"uint64[]\"","type=\"uint[]\"");
    let csv = d.join("widths.csv");
    fs::write(
        &csv,
        fs::read_to_string(&csv)
            .unwrap()
            .replace("4294967295", "18446744073709551615"),
    )
    .unwrap();
    success(run(d, &config, &[]));
    fs::copy(
        "runtime/typescript/reader_core/src/runtime_reader.ts",
        d.join("reader.ts"),
    )
    .unwrap();
    let binary = fs::read_to_string("runtime/typescript/binary_reader/src/runtime_loader.ts")
        .unwrap()
        .replace("@config-forge/runtime-reader-core", "./reader");
    fs::write(d.join("binary.ts"), binary).unwrap();
    success(
        Command::new("tsc")
            .current_dir(d)
            .args([
                "--target",
                "ES2020",
                "--module",
                "commonjs",
                "--strict",
                "--skipLibCheck",
                "reader.ts",
                "binary.ts",
                "gen/wide.ts",
            ])
            .output()
            .unwrap(),
    );
    success(
        Command::new("node")
            .current_dir(d)
            .args([
                "-e",
                r#"
const {GameData}=require('./gen/wide.js'), {RuntimeValueReader}=require('./reader.js');
const doc=require('./data/widths.json'), max=18446744073709551615n;
const load=()=>GameData.loadSync({open:()=>new RuntimeValueReader(doc)});
const row=load().widths.getById(max);
if (row.id!==max || row.numbers[0]!==max) throw Error('precision lost');
const bytes=require('fs').readFileSync('binary/widths.bin');
const {BinaryRuntimeDataReader}=require('./binary.js');
const bin=GameData.loadSync({open:()=>new BinaryRuntimeDataReader(bytes)});
if (bin.widths.getById(max).numbers[0]!==max) throw Error('binary precision lost');
for (const bad of ['-1','18446744073709551616','0xff','1.5']) {
 doc.rows[0].id=bad;
 require('assert').throws(load);
}
"#,
            ])
            .output()
            .unwrap(),
    );
}

#[test]
fn blueprint_unsigned_guard_is_explicit() {
    let dir = fixture();
    let d = dir.path();
    let config = project(
        "type=\"cpp_unreal\"\n[targets.exports.cpp_unreal]\nsupport=\"blueprint\"\napi_macro=\"DEMO_API\"",
    );
    success(run(d, &config, &["--dry-run"]));
    let guarded = format!("{config}blueprint_unsigned_policy=\"error\"\n");
    let rejected = run(d, &guarded, &["--dry-run"]);
    assert!(
        !rejected.status.success()
            && String::from_utf8_lossy(&rejected.stderr).contains("unsigned field id"),
        "{rejected:?}"
    );
    success(run(d, &guarded.replace("error", "native"), &["--dry-run"]));
    assert!(
        !run(
            d,
            &guarded.replace("blueprint\"", "containers\""),
            &["--dry-run"]
        )
        .status
        .success()
    );
}

#[test]
fn reverse_relation_and_index_warnings_work_across_targets() {
    let dir = fixture();
    let d = dir.path();
    let source = fs::read_to_string("tests/fixtures/standard_project/ConfigForge.toml").unwrap();
    let imports = source.split_once("[project]").unwrap().0.replace(
        "\"meta/",
        &format!(
            "\"{}/meta/",
            fs::canonicalize("tests/fixtures/standard_project")
                .unwrap()
                .to_string_lossy()
                .replace('\\', "/")
        ),
    );
    let config = format!(
        r#"{imports}
[project]
name="policy"
[[targets]]
name="client"
tags=["client"]
[[targets.exports]]
type="gdscript"
output="gen"
[targets.exports.policies]
unsupported_index="warn"
unsupported_relation="warn"
[[targets]]
name="other"
tags=["client"]
[[targets.exports]]
type="rust"
output="other"
[targets.exports.policies]
unsupported_index="error"
unsupported_relation="error"
"#
    );
    let warned = run(d, &config, &["--target", "other", "--dry-run"]);
    let text = String::from_utf8_lossy(&warned.stderr);
    assert!(
        warned.status.success()
            && text.contains("drop_entries")
            && text.contains("where")
            && text.contains("inverted")
            && text.contains("interval")
            && text.contains("order_by"),
        "{warned:?}"
    );
    let strict = run(
        d,
        &config.replace(
            "unsupported_relation=\"warn\"",
            "unsupported_relation=\"error\"",
        ),
        &["--target", "other"],
    );
    assert!(
        !strict.status.success()
            && String::from_utf8_lossy(&strict.stderr).contains("reverse_field"),
        "{strict:?}"
    );
    assert!(!d.join("other").exists());
}

#[test]
fn doctor_rejects_unsupported_interface_and_unknown_options_before_writing() {
    let dir = fixture();
    for (lang, option) in [
        ("java", "runtime_interface_emit='reference'"),
        ("csharp", "runtime_interface_emit='reference'"),
        ("typescript", "runtime_interface_emit='reference'"),
        ("gdscript", "optional_policy='typo'"),
        ("csharp", "uint_policy='number'"),
    ] {
        let config = project(&format!(
            "type='{lang}'\n[targets.exports.{lang}]\n{option}"
        ));
        fs::write(dir.path().join("ConfigForge.toml"), config).unwrap();
        let output = Command::new(env!("CARGO_BIN_EXE_config-forge"))
            .current_dir(dir.path())
            .args([
                "doctor",
                "--project",
                "ConfigForge.toml",
                "--target",
                "client",
            ])
            .output()
            .unwrap();
        assert!(!output.status.success(), "{lang}: {output:?}");
    }
    assert!(!dir.path().join("gen").exists());
}

#[test]
fn policy_tables_in_yaml_and_cfs() {
    let dir = fixture();
    let d = dir.path();
    let base = include_str!("fixtures/integer_widths/ConfigForge.toml")
        .split_once("[[targets]]")
        .unwrap()
        .0;
    fs::write(d.join("base.toml"), base).unwrap();
    for (path, source) in [
        (
            "project.cfs",
            r#"import "base.toml";
target client {
 export typescript { output = "gen"; typescript = { uint_policy = "bigint" }; policies = { unsupported_index = "warn" }; }
}"#,
        ),
        (
            "project.yaml",
            r#"imports: [base.toml]
targets:
  client:
    exports:
      - type: typescript
        output: gen
        typescript: {uint_policy: bigint}
        policies: {unsupported_index: warn}
"#,
        ),
    ] {
        let output = format!("{path}-gen");
        let source = source.replace("gen", &output);
        let invoke = || {
            Command::new(env!("CARGO_BIN_EXE_config-forge"))
                .current_dir(d)
                .args(["--project", path, "--target", "client"])
                .output()
                .unwrap()
        };
        fs::write(d.join(path), &source).unwrap();
        success(invoke());
        assert!(
            fs::read_to_string(d.join(output).join("generated.ts"))
                .unwrap()
                .contains("unsignedValue: bigint")
        );
        fs::write(d.join(path), source.replace("warn", "typo")).unwrap();
        assert!(!invoke().status.success());
    }
}

#[test]
fn policies_reject_wrong_targets_and_lua_mixed_forms() {
    let dir = fixture();
    for export in [
        "type='json'\n[targets.exports.policies]\nunsupported_index='skip'",
        "type='go'\n[targets.exports.go]\nuint_policy='number'",
        "type='lua_table'\nreadonly=false\n[targets.exports.lua]\nwide_integer_policy='string'",
        "type='gdscript'\n[targets.exports.typescript]\nuint_policy='number'",
        "type='typescript'\nuint_policy='number'",
        "type='typescript'\n[targets.exports.typescript]\nruntime_interface_emit='reference'",
    ] {
        let result = run(dir.path(), &project(export), &["--dry-run"]);
        assert!(!result.status.success(), "{export}");
    }
    let nested = project(
        "type='lua_table'\n[targets.exports.lua]\nreadonly=true\nwide_integer_policy='string'\n[targets.exports.policies]\nunsupported_index='warn'",
    );
    success(run(dir.path(), &nested, &[]));
    assert!(
        fs::read_to_string(dir.path().join("gen/config/init.lua"))
            .unwrap()
            .contains("__newindex")
    );
}

#[test]
fn explicit_defaults_match_omitted_options_byte_for_byte() {
    let dir = fixture();
    let d = dir.path();
    for (lang, settings) in [
        ("rust", ""),
        ("cpp", ""),
        ("java", ""),
        ("csharp", ""),
        ("python", ""),
        ("go", ""),
        (
            "gdscript",
            "[targets.exports.gdscript]\nunsigned_64_policy='string'\noptional_policy='presence_flag'\nenum_policy='integer'\nbuiltin_policy='native'",
        ),
        (
            "typescript",
            "[targets.exports.typescript]\nuint_policy='number'",
        ),
        ("lua_table", "readonly=false\nwide_integer_policy='string'"),
        (
            "cpp_unreal",
            "[targets.exports.cpp_unreal]\nsupport='blueprint'\napi_macro='DEMO_API'\nblueprint_unsigned_policy='native'",
        ),
    ] {
        let mut source = project(&format!("type='{lang}'"));
        if lang == "cpp_unreal" {
            source.push_str(settings.split("blueprint_unsigned_policy").next().unwrap())
        }
        let explicit = project(&format!(
            "type='{lang}'\n{settings}\n[targets.exports.policies]\nunsupported_index='skip'\nunsupported_relation='skip'"
        ));
        let source = source.replace("output=\"gen\"", &format!("output='{lang}'"));
        let explicit = explicit.replace("output=\"gen\"", &format!("output='{lang}'"));
        success(run(d, &source, &[]));
        let output = run(d, &explicit, &[]);
        assert!(
            output.status.success()
                && String::from_utf8_lossy(&output.stdout).contains("added=0 updated=0 unchanged="),
            "{lang} {output:?}"
        );
    }
}
