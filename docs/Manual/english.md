# ConfigForge field guide

## Quick-Start | Export your first sword with ConfigForge DSL

{{productOverview}}

{{runtimeDownload}} for the sword and runtime readers. For editor projects, get the full examples archive from the {{fullRelease}}. Compare `config-forge --version` with `version` in `examples.json`. For development builds use the CLI and examples from one CI run. Run commands beside `examples.json`.

Before the first release, sign in and get the platform and examples artifacts from the same successful [main CI run](https://github.com/watsonsong/ConfigForge/actions/workflows/ci.yml?query=branch%3Amain+event%3Apush+status%3Asuccess). Unpack both layers. If the artifacts expired, run `cargo build --locked` and `python3 tools/distribution/try_sword.py` from the repository root for a temporary demo.

### Choose a download

{{downloadTable}}

The platform archive includes the CLI, manual and Skill. Choose `windows-x64`, `macos-arm64`, `macos-x64` or `linux-x64-gnu` for your system. Linux musl builds ship with stable releases. Pages offers a smaller game sample. The full examples package adds editor projects and schemas. For a new game use the [standalone Runtime guide](https://watsonsong.github.io/ConfigForge/en/runtime/#use-the-runtime-package). Lua loads the generated module directly.

If the CI summary lacks the **Ready** list, your platform or `examples.json`, use the source trial above. Never mix builds.

Install the CLI from a platform archive, add it to PATH and run `config-forge --version`. Create a sword directory with two UTF-8 files or use sword/ from the matching examples archive. No editor extension is required.

### Upgrade ConfigForge safely

Keep the previous CLI, project and outputs. Extract the new build separately. Match `config-forge --version` to the versions in `examples.json` and `runtime.json`. Run the original target and tags with `--dry-run` in a project copy. Remove the flag to regenerate code and data, update the corresponding readers and recompile. Verify the sword below before switching the game to the new path.

### sword/items.csv

{{swordCsv}}

### sword/ConfigForge.cfs

{{swordCfs}}

### Export and test the limit

Run from the parent of sword/. Row two holds data immediately after the header.

{{swordBuild}}

Check `sword/out/items.json` for ID 1001 and `"attack": "15"` in rows. Change 15 to 150 and retry. Expect `CF_VALIDATION_RANGE_VIOLATION` on row 2. Restore 15 and rerun. Add `--dry-run` to check without writing. Reload the output in your game.

### Read back the exported sword

One build produces both JSON and a Lua module. Pick a script listed in `examples.json` under `readers`. If an older archive lacks Lua, use the JSON check. Run from the examples root. If you created `sword/` by hand, copy `cases/` beside it.

**Lua 5.3+ · Use the generated lookup.** The `lua_table` export writes data and indexes to `sword/out/game/`. The script adds `sword/out/` to the module path and calls `get_by_id(1001)` generated from `by_id`. Expect `Iron Sword` and `15`.

{{readSwordLua}}

**Python 3.9+ · Check the JSON.**

{{readSword}}

Expect `PASS sword · Iron Sword · id=1001 · attack=15`. Change attack to **16** in `sword/items.csv`, repeat the export and check its exit status. Then run the next command.

{{readChanged}}

**Still seeing the old value?** The argument is the expected attack. The script finds ID 1001 and converts the JSON string to an integer. A failed export can leave an older file in place. Check your working directory and output path if the value is still 15. Restore 15 and export again.

Continue with [DSL fields and indexes](https://watsonsong.github.io/ConfigForge/en/dsl/) or [choose a generated reader](https://watsonsong.github.io/ConfigForge/en/runtime/). The standard project adds cross-table lookups.

### Add a column to the sword

Start with a copy of the sword project at attack 15.

1. Add `price: u32;` after `attack` in `sword/ConfigForge.cfs`.
2. Append `,price` to the header and `,80` to the data row in `sword/items.csv`. Editing the sheet alone leaves the schema and generated code unaware of the new field.
3. Repeat the export above. Check for `"price": "80"` on item 1001 in `sword/out/items.json`. Recompile generated code for statically typed clients.

Run the matching Lua reader to check both attack and price. Expect `Iron Sword`, `15` and `price=80`. If the price is absent, check the examples version.

{{readPrice}}

### Runnable game examples

{{caseLinks}}

## DSL | ConfigForge DSL syntax reference

Use `--project ConfigForge.cfs` to select a CFS entry. Import shared types directly with `import "types.cfs";`. Paths are relative to the importing file. Statements end in a semicolon. Use double quotes for strings, // for comments and /// for descriptions.

### Sources and defaults

{{dsl0}}

Defaults apply to this file. Use `source csv("items.csv");` inside a collection or `source xlsx("Items.xlsx", "Weapons");` for a worksheet. Use `override_source` to declare overrides. Check the first exported row.

### Types and fields

{{dsl1}}

Write annotations before the field name, then a colon, a type and an optional default. Use `rarity: Rarity;` for an enum, `stats: Stats;` for a struct and `ids: list<u32>;` for a list. Range endpoints are inclusive. Use `@length(min = 1)` for length and `@export_any(client)` for visibility.

**Upgrading CFS files.** Use `i32`, `u32`, `i64` and `u64` for fixed-width integers. Rewrite `ids: uint32[] @required(true);` as `@required(true) ids: list<u32>;`. Preserve annotation order. Lists can contain enums or structs. Directly nested lists are unsupported. Keep TOML, YAML, field paths and table data unchanged. Check the migrated project with the matching CLI and `--dry-run`.

### Tables, references and indexes

Use `object` for a single record or `collection` for multiple rows. This example requires an items table and drops.csv. The primary key is unique within a pool. A draw uses the weight field.

{{dsl2}}

### Fragments and checks

In a polymorphic collection, declare `fragment stats: Stats;` or inline fields in a fragment block. Select fragments with `with [weapon, stats]` after a source. Assuming weapon, stats and stack fragments, require stats and disallow stack together with weapon.

{{dsl3}}

Use field comparisons or bounded integer sums, products and a product plus one field. Arbitrary scripts and nested expressions are unsupported. Use `@validate` for field checks and `validate` for table checks.

### Targets

{{dsl4}}

Replace the target in the sword example. The target name selects a build, tags determine visibility and output selects the destination. Expect sword/out/client/items.json.

## First-Project | Extend a project with assets and tags

For a new CFS project start with Quick start. This compatibility example uses TOML. Create a new folder. Save these three files relative to it. The first row holds column names, so this example explicitly reads records starting at row two.

### Data/items.csv

{{csv}}

### Meta/items.toml

{{meta}}

### ConfigForge.toml

{{project}}

Place a real PNG at `assets/icons/iron_sword.png`. The shipping target excludes the debug sword. Check project wiring first, then validate the rows and preview the outputs.

{{preview}}

Remove the last flag from the second command to generate JSON data and TypeScript access code.

### Install the Zed extension

Download `configforge-zed-*.zip` and your platform CLI from the same CI run. Check `BUILD.txt`, quit Zed and follow the [installation instructions](https://github.com/watsonsong/ConfigForge/blob/main/editors/zed/INSTALL.md) to copy the entire `configforge` folder into `extensions/installed/`. Add the CLI to PATH and restart Zed. Open a trusted `sword/` folder and check that `ConfigForge.cfs` shows CFS. Use Go to Definition on `id` in `by_id(id)`. If only highlighting works, check the CLI path and language server arguments `lsp --stdio`.

### Install the VS Code extension

Use the full examples archive. In Extensions, choose **Install from VSIX** and select `configforge-cfs.vsix`. Open the extracted `editor/` folder as a trusted workspace and open `ConfigForge.cfs`. Press F12 on `id` in `by_id(id)`. If only highlighting works, set `configforge.languageServer.path` to the absolute path of the matching CLI.

### Read an XLSX workbook

{{workbook}}

This example uses the sheet named `物品`. Keep the field names in row 1 and start data in row 3. Save identifiers with leading zeros as text. ConfigForge reads cached formula results. Recalculate and save the workbook in Excel before rebuilding. Check the selected sheet and original row if the value still looks stale.

## Editing | Find dependencies before changing an ID

From either examples root, generate the data dictionary, inspect direct references to Iron Ore (item 2001), then check the client export. Look for starter items, loot pool entries and both quest costs.

{{editing}}

The dictionary describes the schema. It cannot catch bad row values. Repeat the reference check for each shipping target because filtering changes which rows are visible. After editing a spreadsheet, save it and rerun the same target with the same tags.

{{review}}

## Configuration | Choose TOML, YAML or CFS

### Choose policies per export

Existing projects can omit these options. Under `[targets.exports.policies]`, set `unsupported_index` and `unsupported_relation` to `"warn"` and run with `--dry-run` to check missing index features and reverse accessors. Use `"error"` to stop before writing files. The default `"skip"` preserves existing behavior.

Regenerate code and update callers when changing representations. Under `[targets.exports.typescript]`, `uint_policy = "bigint"` changes uint keys from numbers to values such as `2001n`. Under `[targets.exports.lua]`, `wide_integer_policy = "int"` requires signed 64-bit Lua integers and rejects overflow on export. Explicit `readonly = true` now protects module APIs against ordinary assignment. Rows remain writable.

Under `[targets.exports.gdscript]`, use `unsigned_64_policy = "int"` only if uint and uint64 fit signed 64-bit integers. The default string preserves the full range. Choose `optional_policy = "nullable"` for nulls, `enum_policy = "string"` for enum names or `builtin_policy = "components"` for dictionaries of raw vector and color components.

The two shared options apply to Rust, C++, Unreal, C#, Java, TypeScript, Lua tables, GDScript and Go. Relation checks cover `reverse_field` accessors. Run `doctor --diagnostic-format json` to inspect warnings. For Unreal, set `blueprint_unsigned_policy = "error"` under `[targets.exports.cpp_unreal]` with `support = "blueprint"` and your `api_macro` to reject uint32, uint and uint64 fields. The default `native` keeps the existing mapping.

### Import files and control visibility

The file extension selects the parser. Use an explicit project path for YAML and CFS. Keep import extensions and import a shared type directly where it is used.

{{checks}}

### Check the project configuration

For these two optional checks use only the **full examples archive** from the {{fullRelease}}. Run each command beside `examples.json`.

{{yamlCheck}}

{{editorCheck}}

Compare `yaml/ConfigForge.yaml` with `editor/ConfigForge.cfs`. In the YAML example change the second item ID to 101. The YAML check should report a range violation. Restore 2 and check again. The CFS project uses its own copy of the CSV.

{{cfs}}

## Validators | Check field and table rules

Use the installed CLI to see which rules are available and inspect the range validator before editing a schema.

```sh
config-forge validators list
config-forge validators describe range
```

### Run the rule showcase

{{runtimeDownload}} and run from the directory containing `examples.json`. The showcase imports the standard game plus `meta/showcase.toml`. A successful preview exits with status 0 and writes no files.

{{showcase}}

### Break a loot pool without breaking any individual weight

In a copy of `standard/data/loot_pools.csv`, change the first weight on line 3 from 50 to 51. Run the client preview.

{{checks}}

Pool 100 now totals 101. Each weight is positive, but `CF_VALIDATION_SUM_MISMATCH` identifies the broken group. Restore 50 and repeat. The rule below belongs to the loot table in `standard/meta/gameplay.toml`.

{{poolRule}}

For an automatic failure, repair and game query, run the [dungeon loot example](https://watsonsong.github.io/ConfigForge/en/loot/). If all rows in a pool disappear, use [parent-based group checks](https://watsonsong.github.io/ConfigForge/en/group-coverage/).

### Where to declare a rule

Place field rules under `[[tables.fields.validators]]` or `[[structs.fields.validators]]` immediately after their field. Place record, relation and group checks under `[[tables.validators]]`. Use `config-forge validators describe NAME` to inspect a rule and the [parameter reference](https://watsonsong.github.io/ConfigForge/en/parameters/) to check keys and defaults.

{{validatorCatalog}}

## Validation-Report | Give designers a validation report

### Generate a report

From the examples directory, export the client and request a separate HTML report. Use a disposable copy because this command writes files.

{{buildReport}}

### Read report details

Open `standard/client-report.html` from the examples root. For a failing export, locate the source row and correct the spreadsheet. Run the same command again and check the exit status. The report path controls only the extra report. A dry run does not write it.

## Schema-Docs | Publish a table dictionary

### Configure dictionary export

Build the schema documentation from the standard example.

{{dictionary}}

### Inspect dictionary output

Open `standard/out/schema_docs_html/index.html`. Follow an item reference to its destination table and check which fields form the key. Validate a data target separately before shipping.

## Runtime | Load matching runtime data and code

**Choose a language**　{{languageSupport}}

{{runtimeDownload}} or use the examples from your release. Run the command for your language beside `examples.json` with Python 3.9+ and the matching ConfigForge CLI. The Godot GDScript example also requires the matching Runtime ZIP.

### Python

Export the standard client. Copy `runtime/python/config_forge_runtime.py` from source and `out/client_code/python/client_config.py` next to your script. Run from the project root with Python 3.9+. For bin use `LazyGameData(FileLoader("out/client_data/binary", format="bin"))` from client_config. For MessagePack use `FileLoader("out/client_data/msgpack", format="messagepack")`. All three formats support eager and lazy reads. Use server_config with out/server_data/binary or out/server_data/msgpack. Only the ConfigForge MessagePack subset is supported (string-keyed maps, arrays, UTF-8 strings and float64). Only bin checks the layout revision. A failed table can be retried and `preload_all()` retains earlier successful loads. Keep the directory stable for each instance.

From the examples directory run `python3 cases/python_example.py /path/to/config-forge`. Add `--runtime ../config-forge-VERSION-runtime` to use a matching extracted Runtime ZIP. The script tests both targets and changes the price from 5 to 6 and back in a private copy.

```python
from client_config import GameData
from config_forge_runtime import FileLoader

data = GameData.load(FileLoader("out/client_data/json"))
assert data.items.get_by_id(2001).price == 5
```

### Go

Install Go 1.26+ and Python 3.9+. From the extracted examples directory run `python3 cases/go_example.py /path/to/config-forge`. Add `--runtime ../config-forge-VERSION-runtime` to use a matching Runtime ZIP. Expect JSON, bin and MessagePack checks before and after changing item 2001 from 5 to 6. The script uses a temporary copy.

Add a `go` export with `output = "app/gamecfg"` alongside the data export. The default package is gamecfg. Copy runtime/go into the application as forge. In the main go.mod require `github.com/watsonsong/ConfigForge/runtime/go v0.0.0` and replace that module with `./forge`. See cases/go_check.go for imports. Pass `forge.Files{Root: os.DirFS("data"), Format: "bin"}` to `gamecfg.Load`, check the error and call `data.Items().ByID(2001)`. Use `NewLazy` for concurrent on-demand access. Keep the data directory unchanged during its lifetime. On schema mismatch restore the matching code, module and data together. Only the ConfigForge MessagePack subset is supported.

### Godot GDScript

From the examples folder run `python3 cases/godot.py --runtime ../config-forge-VERSION-runtime --output game` with the matching CLI on PATH. Replace VERSION and use an empty destination path. Open game/project.godot in Godot 4.7 or 4.8. The main scene checks JSON, bin, indexes, forward relations and retry. Keep loader.gd and integer.gd together and include raw data files in the export preset.

Set `unsigned_64_policy` under `[targets.exports.gdscript]` to `string` (default, full uint and uint64 range) or `int` (reject values above 9223372036854775807). Regenerate after changing policy. Use `GameData.load_all(loader)` for eager loading or `GameData.lazy(loader).fetch("items")` for one table. Check the error before using a failed result.

### Use the Runtime package

For `cases/run.py`, append `--cli PATH` if the CLI is outside your PATH. Choose a new output directory on each run or omit `--output` to discard the copy after the test.

For a self-contained demo skip to C# or C++ below. For a game project get the CLI, examples and `config-forge-<version>-runtime.zip` from {{buildLink}}. Rename the folder containing `runtime.json` to `sdk` beside the folder containing `examples.json`. Run one command beside `examples.json`.

{{consumerCommands}}

The runner checks both manifests against the CLI, exports the standard client and compiles only the readers from `../sdk/runtime/`. Expect `PASS csharp` or `PASS cpp`. Both check that quest 5001 spends item 2001, Iron Ore. If a manifest is missing, check for a second archive layer. For missing readers or mismatched versions extract a fresh set from one build.

**C#**　Open `game-csharp/reader/`. Compile `ReferenceGameConfig.cs` with the readers for your formats. System.Text.Json needs both `json_reader` and `system_text_json_reader`. This test also includes `messagepack_reader` and `binary_reader`. Replace the test environment variables with your game's data paths as shown below.

**C++**　Open `game-cpp/reader/CMakeLists.txt`. Use `add_subdirectory(runtime/cpp)` and link `config_forge_runtime::binary_reader`. Compile the generated `reference_game_config.cpp` with its headers and define `CONFIG_FORGE_USE_BINARY_RUNTIME_READER`. Load `out/client_data/binary`. The translation test also needs `I18N_MO`.

**Switch to your own tables.** Export your game target using the same CLI, update data and code together, and replace the quest assertion with a known game record. These tests run on .NET and C++17. Check [engine mappings](https://watsonsong.github.io/ConfigForge/en/engine-mappings/#verify-conversions) separately in Unity or Unreal.

### From one item to related tables

You can start here. Match `config-forge --version` to `examples.json`. Keep the sword output unchanged. These commands build separate copies of the standard game. C#, C++ and TypeScript resolve item **2001**, Iron Ore, through quest 5001. Rust looks it up by ID. Changing sword 1001 has no effect on these checks.

### C# with JSON, MessagePack and binary files

Install the .NET 8 SDK. This command exports the standard `client` target, compiles its generated `reference_game_config.cs` together with the readers and runs the checks. Expect `PASS csharp`.

{{csharpRun}}

Open `demo-csharp/reader/Program.cs`. Start with `ConfigForgeJsonRuntimeDataLoaderAdapter` and the absolute path to `out/client_data/json` inside the saved project. The following excerpt from `CheckRuntime` checks that quest 5001 spends Iron Ore and resolves the same object as a direct lookup.

{{csharpRead}}

To switch formats, pair `ConfigForgeMessagePackRuntimeDataLoaderAdapter` with `msgpack/` or `ConfigForgeBinaryRuntimeDataLoaderAdapter` with `binary/` under the same data root. The runner sets `DATA_DIR`, `MSGPACK_DATA_DIR` and `BIN_DATA_DIR` for you. In `CheckLazyRuntime` the first item lookup opens one table, the second reuses it and `PreloadAll()` loads the remaining tables.

### C++17 with the binary reader

Install a C++17 compiler and CMake 3.20+ with CTest. This example uses the bundled binary reader and translation catalog. It runs without RapidJSON, gettext or Rust. Expect `PASS cpp`.

{{cppRun}}

Open `demo-cpp/reader/CMakeLists.txt` to see how to compile `runtime_check.cpp` alongside `out/client_code/cpp/reference_game_config.cpp`. The runner points `DATA_DIR` at `out/client_data/binary`. These lines come from the test program.

{{cppRead}}

Check both pointers and the optional costs list before indexing it. The first cost's `LookupItemId(data)` should return `item`. If `item->GetRarity(data).NameText()` fails to return “普通”, check that `I18N_MO` points to `i18n/zh_CN/reference_game_config.mo`.

### TypeScript on Node.js

Install Node.js 22+ and TypeScript 5.9+ with `node` and `tsc` on PATH. Run from the directory containing `examples.json`. The runner copies the generated module to `reader/generated.ts`, compiles it and uses the Node.js filesystem loader. Expect `PASS typescript`.

{{typescriptRun}}

Open `demo-typescript/reader/runtime_check.ts`. After loading the client data, check that the first cost of quest 5001 resolves to the indexed item.

{{typescriptRead}}

The harness checks synchronous and asynchronous reads of JSON, MessagePack and binary data. The bundled `msgpack.cjs` decoder supports the test fixtures only. Use a complete MessagePack implementation in your game. If a module is missing, run the example through the wrapper to prepare local modules before compiling.

### Lua with embedded data

Install Lua 5.3 or 5.4. The runner sets `LUA_CONFIG_ROOT` to `out/client_lua`. Generated Lua modules contain their own data. Expect `PASS lua`.

{{luaRun}}

Inspect `demo-lua/reader/runtime_check.lua`. Set `package.path` before requiring the root module. The first lookup loads the item table. Missing keys return `nil`.

{{luaRead}}

Follow `game_rules.starter_items(config)` to check the first starter item at index 1. Call `config.preload_all()` to load remaining tables.

### Java with the JDK

Use JDK 11+ with `javac` and `java` from the same installation. The runner compiles `ReferenceGameConfig.java` and the readers directly into `classes/`. Expect `PASS java`.

{{javaRun}}

In `demo-java/reader/RuntimeCheck.java`, `checkRuntime` verifies that Iron Ore has rarity 2 and that the second cost of quest 5002 resolves to item 2002.

{{javaRead}}

Repeat the checks through `checkLazyRuntime` to see when each table opens. The same tests run against JSON, MessagePack and binary files. Keep the generated package name `referencegame.config` when moving these files into an IDE.

#### Select Java readers

For Java and Kotlin/JVM, set `emit_runtime_adapters = true` and `runtime_adapter_formats = ["bin"]` under `[targets.exports.java]`. Compile the generated file with only `runtime/java/binary_reader/src`. For `json` and `messagepack`, add the corresponding `json_reader/src` and `messagepack_reader/src` roots. Select one or more distinct formats, or omit the list to keep all three. Remove the list when adapters are disabled. Export the data separately. The bundled examples use all three adapters, so remove unused calls when adapting them.

### Kotlin/JVM

Use `type = "java"`, a JDK 11+ with matching `java` and `javac`, and `kotlinc` on PATH. Run from the extracted examples directory.

{{kotlinRun}}

Expect `PASS kotlin`. Open `demo-kotlin/reader/KotlinCheck.kt`. It imports `ReferenceGameConfig` as `C` and reads bin, JSON and MessagePack using the same Java classes. A missing unique key returns null. Use `?.` or a nullable type, and `checkNotNull` for required rows.

{{kotlinRead}}

In a Kotlin/JVM Gradle module, register the generated Java directory and the selected reader source roots in `sourceSets.main.java`. Put Kotlin in `app/src/main/kotlin`. Make both `compileKotlin` and `compileJava` depend on export and target JVM 11. Point the loader at the matching directory under `out/client_data` (`binary`, `json` or `msgpack`). Android assets and multiplatform common code are outside this example.

### JVM server snapshots

Run `config-forge --project ConfigForge.toml --target server` in the standard project directory. Compile `out/server_code/java/ServerConfig.java` with both the binary and MessagePack Java readers. Read from `out/server_data/binary` or `out/server_data/msgpack`. The server omits client-only item names.

For hot reloads, also compile `runtime/java/snapshots/src` from the runtime archive. Import `configforge.runtime.snapshots.*`, `configforge.runtime.binary.*` and `referencegame.server.ServerConfig as C`. On the publisher, generate a manifest for each finished binary directory. Deliver it through a trusted channel.

```kotlin
// Publisher
val v1 = SnapshotBatch.manifest(1L, dir1, ".bin")
val v2 = SnapshotBatch.manifest(2L, dir2, ".bin")

// Server startup
val store = SnapshotStore<C.GameData>(dir1, v1, { batch ->
    C.GameData.load { name ->
        C.ConfigForgeBinaryRuntimeDataReaderAdapter(
            ConfigForgeBinaryRuntimeDataReader(batch.read(name + ".bin")))
    }
}, { data -> requireNotNull(data.items.getById(2001L)) })

// Request handler
val root = store.current().root()
val rarity = root.items.getById(2001L)?.rarity(root)

// Separate update task
store.reload(dir2, v2)
```

Capture one root per request, including across suspension points. Java callers use the same API. Array getters return copies. Reload runs synchronously and publishes the entire validated root. Exceptions leave the previous snapshot active. Retry after repair. Never regenerate the expected manifest from received files. Versions must increase, even when republishing older data for rollback. The host schedules updates and selects the startup version. Budget for retained roots and temporary allocations.

### Pick a target for your game

To generate files without running a harness, run this command from the examples root.

{{build}}

| Target | Integration | First check |
| --- | --- | --- |
| `client` | Pair `standard/out/client_code/` with `standard/out/client_data/` from this build | Verify item 2001, then test a missing key |
| `client` with TypeScript | Await `GameData.load(loader)` | `data.items.getById(2001)` |
| `client` with Java | Call `ReferenceGameConfig.GameData.load(loader)` | `data.getItems().getById(2001)` |
| `client` with Lua | Load the embedded tables from `out/client_lua` | `config.items().get_by_id(2001)` |
| `server` | Rust with MessagePack or binary data | Test a server-only record |
| `client_unity` or `server_dotnet` | Code only | Export compatible data with matching tags and visible fields |

{{runtimeSource}} includes the TypeScript and Lua harnesses. If binary loading reports a schema revision mismatch, regenerate both code and data together. Keep the same target, tags and build revision in the deployment.

### Rust and related rows

With Rust 1.85+ and Cargo, run `python3 cases/run.py inventory --output demo-inventory` to verify stack limits and capacity. Expect `PASS inventory`. In a loaded game, pass `data: &impl GameDataAccess` to the following query and handle missing rows separately from reader failures.

{{lookup}}

### Follow a composite reference

Quest 5001 has two costs. The first uses the default origin kind 1 and resolves class 1 at level 2. The second uses kind 2 and resolves entry 2 in loot pool 100. The discriminator selects one table. A matching key in another table cannot substitute for a missing row.

{{runtimeOrigin}}

Find the quests that would break if you removed the second entry.

{{runtimeRefs}}

Look for `costs[1].origin_id` in quests 5001 and 5002. One comes from a JSON cell and the other from expanded columns. With `allow_empty` the entire key can be empty. Omitting only the step produces an error on `origin_step`. An unknown kind produces an error on `origin_kind`.

## Indexes | Choose an index for a game query

### Unique and grouped indexes

Use a unique key to fetch one item. Use a group when several rows share a rarity. A loot entry number is unique only within its pool, so look it up with both fields.

{{lookup}}

### Ordered queries

For a progression curve, group by class and order by experience. Use the last threshold at or below the player's XP. For eligibility windows use an interval index and decide whether both bounds count.

## Index-Cookbook | Six queries with generated Rust readers

Build the standard client without extra tags. These assertions use its default rows. Each snippet assumes a loaded game data accessor.

{{build}}

### Items and composite keys
{{lookup}}

### Experience thresholds
{{growth}}

### Weighted tickets
{{tickets}}

### Draw without repeating a reward group
{{exclusion}}

### Level eligibility
{{intervals}}

### Reverse references
{{origins}}

## Index-Operations | Diagnose missing rows and expensive lookups

### Check the query scope

Check the active target and tags before debugging a lookup. Confirm the key type and field order. For an empty interval result, test the lower bound, upper bound and one value beyond the upper bound.

{{intervals}}

### Estimate dense storage

Dense storage depends on the span between IDs. Compare that span with the number of records before choosing it.

### Estimate weighted draw costs

A prefix sum pays a preparation cost to reduce repeated draw work. Benchmark with representative pool sizes and update rates.

## CLI | Preview and export safely

Run this check from the root of either examples archive. A dry run reads and validates data and plans the outputs without writing artifacts.

{{checks}}

To write the standard client artifacts, run the following command. Check the exit status before publishing any output.

{{build}}

Use `config-forge --help` for the options of your installed version. A project environment check with `doctor` does not replace row validation.

{{commands}}

{{buildOptions}}

### Exit codes

Check the exit code before reading files. Zero indicates success, including warnings. Code 1 covers build and report option errors. Code 2 indicates argument parsing failed, for example on a missing required option.

## Tutorial | From a spreadsheet to two game targets

{{swordPath}}

### Change one cell

{{lab_sword}}

Change attack from 10 to 15. Try 150 or text, then restore 15. The ID stays fixed while the displayed attack changes. This browser preview checks the range only. Run the [CLI walkthrough](https://watsonsong.github.io/ConfigForge/en/quick-start/) to write and read a real file.

<!-- preview sword -->

{{swordCsv}}

### Compare two targets

The standard game uses required and excluded tags. Switch from client to server. Quest 5002 disappears and 5004 becomes visible. Turn on the broken reference and look for the client-only prerequisite. Reset to restore the original fixture.

<!-- preview targets -->

### Follow the potion exercises in the Chinese lab

{{lab_bare}}

A login reward and a dungeon each request two potions. A daily limit of three only works if both use the same player ledger. The game server must track grants, while the exported item definition supplies the limit.

Change the daily cap and compare a shared ledger with two independent ledgers.

### Catch a bad cell

{{lab_types}}

Try a nonnumeric limit. Fix the cell before exporting.

### Keep the grant limit private

{{lab_forge}}

Switch between client and server. The icon belongs on both sides, while the grant limit can stay private.

### Trace a missing skin

{{lab_visibility}}

Hide the referenced skin from the client and inspect the missing reference.

### Regenerate after a rename

{{lab_generate}}

Rename a field and compare handwritten access with regenerated code.

### Keep the last good build

{{lab_forgecheck}}

Simulate one failed target and inspect which files remain available.

## Index-Tutorial | Explore runtime indexes

Move experience from 350 to 400. Class 2 crosses the threshold for level 3 exactly at 400. At 399 it still uses level 2. Compare both classes at the same experience.

### Read the thresholds

{{lab_growth}}

The following columns come from `standard/data/class_levels.csv`. Select the class first. Within that group take the last threshold less than or equal to the available XP.

{{xpRows}}

### Test other boundaries

- [Inventory](https://watsonsong.github.io/ConfigForge/en/inventory/) — compare 999 units with 1001. The second grant needs two slots.
- [Loot](https://watsonsong.github.io/ConfigForge/en/loot/) — move the level from 20 to 23. Check which pool disappears, then draw twice and inspect excluded reward groups.
- [Quests](https://watsonsong.github.io/ConfigForge/en/quests/) — switch classes after completing quest 5001. A matching prerequisite alone cannot unlock a quest.

### More exercises in Chinese

Open each Chinese lab to change the sample inputs.

### Choose a lookup key

{{lab_lookup}}

Look up item 2001 by ID. Entry 1 occurs in several pools, so supply both the pool and entry IDs.

### Check ticket boundaries

{{lab_tickets}}

In pool 100, ticket 49 awards ore and ticket 50 awards wood. Tickets start at zero.

### Exclude a reward family

{{lab_exclusion}}

Draw ore, then inspect the remaining candidates. Wood belongs to the same family, so it drops out too.

### Check level eligibility

{{lab_intervals}}

Compare levels 20 and 23. Filter the candidates before drawing a reward.

### Find the source of an item

{{lab_origins}}

Start at item 2001 and follow incoming drops. Compare with 3002, which has no drop in this table.

### Estimate dense storage

{{lab_dense}}

Keep three IDs and widen their span from 3 to 12. Empty slots count toward the allocation.

### Estimate prefix sum costs

{{lab_cost}}

Compare one draw with 10,000 draws. A cached prefix sum assumes a fixed candidate set.

The final two exercises estimate storage and operation counts. Measure actual memory use and latency in your game before choosing a representation.

## Data-Model | Define tables, fields and relationships

### Choose the shape of a record

| Game question | Model | How to identify a value |
| --- | --- | --- |
| Which item was spent? | Collection `items` | A unique item ID |
| What are the starting items? | Object `game_rules` | One global row, then its `starter_item_ids` field |
| Which loot entry is this? | Collection `loot_pools` | Both `pool_id` and `entry_id` |
| How many units of each item? | A list of `QuestCost` structures | Keep ID and amount together in each element |

Start with [the DSL sword](https://watsonsong.github.io/ConfigForge/en/quick-start/) for a new table. The following excerpts come from `standard/meta/gameplay.toml` in the standard project. {{runtimeDownload}}. Run from the examples root and edit a copy.

### Constrain a value with an enum

{{questKind}}

In `standard/data/quests.csv` change the `quest_type` of quest 5002 on line 4 from `story` to `stroy`. Run the client preview. Expect `CF_DATA_INVALID_TYPE`. Restore `story`. A valid but unintended `side` value still needs a game design review.

{{checks}}

### Keep a list element intact

{{questCost}}

These are the first two members of the cost type. A missing amount defaults to 1. Explicit zero violates the minimum. An absent cost and one item costing zero have different meanings. The containing quest field limits the number of costs.

{{questField}}

Quest 5001 stores costs in one JSON cell. Quest 5002 uses columns such as `costs[1].item_id` and `costs[1].amount`. Both representations give the reader an ordered list. [Follow a cost to the item table](https://watsonsong.github.io/ConfigForge/en/relations/) or [experiment with the model](https://watsonsong.github.io/ConfigForge/en/modeling/).

### Check assets and release visibility

In the separate [first project](https://watsonsong.github.io/ConfigForge/en/first-project/), inspect the ID type, icon search path and row tags together. Keep its project and CSV with this declaration.

{{meta}}

## Target-Validation | Validate the client and server views

### Filter rows and fields by target

A target selects the tags used for filtering. Check table, row and field visibility before checking a reference. If a client item references a skin only the server exports, the item cannot resolve that skin on the client even though both source rows exist. Correct the visibility or the ID and preview both targets again.

{{checks}}

## Parameters | Project and validator parameter reference

Read the TOML project schema from the root down. Use the type column to find the next block. Required means statically required by that object. Conditional checks and generator options still apply. A dash in the default column means the schema does not declare a default.

{{reference}}

## Assets | Resolve icons and build asset manifests

### Configure asset search paths

Register a search path in the project, declare a texture kind in Meta and bind the item icon to it. Check the path relative to the declared root, extension and letter case on the target filesystem. Use the first project files for this check.

{{project}}

### Validate asset references

With the shipping target selected, remove the iron sword icon from a disposable copy, run the dry run and inspect the failure. Restore the file and repeat. Use an asset_manifest task for a list of references. A manifest does not copy the referenced assets.

## Validation-Recipes | Pick a validation rule for game data

Use a field rule for a price range, a record rule for a comparison between two columns and a grouped sum for loot weights. Keep each rule under its owning field or table. A valid individual probability cannot guarantee the pool total. Run the check on the actual target.

{{recipes}}

## Relations | Validate lists, groups and references

### Follow an item through a list

{{runtimeDownload}} and work on a copy beside `examples.json`. Run the middle command before changing any ID. It finds the incoming references to Iron Ore for the client target. Expect starter items, loot and two quest costs.

{{editing}}

In `standard/data/quests.csv` locate quest 5002 on line 4. Change one cell at a time and run this preview after each edit and repair.

{{checks}}

| Column | Change | Expected result | Restore |
| --- | --- | --- | --- |
| `costs[1].item_id` | 2002 → 404 | `CF_VALIDATION_FOREIGN_KEY` at the second element | 2002 |
| `costs[1].amount` | 3 → 0 | `CF_VALIDATION_RANGE_VIOLATION` at the same element | 3 |

A valid item ID cannot repair an invalid quantity. The first cost remains unchanged. The following lines come from the TypeScript harness. They compare quest 5001's first cost with a direct lookup of item 2001.

{{typescriptRead}}

{{typescriptRun}}

### Prevent cycles across quests

The standard quest table names its prerequisite relation `prerequisite_quest`. Quest 5002 already depends on 5001. Giving 5001 the prerequisite 5002 closes a cycle. Both IDs exist, so an existence check alone passes.

{{questRules}}

Run the [quest example](https://watsonsong.github.io/ConfigForge/en/quests/) to reproduce `CF_VALIDATION_NO_CYCLE`. For a multi-column key such as class and level, pass both components in index order. For a tagged reference, select the branch first. [Inspect both origin branches](https://watsonsong.github.io/ConfigForge/en/runtime/).

## Group-Coverage | Detect missing groups

### Find a pool with no active entries

{{runtimeDownload}} and use a disposable copy of `cases/coverage/`. From the examples root, preview the unmodified project. It should pass.

{{coverageRun}}

The parent file `pools.csv` has two pools numbered 7. Only region 2 is enabled. The second line contains display labels.

{{parents}}

The detail file `entries.csv` supplies exactly one active row for region 2.

{{details}}

### Reproduce both failures

1. Delete the data row in `entries.csv` but keep both header lines. Run the preview. Expect `CF_VALIDATION_GROUP_COUNT` on `pools.csv` line 4. There is no detail row to mark.
2. Paste the data row back twice. The second copy violates the maximum. Inspect `entries.csv` line 4.
3. Keep one active row. Run again and confirm a successful exit. Changing `active` to `false` would again leave zero matching entries.

### Why the parent key matters

{{coverageRule}}

`owner_pool` maps `(area, pool_id)` to `(region, pool)` through the unique `by_region` index. The parent's primary ID is a separate field. `parent_when` selects which parents must be covered. `when` selects which visible children count. The bounds include both endpoints.

A local `group_by` can only see groups represented by rows. Use a parent relation to include missing groups. Use a separate foreign key check to reject unknown parents. Filtering parents for coverage alone does not forbid links to a disabled pool.

## Engine-Mappings | Map colors, vectors and integers

Keep the data definition independent of the engine. Choose the language and its profile in the export task. Check the emitted type, includes or namespaces and runtime conversion together. Verify the same vector and color in both readers before changing the profile. In the standard project, `client_unity` uses `profile = "unity"` and writes `out/client_code/unity`. The `server_dotnet` target uses `profile = "dotnet"` and writes `out/server_code/dotnet`. Both generate code only. Inspect the namespaces before adding either output to a game.

### Unity and Unreal export tasks

The two excerpts below come from the engine mapping walkthrough. Add the chosen task under a target that already exports data. Adjust output paths and names to match your game.

For Unity, keep the platform types in the C# export settings. Fully qualified names work without extra imports. If you shorten them, supply the corresponding namespaces in `using`.

{{unityExport}}

For Unreal, select the `cpp_unreal` generator. Set `api_macro` to your module's export macro and choose a type prefix that will not collide with existing game classes.

{{unrealExport}}

### Verify conversions

| Backend | What to check before compiling |
| --- | --- |
| .NET | Ensure the project references the mapped `System.Numerics` types. |
| C++ | Make the mapped type visible to the generated code and support positional construction or aggregate initialization. |
| Java | Use a qualified class name with a constructor accepting the components in order. |
| TypeScript | For `cocos_creator`, set `cocos_import` if the engine types are re-exported from a module other than `cc`. |

For a baseline, run the [C# and C++ readers](https://watsonsong.github.io/ConfigForge/en/runtime/). Check that the spawn position has X = 1.5 and Z = 3.5 and that rarity 2 retains its white color. After switching profiles, repeat these checks in the engine with the matching data. The standalone reader tests do not compile Unity or Unreal projects.

## Errors | Error code dictionary

Check the target, table, row and field in the diagnostic. Fix the input and repeat the same check with the original tags. In the sword example, restore attack from 150 to 15 on row two before retrying.

{{swordBuild}}

{{diagnostics}}

## Modeling | Model quests and items

### Catch a misspelled task type

{{lab_enums}}

Quest 5001 is a story quest. Try stroy and restore story. An enum can reject an unknown value, but side is a valid value even when the designer intended story.

<!-- preview kind -->

{{questKind}}

### Keep each material with its quantity

{{lab_costs}}

Quest 5002 stores the item ID and amount together in each QuestCost element. Set costs[1].amount to zero to see a range error. Restore 3, then try item 404 to isolate a missing reference.

<!-- preview cost -->

{{questField}}

### Share IDs across different kinds of items

{{lab_fragments}}

Materials use a stack fragment. Weapons use attributes and skill. Armor uses attributes alone. Remove attributes from a weapon to break the skill requirement. Restore it and add stack to trigger exclusion. These experiments check only the selected rules.

<!-- preview fragments -->

To verify the actual source cells, follow the [data model](https://watsonsong.github.io/ConfigForge/en/data-model/) and [relationship checks](https://watsonsong.github.io/ConfigForge/en/relations/).
