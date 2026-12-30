// SPDX-License-Identifier: Apache-2.0
use std::{fs, process::Command};
#[allow(dead_code)]
#[path = "cli_integration/support/commands.rs"]
mod commands;
const CLI: &str = env!("CARGO_BIN_EXE_config-forge");
#[test]
fn meta_only_and_invalid_package() {
    let tmp = tempfile::tempdir().unwrap();
    let p = tmp.path().join("ConfigForge.toml");
    let (meta, _) = include_str!("fixtures/integer_widths/ConfigForge.toml")
        .split_once("[[targets.exports]]")
        .unwrap();
    let config = format!("{meta}[[targets.exports]]\ntype='go'\noutput='gen'\n");
    let run = || {
        Command::new(CLI)
            .arg("--project")
            .arg(&p)
            .args(["--target", "client"])
            .output()
            .unwrap()
    };
    fs::write(&p, &config).unwrap();
    assert!(run().status.success());
    let file = tmp.path().join("gen/config_gen.go");
    let before = fs::read(&file).unwrap();
    fs::write(&p, config + "module_name='func'").unwrap();
    assert!(!run().status.success());
    assert_eq!(fs::read(file).unwrap(), before);
}
#[test]
fn offline_reader() {
    let name = "Go generated consumer";
    if commands::skip_language_or_continue(name, "go") {
        assert!(
            !commands::current_test_profile().requires_optional_tools()
                && !commands::tool_is_required("go")
        );
        return;
    }
    if commands::require_tool_or_skip(name, "go").is_none() {
        return;
    }
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path();
    for file in ["ConfigForge.toml", "widths.csv"] {
        fs::copy(
            format!("tests/fixtures/integer_widths/{file}"),
            root.join(file),
        )
        .unwrap();
    }
    fs::copy(
        "tests/fixtures/runtime_reader_compliance/payloads/scalar_compat.json",
        root.join("scalar_compat.json"),
    )
    .unwrap();
    assert!(
        Command::new(CLI)
            .current_dir(root)
            .args(["--project", "ConfigForge.toml", "--target", "client"])
            .status()
            .unwrap()
            .success()
    );
    let module = "github.com/watsonsong/ConfigForge/runtime/go";
    let path = env!("CARGO_MANIFEST_DIR").replace('\\', "/");
    fs::write(root.join("go.mod"),format!("module sample\n\ngo 1.26.0\nrequire {module} v0.0.0\nreplace {module} => \"{path}/runtime/go\"\n")).unwrap();
    fs::copy(
        "tests/fixtures/go/reader_test.go",
        root.join("reader_test.go"),
    )
    .unwrap();
    fs::copy(
        "tests/fixtures/runtime_reader_compliance/payloads/missing_vs_null.json",
        root.join("missing_vs_null.json"),
    )
    .unwrap();
    let corpus: toml::Value = toml::from_str(include_str!(
        "fixtures/runtime_reader_compliance/expected/error_cases.toml"
    ))
    .unwrap();
    fs::write(
        root.join("errors.json"),
        serde_json::to_vec(&corpus["cases"]).unwrap(),
    )
    .unwrap();
    assert!(
        Command::new("go")
            .args(["test", "-mod=readonly", "."])
            .env("GOWORK", "off")
            .env("GOTOOLCHAIN", "local")
            .env("GOPROXY", "off")
            .current_dir(root)
            .status()
            .unwrap()
            .success()
    );
}
