# <img src="docs/brand/configforge-icon.svg" width="48" alt=""> ConfigForge

<!-- generated:sword · npm run docs:build --prefix tools/docs -->

**ConfigForge 是一款面向 Excel 和 CSV 的游戏导表工具。** 它校验表格内容，为客户端和服务端分别生成配置数据和查询代码。

**支持语言**　C# · C++ · GDScript (Godot) · TypeScript · Lua · Python · Go · Java · Kotlin/JVM · Rust<br>
**数据格式**　按语言选用 JSON、二进制或 MessagePack。Lua 模块自带数据。

策划只维护一张药剂表。客户端用外观编号显示图标，只有服务端能读到每日发放上限。如果引用的外观被误设为仅服务端可见，导出客户端数据时就会报错。

**[从源码试用](#从源码试用铁剑)**　[下载 CLI 和示例](#下载-cli-和示例)　[English](README.md)

## 一把铁剑，从表格到游戏

铁剑的 CSV 记录是 `1001,Iron Sword,15`。用 ConfigForge DSL（`.cfs`）限制攻击力范围，并按道具 ID 建索引。

```cfs
@range(1, 99) attack: u32;
primary unique index by_id(id);
```

把 Iron Sword 的攻击力填成 **150**，校验会定位到 CSV 第 2 行并报 `CF_VALIDATION_RANGE_VIOLATION`。改回 **15**，即可导出 `items.json` 和 Lua 模块。

```lua
local sword = require("game").items().get_by_id(1001)
print(sword.attack)  -- 15
```

### 从源码试用铁剑

用 Rust 和 Python 3.9+ 在[源码](https://github.com/watsonsong/ConfigForge/archive/refs/heads/main.zip)根目录运行，无需登录。

```sh
cargo build --locked
python3 tools/distribution/try_sword.py
```

看到 `PASS Iron Sword 1001` 即已验证导出、报错和修复。安装 Lua 后还会运行生成的查询代码。

### 下载 CLI 和示例

登录 GitHub，从[成功构建](https://github.com/watsonsong/ConfigForge/actions/workflows/ci.yml?query=branch%3Amain+event%3Apush+status%3Asuccess)的 **Ready** 清单下载同一提交的平台包和 `examples`。解开两层归档，将 CLI 加入 PATH。附件过期时可[从源码试用](#从源码试用铁剑)。

在 `examples.json` 所在目录核对 `config-forge --version`，再导出并读回铁剑（Python 3.9+）。

```sh
config-forge --project sword/ConfigForge.cfs --target client
python3 cases/read_sword.py 15
```

**从单表到关联查询**　以下示例各用一个新目录。Lua 读取改表副本，C# 和 C++ 分别验证原始工程。

| 任务 | 在示例包运行 | 预期结果 |
| --- | --- | --- |
| [任务 5001](tools/distribution/cases/README.md#quest-5001--任务改表) · Lua 5.3+ | `python3 cases/run.py review --output ore-review` | 2003 · Health Herb |
| C# · .NET 8 SDK | `python3 cases/run.py csharp --output demo-csharp` | `PASS csharp` · 2001 Iron Ore |
| C++ · CMake 3.20+ · CTest · C++17 | `python3 cases/run.py cpp --output demo-cpp` | `PASS cpp` · 2001 Iron Ore |

接入自己的工程时，另取同版 `runtime`，按[独立接入步骤](tools/distribution/cases/README.md#use-the-standalone-runtime--验证独立运行时包)替换读取器。

### 查错和下一步

下载 [index.html](docs/Manual/html/index.html) 原文件，按 `Ctrl/⌘ + K` 搜索 `CF_VALIDATION_RANGE_VIOLATION` 或 `refs`。编辑 `.cfs` 可使用 [VS Code](editors/vscode/README.md) 或 [Zed](editors/zed/INSTALL.md)。

## 构建性能

一次生成 JSON、二进制和 MessagePack。每项取 10 次运行的中位数。

| Excel 工作表 | 首次导出 | 无改动重建 |
| --- | ---: | ---: |
| 500,000 行 × 10 列 · 整数 | **761.12 ms** | **66.74 ms** |
| 200,000 行 × 10 列 · 混合 | **397.33 ms** | **33.18 ms** |

<sub>Apple M5 Pro · macOS 26.6.2 arm64 · a04fa19 · 4 线程</sub>

<details>
<summary>Excel 明细、真实工程与 Criterion 微基准</summary>

| Excel 行数 | 构建 | 中位数 | P90 | 峰值 RSS | 行/秒 | 产物大小 |
| --- | --- | --- | --- | --- | --- | --- |
| 500,000 · 整数 | 首次导出 | 761.12 ms | 1104.45 ms | 289.4 MiB | 656,927 | 206.2 MiB |
| 500,000 · 整数 | 无改动重建 | 66.74 ms | 129.45 ms | 23.9 MiB | — | 206.2 MiB |
| 200,000 · 混合 | 首次导出 | 397.33 ms | 402.10 ms | 134.0 MiB | 503,358 | 92.5 MiB |
| 200,000 · 混合 | 无改动重建 | 33.18 ms | 34.16 ms | 18.4 MiB | — | 92.5 MiB |

<sub>单张 XLSX，每行 10 列。混合表含中文、布尔值、小数与公式缓存。每组预热两次后计 10 次独立 Release CLI 运行，含启动与写盘。表中峰值内存取中位数。 [采样记录](tools/docs/benchmark.json) · [复测方法](docs/Tech/build-benchmarks.md#更新公开样本)</sub>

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

### Criterion 微基准 · 解析、校验与编码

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

## 核心能力

| 任务 | 示例与参考 |
| --- | --- |
| 创建第一张表 | [快速开始](docs/Manual/README.md) |
| 删除道具前查引用 | [策划改表](docs/Manual/editing.md#策划改表) |
| 检查取值、权重和任务依赖 | [34 个内置校验器](#内置校验器) |
| 选择数据格式与生成代码 | [18 种导出类型](#导出类型) |
| 按语言接入游戏 | [运行时示例](docs/Manual/runtime-integration.md) · [Java / Kotlin 按需读取、整套热更新与性能](docs/Tech/kotlin-plan.md#jvm-readers) · [查询能力矩阵](docs/Implementation/09-codegen-module-detail-design.md#941-codegen-backend-capability-matrix) |

## 内置校验器

<details>
<summary>按任务查看校验规则与修复示例</summary>

| 检查内容 | 34 个内置校验器 |
| --- | --- |
| 字段格式与取值 | [`range`](docs/Design/09b-validator-recipes.md#暴击百分比--range) · [`regex`](docs/Design/09b-validator-recipes.md#资源短名--regex) · [`string_length`](docs/Design/09b-validator-recipes.md#称号长度--string_length) · [`color`](docs/Design/09b-validator-recipes.md#队伍标记颜色--color) · [`vector`](docs/Design/09b-validator-recipes.md#出生点偏移--vector) · [`placeholder`](docs/Design/09b-validator-recipes.md#译文参数--placeholder) |
| 条件与互斥 | [`required_when`](docs/Design/09b-validator-recipes.md#启用后必填--required_when) · [`at_least_one`](docs/Design/09b-validator-recipes.md#奖励至少填一种--at_least_one) · [`exactly_one`](docs/Design/09b-validator-recipes.md#奖励二选一--exactly_one) · [`mutually_exclusive`](docs/Design/09b-validator-recipes.md#可选奖励互斥--mutually_exclusive) · [`fragment_presence`](docs/Design/09b-validator-recipes.md#装备不可堆叠--fragment_presence) |
| 列表与去重 | [`list_length`](docs/Design/09b-validator-recipes.md#队伍出战名单--list_length) · [`same_length`](docs/Design/09a-validator-extensions.md#商品包与套装) · [`list_contains`](docs/Design/09a-validator-extensions.md#套装不能包含自身--list_contains) · [`unique_within_list`](docs/Design/09b-validator-recipes.md#重复技能--unique_within_list) · [`unique_across_lists`](docs/Design/09a-validator-extensions.md#区服定价) |
| 比较与计算 | [`compare`](docs/Design/09b-validator-recipes.md#限购数量--compare) · [`arithmetic`](docs/Design/09b-validator-recipes.md#强化总消耗--arithmetic) · [`cross_table_compare`](docs/Design/09b-validator-recipes.md#礼包堆叠限制--cross_table_compare) · [`date_range`](docs/Design/09b-validator-recipes.md#活动起止时间--date_range) |
| 分组与权重 | [`group_count`](docs/Design/09a-validator-extensions.md#每组数量与末级经验) · [`sum`](docs/Design/09b-validator-recipes.md#掉落权重--sum) · [`weighted_sum`](docs/Design/09b-validator-recipes.md#奖池加权总量--weighted_sum) |
| 顺序与区间 | [`continuous`](docs/Design/09b-validator-recipes.md#等级缺档--continuous) · [`monotonic`](docs/Design/09b-validator-recipes.md#升级经验递增--monotonic) · [`interval_coverage`](docs/Design/09b-validator-recipes.md#排行榜奖励覆盖--interval_coverage) · [`no_gap`](docs/Design/09b-validator-recipes.md#奖励档位空档--no_gap) · [`no_overlap`](docs/Design/09b-validator-recipes.md#排期重叠--no_overlap) |
| 引用与关系图 | [`foreign_key`](docs/Design/09b-validator-recipes.md#上线道具引用--foreign_key) · [`max_depth`](docs/Design/09b-validator-recipes.md#合成依赖深度--max_depth) · [`no_cycle`](docs/Design/09b-validator-recipes.md#任务前置环--no_cycle) · [`no_isolated`](docs/Design/09b-validator-recipes.md#孤立天赋--no_isolated) · [`reachable`](docs/Design/09b-validator-recipes.md#关卡可达性--reachable) · [`symmetric_relation`](docs/Design/09a-validator-extensions.md#同场次事件互斥) |

[按错误码查规则与修复方法](docs/Manual/catalog.zh-CN.md#按错误码查规则)

</details>

## 导出类型

<details>
<summary>按用途查看导出配置与读取示例</summary>

| 用途 | 18 种导出类型 |
| --- | --- |
| 脚本类型预览 | [`angelscript_unreal`](docs/Manual/catalog.zh-CN.md#export-angelscript_unreal) |
| 运行时数据 | [`json`](docs/Manual/catalog.zh-CN.md#export-json) · [`bin`](docs/Manual/catalog.zh-CN.md#export-bin) · [`messagepack`](docs/Manual/catalog.zh-CN.md#export-messagepack) |
| 访问代码 | [`csharp`](docs/Manual/catalog.zh-CN.md#export-csharp) · [`cpp`](docs/Manual/catalog.zh-CN.md#export-cpp) · [`cpp_unreal`](docs/Manual/catalog.zh-CN.md#export-cpp_unreal) · [`gdscript`](docs/Manual/catalog.zh-CN.md#export-gdscript) · [`typescript`](docs/Manual/catalog.zh-CN.md#export-typescript) · [`python`](docs/Manual/catalog.zh-CN.md#export-python) · [`go`](docs/Manual/catalog.zh-CN.md#export-go) · [`java`](docs/Manual/catalog.zh-CN.md#export-java) · [`rust`](docs/Manual/catalog.zh-CN.md#export-rust) |
| 嵌入式数据与查询 | [`lua_table`](docs/Manual/catalog.zh-CN.md#export-lua_table) |
| 本地化与资源 | [`gettext_pot`](docs/Manual/catalog.zh-CN.md#export-gettext_pot) · [`asset_manifest`](docs/Manual/catalog.zh-CN.md#export-asset_manifest) |
| 表字典与校验报告 | [`schema_doc`](docs/Manual/catalog.zh-CN.md#export-schema_doc) · [`validation_report`](docs/Manual/catalog.zh-CN.md#export-validation_report) |

</details>

<!-- /generated:sword -->

## 文档与开发

[![CI Status](https://github.com/watsonsong/ConfigForge/actions/workflows/ci.yml/badge.svg)](https://github.com/watsonsong/ConfigForge/actions/workflows/ci.yml)
[![License](https://img.shields.io/badge/license-Apache--2.0-blue.svg)](LICENSE)

[文档地图](docs/README.md) · [功能状态](docs/Design/README.md) · [开发规范](docs/code-style.md) · [测试矩阵](docs/Tech/test-ci-matrix.md) · [问题反馈](https://github.com/watsonsong/ConfigForge/issues)

## 开源协议

[Apache License 2.0](LICENSE)。
