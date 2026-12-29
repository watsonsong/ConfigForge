# ConfigForge field guide

## Quick-Start | Export your first sword with ConfigForge DSL

{{runtimeDownload}} for the sword and runtime readers. For editor projects, get the full examples archive from the {{fullRelease}}. Compare `config-forge --version` with `version` in `examples.json`. For development builds use the CLI and examples from one CI run. Run commands beside `examples.json`.

Install the CLI from a platform archive, add it to PATH and run `config-forge --version`. Create a sword directory with two UTF-8 files or use sword/ from the matching examples archive. No editor extension is required.

### sword/items.csv

{{swordCsv}}

### sword/ConfigForge.cfs

{{swordCfs}}

### Export and test the limit

Run from the parent of sword/. Row two holds data immediately after the header.

{{swordBuild}}

Check `sword/out/items.json` for ID 1001 and `"attack": "15"` in rows. Change 15 to 150 and retry. Expect `field.range_violation` on row 2. Restore 15 and rerun. Add `--dry-run` to check without writing. Reload the output in your game.

### Read back the exported sword

Use Python 3.9+ from the examples root. If you created `sword/` by hand, copy `cases/` beside it. After a successful export, run this check.

{{readSword}}

Expect `PASS sword · Iron Sword · id=1001 · attack=15`. Change attack to **16** in `sword/items.csv`, repeat the export and check its exit status. Then run the next command.

{{readChanged}}

The argument is the expected attack. The script finds ID 1001 and converts the JSON string to an integer. A failed export can leave an older file in place. Check your working directory and output path if the value is still 15. Restore 15 and export again.

Continue with [DSL fields and indexes](https://watsonsong.github.io/ConfigForge/en/dsl/) or [load generated code in C#, C++ or Rust](https://watsonsong.github.io/ConfigForge/en/runtime/). The sword exports JSON only. The next project adds related tables and generated readers.

## DSL | ConfigForge DSL syntax reference

Use `--project ConfigForge.cfs` to select a CFS entry. Import shared types directly with `import "types.cfs";`. Paths are relative to the importing file. Statements end in a semicolon. Use double quotes for strings, // for comments and /// for descriptions.

### Sources and defaults

{{dsl0}}

Defaults apply to this file. Use `source csv("items.csv");` inside a collection or `source xlsx("Items.xlsx", "Weapons");` for a worksheet. Use `override_source` to declare overrides. Check the first exported row.

### Types and fields

{{dsl1}}

Fields take a name, type, optional annotations and an optional default. Use `rarity: Rarity;` for an enum, `stats: Stats;` for a struct and `ids: uint32[];` for a list. Range endpoints are inclusive. Use `@length(min = 1)` for length and `@export_any(client)` for visibility.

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

## Editing | Find dependencies before changing an ID

From either examples root, generate the data dictionary, inspect direct references to Iron Ore (item 2001), then check the client export. Look for starter items, loot pool entries and both quest costs.

{{editing}}

The dictionary describes the schema. It cannot catch bad row values. Repeat the reference check for each shipping target because filtering changes which rows are visible. After editing a spreadsheet, save it and rerun the same target with the same tags.

## Configuration | Choose TOML, YAML or CFS

The file extension selects the parser. Use an explicit project path for YAML and CFS. Keep import extensions and import a shared type directly where it is used.

{{checks}}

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

Try an out-of-range ID in the YAML example. A weight total needs a group check instead. In the standard project, inspect the sum rule for loot pools before changing the weights. Proportional weights can still violate an explicit total.

## Validation-Report | Give designers a validation report

From the examples directory, export the client and request a separate HTML report. Use a disposable copy because this command writes files.

{{buildReport}}

Open `standard/client-report.html` from the examples root. For a failing export, locate the source row and correct the spreadsheet. Run the same command again and check the exit status. The report path controls only the extra report. A dry run does not write it.

## Schema-Docs | Publish a table dictionary

Build the schema documentation from the standard example.

{{dictionary}}

Open `standard/out/schema_docs_html/index.html`. Follow an item reference to its destination table and check which fields form the key. Validate a data target separately before shipping.

## Runtime | Load matching runtime data and code

{{runtimeDownload}} or open the examples from your release. Run one example from the directory containing `cases/` and `standard/`. Install Python 3.9+ and the matching ConfigForge CLI. Append `--cli PATH` if it is outside your PATH. Choose a new output directory on each run or omit `--output` to discard the copy after the test.

### From one item to related tables

You can start here. Match `config-forge --version` to `examples.json`. Keep the sword output unchanged. These commands build separate copies of the standard game. C# and C++ resolve item **2001**, Iron Ore, through quest 5001. Rust looks it up by ID. Changing sword 1001 has no effect on these checks.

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

Use a unique key to fetch one item. Use a group when several rows share a rarity. A loot entry number is unique only within its pool, so look it up with both fields.

{{lookup}}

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

Check the active target and tags before debugging a lookup. Confirm the key type and field order. For an empty interval result, test the lower bound, upper bound and one value beyond the upper bound.

{{intervals}}

Dense storage depends on the span between IDs. Compare that span with the number of records before choosing it. A prefix sum pays a preparation cost to reduce repeated draw work. Benchmark with representative pool sizes and update rates.

## CLI | Preview and export safely

Run this check from the root of either examples archive. A dry run reads and validates data and plans the outputs without writing artifacts.

{{checks}}

To write the standard client artifacts, run the following command. Check the exit status before publishing any output.

{{build}}

Use `config-forge --help` for the options of your installed version. A project environment check with `doctor` does not replace row validation.

## Tutorial | From a spreadsheet to two game targets

{{swordPath}}

Start with a single sword. Change attack from 10 to 15, try invalid text and restore a valid integer. The ID stays fixed while the game display changes.

A login reward and a dungeon each request two potions. A daily limit of three only works if both use the same player ledger. The game server must track grants, while the exported item definition supplies the limit.

1. Change the daily cap and compare a shared ledger with two independent ledgers.
2. Try a nonnumeric limit. Fix the cell before exporting.
3. Switch between client and server. The icon belongs on both sides, while the grant limit can stay private.
4. Hide the referenced skin from the client and inspect the missing reference.
5. Rename a field and compare handwritten access with regenerated code.
6. Simulate one failed target and inspect which files remain available.

{{basicLabs}}

## Index-Tutorial | Explore runtime indexes

Use the standard game data to test query boundaries. Try an unknown item, an exact XP threshold and a ticket on the edge of two weight ranges. Then compare group exclusion, level windows and reverse references.

{{indexLabs}}

The final two exercises estimate storage and operation counts. Measure actual memory use and latency in your game before choosing a representation.

## Data-Model | Define tables, fields and relationships

Start with a collection for multiple rows or an object for one global record. Declare a stable primary key before linking other tables. Choose the integer width for your largest ID, then check the language mapping. Treat a missing value, an explicit zero and an empty list separately. Verify the result on exported rows.

For the item table below, check how the identifier is required, how the texture is resolved and how shipping tags affect rows. Keep the matching project and data from First Project.

{{meta}}

## Target-Validation | Validate the client and server views

A target selects the tags used for filtering. Check table, row and field visibility before checking a reference. If a client item references a skin only the server exports, the item cannot resolve that skin on the client even though both source rows exist. Correct the visibility or the ID and preview both targets again.

{{checks}}

## Parameters | Project and validator parameter reference

Read the TOML project schema from the root down. Use the type column to find the next block. Required means statically required by that object. Conditional checks and generator options still apply. A dash in the default column means the schema does not declare a default.

{{reference}}

## Assets | Resolve icons and build asset manifests

Register a search path in the project, declare a texture kind in Meta and bind the item icon to it. Check the path relative to the declared root, extension and letter case on the target filesystem. Use the first project files for this check.

{{project}}

With the shipping target selected, remove the iron sword icon from a disposable copy, run the dry run and inspect the failure. Restore the file and repeat. Use an asset_manifest task for a list of references. A manifest does not copy the referenced assets.

## Validation-Recipes | Pick a validation rule for game data

Use a field rule for a price range, a record rule for a comparison between two columns and a grouped sum for loot weights. Keep each rule under its owning field or table. A valid individual probability cannot guarantee the pool total. Run the check on the actual target.

{{recipes}}

## Relations | Validate lists, groups and references

Check for duplicate members inside one reward list before comparing two lists. For cross-table comparisons, select a named relationship and check how empty lists and missing targets are handled. Change one referenced ID in a copy, then inspect the incoming references before restoring it.

{{editing}}

## Group-Coverage | Detect missing groups

A check over existing reward rows cannot detect a pool with no rows. Start from the parent pool table to enumerate expected groups. Check the minimum count for each enabled pool, including empty ones. Test both a missing group and an unexpected combination before publishing.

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

Quest 5001 is a story quest. Try stroy and restore story. An enum can reject an unknown value, but side is a valid value even when the designer intended story.

### Keep each material with its quantity

Quest 5002 stores the item ID and amount together in each QuestCost element. Set costs[1].amount to zero to see a range error. Restore 3, then try item 404 to isolate a missing reference.

### Share IDs across different kinds of items

Materials use a stack fragment. Weapons use attributes and skill. Armor uses attributes alone. Remove attributes from a weapon to break the skill requirement. Restore it and add stack to trigger exclusion. These experiments check only the selected rules.

Interactive lessons in Chinese

{{modelLabs}}
