[English](README.md) | [简体中文](README.zh-CN.md)

[![CI Status](https://github.com/watsonsong/ConfigForge/actions/workflows/ci.yml/badge.svg)](https://github.com/watsonsong/ConfigForge/actions/workflows/ci.yml)
[![License](https://img.shields.io/badge/license-Apache--2.0-blue.svg)](LICENSE)

# <img src="docs/brand/configforge-icon.svg" width="48" alt=""> ConfigForge

Define game tables in **ConfigForge DSL** (`.cfs`), validate CSV or Excel, and generate data and access code for client and server.

[Try from source](#try-the-sword-from-source) · [Download](#download-the-cli-and-examples) · [Troubleshooting](#troubleshooting-and-next-steps) · [Offline manual · Download raw file → English](docs/Manual/html/index.html)

<!-- generated:sword · npm run docs:build --prefix tools/docs -->

**[14 export types](#features)** · **[34 built-in validators](#features)** · **[500,000 Excel rows → 3 formats on first export · 1.27 s (4 workers)](#build-performance)**

## One iron sword, from spreadsheet to game

| Step | Item 1001 · Iron Sword |
| --- | --- |
| Define the DSL | `attack: uint32 @range(1, 99);` · `primary unique index by_id(id);` |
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

Sign in to GitHub and pick a successful [main CI run](https://github.com/watsonsong/ConfigForge/actions/workflows/ci.yml?query=branch%3Amain+event%3Apush). Check the **Ready** list in its summary. Download `config-forge-dev-<sha>-<platform>` and `config-forge-dev-<sha>-examples` from that run. If the list or platform is missing, artifacts expired or you cannot sign in, [try the source checkout](#try-the-sword-from-source).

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

## Build performance

With 4 workers, the first export of 500,000 Excel rows to JSON, binary and MessagePack took a median of 1.27 s (range 1.22 s–1.73 s). Unchanged builds reuse all three files.

<details>
<summary>Compare first exports, unchanged builds and memory</summary>

| Excel rows | Build | Previous | Optimized | Previous RSS | Optimized RSS | Output |
| --- | --- | --- | --- | --- | --- | --- |
| 200,000 | First export | 0.57 s | 0.52 s | 263.4 MiB | 134.4 MiB | 81.2 MiB |
| 200,000 | Unchanged | 0.55 s | 31.2 ms | 263.1 MiB | 13.7 MiB | 81.2 MiB |
| 500,000 | First export | 1.44 s | 1.27 s | 633.4 MiB | 313.2 MiB | 206.2 MiB |
| 500,000 | Unchanged | 1.39 s | 66.8 ms | 633.6 MiB | 23.7 MiB | 206.2 MiB |

</details>

<sub>Apple M5 Pro · macOS 26.6.2 arm64 · b4f382e → Dev build SHA-256 fbf0e6f127c7… · One generated XLSX sheet with 10 integer columns, no formulas or styles. Release CLI startup through publication. Median time and peak RSS over five runs after one warm-up. All three outputs matched across versions. [Samples](docs/Archive/2026-12-30-incremental.json) · [Method](docs/Tech/build-benchmarks.md#更新公开样本)</sub>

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
