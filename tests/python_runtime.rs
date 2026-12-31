// SPDX-License-Identifier: Apache-2.0
use std::{fs, process::Command};
const CLI: &str = env!("CARGO_BIN_EXE_config-forge");
#[test]
fn python_json_binary_and_lazy() {
    let root = env!("CARGO_MANIFEST_DIR");
    let tmp = tempfile::tempdir().unwrap();
    let python = if cfg!(windows) { "python" } else { "python3" };
    assert!(
        Command::new(python)
            .args([
                "-I",
                &format!("{root}/tests/fixtures/python/check.py"),
                CLI,
                root
            ])
            .current_dir(tmp.path())
            .status()
            .unwrap()
            .success()
    );
}
#[test]
fn python_meta_only() {
    let tmp = tempfile::tempdir().unwrap();
    let (meta, _) = include_str!("fixtures/integer_widths/ConfigForge.toml")
        .split_once("[[targets.exports]]")
        .unwrap();
    let run = |name: &str| {
        fs::write(
            tmp.path().join("ConfigForge.toml"),
            format!("{meta}[[targets.exports]]\ntype='python'\noutput='out'\nfile_name='{name}'"),
        )
        .unwrap();
        Command::new(CLI)
            .current_dir(tmp.path())
            .args(["--project", "ConfigForge.toml", "--target", "client"])
            .env("PATH", "")
            .output()
            .unwrap()
            .status
            .success()
    };
    assert!(run("game_config"));
    assert!(tmp.path().join("out/game_config.py").is_file());
    for n in ["class", "json", "broken-name", "x.rs"] {
        assert!(!run(n))
    }
}
