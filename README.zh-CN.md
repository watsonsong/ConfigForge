[English](README.md) | [简体中文](README.zh-CN.md)

[![CI Status](https://github.com/watsonsong/ConfigForge/actions/workflows/ci.yml/badge.svg)](https://github.com/watsonsong/ConfigForge/actions/workflows/ci.yml)
[![License](https://img.shields.io/badge/license-Apache--2.0-blue.svg)](LICENSE)

# <img src="docs/brand/configforge-icon.svg" width="48" alt=""> ConfigForge

用 **ConfigForge DSL**（`.cfs`）定义游戏表，校验 CSV 和 Excel，为客户端与服务端生成数据和访问代码。

[源码试用](#从源码试用铁剑) · [下载](#下载-cli-和示例) · [查错](#查错和下一步) · [快速开始](docs/Manual/README.md) · [离线手册](docs/Manual/html/index.html)

<!-- generated:sword · npm run docs:build --prefix tools/docs -->

**[14 种导出类型](#核心能力)** · **[34 个内置校验器](#核心能力)** · **[500,000 行 Excel 首次导出 → 三种格式 · 1.27 s (4 线程)](#构建性能)**

## 一把铁剑，从表格到游戏

| 步骤 | 道具 1001 · Iron Sword |
| --- | --- |
| 定义 DSL | `attack: uint32 @range(1, 99);` · `primary unique index by_id(id);` |
| 校验 CSV | 第 2 行将攻击力填为 150，触发 `CF_VALIDATION_RANGE_VIOLATION`，改回 **15** 后通过 |
| 生成数据与代码 | `items.json` + `game/items.lua` · 含主键查询 |
| 游戏读取 | `local sword = require("game").items().get_by_id(1001)` → `sword.attack` → **15** |

### 从源码试用铁剑

准备 Rust 和 Python 3.9+，在含 `Cargo.toml` 的仓库根目录运行。脚本从手册提取 DSL 与 CSV，在临时目录验证导出、越界和恢复。有 Lua 时还会运行[生成代码的查询示例](tools/distribution/cases/read_sword.lua)。

```sh
cargo build --locked
python3 tools/distribution/try_sword.py
```

预期看到 `PASS Iron Sword 1001`。没有账号也可以[下载源码](https://github.com/watsonsong/ConfigForge/archive/refs/heads/main.zip)后解压试用。

### 下载 CLI 和示例

登录 GitHub，打开 [main 的 CI 构建](https://github.com/watsonsong/ConfigForge/actions/workflows/ci.yml?query=branch%3Amain+event%3Apush)。查看成功运行摘要的 **Ready / 可试用** 清单，同时下载 `config-forge-dev-<sha>-<平台>` 和 `config-forge-dev-<sha>-examples`。缺少清单、目标平台、附件过期或没有账号时可[直接从源码试用](#从源码试用铁剑)。

按操作系统和 CPU 选择平台包，解开两份附件及其中的归档，将 CLI 所在目录加入 PATH。进入含 `examples.json` 的目录，核对 `config-forge --version` 与清单版本。正式版可从[同一版本](https://github.com/watsonsong/ConfigForge/releases)取平台包和示例包。

接入游戏工程时，从同一次 CI 或同一版本 Release 下载 `config-forge-<version>-runtime.zip`。核对 `runtime.json` 的 version 与 CLI 版本，按[接入步骤](tools/distribution/cases/README.md)验证 C# 或 C++。只跑示例无需另装 Runtime。

先导出。退出成功后，若清单 `readers` 含 `cases/read_sword.lua` 且已安装 Lua 5.3+，再执行第二行。

```sh
config-forge --project sword/ConfigForge.cfs --target client
lua cases/read_sword.lua 15
```

没有 Lua 或旧包不含 Lua 脚本时，若清单含 `cases/read_sword.py`，用 `python3 cases/read_sword.py 15` 验证 JSON。更早版本请按随包手册操作。

### 查错和下一步

| 任务 | 入口 |
| --- | --- |
| 查错误码 | 下载 [index.html](docs/Manual/html/index.html) 原文件并打开，按 `Ctrl/⌘ + K`，粘贴 `CF_VALIDATION_RANGE_VIOLATION`。修复后重新预检。 |
| 查引用 | 在手册搜索 `refs`，查看哪些表引用铁矿石 2001。 |
| 运行游戏案例 | 在含 `examples.json` 的解压目录按[案例说明](tools/distribution/cases/README.md)运行。 |
| 编辑 .cfs | 同一次 CI 提供 [VS Code](editors/vscode/README.md) 和 [Zed](editors/zed/INSTALL.md) 插件，请搭配同版 CLI。 |

<details>
<summary>源码用户：预检标准工程并反查铁矿石</summary>

在含 `Cargo.toml` 的仓库根目录运行。去掉第一行的 `--dry-run` 可生成客户端文件。

```sh
cargo run -- --project tests/fixtures/standard_project/ConfigForge.toml --target client --dry-run
cargo run -- refs --project tests/fixtures/standard_project/ConfigForge.toml --target client --table items --key 2001
```

</details>

## 构建性能

4 线程将 500,000 行 Excel 首次导出为 JSON、二进制和 MessagePack，耗时中位数 1.27 s，五轮范围 1.22 s–1.73 s。无改动重建复用全部三个文件。

<details>
<summary>展开各组首次导出、无改动重建和内存对比</summary>

| Excel 行数 | 构建 | 优化前 | 优化后 | 原峰值 RSS | 现峰值 RSS | 产物大小 |
| --- | --- | --- | --- | --- | --- | --- |
| 200,000 | 首次导出 | 0.57 s | 0.52 s | 263.4 MiB | 134.4 MiB | 81.2 MiB |
| 200,000 | 无改动重建 | 0.55 s | 31.2 ms | 263.1 MiB | 13.7 MiB | 81.2 MiB |
| 500,000 | 首次导出 | 1.44 s | 1.27 s | 633.4 MiB | 313.2 MiB | 206.2 MiB |
| 500,000 | 无改动重建 | 1.39 s | 66.8 ms | 633.6 MiB | 23.7 MiB | 206.2 MiB |

</details>

<sub>Apple M5 Pro · macOS 26.6.2 arm64 · b4f382e → 开发版 SHA-256 fbf0e6f127c7… · 生成的单工作表 XLSX，每行 10 列整数，无公式和样式。Release 版从 CLI 启动计至发布完成，预热一次后取五轮耗时和峰值 RSS 的中位数。三种产物跨版本摘要一致。 [采样记录](docs/Archive/2026-12-30-incremental.json) · [复测方法](docs/Tech/build-benchmarks.md#更新公开样本)</sub>

<!-- /generated:sword -->

## 核心能力

- 表、枚举、结构体、标量列表、多态 fragment、索引、外键、默认值和 target tags。
- 本地 CSV/XLSX 输入，可按既有多源和 override 规则混用；远端 Sheet provider 为未来扩展。
- target-aware 校验、资源引用检查和补齐，以及范围、正则、字符串长度、条件必填、比较、求和、单调性等规则。
- JSON、MessagePack、ConfigForge binary 运行时数据；Lua 内嵌数据/代码；gettext POT 和资源清单。CSV 输出用于资源清单与验证报告。
- Rust、C++、Unreal C++、C#、Java、TypeScript 访问代码；Lua 内嵌数据附带访问 helper。各 backend 边界见 [能力矩阵](docs/Implementation/09-codegen-module-detail-design.md#941-codegen-backend-capability-matrix)。
- HTML/Markdown/JSON/CSV 验证报告与 Markdown/HTML schema 文档，包含表关系和 source map。

## 文档与开发

- [策划改表与排错](docs/Manual/editing.md)、[运行时接入](docs/Manual/runtime-integration.md)、[QA 验收](docs/Design/12-qa.md)。
- [最小工程](docs/Manual/first-project.md)、[配置说明](docs/Design/03-configuration.md)、[CLI 设计说明](docs/Design/06-export-cli.md#66-cli-总体形式)。
- [完整文档地图](docs/README.md)、[当前实现状态](docs/Design/README.md)、[Design HTML 阅读版](docs/Design/html/index.html)。
- [模块架构](docs/Implementation/01-module-outline.md)、[代码与 commit 规范](docs/code-style.md)、[测试/CI 矩阵](docs/Tech/test-ci-matrix.md)。
- [AGENTS.md](AGENTS.md) 是简短的 agent 入口索引；人工与 AI 辅助开发使用同一套设计与实现文档。

可通过 [GitHub Issues](https://github.com/watsonsong/ConfigForge/issues)反馈问题。代码变更提交前运行 `cargo fmt`、`cargo lint`、`cargo test` 和相关 runtime harness；纯文档变更遵循 [文档维护流程](docs/Tech/documentation-maintenance.md)。

## 开源协议

[Apache License 2.0](LICENSE)。
