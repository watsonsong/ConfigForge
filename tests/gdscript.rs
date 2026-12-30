// SPDX-License-Identifier: Apache-2.0
use std::{fs, process::Command};

#[test]
fn policy_is_typed_per_export_and_invalid_input_is_atomic() {
    let dir = tempfile::tempdir().unwrap();
    let project = dir.path().join("ConfigForge.toml");
    let source = include_str!("fixtures/integer_widths/ConfigForge.toml");
    let (meta, _) = source.split_once("[[targets.exports]]").unwrap();
    let config = format!(
        "{meta}[[targets.exports]]\ntype=\"gdscript\"\noutput=\"gen\"\n[targets.exports.gdscript]\nunsigned_64_policy=\"int\"\n"
    );
    let run = |args: &[&str]| {
        Command::new(env!("CARGO_BIN_EXE_config-forge"))
            .arg("--project")
            .arg(&project)
            .args(["--target", "client"])
            .args(args)
            .output()
            .unwrap()
    };
    fs::write(&project, &config).unwrap();
    let file = dir.path().join("gen/game_config.gd");
    assert!(run(&["--dry-run"]).status.success());
    assert!(!file.exists());
    let output = run(&[]);
    assert!(output.status.success(), "{:?}", output);
    let code = fs::read_to_string(&file).unwrap();
    assert!(code.contains("var large: int") && code.contains("var numbers: Array[int]"));
    for wrong in [
        config
            .replace("\"int\"\n", "\"auto\"\n")
            .replace("type=\"auto\"", "type=\"int\""),
        config.replace("unsigned_64_policy", "unsigned_64_polciy"),
        config.replace("name=\"large\"", "name=\"present\""),
    ] {
        fs::write(&project, wrong).unwrap();
        let result = run(&[]);
        assert!(!result.status.success());
        assert!(
            String::from_utf8_lossy(&result.stderr).contains("CF_GENERATOR_INVALID_OPTION"),
            "{:?}",
            result
        );
        assert_eq!(fs::read_to_string(&file).unwrap(), code);
    }
}
