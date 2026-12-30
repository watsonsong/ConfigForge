# ConfigForge CFS

Install the standalone `configforge-cfs-<version>.vsix` from the same release or CI run as the CLI using **Extensions → … → Install from VSIX**. The examples ZIP includes an identical copy. For development builds, match the run ID even when the extension version is unchanged. Open the offline manual in the platform archive for a guided exercise.

Open a ConfigForge `.cfs` file or select **ConfigForge CFS** as the language.

Use the matching CLI for CFS fields such as `@range(1, 99) attack: u32;` and `ids: list<u32>;`. Type `list-field` for a snippet or trigger completion inside `list<`. Put annotations before the field name. TOML and YAML keep their own type names.
Use Ctrl+Space to insert a declaration such as `collection`. Tab moves between
placeholders. Toggle line comments with the editor's Toggle Line Comment command.

This extension provides TextMate highlighting, folding, bracket pairs and snippets.

In a trusted workspace, add a matching ConfigForge CLI to PATH or set
`configforge.languageServer.path` to its absolute path. Open a CFS file to
start `config-forge lsp --stdio`. Try typing a field type after a colon,
or a comma inside `@range(1, 10)`. Diagnostics, local and directly imported enum and struct
completion, signature help and the document outline work on unsaved edits.

Set `configforge.languageServer.enabled` to false for static features only.
Static features also work without a compatible CLI.

Open a CFS file or a workspace containing a ConfigForge project. Use **Go to Definition**,
**Hover** and **Find All References** on struct and enum types across CFS, TOML and YAML.
Only declarations in the same file and direct imports are visible. The server follows
relative imports within a workspace folder. For nested projects, set
`configforge.languageServer.projects` to an array of entry paths relative to the folder.
Use the CLI dry run for full validation and data checks.

## Navigating and editing schemas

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

**Rename data values** in a trusted local workspace with the matching CLI. Install the CLI and VSIX from the same build and reload the window. Foreign key navigation uses the CLI binding plan. Data rename requires the running ConfigForge language server. Save inputs and close Excel first. On a CSV value or an Excel preview value, run `ConfigForge: Rename Data Value` (F2 in the sheet). Try changing 42 to 44 in uses.csv in a copy of editor-navigation. Check the affected files and positions before confirming. The command writes to disk, validates and attempts to restore originals on failure. Editor Undo cannot reverse this operation. Keep a backup. CSV F2 offers native preview for text-only edits.

Enum members include their declaration, indexed defaults and branch labels. Key edits include the target and matching references, including list elements and conditional references inside JSON. Asset references can be redirected to another existing valid asset. Asset files stay in place. Ambiguous bindings, existing project errors and unsupported cells such as formulas or rich text block the command.

**Rename a file and its sidecars** with `ConfigForge: Rename Asset File and Sidecars`. In a copy of editor-navigation, right-click art/Star.svg or Star.svg.meta in Explorer, or place the cursor on Star.svg in CSV or the Excel preview. Enter Comet.svg and review the paths and references. Save your work and close Excel first. The command renames the indexed file and required suffix sidecars such as `{path}.meta`, keeping the directory and extension. It updates typed CSV and Excel references, including lists and nested JSON, then reopens the data and verifies each binding. It refuses collisions or ambiguous bindings and attempts rollback on failure. Keep a backup. Editor Undo does not apply.

**Move an asset or rename a directory** after saving inputs, closing Excel and making a backup. In a copy of editor-navigation, create art/Icons. Right-click Star.svg or Star.svg.meta and choose `ConfigForge: Move Asset File and Sidecars`, then select Icons. You can also start from a CSV or Excel preview reference. Check `Icons/Star.svg` in uses.csv and nested JSON. Right-click Icons and run `ConfigForge: Rename Asset Directory` to rename it to Sprites. This includes unreferenced files and empty subdirectories.

**Use VS Code Explorer directly** in a trusted local workspace. Save inputs and close Excel, then drag, cut and paste, or press F2 on indexed assets or directories. You can include sidecars in a multi-selection. After VS Code moves the files, review the preview and choose “Update references and sidecars”. Set `configforge.assets.explorerSync` in User Settings to `prompt` (default), `always` for automatic disk writes, or `never` to disable. Skipping or failing leaves the original VS Code move in place. Undo that move if needed and retry.

**Moving assets outside VS Code** · Save project inputs, close Excel and run `ConfigForge: Check External Asset Moves` in a trusted local workspace to verify the initial snapshot. After a move or rename in a terminal or file manager, the extension checks on file events, window focus and workspace reopening. Run the command again if needed. Review and confirm the remaining sidecar moves and CSV/Excel edits, including lists, conditional branches and nested JSON. Set `configforge.assets.externalSync` to `prompt` (default), `always` for automatic writes or `never` to disable checks. For cross-volume moves keep both volumes online and use configured asset roots in the participating local workspace folders. The original path must disappear and exactly one new file or complete directory on another volume must match its content. A copy followed by a separate deletion can look identical, so check the preview. Pre-existing copies, ambiguous matches, content changes and concurrent project edits cannot establish a move. Keep backups. Explorer Undo does not cover external moves.

**Moving across workspaces** · Open the folders together in a trusted multi-root window. For separate windows, add `"configforge.assets.linkedWorkspaces": ["/Projects/Game", "/Projects/Art"]` to your local user settings with the actual absolute paths, including the current folder. This grants access to read and update sidecars and saved tables in linked folders even when closed. Include only trusted projects. Configure asset search paths in every referencing project to resolve both locations. Save all windows, close Excel and run the check command before moving. Use the same VS Code profile, linked folders and a compatible extension in every window. Updates pause on unsaved project inputs, affected assets or sidecars, workbook locks or an unresponsive participating window. Save or revert changes in the affected window, close Excel and choose `Retry` if needed. The extension recomputes reference locations from the saved tables. It cannot inspect unsaved buffers in other profiles, inactive extensions or external editors.

**Undo or redo from any participating window** · Wait for synchronization to finish, then run `ConfigForge: Undo Workspace Asset Move` or `ConfigForge: Redo Workspace Asset Move`. The command restores assets, companions and CSV/Excel tables across the group. New edits, occupied destinations and unresponsive windows block replay. Windows must share extension storage and the same VS Code SecretStorage key. The extension encrypts the local index and full before and after table copies. Under `configforge.assets`, set `configforge.assets.workspaceHistoryMaxSteps` (1–128, default 24), `configforge.assets.workspaceHistoryMaxMiB` (1–256, default 64) and `configforge.assets.workspaceHistoryRetentionDays` (1–365, default 30). Limits cover both directions per group and count table bytes before encryption. Active groups expire steps hourly and before replay. Closed groups are checked when reopened. Run `ConfigForge: Check and Repair Workspace Asset History` to verify copies and remove unreachable steps. If the key is missing, restore the original profile before clearing history. Plaintext history is unsupported. Back up the index and table copies before clearing it. Ordinary move-detection snapshots without history remain readable. Clearing is irreversible. Run `ConfigForge: Clear Workspace Asset History` to remove them or set `configforge.assets.workspaceHistory` to `false` to disable this history.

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
