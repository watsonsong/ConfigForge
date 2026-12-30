# ConfigForge CFS for Zed

Local development extension for Zed. Use the same ConfigForge checkout for the
CLI and extension. Nothing is published or installed globally by the preparation script.

## Prebuilt CI package

Download `configforge-zed-dev-<12-character commit>.zip` and the matching CLI
from the same Actions run. Follow [the installation guide](INSTALL.md) for the
prebuilt directory. The archive includes the extension, grammar, snippets,
task template, build revision and SHA-256 checksums. No local CLI is embedded.

## Build and install

From the repository root with Git, Python 3.11+, Node.js, npm, a C compiler and rustup:

```sh
cargo build --bin config-forge
rustup target add wasm32-wasip2
npm ci --prefix editors/tree-sitter-cfs
python3 editors/zed/prepare.py --check
```

In Zed run **zed: install dev extension** and select **editors/zed/target/dev**.
Zed builds the extension and grammar and may download its WASI SDK on first use.
Keep the generated directories while installed. After edits, rerun preparation
and rebuild the dev extension. After rebuilding, run **editor: restart language server**
in a CFS buffer if the server stopped. Reopen buffers that were open during a failed startup. If the checkout moves, regenerate and reinstall.
The local grammar URL belongs to this machine. A registry release will need a
published Git revision containing the generated parser.

The dev extension uses PATH first, then the local debug CLI if it existed at
preparation time. To override it, specify both path and arguments in personal
Zed settings. Zed 1.33 bypasses the extension command when binary.path is set
and otherwise starts the executable without arguments.
The language server runs `config-forge lsp --stdio` in trusted worktrees.
Without the CLI the static grammar, snippets, brackets and outline remain available.
To suppress startup entirely set CFS language_servers to ["!configforge", "..."].

```json
{
  "lsp": {
    "configforge": {
      "binary": {
        "path": "/absolute/path/to/ConfigForge/target/debug/config-forge",
        "arguments": ["lsp", "--stdio"]
      }
    }
  }
}
```

## Project settings

Root ConfigForge.cfs, ConfigForge.toml, ConfigForge.yaml and ConfigForge.yml
are detected automatically. For nested projects list **all** desired entry paths
relative to each worktree. Merge only the needed sections into .zed/settings.json.
TOML and YAML are opt-in to keep other projects on their usual servers.
Check the status bar before testing. If .toml opens as Unknown, install the
TOML language extension recommended by Zed. To test the default CLI path,
omit the entire binary object.

```json
{
  "languages": {
    "TOML": { "language_servers": ["configforge", "..."] },
    "YAML": { "language_servers": ["configforge", "..."] }
  },
  "lsp": {
    "configforge": {
      "initialization_options": {
        "projectPaths": ["game/ConfigForge.cfs", "shared/ConfigForge.yaml"]
      }
    }
  }
}
```

Restart the language server after changing entry points. Older CLIs may ignore
new initialization options. Protocol 1 servers reject incompatible explicit
protocol versions. If the client lacks dynamic watcher support, restart after
changing closed imports externally.

Merge [tasks.json](tasks.json) into the project's .zed/tasks.json. Adjust the
entry and target to the project. Tasks use PATH independently of the LSP binary
setting. If config-forge is absent from PATH, set each task's command to the
absolute CLI path. Validate reads saved inputs with --dry-run. Build writes outputs.

## Smoke test

Open [editor_project](../../tests/fixtures/editor_project) as the worktree.
Use default entry discovery. In ConfigForge.cfs, check the items outline,
complete a type after a colon or inside `list<`, request signature help in a leading `@range` and hover over
id. Change by_id(id) to by_id(idd) and apply the suggested fix. Jump from State
to Types.yaml. With YAML enabled, find references from the enum and rename
it in a disposable copy. Run both client tasks there. Excel preview, data
renames and asset transactions remain VS Code features.

The CI job tests the prepared crate and WASI build. Run the shared protocol
suite with `cargo test --test lsp`. These checks do not drive the Zed UI.
