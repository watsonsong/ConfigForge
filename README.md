[English](README.md) | [简体中文](README.zh-CN.md)

[![CI Status](https://github.com/watsonsong/ConfigForge/actions/workflows/ci.yml/badge.svg)](https://github.com/watsonsong/ConfigForge/actions/workflows/ci.yml)
[![License](https://img.shields.io/badge/license-Apache--2.0-blue.svg)](LICENSE)

# <img src="docs/brand/configforge-icon.svg" width="48" alt=""> ConfigForge

Define game tables in **ConfigForge DSL** (`.cfs`), validate CSV or Excel, and generate data and access code for client and server.

[Try from source](#try-the-sword-from-source) · [Download](#download-the-cli-and-examples) · [Troubleshooting](#troubleshooting-and-next-steps) · [Offline manual · Download raw file → English](docs/Manual/html/index.html)

<!-- generated:sword · npm run docs:build --prefix tools/docs -->

**[14 export types](#export-types)** · **[34 built-in validators](#built-in-validators)** · **[500,000 Excel rows → 3 formats on first export · 761.12 ms (4 workers)](#build-performance)**

## One iron sword, from spreadsheet to game

| Step | Item 1001 · Iron Sword |
| --- | --- |
| Define the DSL | `@range(1, 99) attack: u32;` · `primary unique index by_id(id);` |
| Validate CSV | Setting attack to 150 on row 2 triggers `CF_VALIDATION_RANGE_VIOLATION`. Set attack to **15** to pass. |
| Generate data and code | `items.json` + `game/items.lua` · includes a primary-key lookup |
| Read in Lua | `local sword = require("game").items().get_by_id(1001)` → `sword.attack` → **15** |

### Try the sword from source

With Rust and Python 3.9+, run these commands beside `Cargo.toml` in the repository root. The script extracts the DSL and CSV into a temporary directory and tests export, rejection and recovery. With Lua installed it also runs the [generated lookup](tools/distribution/cases/read_sword.lua).

```sh
cargo build --locked
python3 tools/distribution/try_sword.py
```

Look for `PASS Iron Sword 1001`. You can also [download the source ZIP](https://github.com/watsonsong/ConfigForge/archive/refs/heads/main.zip) without signing in and extract it first.

### Download the CLI and examples

Sign in to GitHub and pick a successful [main CI run](https://github.com/watsonsong/ConfigForge/actions/workflows/ci.yml?query=branch%3Amain+event%3Apush+status%3Asuccess). Check the **Ready** list in its summary. Download `config-forge-dev-<sha>-<platform>` and `config-forge-dev-<sha>-examples` from that run. If the list or platform is missing, artifacts expired or you cannot sign in, [try the source checkout](#try-the-sword-from-source).

Choose the build for your OS and CPU. Unpack both artifacts and the archives inside. Add the CLI directory to PATH. Beside `examples.json`, match `config-forge --version` to its version. For stable builds, take both archives from [one release](https://github.com/watsonsong/ConfigForge/releases).

For game integration, download `config-forge-<version>-runtime.zip` from the same CI run or release. Match the version in `runtime.json` to the CLI and follow the [C# or C++ integration steps](tools/distribution/cases/README.md). The examples run independently.

Export first. Run the second line only after success, with Lua 5.3+ and `cases/read_sword.lua` listed in `readers`.

```sh
config-forge --project sword/ConfigForge.cfs --target client
lua cases/read_sword.lua 15
```

Without Lua or its script, if `cases/read_sword.py` is listed, run `python3 cases/read_sword.py 15` to verify JSON. For older packages follow the bundled manual.

### Troubleshooting and next steps

| Task | Start here |
| --- | --- |
| Look up an error | Use **Download raw file** on [index.html](docs/Manual/html/index.html), open it and select English. Press `Ctrl/⌘ + K` and paste `CF_VALIDATION_RANGE_VIOLATION`. Fix the value and preview again. |
| Find references | Search the manual for `refs` to find uses of Iron Ore 2001. |
| Run game examples | Follow the [case guide](tools/distribution/cases/README.md) in the extracted folder containing `examples.json`. |
| Edit .cfs files | Get the [VS Code](editors/vscode/README.md) or [Zed](editors/zed/INSTALL.md) extension and CLI from the same CI run. |

<details>
<summary>Source checkout · preview the standard project and find uses of Iron Ore</summary>

Run at the repository root containing `Cargo.toml`. Remove `--dry-run` from the first line to write client files.

```sh
cargo run -- --project tests/fixtures/standard_project/ConfigForge.toml --target client --dry-run
cargo run -- refs --project tests/fixtures/standard_project/ConfigForge.toml --target client --table items --key 2001
```

</details>

## Built-in validators

Choose a rule by task. Each rule links to a configuration example, a failing input and a fix.

| What to check | 34 built-in validators |
| --- | --- |
| Field values and formats | [`range`](docs/Manual/catalog.en.md#range) · [`regex`](docs/Manual/catalog.en.md#regex) · [`string_length`](docs/Manual/catalog.en.md#string_length) · [`color`](docs/Manual/catalog.en.md#color) · [`vector`](docs/Manual/catalog.en.md#vector) · [`placeholder`](docs/Manual/catalog.en.md#placeholder) |
| Conditional fields | [`required_when`](docs/Manual/catalog.en.md#required_when) · [`at_least_one`](docs/Manual/catalog.en.md#at_least_one) · [`exactly_one`](docs/Manual/catalog.en.md#exactly_one) · [`mutually_exclusive`](docs/Manual/catalog.en.md#mutually_exclusive) · [`fragment_presence`](docs/Manual/catalog.en.md#fragment_presence) |
| Lists and duplicates | [`list_length`](docs/Manual/catalog.en.md#list_length) · [`same_length`](docs/Manual/catalog.en.md#same_length) · [`list_contains`](docs/Manual/catalog.en.md#list_contains) · [`unique_within_list`](docs/Manual/catalog.en.md#unique_within_list) · [`unique_across_lists`](docs/Manual/catalog.en.md#unique_across_lists) |
| Comparisons and arithmetic | [`compare`](docs/Manual/catalog.en.md#compare) · [`arithmetic`](docs/Manual/catalog.en.md#arithmetic) · [`cross_table_compare`](docs/Manual/catalog.en.md#cross_table_compare) · [`date_range`](docs/Manual/catalog.en.md#date_range) |
| Groups and weights | [`group_count`](docs/Manual/catalog.en.md#group_count) · [`sum`](docs/Manual/catalog.en.md#sum) · [`weighted_sum`](docs/Manual/catalog.en.md#weighted_sum) |
| Sequences and intervals | [`continuous`](docs/Manual/catalog.en.md#continuous) · [`monotonic`](docs/Manual/catalog.en.md#monotonic) · [`interval_coverage`](docs/Manual/catalog.en.md#interval_coverage) · [`no_gap`](docs/Manual/catalog.en.md#no_gap) · [`no_overlap`](docs/Manual/catalog.en.md#no_overlap) |
| References and graphs | [`foreign_key`](docs/Manual/catalog.en.md#foreign_key) · [`max_depth`](docs/Manual/catalog.en.md#max_depth) · [`no_cycle`](docs/Manual/catalog.en.md#no_cycle) · [`no_isolated`](docs/Manual/catalog.en.md#no_isolated) · [`reachable`](docs/Manual/catalog.en.md#reachable) · [`symmetric_relation`](docs/Manual/catalog.en.md#symmetric_relation) |

Run `config-forge validators list` to check your build or `config-forge validators describe range` for one rule’s parameters.

## Export types

| Use | 14 export types |
| --- | --- |
| Runtime data | [`json`](docs/Manual/catalog.en.md#export-json) · [`bin`](docs/Manual/catalog.en.md#export-bin) · [`messagepack`](docs/Manual/catalog.en.md#export-messagepack) |
| Generated readers | [`rust`](docs/Manual/catalog.en.md#export-rust) · [`cpp`](docs/Manual/catalog.en.md#export-cpp) · [`cpp_unreal`](docs/Manual/catalog.en.md#export-cpp_unreal) · [`csharp`](docs/Manual/catalog.en.md#export-csharp) · [`java`](docs/Manual/catalog.en.md#export-java) · [`typescript`](docs/Manual/catalog.en.md#export-typescript) |
| Embedded data and lookups | [`lua_table`](docs/Manual/catalog.en.md#export-lua_table) |
| Localization and assets | [`gettext_pot`](docs/Manual/catalog.en.md#export-gettext_pot) · [`asset_manifest`](docs/Manual/catalog.en.md#export-asset_manifest) |
| Dictionaries and reports | [`schema_doc`](docs/Manual/catalog.en.md#export-schema_doc) · [`validation_report`](docs/Manual/catalog.en.md#export-validation_report) |

Use these identifiers inside a DSL `target`, for example `export json { output = "out"; }`. See the [DSL export example](docs/Manual/dsl.md#选择目标并导出) (Chinese).

## Build performance

With 4 workers, the first export of 500,000 Excel rows of integers to JSON, binary and MessagePack took a median of 761.12 ms. Rebuilding unchanged inputs took 66.74 ms.

| Excel rows | Build | Median | P90 | Peak RSS | Rows/s | Output |
| --- | --- | --- | --- | --- | --- | --- |
| 500,000 · integers | First export | 761.12 ms | 1104.45 ms | 289.4 MiB | 656,927 | 206.2 MiB |
| 500,000 · integers | Unchanged | 66.74 ms | 129.45 ms | 23.9 MiB | — | 206.2 MiB |
| 200,000 · mixed | First export | 397.33 ms | 402.10 ms | 134.0 MiB | 503,358 | 92.5 MiB |
| 200,000 · mixed | Unchanged | 33.18 ms | 34.16 ms | 18.4 MiB | — | 92.5 MiB |

<sub>Apple M5 Pro · macOS 26.6.2 arm64 · a04fa19 · 4 workers · One XLSX sheet with 10 columns. Mixed rows include Chinese text, booleans, decimals and cached formula results. Each phase includes 10 Release CLI runs after two warm-ups, including startup and writes. Peak RSS is a median. [Samples](tools/docs/benchmark.json) · [Method](docs/Tech/build-benchmarks.md#更新公开样本)</sub>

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

<details>
<summary>Criterion microbenchmarks · Parsing, validation and encoding</summary>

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

<!-- /generated:sword -->

## Features

- Tables, enums, structs, scalar lists, polymorphic fragments, indexes, foreign keys, defaults, and target tags.
- Local CSV/XLSX sources, with mixed providers under the supported multi-source and override rules. Remote Sheet providers are planned.
- Target-aware validation and asset reference checks/completion; range, regex, string length, conditional required, comparison, sum, and monotonic rules.
- JSON, MessagePack, and ConfigForge binary runtime data; Lua embedded data/code; gettext POT and asset manifests. CSV output is available for asset manifests and validation reports.
- Generated access code for Rust, C++, Unreal C++, C#, Java, and TypeScript; Lua access helpers accompany embedded data. See the [backend capability matrix](docs/Implementation/09-codegen-module-detail-design.md#941-codegen-backend-capability-matrix) for each backend's scope.
- HTML/Markdown/JSON/CSV validation reports and Markdown/HTML schema documentation with table relationships and source maps.

## Documentation and development

- [Designer workflow](docs/Manual/editing.md), [runtime integration](docs/Manual/runtime-integration.md), [QA](docs/Design/12-qa.md) (Chinese).
- [Minimal project](docs/Manual/first-project.md), [configuration](docs/Design/03-configuration.md), and [CLI design notes](docs/Design/06-export-cli.md#66-cli-总体形式) (Chinese).
- [Documentation map](docs/README.md), [feature status](docs/Design/README.md), and [Design HTML reading edition](docs/Design/html/index.html).
- [Architecture](docs/Implementation/01-module-outline.md), [code/commit conventions](docs/code-style.md), and [test/CI matrix](docs/Tech/test-ci-matrix.md).
- [AGENTS.md](AGENTS.md) is the short agent entry index; human and AI-assisted contributions use the same canonical docs.

Report bugs through [GitHub Issues](https://github.com/watsonsong/ConfigForge/issues). Before submitting code changes, run `cargo fmt`, `cargo lint`, and `cargo test`, including relevant runtime harnesses. Documentation-only changes follow the [documentation maintenance workflow](docs/Tech/documentation-maintenance.md).

## License

[Apache License 2.0](LICENSE).
