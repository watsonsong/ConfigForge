# <img src="docs/brand/configforge-icon.svg" width="48" alt=""> ConfigForge

<!-- generated:sword · npm run docs:build --prefix tools/docs -->

**ConfigForge turns Excel and CSV tables into game data and lookup code.** Choose which fields go to the client and server. ConfigForge validates each export.

**Supported languages**　C# · C++ · GDScript (Godot) · TypeScript · Lua · Python · Go · Java · Kotlin/JVM · Rust<br>
**Data formats**　JSON, binary or MessagePack, depending on the language. Lua modules include the data.

One potion table supplies both builds. The client gets the icon ID. Only the server gets the daily limit. If the referenced icon is missing from the client data, ConfigForge flags it during export.

**[Try from source](#try-the-sword-from-source)**　[Download CLI and examples](#download-the-cli-and-examples)　[简体中文](README.zh-CN.md)

## One iron sword, from spreadsheet to game

Start with the CSV row `1001,Iron Sword,15`. Use ConfigForge DSL (`.cfs`) to set the attack range and index items by ID.

```cfs
@range(1, 99) attack: u32;
primary unique index by_id(id);
```

Set the attack of Iron Sword to **150** and validation flags CSV row 2 with `CF_VALIDATION_RANGE_VIOLATION`. Restore **15** to export `items.json` and a Lua module.

```lua
local sword = require("game").items().get_by_id(1001)
print(sword.attack)  -- 15
```

### Try the sword from source

Run at the root of the [source ZIP](https://github.com/watsonsong/ConfigForge/archive/refs/heads/main.zip) with Rust and Python 3.9+. No sign-in required.

```sh
cargo build --locked
python3 tools/distribution/try_sword.py
```

`PASS Iron Sword 1001` confirms export, rejection and recovery. With Lua installed, the script also checks the generated lookup.

### Download the CLI and examples

Sign in to GitHub. From the **Ready** list of [one successful build](https://github.com/watsonsong/ConfigForge/actions/workflows/ci.yml?query=branch%3Amain+event%3Apush+status%3Asuccess), download your platform and `examples`. Unpack both layers and add the CLI to PATH. Expired artifacts? [Use the source](#try-the-sword-from-source).

Match `config-forge --version` to `examples.json`. In that directory, export the sword and read it back with Python 3.9+.

```sh
config-forge --project sword/ConfigForge.cfs --target client
python3 cases/read_sword.py 15
```

**From one row to related tables**　Each command uses a fresh directory. Lua reads the edited copy. C# and C++ each verify the original project.

| Task | Run in the examples package | Expected result |
| --- | --- | --- |
| [Quest 5001](tools/distribution/cases/README.md#quest-5001--任务改表) · Lua 5.3+ | `python3 cases/run.py review --output ore-review` | 2003 · Health Herb |
| C# · .NET 8 SDK | `python3 cases/run.py csharp --output demo-csharp` | `PASS csharp` · 2001 Iron Ore |
| C++ · CMake 3.20+ · CTest · C++17 | `python3 cases/run.py cpp --output demo-cpp` | `PASS cpp` · 2001 Iron Ore |

For your own game, get the matching `runtime` and follow the [standalone integration steps](tools/distribution/cases/README.md#use-the-standalone-runtime--验证独立运行时包).

### Troubleshooting and next steps

Download the raw [index.html](docs/Manual/html/index.html), open it and select English. Press `Ctrl/⌘ + K` to find `CF_VALIDATION_RANGE_VIOLATION` or `refs`. Edit `.cfs` in [VS Code](editors/vscode/README.md) or [Zed](editors/zed/INSTALL.md).

## Build performance

One run writes JSON, binary and MessagePack. Each time is the median of 10 runs.

| Excel worksheet | First export | Unchanged rebuild |
| --- | ---: | ---: |
| 500,000 rows × 10 columns · integers | **761.12 ms** | **66.74 ms** |
| 200,000 rows × 10 columns · mixed | **397.33 ms** | **33.18 ms** |

<sub>Apple M5 Pro · macOS 26.6.2 arm64 · a04fa19 · 4 workers</sub>

<details>
<summary>Excel results, game project and Criterion benchmarks</summary>

| Excel rows | Build | Median | P90 | Peak RSS | Rows/s | Output |
| --- | --- | --- | --- | --- | --- | --- |
| 500,000 · integers | First export | 761.12 ms | 1104.45 ms | 289.4 MiB | 656,927 | 206.2 MiB |
| 500,000 · integers | Unchanged | 66.74 ms | 129.45 ms | 23.9 MiB | — | 206.2 MiB |
| 200,000 · mixed | First export | 397.33 ms | 402.10 ms | 134.0 MiB | 503,358 | 92.5 MiB |
| 200,000 · mixed | Unchanged | 33.18 ms | 34.16 ms | 18.4 MiB | — | 92.5 MiB |

<sub>One XLSX sheet with 10 columns. Mixed rows include Chinese text, booleans, decimals and cached formula results. Each phase includes 10 Release CLI runs after two warm-ups, including startup and writes. Peak RSS is a median. [Samples](tools/docs/benchmark.json) · [Method](docs/Tech/build-benchmarks.md#更新公开样本)</sub>

### Game project · First build, rebuild and single-field edit

| Platform | Action | Median | P90 | Peak memory |
| --- | --- | --- | --- | --- |
| macOS ARM64 | First build | 329.32 ms | 750.53 ms | 14.8 MiB |
| macOS ARM64 | Unchanged | 36.17 ms | 63.93 ms | 13.5 MiB |
| macOS ARM64 | One field edited | 73.66 ms | 141.62 ms | 13.9 MiB |
| Windows ARM64 VM | First build | 293.87 ms | 484.47 ms | 17.0 MiB |
| Windows ARM64 VM | Unchanged | 86.09 ms | 109.10 ms | 15.2 MiB |
| Windows ARM64 VM | One field edited | 72.78 ms | 119.47 ms | 15.8 MiB |

<sub>GameConfig c6d9253 · CLI 4b39abd · 40 runs per action, 4 workers. Windows 11 ran in Parallels. Rebuilds restarted the CLI in a later second. Compare within each platform only. [Samples](docs/Archive/2026-12-30-paired-publication.json)</sub>

### Criterion microbenchmarks · Parsing, validation and encoding

Apple M5 Pro · macOS 26.6.2 arm64 · a04fa19 · Mean of 30 per-sample times normalized by iteration count. Encoding uses a counting sink. Inputs differ across groups. These times do not add up to CLI latency.

| Case | Input per iteration | Mean time |
| --- | --- | --- |
| encoding/bin | 8,192 rows | 2.33 ms |
| encoding/json | 8,192 rows | 753.37 µs |
| encoding/messagepack | 8,192 rows | 446.36 µs |
| encoding/resolve | 8,192 rows | 2.54 ms |
| encoding/resolve_distinct | 8,192 rows | 6.88 ms |
| encoding/resolve_varied | 8,192 rows | 6.25 ms |
| encoding/sha256_1mib | 1 MiB | 310.13 µs |
| normalized/nested | 512 rows | 296.73 µs |
| normalized/scalar | 2,048 rows | 174.00 µs |
| parsing/ints_64 | 2,048 rows | 2.57 ms |
| parsing/mixed | 2,048 rows | 1.06 ms |
| parsing/object_pair | 2,048 rows | 574.56 µs |
| parsing/objects_16 | 2,048 rows | 1.86 ms |
| rules/combined | 4 × 16,384 rows | 7.96 ms |
| rules/dense_fk | 4 × 16,384 rows | 6.07 ms |
| rules/grouped_sum | 16,384 rows | 1.90 ms |
| rules/shuffled_index | 16,384 rows | 1.37 ms |
| rules/sparse_fk | 4 × 16,384 rows | 8.84 ms |

[Benchmark setup and commands](docs/Tech/build-benchmarks.md#criterion-微基准)

</details>

## Features

| Task | Examples and reference |
| --- | --- |
| Create a table | [Sword project](tools/distribution/cases/README.md#sword--铁剑) |
| Check references before deleting an item | [Quest 5001](tools/distribution/cases/README.md#quest-5001--任务改表) |
| Check values, loot weights and quest dependencies | [34 built-in validators](#built-in-validators) |
| Choose data formats and generated code | [18 export types](#export-types) |
| Integrate with a game | [Runtime examples](tools/distribution/cases/README.md#use-the-standalone-runtime--验证独立运行时包) · [Java / Kotlin readers, server snapshots and benchmarks](docs/Tech/kotlin-plan.md#jvm-readers) · [Query support](docs/Implementation/09-codegen-module-detail-design.md#941-codegen-backend-capability-matrix) |

## Built-in validators

<details>
<summary>Browse validation rules and fixes by task</summary>

| What to check | 34 built-in validators |
| --- | --- |
| Field values and formats | [`range`](docs/Manual/catalog.en.md#range) · [`regex`](docs/Manual/catalog.en.md#regex) · [`string_length`](docs/Manual/catalog.en.md#string_length) · [`color`](docs/Manual/catalog.en.md#color) · [`vector`](docs/Manual/catalog.en.md#vector) · [`placeholder`](docs/Manual/catalog.en.md#placeholder) |
| Conditional fields | [`required_when`](docs/Manual/catalog.en.md#required_when) · [`at_least_one`](docs/Manual/catalog.en.md#at_least_one) · [`exactly_one`](docs/Manual/catalog.en.md#exactly_one) · [`mutually_exclusive`](docs/Manual/catalog.en.md#mutually_exclusive) · [`fragment_presence`](docs/Manual/catalog.en.md#fragment_presence) |
| Lists and duplicates | [`list_length`](docs/Manual/catalog.en.md#list_length) · [`same_length`](docs/Manual/catalog.en.md#same_length) · [`list_contains`](docs/Manual/catalog.en.md#list_contains) · [`unique_within_list`](docs/Manual/catalog.en.md#unique_within_list) · [`unique_across_lists`](docs/Manual/catalog.en.md#unique_across_lists) |
| Comparisons and arithmetic | [`compare`](docs/Manual/catalog.en.md#compare) · [`arithmetic`](docs/Manual/catalog.en.md#arithmetic) · [`cross_table_compare`](docs/Manual/catalog.en.md#cross_table_compare) · [`date_range`](docs/Manual/catalog.en.md#date_range) |
| Groups and weights | [`group_count`](docs/Manual/catalog.en.md#group_count) · [`sum`](docs/Manual/catalog.en.md#sum) · [`weighted_sum`](docs/Manual/catalog.en.md#weighted_sum) |
| Sequences and intervals | [`continuous`](docs/Manual/catalog.en.md#continuous) · [`monotonic`](docs/Manual/catalog.en.md#monotonic) · [`interval_coverage`](docs/Manual/catalog.en.md#interval_coverage) · [`no_gap`](docs/Manual/catalog.en.md#no_gap) · [`no_overlap`](docs/Manual/catalog.en.md#no_overlap) |
| References and graphs | [`foreign_key`](docs/Manual/catalog.en.md#foreign_key) · [`max_depth`](docs/Manual/catalog.en.md#max_depth) · [`no_cycle`](docs/Manual/catalog.en.md#no_cycle) · [`no_isolated`](docs/Manual/catalog.en.md#no_isolated) · [`reachable`](docs/Manual/catalog.en.md#reachable) · [`symmetric_relation`](docs/Manual/catalog.en.md#symmetric_relation) |

[Find a rule and fix by error code](docs/Manual/catalog.en.md#diagnostics-by-rule)

</details>

## Export types

<details>
<summary>Browse export and loading examples by task</summary>

| Use | 18 export types |
| --- | --- |
| Script type preview | [`angelscript_unreal`](docs/Manual/catalog.en.md#export-angelscript_unreal) |
| Runtime data | [`json`](docs/Manual/catalog.en.md#export-json) · [`bin`](docs/Manual/catalog.en.md#export-bin) · [`messagepack`](docs/Manual/catalog.en.md#export-messagepack) |
| Generated readers | [`csharp`](docs/Manual/catalog.en.md#export-csharp) · [`cpp`](docs/Manual/catalog.en.md#export-cpp) · [`cpp_unreal`](docs/Manual/catalog.en.md#export-cpp_unreal) · [`gdscript`](docs/Manual/catalog.en.md#export-gdscript) · [`typescript`](docs/Manual/catalog.en.md#export-typescript) · [`python`](docs/Manual/catalog.en.md#export-python) · [`go`](docs/Manual/catalog.en.md#export-go) · [`java`](docs/Manual/catalog.en.md#export-java) · [`rust`](docs/Manual/catalog.en.md#export-rust) |
| Embedded data and lookups | [`lua_table`](docs/Manual/catalog.en.md#export-lua_table) |
| Localization and assets | [`gettext_pot`](docs/Manual/catalog.en.md#export-gettext_pot) · [`asset_manifest`](docs/Manual/catalog.en.md#export-asset_manifest) |
| Dictionaries and reports | [`schema_doc`](docs/Manual/catalog.en.md#export-schema_doc) · [`validation_report`](docs/Manual/catalog.en.md#export-validation_report) |

</details>

<!-- /generated:sword -->

## Documentation and development

[![CI Status](https://github.com/watsonsong/ConfigForge/actions/workflows/ci.yml/badge.svg)](https://github.com/watsonsong/ConfigForge/actions/workflows/ci.yml)
[![License](https://img.shields.io/badge/license-Apache--2.0-blue.svg)](LICENSE)

[Documentation map](docs/README.md) · [Feature status](docs/Design/README.md) · [Contributing](docs/code-style.md) · [Tests](docs/Tech/test-ci-matrix.md) · [Issues](https://github.com/watsonsong/ConfigForge/issues)

## License

[Apache License 2.0](LICENSE).
