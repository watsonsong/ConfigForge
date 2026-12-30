# 01. 程序实现模块划分大纲

## 1.2 顶层模块划分

[模块声明与公开 API](../../src/lib.rs) · [按任务定位](../../AGENTS.md) · [生成器索引](10-build-module-detail-design.md#内置生成器索引) · [后端能力](09-codegen-module-detail-design.md#941-codegen-backend-capability-matrix)

构建由 `build` 编排，具体产物在 `generator` 下注册。数据和代码工具只提供共享能力。跨层变更先检查下列依赖规则，再查对应专题。

## 1.3 强制单向依赖规则

`tests/architecture.rs` 使用仅测试依赖的 Rust 语法解析检查显式 `crate::` 路径与 imports，忽略 `#[cfg(test)]` item、注释和字符串；文件前部声明测试模块不会跳过后续生产代码。该 guard 不执行名称解析，也不展开宏，不替代 compiler / review 对其他路径形式与生成代码的依赖判断。

模块之间必须保持**单向依赖**，禁止形成循环依赖。任何新增 API、re-export 或 helper 都必须先判断是否会让下层模块反向依赖上层模块。

模块公共入口必须遵循**最小公开 API**原则：目录拆分是内部实现组织，不代表子模块都需要公开。
默认使用私有 `mod`，再由模块根按稳定契约选择性 `pub use`。只有配置 schema、跨模块输入/输出、
插件 trait / registry、用户可依赖的 facade 才应暴露为 `pub`；纯 builder helper、格式实现文件、
运行时中间产物和测试辅助不应因为位于独立文件而变成公共 API。

依赖方向

```text
main / cli
  ├─ config_schema → validation catalog / generator registry
  └─ build
      ├─ project
      │   ├─ frontend → meta / diagnostic
      │   └─ meta
      ├─ meta
      ├─ data
      │   ├─ meta
      │   └─ diagnostic
      ├─ validation
      │   ├─ asset
      │   ├─ meta
      │   ├─ data
      │   └─ diagnostic
      ├─ asset
      │   ├─ meta
      │   └─ project
      ├─ generator      # build-facing facade + concrete artifact generators
      │   ├─ meta
      │   ├─ data
      │   ├─ validation
      │   ├─ artifact
      │   ├─ artifact_info
      │   ├─ code_artifact   # 仅作为工具箱依赖
      │   ├─ data_artifact   # 仅作为工具箱依赖
      │   └─ runtime_contract
      ├─ runtime_contract
      │   └─ meta
      ├─ artifact_info
      └─ artifact

diagnostic foundation 位于底层共享层；`diagnostic::error` 是 crate API 错误 facade，用于在边界层聚合各模块诊断。
`runtime_contract` 是 data artifact toolkit / code artifact toolkit / generator / build 的共享底层契约层；`code_artifact` 与 `data_artifact` 是被具体 generator 依赖的工具箱，不是 Build 直接编排的平级 generator 分类；新依赖不应扩大 Build 对它们的直接认知。
```

强制约束：

- `diagnostic` 的基础类型只能依赖标准库和通用 serde 等底层库，不能依赖 `meta`、`data`、`validation`、`data_artifact`、`code_artifact`、`generator`、`project`、`build`。
- `diagnostic::error` 作为 crate 错误桥接层可以引用稳定诊断类型和各模块诊断集合，但不能承载业务逻辑，也不能让业务模块为了错误格式化反向依赖上层模块。
- `meta` 不依赖 `project`、`data`、`validation`、`data_artifact`、`code_artifact`、`generator`、`build`。Meta 只描述 schema 与 link/validate 结果。
- `data` 可以依赖 `meta` 做 resolver，但 source reader 层应保持 source-neutral；CSV reader 不能读取 data artifact / code artifact / validation 语义。
- `runtime_contract` 可以依赖 `meta` 表达 target-visible runtime schema，但不能依赖 `data`、`validation`、`data_artifact`、`code_artifact`、`generator`、`project`、`build`。
- `asset` 可以依赖 `meta` 与 `project` 的资产配置模型，不能依赖 `data`、`validation`、`data_artifact`、`code_artifact`、`generator`、`build`。
- `validation` 可以依赖 `meta`、`data`、`diagnostic`、`asset`，不能依赖 `data_artifact`、`code_artifact`、`generator`、`build`。
- `artifact` 可以依赖标准库、`diagnostic::error` 等底层能力，不能依赖 `meta`、`data`、`validation`、`data_artifact`、`code_artifact`、`generator`、`project`、`build`。
- `artifact_info` 是轻量共享 facade，只依赖标准库；`project` 可从 `ProjectConfigMeta` 构造它，code-like / doc / report / manifest generator 可消费它，避免互相依赖专属 Project 类型。
- `generator` 是 build-facing facade 与具体 artifact generator 的归属层，可以依赖满足 generator requirements 所需的共享输入类型，也可以按需依赖 `code_artifact` / `data_artifact` 工具箱；不能让工具箱或下层领域模块反向依赖 build。`MetaOnly` / `MetaAndData` 在此层只是 `GeneratorRequirements` 派生出的调度属性。
- `data_artifact`（当前 `src/data_artifact/`）可以依赖 `meta`、`data`、`artifact`、`diagnostic`、`runtime_contract` 和 code artifact option facet，不能依赖 `validation`、`generator` 或 `build`；导出前校验由 build 编排层调用 validation。Build-facing data-backed 执行通过具体 generator 暴露为 requirements 包含 Data 的 artifact generator。
- `schema_doc` 已位于 `src/generator/schema_doc/`，作为 requirements 只含 Meta 的 doc artifact generator；它可以依赖 `meta`、`artifact`、`artifact_info` 和 `generator` trait，但不能依赖 `data`、`validation`、`data_artifact`、`code_artifact` 或 `build`，也不能读取 source data。
- `code_artifact`（当前 `src/code_artifact/`）可以依赖 `meta`、`artifact` 和 `runtime_contract`；生成代码使用逻辑 table name 作为 runtime load key，不依赖 data artifact toolkit 真实写出的 runtime data artifact path / format；不能依赖 `data_artifact`、`data`、`validation`、`generator`、`build`。`CodeGenerator` 表达 code artifact 能力，不应长期承担 doc/report/manifest 等非代码 generator 的统一基类职责。
- `frontend` 提供单文件解析、声明 DTO、注册表和独立 Meta 加载入口。不得依赖 project、build、generator 或验证执行器。meta 不得反向依赖 frontend。依赖检查见 [architecture](../../tests/architecture.rs)。
- `project` 只解析 `TargetExportConfig` 这一统一 Project TOML 结构，不引用 data/code artifact toolkit 内部 task 配置，也不能依赖 `build`。
- `build` 是顶层业务编排层，可以依赖 `project`、`meta`、`data`、`validation`、`generator`、`runtime_contract` 和 `artifact`；不应新增对具体 code/data artifact toolkit 的直接调度依赖。测试场景也应优先构造 stub `ArtifactGenerator`，而不是绕过 registry facade 调用 toolkit trait。
- CLI 的构建入口委托给 `build`。Schema 和校验器目录等查询命令可以直接使用对应模块。

如果一个新增能力需要跨模块协作，优先选择：

1. 把共享数据结构下沉到更底层模块；
2. 由上层 build 编排组合多个模块；
3. 使用 trait / input model 反转具体实现，而不是让下层模块引用上层模块。

## 1.4 执行流水线与模块边界

[执行流程](../Design/02-execution-pipeline.md#21-总体流程)定义阶段，[Build](10-build-module-detail-design.md)说明实际并行、错误优先级和发布屏障。生成器借用 `ValidatedExportView`，不可重新构建目标解析视图、过滤行或查找资源。[二进制编码器](13-runtime-binary-format-detail-design.md#1321-collectiontable-payload)可以调用 Data 的标量转换函数，将视图已核对的文本转成对应的线格式数值。

## 1.5 当前 Implementation 文档目录

按职责进入[实现索引](../README.md#实现专题)。

## 1.6 测试分层

| 测试层级 | 位置 | 覆盖内容 |
| --- | --- | --- |
| 模块单元测试 | `src/<module>/tests.rs` 或模块内 `#[cfg(test)]` | 单模块数据结构、边界条件、错误诊断。 |
| 跨模块单元测试 | build / generator / data artifact / code artifact 模块测试 | target normalization、export task dependency 分发、runtime data artifact 与 code artifact 解耦。 |
| 集成测试 | `tests/cli_integration.rs` | CLI 从工程配置到执行结果的跨模块流程。 |
| fixture 回归测试 | `tests/fixtures/standard_project/` | 标准工程样例稳定输出、runtime reader 编译与读取。 |

新增模块或专项能力时，应同时明确其单元测试归属和至少一个端到端回归入口；如果能力只影响模块内部，不应为了测试方便突破单向依赖规则。
