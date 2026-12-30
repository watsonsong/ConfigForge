// SPDX-License-Identifier: Apache-2.0
use serde_json::{Value, json};
use zed::settings::LspSettings;
use zed_extension_api as zed;

struct ConfigForge;

// prepare.py supplies this file only in the local development build.
const LOCAL_CLI: &str = include_str!("local_cli.txt");

fn options(settings: LspSettings) -> zed::Result<Value> {
    let mut options = settings.initialization_options.unwrap_or_else(|| json!({}));
    if !options.is_object() {
        return Err("Expected an object for configforge.initialization_options".into());
    }
    options["configforgeEditorProtocol"] = json!(1);
    options["watchProjectFiles"] = json!(true);
    Ok(options)
}

impl zed::Extension for ConfigForge {
    fn new() -> Self {
        Self
    }

    fn language_server_command(
        &mut self,
        id: &zed::LanguageServerId,
        worktree: &zed::Worktree,
    ) -> zed::Result<zed::Command> {
        let settings = LspSettings::for_worktree(id.as_ref(), worktree)?;
        let command = settings
            .binary
            .and_then(|b| b.path)
            .filter(|path| !path.trim().is_empty())
            .or_else(|| worktree.which("config-forge"))
            .or_else(|| (!LOCAL_CLI.is_empty()).then(|| LOCAL_CLI.to_owned()))
            .ok_or("Install config-forge on PATH or configure binary.path and arguments [lsp, --stdio]")?;
        Ok(zed::Command {
            command,
            args: vec!["lsp".into(), "--stdio".into()],
            env: Default::default(),
        })
    }

    fn language_server_initialization_options(
        &mut self,
        id: &zed::LanguageServerId,
        worktree: &zed::Worktree,
    ) -> zed::Result<Option<Value>> {
        options(LspSettings::for_worktree(id.as_ref(), worktree)?).map(Some)
    }
}

zed::register_extension!(ConfigForge);

#[test]
fn preserves_nested_projects() {
    let settings = LspSettings {
        initialization_options: Some(json!({"projectPaths":["a/ConfigForge.cfs","b/game.yaml"]})),
        ..Default::default()
    };
    let result = options(settings).unwrap();
    assert_eq!(result["projectPaths"][1], "b/game.yaml");
    assert_eq!(result["watchProjectFiles"], true);
    assert_eq!(result["configforgeEditorProtocol"], 1);
}
