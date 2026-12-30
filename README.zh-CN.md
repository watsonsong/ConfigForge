[English](README.md) | [简体中文](README.zh-CN.md)

[![CI Status](https://github.com/watsonsong/ConfigForge/actions/workflows/ci.yml/badge.svg)](https://github.com/watsonsong/ConfigForge/actions/workflows/ci.yml)
[![License](https://img.shields.io/badge/license-Apache--2.0-blue.svg)](LICENSE)

# <img src="docs/brand/configforge-icon.svg" width="48" alt=""> ConfigForge

用 **ConfigForge DSL**（`.cfs`）定义游戏表，校验 CSV 和 Excel，为客户端与服务端生成数据和访问代码。

[源码试用](#从源码试用铁剑) · [下载](#下载-cli-和示例) · [查错](#查错和下一步) · [快速开始](docs/Manual/README.md) · [离线手册](docs/Manual/html/index.html)

<!-- generated:sword · npm run docs:build --prefix tools/docs -->

**[14 种导出类型](#导出类型)** · **[34 个内置校验器](#内置校验器)** · **[500,000 行 Excel 首次导出 → 三种格式 · 761.12 ms (4 线程)](#构建性能)**

## 一把铁剑，从表格到游戏

| 步骤 | 道具 1001 · Iron Sword |
| --- | --- |
| 定义 DSL | `@range(1, 99) attack: u32;` · `primary unique index by_id(id);` |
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

登录 GitHub，打开 [main 的成功构建](https://github.com/watsonsong/ConfigForge/actions/workflows/ci.yml?query=branch%3Amain+event%3Apush+status%3Asuccess)。查看成功运行摘要的 **Ready / 可试用** 清单，同时下载 `config-forge-dev-<sha>-<平台>` 和 `config-forge-dev-<sha>-examples`。缺少清单、目标平台、附件过期或没有账号时可[直接从源码试用](#从源码试用铁剑)。

按操作系统和 CPU 选择平台包，解开两份附件及其中的归档，将 CLI 所在目录加入 PATH。进入含 `examples.json` 的目录，核对 `config-forge --version` 与清单版本。有正式版后可从[同一版本](https://github.com/watsonsong/ConfigForge/releases)取平台包和示例包。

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

## 内置校验器

按任务选择规则，点击规则名查看配置示例。

| 检查内容 | 34 个内置校验器 |
| --- | --- |
| 字段格式与取值 | [`range`](docs/Design/09b-validator-recipes.md#暴击百分比--range) · [`regex`](docs/Design/09b-validator-recipes.md#资源短名--regex) · [`string_length`](docs/Design/09b-validator-recipes.md#称号长度--string_length) · [`color`](docs/Design/09b-validator-recipes.md#队伍标记颜色--color) · [`vector`](docs/Design/09b-validator-recipes.md#出生点偏移--vector) · [`placeholder`](docs/Design/09b-validator-recipes.md#译文参数--placeholder) |
| 条件与互斥 | [`required_when`](docs/Design/09b-validator-recipes.md#启用后必填--required_when) · [`at_least_one`](docs/Design/09b-validator-recipes.md#奖励至少填一种--at_least_one) · [`exactly_one`](docs/Design/09b-validator-recipes.md#奖励二选一--exactly_one) · [`mutually_exclusive`](docs/Design/09b-validator-recipes.md#可选奖励互斥--mutually_exclusive) · [`fragment_presence`](docs/Design/09b-validator-recipes.md#装备不可堆叠--fragment_presence) |
| 列表与去重 | [`list_length`](docs/Design/09b-validator-recipes.md#队伍出战名单--list_length) · [`same_length`](docs/Design/09a-validator-extensions.md#商品包与套装) · [`list_contains`](docs/Design/09a-validator-extensions.md#套装不能包含自身--list_contains) · [`unique_within_list`](docs/Design/09b-validator-recipes.md#重复技能--unique_within_list) · [`unique_across_lists`](docs/Design/09a-validator-extensions.md#区服定价) |
| 比较与计算 | [`compare`](docs/Design/09b-validator-recipes.md#限购数量--compare) · [`arithmetic`](docs/Design/09b-validator-recipes.md#强化总消耗--arithmetic) · [`cross_table_compare`](docs/Design/09b-validator-recipes.md#礼包堆叠限制--cross_table_compare) · [`date_range`](docs/Design/09b-validator-recipes.md#活动起止时间--date_range) |
| 分组与权重 | [`group_count`](docs/Design/09a-validator-extensions.md#每组数量与末级经验) · [`sum`](docs/Design/09b-validator-recipes.md#掉落权重--sum) · [`weighted_sum`](docs/Design/09b-validator-recipes.md#奖池加权总量--weighted_sum) |
| 顺序与区间 | [`continuous`](docs/Design/09b-validator-recipes.md#等级缺档--continuous) · [`monotonic`](docs/Design/09b-validator-recipes.md#升级经验递增--monotonic) · [`interval_coverage`](docs/Design/09b-validator-recipes.md#排行榜奖励覆盖--interval_coverage) · [`no_gap`](docs/Design/09b-validator-recipes.md#奖励档位空档--no_gap) · [`no_overlap`](docs/Design/09b-validator-recipes.md#排期重叠--no_overlap) |
| 引用与关系图 | [`foreign_key`](docs/Design/09b-validator-recipes.md#上线道具引用--foreign_key) · [`max_depth`](docs/Design/09b-validator-recipes.md#合成依赖深度--max_depth) · [`no_cycle`](docs/Design/09b-validator-recipes.md#任务前置环--no_cycle) · [`no_isolated`](docs/Design/09b-validator-recipes.md#孤立天赋--no_isolated) · [`reachable`](docs/Design/09b-validator-recipes.md#关卡可达性--reachable) · [`symmetric_relation`](docs/Design/09a-validator-extensions.md#同场次事件互斥) |

用 `config-forge validators list` 核对本机版本，用 `config-forge validators describe range` 查看一条规则的参数。

## 导出类型

| 用途 | 14 种导出类型 |
| --- | --- |
| 运行时数据 | [`json`](docs/Manual/catalog.zh-CN.md#export-json) · [`bin`](docs/Manual/catalog.zh-CN.md#export-bin) · [`messagepack`](docs/Manual/catalog.zh-CN.md#export-messagepack) |
| 访问代码 | [`rust`](docs/Manual/catalog.zh-CN.md#export-rust) · [`cpp`](docs/Manual/catalog.zh-CN.md#export-cpp) · [`cpp_unreal`](docs/Manual/catalog.zh-CN.md#export-cpp_unreal) · [`csharp`](docs/Manual/catalog.zh-CN.md#export-csharp) · [`java`](docs/Manual/catalog.zh-CN.md#export-java) · [`typescript`](docs/Manual/catalog.zh-CN.md#export-typescript) |
| 嵌入式数据与查询 | [`lua_table`](docs/Manual/catalog.zh-CN.md#export-lua_table) |
| 本地化与资源 | [`gettext_pot`](docs/Manual/catalog.zh-CN.md#export-gettext_pot) · [`asset_manifest`](docs/Manual/catalog.zh-CN.md#export-asset_manifest) |
| 表字典与校验报告 | [`schema_doc`](docs/Manual/catalog.zh-CN.md#export-schema_doc) · [`validation_report`](docs/Manual/catalog.zh-CN.md#export-validation_report) |

在 DSL 的 `target` 中使用这些标识，例如 `export json { output = "out"; }`。详见 [DSL 导出配置](docs/Manual/dsl.md#选择目标并导出)。

## 构建性能

4 线程将 500,000 行整数 Excel 表首次导出为 JSON、二进制和 MessagePack，中位数 761.12 ms。输入不变时再次构建为 66.74 ms。

| Excel 行数 | 构建 | 中位数 | P90 | 峰值 RSS | 行/秒 | 产物大小 |
| --- | --- | --- | --- | --- | --- | --- |
| 500,000 · 整数 | 首次导出 | 761.12 ms | 1104.45 ms | 289.4 MiB | 656,927 | 206.2 MiB |
| 500,000 · 整数 | 无改动重建 | 66.74 ms | 129.45 ms | 23.9 MiB | — | 206.2 MiB |
| 200,000 · 混合 | 首次导出 | 397.33 ms | 402.10 ms | 134.0 MiB | 503,358 | 92.5 MiB |
| 200,000 · 混合 | 无改动重建 | 33.18 ms | 34.16 ms | 18.4 MiB | — | 92.5 MiB |

<sub>Apple M5 Pro · macOS 26.6.2 arm64 · a04fa19 · 4 线程 · 单张 XLSX，每行 10 列。混合表含中文、布尔值、小数与公式缓存。每组预热两次后计 10 次独立 Release CLI 运行，含启动与写盘。表中峰值内存取中位数。 [采样记录](tools/docs/benchmark.json) · [复测方法](docs/Tech/build-benchmarks.md#更新公开样本)</sub>

### 真实游戏工程 · 首次、重建与改字段

| 平台 | 操作 | 中位数 | P90 | 峰值内存 |
| --- | --- | --- | --- | --- |
| macOS ARM64 | 首次构建 | 329.32 ms | 750.53 ms | 14.8 MiB |
| macOS ARM64 | 无改动重建 | 36.17 ms | 63.93 ms | 13.5 MiB |
| macOS ARM64 | 改一个字段 | 73.66 ms | 141.62 ms | 13.9 MiB |
| Windows ARM64 VM | 首次构建 | 293.87 ms | 484.47 ms | 17.0 MiB |
| Windows ARM64 VM | 无改动重建 | 86.09 ms | 109.10 ms | 15.2 MiB |
| Windows ARM64 VM | 改一个字段 | 72.78 ms | 119.47 ms | 15.8 MiB |

<sub>GameConfig c6d9253 · CLI 4b39abd · 每种操作 40 次，4 线程。Windows 11 在 Parallels 中运行。重建跨秒并重启 CLI。平台环境不同，仅在同一平台内比较。 [采样记录](docs/Archive/2026-12-30-paired-publication.json)</sub>

<details>
<summary>Criterion 微基准 · 解析、校验与编码</summary>

Apple M5 Pro · macOS 26.6.2 arm64 · a04fa19 · 每例 30 个样本，各样本按迭代次数折算后取均值。编码使用内存计数流。各组输入不同，不能相加推算 CLI 时间。

| 用例 | 每轮输入 | 平均耗时 |
| --- | --- | --- |
| encoding/bin | 8,192 行 | 2.33 ms |
| encoding/json | 8,192 行 | 753.37 µs |
| encoding/messagepack | 8,192 行 | 446.36 µs |
| encoding/resolve | 8,192 行 | 2.54 ms |
| encoding/resolve_distinct | 8,192 行 | 6.88 ms |
| encoding/resolve_varied | 8,192 行 | 6.25 ms |
| encoding/sha256_1mib | 1 MiB | 310.13 µs |
| normalized/nested | 512 行 | 296.73 µs |
| normalized/scalar | 2,048 行 | 174.00 µs |
| parsing/ints_64 | 2,048 行 | 2.57 ms |
| parsing/mixed | 2,048 行 | 1.06 ms |
| parsing/object_pair | 2,048 行 | 574.56 µs |
| parsing/objects_16 | 2,048 行 | 1.86 ms |
| rules/combined | 4 × 16,384 行 | 7.96 ms |
| rules/dense_fk | 4 × 16,384 行 | 6.07 ms |
| rules/grouped_sum | 16,384 行 | 1.90 ms |
| rules/shuffled_index | 16,384 行 | 1.37 ms |
| rules/sparse_fk | 4 × 16,384 行 | 8.84 ms |

[微基准方案与命令](docs/Tech/build-benchmarks.md#criterion-微基准)

</details>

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
