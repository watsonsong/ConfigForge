[English](README.md) | [简体中文](README.zh-CN.md)

[![CI Status](https://github.com/watsonsong/ConfigForge/actions/workflows/ci.yml/badge.svg)](https://github.com/watsonsong/ConfigForge/actions/workflows/ci.yml)
[![License](https://img.shields.io/badge/license-Apache--2.0-blue.svg)](LICENSE)

# <img src="docs/brand/configforge-icon.svg" width="48" alt=""> ConfigForge

Define game tables in **ConfigForge DSL** (`.cfs`), validate CSV or Excel, and generate data and access code for client and server.

[Try from source](#try-the-sword-from-source) · [Game examples](tools/distribution/cases/README.md) · [Offline manual](docs/Manual/html/index.html) (download the raw file, open it and select English)

<!-- generated:sword · npm run docs:build --prefix tools/docs -->

**[14 export types](#features)** · **[34 built-in validators](#browse-built-in-validators)** · **[100,000 rows validated and exported to JSON · 0.60 s (4 workers)](#build-performance)**

## One iron sword, from spreadsheet to game

| Step | Item 1001 · Iron Sword |
| --- | --- |
| Define the DSL | `attack: uint32 @range(1, 99);` · `primary unique index by_id(id);` |
| Validate CSV | Setting attack to 150 on row 2 triggers `field.range_violation`. Set attack to **15** to pass. |
| Generate data and code | `items.json` + `game/items.lua` · includes a primary-key lookup |
| Read in Lua | `local sword = require("game").items().get_by_id(1001)` → `sword.attack` → **15** |

**Download a build.** Sign in to GitHub and pick a successful [main CI run](https://github.com/watsonsong/ConfigForge/actions/workflows/ci.yml?query=branch%3Amain+event%3Apush). Download `config-forge-dev-<sha>-<platform>` and `config-forge-dev-<sha>-examples` from that run. For expired artifacts or access without an account, [try the source checkout](#try-the-sword-from-source).

Unpack both artifacts and the archives inside. Add the CLI directory to PATH. Beside `examples.json`, match `config-forge --version` to its version. For stable builds, take both archives from [one release](https://github.com/watsonsong/ConfigForge/releases).

Export first. Run the second line only after success, with Lua 5.3+ and `cases/read_sword.lua` listed in `readers`.

```sh
config-forge --project sword/ConfigForge.cfs --target client
lua cases/read_sword.lua 15
```

Without Lua or its script, if `cases/read_sword.py` is listed, run `python3 cases/read_sword.py 15` to verify JSON. For older packages follow the bundled manual.

### Try the sword from source

From the repository root with Rust and Python 3.9+, run the following. The script extracts the DSL and CSV into a temporary directory and tests export, rejection and recovery. With Lua installed it also runs the [generated lookup](tools/distribution/cases/read_sword.lua).

```sh
cargo build --locked
python3 tools/distribution/try_sword.py
```

## Build performance

Exporting 10,000,000 CSV rows to JSON with 4 workers took a median of 7.81 s (range 6.79–22.63 s), with a median peak RSS of 5.61 GiB. Each row holds three integers except in the long-text test, which uses two integers and ten 259-byte strings.

| Workload | Tables × rows | Serial | 4 workers | Peak RSS | Rows/s | Output |
| --- | --- | --- | --- | --- | --- | --- |
| Keys, references, group sums + JSON | 100 × 1,000 | 0.95 s | 0.60 s | 71.6 MiB | 165,707 | 7.0 MiB |
| JSON + bin + MessagePack + Rust + TypeScript | 100 × 1,000 | 3.22 s | 1.58 s | 71.0 MiB | 63,270 | 10.5 MiB |
| Long text + JSON | 10 × 1,000 | 1.34 s | 0.49 s | 85.7 MiB | 20,212 | 27.1 MiB |
| Single table → JSON | 1 × 1,000,000 | 0.83 s | 0.85 s | 594.3 MiB | 1,176,794 | 72.4 MiB |
| Multiple tables → JSON | 200 × 10,000 | 3.44 s | 2.34 s | 1.13 GiB | 854,317 | 140.9 MiB |
| Multiple tables → JSON | 100 × 100,000 | 31.27 s | 7.81 s | 5.61 GiB | 1,280,852 | 714.2 MiB |

<sub>Apple M5 Pro · macOS 26.6.2 · cae6b39 · Local release build. Medians of five runs after one warm-up, including CLI startup and first publication. RSS and throughput use 4 workers. JSON digests matched across runs. Other formats were excluded from the digest check. [Samples](tools/docs/benchmark.json) · [Method](docs/Tech/build-benchmarks.md) · [Stage breakdown](docs/Archive/2026-12-30-export.md)</sub>

<!-- /generated:sword -->

## More downloads and examples

Check `config-forge --version` against `examples.json`. The Cargo commands below require a source checkout.

<details>
<summary>Other downloads and installation</summary>

Choose your platform from [Releases](https://github.com/watsonsong/ConfigForge/releases) or a successful main push in [CI](https://github.com/watsonsong/ConfigForge/actions/workflows/ci.yml) (14 days). Unpack the archive inside the CI artifact. Add the extracted executable directory to PATH and keep `skills/config-forge/SKILL.md` alongside it under `skills/`. The Skill is optional and is not installed automatically.

Platform archives include [the offline user manual](docs/Manual/html/index.html) as `index.html`. Download matching `config-forge-<version>-docs.zip`, `config-forge-<version>-skill.zip`, `config-forge-<version>-examples.zip` or `configforge-cfs-<version>.vsix` separately. Copy the entire config-forge Skill directory into your agent’s skills folder. Use one release or CI run for all components. Verify release files against SHA256SUMS.

</details>

| Try a game task | See how it works |
| --- | --- |
| Remove an item | [Find tables that still reference it](#find-incoming-references) |
| Check a loot pool with no entries | [Catch groups that a sum check misses](tools/distribution/cases/README.md#empty-groups--空分组) |
| Investigate a failed build | [Look up the diagnostic code](src/diagnostic/code.rs) |
| Load exported data in a game | [Run a reader in your language](tools/distribution/cases/README.md) |

## Features

- Tables, enums, structs, scalar lists, polymorphic fragments, indexes, foreign keys, defaults, and target tags.
- Local CSV/XLSX sources, with mixed providers under the supported multi-source and override rules. Remote Sheet providers are planned.
- Target-aware validation and asset reference checks/completion; range, regex, string length, conditional required, comparison, sum, and monotonic rules.
- JSON, MessagePack, and ConfigForge binary runtime data; Lua embedded data/code; gettext POT and asset manifests. CSV output is available for asset manifests and validation reports.
- Generated access code for Rust, C++, Unreal C++, C#, Java, and TypeScript; Lua access helpers accompany embedded data. See the [backend capability matrix](docs/Implementation/09-codegen-module-detail-design.md#941-codegen-backend-capability-matrix) for each backend's scope.
- HTML/Markdown/JSON/CSV validation reports and Markdown/HTML schema documentation with table relationships and source maps.

## Build the standard project from source

Run the standard reference project from the repository root. Cargo uses the Rust toolchain pinned in `rust-toolchain.toml`; setup details are in the [development environment guide](docs/Tech/development-environment.md).

```bash
git clone https://github.com/watsonsong/ConfigForge.git
cd ConfigForge
cargo run -- --project tests/fixtures/standard_project/ConfigForge.toml --target client --dry-run
cargo run -- --project tests/fixtures/standard_project/ConfigForge.toml --target client
```

The `client` target writes its configured data, code, report, docs, asset manifest, and POT artifacts beneath `tests/fixtures/standard_project/out/`. Output directories come from `[[targets.exports]].output`, resolved relative to the project configuration; `--report-output` only selects the file for an additional validation report. `--dry-run` runs validation and generation without writing artifacts.

Repeat `--target` to build a selection together (for example, `--target client --target server`), or use `--all-targets`. The default publishes managed outputs for all selected targets in one transaction after every target succeeds. For multiple targets, configure separate validation report exports in the project.

Builds default to `temp-commit`. Keep the local `.configforge/` directory for ownership records and crash recovery. Each target replaces changed files and removes obsolete outputs only when their previous checksums still match. Untracked files with different content block publication. Validation reports are written independently. Use `--write-mode direct` only when overwriting all planned files is safe. It skips stale-file cleanup and can leave partial output.

Generate schema documentation without loading source data:

```bash
cargo run -- --project tests/fixtures/standard_project/ConfigForge.toml --target schema_docs
```

Try the [XLSX fixture](tests/fixtures/xlsx/README.md):

```bash
cargo run -- --project tests/fixtures/xlsx/ConfigForge.toml --target client
```

Build a standalone executable with `cargo build --release` or check [GitHub Releases](https://github.com/watsonsong/ConfigForge/releases). Run `config-forge --help` for the current CLI; builds use `--project` and `--target` without a subcommand.

## Check a project

Use `--scope export` to check imports, Meta, selected sources and output directories without running language tools. Omit the scope to probe toolchains for the selected target. Installed binaries use `config-forge doctor`. See the [check scope and limitations](docs/Design/06-export-cli.md#68-项目环境检查).

```bash
cargo doctor --project tests/fixtures/standard_project/ConfigForge.toml --target client --scope export
cargo doctor --project tests/fixtures/standard_project/ConfigForge.toml --target server_dotnet
```

## Find incoming references

Use [refs](docs/Design/06-export-cli.md#69-反向引用查询) to list records that directly reference a key in the selected target. This read-only example finds three class levels, a quest and a game rule that reference class 1.

```bash
cargo run -- refs --project tests/fixtures/standard_project/ConfigForge.toml --target client --table classes --key 1
```

## Browse built-in validators

Explore [validator parameters and examples](docs/Design/06-export-cli.md#662-查询内置校验器) without a project file.

```bash
cargo run -- validators list
cargo run -- validators describe placeholder
cargo run -- validators list --format markdown > validators.md
```

## TOML schemas and validator showcase

Open the repository root in a Taplo-enabled editor to load the local [TOML schemas](docs/Design/03-configuration.md#39-toml-编辑器配置). Use the project schema for imported fragments too. The [showcase](tests/fixtures/standard_project/Validators.toml) covers every built-in validator without adding tables to existing runtime targets.

```bash
cargo run -- schema project
cargo run -- --project tests/fixtures/standard_project/Validators.toml --target showcase --dry-run
```

## Editor setup for an existing project

<details>
<summary>VS Code, project settings and troubleshooting</summary>

With the installed CLI on PATH, run these commands from your project root
in a POSIX shell. Refresh the schema when upgrading the CLI. The optional
Examples ZIP already includes the schemas and Taplo configuration.

```sh
mkdir -p schemas
config-forge schema project > schemas/configforge-project.schema.json
config-forge schema yaml-project > schemas/configforge-yaml-project.schema.json
config-forge validators list
config-forge validators describe range
```

Add this rule to the root `.taplo.toml`, adapting the paths to your imports.
Open that directory in a Taplo-enabled editor.

```toml
[[rule]]
include = ["ConfigForge.toml", "meta/*.toml"]
[rule.schema]
path = "schemas/configforge-project.schema.json"
```

In VS Code install Even Better TOML and YAML by Red Hat. Merge this mapping into the workspace root's `.vscode/settings.json`. Adjust case and paths to match your imports. For standalone Meta files use `schema yaml-meta` with a separate, non-overlapping pattern.

```json
{
  "yaml.schemas": {
    "./schemas/configforge-yaml-project.schema.json": [
      "/ConfigForge.yaml", "/ConfigForge.yml",
      "/meta/**/*.yaml", "/meta/**/*.yml"
    ]
  }
}
```

Download the matching VSIX or extract `configforge-cfs.vsix` from the matching examples ZIP and select **Extensions → … → Install from VSIX**. Open `editor/ConfigForge.cfs`, trigger suggestions and insert the `collection` snippet. Tab moves between placeholders. The extension supports highlighting, comments, brackets, indentation and folding. Use the CLI for cross-file checks.

In trusted workspaces the extension starts `config-forge lsp --stdio` from PATH. Alternatively set `configforge.languageServer.path` to the matching executable. Get diagnostics, a top-level outline, local type completion after `:` and parameter hints inside `@range()` while editing. Disable `configforge.languageServer.enabled` to keep only static features.

Open `editor/ConfigForge.cfs` and press F12 on the type in `state: State;` to jump to `Types.yaml`. Hover shows the definition. Find All References lists bound uses in the loaded import graph. Type completion and navigation work across CFS, TOML and YAML for local and directly imported structs and enums. Set `configforge.languageServer.projects` to workspace-relative entry paths for nested projects. Use relative imports inside the same workspace folder.

Press F12 on `id` in `by_id(id)` to jump to its declaration. Shift+F12 lists references. Trigger suggestions inside the parentheses to see the current table’s fields. The same commands work for fields, tables, indexes, foreign keys, asset kinds and search path names across CFS, YAML and TOML.

- Use `@ref(` or `target_table` for visible tables, `target_index` for indexes on the selected table and `relation` for local foreign keys.
- Use `@asset_kind(`, `asset_kind` or `extends` for visible asset kinds. Entries in `search_paths` refer to project search path names. File paths are outside symbol lookup.
- After a dot, suggestions follow the nested struct or fragment. If suggestions are missing, check direct imports, ambiguous names and unfinished delimiters.

Press F2 on `State` to preview the YAML declaration and its CFS references. Try `id` to see the field and its use in `by_id(id)`. Fields with the same name in other tables stay unchanged.

Rename supports enums, structs, fields, tables, indexes, foreign key names, asset kinds and search path names in the loaded CFS, YAML and TOML import graph. Table edits include `@ref` and `target_table`. Asset kind edits include `asset_kind` and `extends`. Configure all relevant entry points first. Check the preview, update external code and CSV/XLSX headers separately, then run a project dry run. File locations and asset paths stay unchanged. Conflicts, ambiguous bindings or stale snapshots can prevent a rename.

Hover over `id` in `by_id(id)` for its type and description. Change it to `idd` and use **Quick Fix** to restore the field name. In loaded CFS, YAML and TOML files, hover also shows table fields, index columns, foreign key targets and asset settings. Semantic colors depend on the theme.

The Problems panel flags unresolved names, duplicate declarations and ambiguous references. Suggestions respect scope. A direct import is offered when there is one conflict-free source and the proposed insertion parses. Omitting `target_index` selects the primary index. Index suggestions respect uniqueness, column order, arity and key types. Ordinary foreign keys compare primitive types exactly, using the element type for a list source. Enums must resolve to the same declaration. The `@ref` and YAML `ref` shorthands use the validator’s integer compatibility rules. Review the data range and other uses before applying a source type change.

Asset fields require `asset_kind`. Quick Fix can insert a visible kind or remove a forbidden extension from a default reference. The editor checks inheritance cycles, path traversal, mount prefixes and extension policy. For unambiguous relative references it also checks name, prefix and pattern rules.

Save your project and run `ConfigForge: Validate Project Data and Assets` in a trusted local workspace. The matching CLI checks CSV and Excel rows per target, including types, ranges, foreign keys and asset references. Asset defaults and data use the configured file existence, case and sidecar rules. No exports are written. Set `"configforge.validation.onSave": true` to recheck after saving a schema or CSV file. This is off by default. Rerun the command after changing assets on disk.

Look for `ConfigForge Data` in Problems. Quick Fix can replace a relative asset reference with a unique verified spelling or correct an unambiguous CSV enum typo. Excel diagnostics point to the cell in the read-only preview, falling back to the project entry when the index or coordinates are unavailable. Quick Fix never edits workbooks, renames files or creates sidecars.

**Rename data values** in a trusted local workspace with the matching CLI. Save inputs and close Excel first. On a CSV value or an Excel preview value, run `ConfigForge: Rename Data Value` (F2 in the sheet). Try changing 42 to 44 in uses.csv in a copy of editor-navigation. Check the affected files and positions before confirming. The command writes to disk, validates and attempts to restore originals on failure. Editor Undo cannot reverse this operation. Keep a backup. CSV F2 offers native preview for text-only edits.

Enum members include their declaration, indexed defaults and branch labels. Key edits include the target and matching references, including list elements and conditional references inside JSON. Asset references can be redirected to another existing valid asset. Asset files stay in place. Ambiguous bindings, existing project errors and unsupported cells such as formulas or rich text block the command.

**Rename a file and its sidecars** with `ConfigForge: Rename Asset File and Sidecars`. In a copy of editor-navigation, right-click art/Star.svg or Star.svg.meta in Explorer, or place the cursor on Star.svg in CSV or the Excel preview. Enter Comet.svg and review the paths and references. Save your work and close Excel first. The command renames the indexed file and required suffix sidecars such as `{path}.meta`, keeping the directory and extension. It updates typed CSV and Excel references, including lists and nested JSON, then reopens the data and verifies each binding. It refuses collisions or ambiguous bindings and attempts rollback on failure. Keep a backup. Editor Undo does not apply.

**Move an asset or rename a directory** after saving inputs, closing Excel and making a backup. In a copy of editor-navigation, create art/Icons. Right-click Star.svg or Star.svg.meta and choose `ConfigForge: Move Asset File and Sidecars`, then select Icons. You can also start from a CSV or Excel preview reference. Check `Icons/Star.svg` in uses.csv and nested JSON. Right-click Icons and run `ConfigForge: Rename Asset Directory` to rename it to Sprites. This includes unreferenced files and empty subdirectories.

**Use VS Code Explorer directly** in a trusted local workspace. Save inputs and close Excel, then drag, cut and paste, or press F2 on indexed assets or directories. You can include sidecars in a multi-selection. After VS Code moves the files, review the preview and choose “Update references and sidecars”. Set `configforge.assets.explorerSync` in User Settings to `prompt` (default), `always` for automatic disk writes, or `never` to disable. Skipping or failing leaves the original VS Code move in place. Undo that move if needed and retry.

**Moving assets outside VS Code** · Save project inputs, close Excel and run `ConfigForge: Check External Asset Moves` in a trusted local workspace to verify the initial snapshot. After a move or rename in a terminal or file manager, the extension checks on file events, window focus and workspace reopening. Run the command again if needed. Review and confirm the remaining sidecar moves and CSV/Excel edits, including lists, conditional branches and nested JSON. Set `configforge.assets.externalSync` to `prompt` (default), `always` for automatic writes or `never` to disable checks. For cross-volume moves keep both volumes online and use configured asset roots in the participating local workspace folders. The original path must disappear and exactly one new file or complete directory on another volume must match its content. A copy followed by a separate deletion can look identical, so check the preview. Pre-existing copies, ambiguous matches, content changes and concurrent project edits cannot establish a move. Keep backups. Explorer Undo does not cover external moves.

**Moving across workspaces** · Open the folders together in a trusted multi-root window. For separate windows, add `"configforge.assets.linkedWorkspaces": ["/Projects/Game", "/Projects/Art"]` to your local user settings with the actual absolute paths, including the current folder. This grants access to read and update sidecars and saved tables in linked folders even when closed. Include only trusted projects. Configure asset search paths in every referencing project to resolve both locations. Save all windows, close Excel and run the check command before moving. Use the same VS Code profile, linked folders and a compatible extension in every window. Updates pause on unsaved project inputs, affected assets or sidecars, workbook locks or an unresponsive participating window. Save or revert changes in the affected window, close Excel and choose `Retry` if needed. The extension recomputes reference locations from the saved tables. It cannot inspect unsaved buffers in other profiles, inactive extensions or external editors.

**Undo or redo from any participating window** · Wait for synchronization to finish, then run `ConfigForge: Undo Workspace Asset Move` or `ConfigForge: Redo Workspace Asset Move`. The command restores assets, companions and CSV/Excel tables across the group. New edits, occupied destinations and unresponsive windows block replay. Windows must share extension storage and the same VS Code SecretStorage key. The extension encrypts the local index and full before and after table copies. Under `configforge.assets`, set `workspaceHistoryMaxSteps` (1–128, default 24), `workspaceHistoryMaxMiB` (1–256, default 64) and `workspaceHistoryRetentionDays` (1–365, default 30). Limits cover both directions per group and count table bytes before encryption. Active groups expire steps hourly and before replay. Closed groups are checked when reopened. Run `ConfigForge: Check and Repair Workspace Asset History` to verify copies and remove unreachable steps. If the key is missing, restore the original profile before clearing history. Clearing is irreversible. Run `ConfigForge: Clear Workspace Asset History` to remove them or set `configforge.assets.workspaceHistory` to `false` to disable this history.

After a successful sync, focus Explorer and use Undo or Redo to restore sidecars and CSV and Excel references, including lists, conditional branches and nested JSON. Wait for each sync to finish. The extension retains up to 24 steps and 64 MiB of file snapshots in memory per session. Reloading the window clears history. If a file has changed or a destination is occupied, reverse the Explorer operation and resolve the conflict before retrying.

**Data navigation and completion** works in trusted local workspaces with the matching CLI. Open the `editor-navigation` example folder. Indexing starts on demand and does not require validation on save.

- Hover over a CSV or Excel value for field descriptions, source coordinates, enum members, target rows or asset paths and sidecar rules. Semantic colors depend on your theme.
- Validate saved data and press Ctrl+. on an error to choose an enum, foreign key or asset. CSV fixes preserve quotes. Excel actions copy a candidate labeled with the destination sheet, row and column. Review the value, paste into the original workbook, save and recheck.
- Press F12 on `42` in `uses.csv` to open the target row in `links.xlsx`. Use Shift+F12 on the target key to find uses. Ctrl+Space in a CSV cell preserves quotes and filters compound key candidates by the other filled columns.
- Run `ConfigForge: Open Excel Data Sheet` for a read-only view with physical row and column numbers. Press F12 on the value of `item_id=2` to return to CSV. Ctrl+Space or `ConfigForge: Copy Cell Completion` copies the selected suggestion for pasting into Excel.
- Follow `Busy` to its YAML enum member or find references from that member. Follow `Star.svg` to the file or right-click the file in Explorer and choose `ConfigForge: Find Asset References`. The example excludes `Sun.svg` from completion because its sidecar is missing.
- Existing CSV cell edits are reflected before saving. Save schema and structural changes first. Run `ConfigForge: Refresh Data Index` after changing asset files.
- In `bundles.csv` or the Bundles preview of `bundles.xlsx`, follow one ID in the `links` array with F12. Shift+F12 on its target key finds individual occurrences. In `payload.recipients`, F12 on a `key` property name opens the struct field. F12 on its value follows the sibling `kind` to items or links. Change Item to Link in CSV and press Ctrl+Space on the ID to see the new target candidates before saving.
- Complete JSON properties, enum members, asset paths and foreign keys at the cursor. In an empty object `{}`, a property completion inserts a `null` placeholder. Excel preview copies only the selected fragment.
- Hover over a JSON property for its struct, type and declaration. Hover over a discriminator for the active branch and available targets. List paths include the element index. Property names and values have separate semantic tokens.
- Change `[42,43]` in `bundles.csv` to `[49,49]`, save and validate. Use Ctrl+. on the second 49 to replace just that element with 43. Nested key suggestions follow the active branch. Property suggestions exclude names already present in the same object.
- Excel fixes copy a JSON fragment identified by row, column and field path. Replace the whole cell only for **Copy corrected JSON**. This action is available when deleting one trailing comma makes the entire cell parse successfully.
- Foreign keys use exact text matches on unfiltered index columns. Unknown branches have no inferred target. Fix duplicate properties or missing delimiters before navigating a malformed JSON cell.

Use **Format Document** in CFS. To keep only TextMate highlighting, set `editor.semanticHighlighting.enabled` to false in the `[configforge-cfs]` section.

Use `schema meta` for pure Meta declarations and `schema validator` for a
single rule object. Use `schema project` for imported fragments with project
settings or assets. Run a dry run for full validation.

</details>

## Documentation and development

- [Designer workflow](docs/Manual/editing.md), [runtime integration](docs/Manual/runtime-integration.md), [QA](docs/Design/12-qa.md) (Chinese).
- [Minimal project](docs/Manual/first-project.md), [configuration](docs/Design/03-configuration.md), and [CLI reference](docs/Design/06-export-cli.md#66-cli-总体形式).
- [Documentation map](docs/README.md), [feature status](docs/Design/README.md), and [Design HTML reading edition](docs/Design/html/index.html).
- [Architecture](docs/Implementation/01-module-outline.md), [code/commit conventions](docs/code-style.md), and [test/CI matrix](docs/Tech/test-ci-matrix.md).
- [AGENTS.md](AGENTS.md) is the short agent entry index; human and AI-assisted contributions use the same canonical docs.

Report bugs through [GitHub Issues](https://github.com/watsonsong/ConfigForge/issues). Before submitting code changes, run `cargo fmt`, `cargo lint`, and `cargo test`, including relevant runtime harnesses. Documentation-only changes follow the [documentation maintenance workflow](docs/Tech/documentation-maintenance.md).

## License

[Apache License 2.0](LICENSE).
