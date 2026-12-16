# 01. 程序实现模块划分大纲

本文档是 ConfigForge 的程序实现概要设计，用于把 `Documentation/Design/` 中的产品设计落到 Rust 工程模块边界。产品语义仍以 `Documentation/Design/` 为准；本目录只约束实现结构、依赖方向、阶段目标和测试组织。

## 1.1 文档组织原则

`Documentation/Implementation/` 按“模块文档优先，专项技术文档随后”的结构维护：

1. [01-module-outline.md](01-module-outline.md)：总览模块职责、依赖方向、执行流水线和测试分层。
2. `02`～`10`：每个已落地或即将落地的核心模块各自维护一份实现文档，描述该模块内部结构、公共 API、依赖约束和测试边界。
3. `11` 起：跨模块专项技术点文档，例如 foreign key、struct expanded value 等。
4. 过程型阶段记录放在 `Documentation/DevLogs/`；模块文档只描述当前模块边界和计划中的实现状态。

## 1.2 顶层模块划分

仓库核心业务模块采用目录模块承载实现；`src/` 外层只保留 crate 入口、CLI 入口和少量稳定公共入口文件。

| 模块 | 路径 | 责任 | 主要输入 | 主要输出 | 模块文档 |
| --- | --- | --- | --- | --- | --- |
| Configuration Schema | `src/config_schema/` | 离线生成 Project、Meta 及 Validator 配置 Schema。仅依赖校验器目录及生成器注册表。 | 文档种类 | JSON Schema Draft 7 | [实现与校验](06-validation-module-detail-design.md#612-配置文件-schema) |
| CLI | `src/cli.rs` / `src/main.rs` | 命令行参数、用户入口、错误展示。CLI 只做输入解析和调用 build，不承载业务流程。 | argv、环境变量。 | `BuildOptions`、用户可读输出。 | 本文档总览。 |
| Diagnostic / Error | `src/diagnostic/` | 统一诊断基础类型、严重级别、位置、报告聚合、格式化，以及 crate 级错误桥接。 | 各模块诊断条目、底层错误。 | `DiagnosticSeverity`、`DiagnosticLocation`、`DiagnosticReport<T>`、`ConfigForgeError`。 | [02-diagnostic-module-detail-design.md](02-diagnostic-module-detail-design.md) |
| Project | `src/project/` | 加载 `ConfigForge.toml`、解析工程级配置、合并 imports、归一化路径、抽取 Meta。 | Project Config TOML。 | `ProjectConfig`、`TargetConfig`、`MetaModel`。 | [03-project-module-detail-design.md](03-project-module-detail-design.md) |
| Meta | `src/meta/` | Meta schema 加载、纯配置模型、link 借用视图、结构校验；模型定义按 raw / linked / types / conditions 拆分。 | Meta TOML 片段。 | `MetaModel`、`LinkedMetaModel<'meta>`、`MetaDiagnostic`。 | [04-meta-module-detail-design.md](04-meta-module-detail-design.md) |
| Runtime Contract | `src/runtime_contract.rs` | data artifact toolkit / code artifact toolkit / generator / build 共享的底层运行时契约，包括 runtime data file metadata 和 binary schema revision 计算。 | `LinkedTableMeta<'meta>`、`TargetTags`。 | `RuntimeDataFile`、schema revision。 | 本文档总览。 |
| Data | `src/data/` | 根据加载计划读取 CSV/XLSX 数据源，形成 raw `DataSet`，并提供 Meta-aware resolver 和 TypedExportView。 | `DataLoadPlan`、source files、`LinkedMetaModel<'meta>`。 | `DataSet`、`ResolvedTable` / resolved view。 | [05-data-module-detail-design.md](05-data-module-detail-design.md) |
| Asset Resolver | `src/asset/` | 共享 Asset 字段路径遍历；根据 Meta `asset_kind` 与 Project asset search paths 解析资源引用，生成 canonical export ref，并执行存在性、sidecar、命名、prefix / regex、target-gated deny 等检查。 | `LinkedMetaModel<'meta>`、`AssetsConfig`、`TargetTags`、raw asset ref。 | `ResolvedAssetRef` / validation error。 | [08-asset-validation-and-manifest.md](../Design/08-asset-validation-and-manifest.md) |
| Validation | `src/validation/` | 数据归一化、基础规则校验、target-aware 视图校验、asset reference validation、注册式 validator；入口、table、FK、struct value、default、asset 逻辑分文件维护。 | `LinkedMetaModel<'meta>`、`DataSet`、`TargetTags`、可选 `AssetsConfig`。 | `ValidationReport` / `ValidationIssue`。 | [06-validation-module-detail-design.md](06-validation-module-detail-design.md) |
| Artifact | `src/artifact/` | 统一制品模型、路径冲突检查、dry-run、direct/temp-commit 写入策略和写入结果。 | `Artifact` 兼容列表或 `ArtifactSink` stream 写入请求、写入模式。 | `ArtifactWriteResult` / write entries / 文件系统产物。 | [07-artifact-module-detail-design.md](07-artifact-module-detail-design.md) |
| Artifact Info | `src/artifact_info.rs` | 跨 codegen、schema_doc、validation report / manifest 等 artifact 生成器共享的轻量 Project 信息 facade，避免文档/导出模块依赖 codegen 专属类型。 | `ProjectConfigMeta`。 | `ArtifactProjectInfo`。 | 本文档总览。 |
| Generator | `src/generator/` | Build-facing artifact generator facade、generator registry、input requirements 与具体 export type generator 的归属目录。它把 `MetaOnly` / `MetaAndData` 作为 requirements 派生出的调度属性，而不是继承体系；Rust / C++ / JSON / MessagePack / `bin` / POT / Lua / Asset Manifest / Schema Doc / report 等具体产物均作为平级 generator 接入，内部按需复用 data/code artifact toolkit facet。 | `NormalizedExportTask`、`LinkedMetaModel<'meta>`、可选 `ValidatedExportView` / validation report、`ArtifactProjectInfo`、`ArtifactSink`。 | artifact generator dispatch / `GeneratorRequirements`。 | [10-build-module-detail-design.md](10-build-module-detail-design.md) |
| Data Artifact Toolkit | `src/data_artifact/` | Target-aware runtime payload、`ExportedTablePayload` / `ExportedValue`、payload builder、runtime table serialization helper、binary layout helper 和 aggregate data artifact facet。历史名称 `exporter` 在具体 generator 迁入 `src/generator/` 后容易误导为“生成器归属地”，因此已落地命名为 data artifact toolkit。 | `LinkedMetaModel<'meta>`、`TargetTags`、`DataSet`、`ArtifactSink`。 | payload model、runtime table artifact helper、`RuntimeDataFile` metadata。 | [08-exporter-module-detail-design.md](08-exporter-module-detail-design.md) |
| SchemaDoc Generator | `src/generator/schema_doc/` | 基于 linked Meta、Project info 与 TargetTags 生成表结构文档 normalized model，并规划/写入 Markdown / HTML schema docs artifact。它直接实现 `ArtifactGenerator`，作为 requirements 只含 Meta 的 doc artifact generator 注册到 `GeneratorRegistry`；不属于 runtime data exporter，也不读取 source data。 | `LinkedMetaModel<'meta>`、`TargetTags`、`ArtifactProjectInfo`、`ArtifactSink`。 | `SchemaDoc` / schema docs artifacts。 | [14-schema-doc-html-relationship-diagrams.md](14-schema-doc-html-relationship-diagrams.md) |
| Code Artifact Toolkit | `src/code_artifact/` | 语言无关 CodeModel IR、CodeWriter、naming / formatting / keyword conflict、`CodeArtifactOptions`、runtime reader contract helper 和 `CodeGenerator` renderer facet。历史名称 `codegen` 在具体语言 generator 迁入 `src/generator/` 后容易误导为“生成器归属地”，因此已落地命名为 code artifact toolkit。 | `LinkedMetaModel<'meta>`、target tags、`ArtifactSink`。 | CodeModel / writer / code artifact helper。 | [09-codegen-module-detail-design.md](09-codegen-module-detail-design.md) |
| Build | `src/build/` | 工程构建主编排：归一化 target，并按 generator requirements 调度 data load、validation、artifact generator 执行和 artifact 写入。 | `ProjectConfig`、CLI options。 | `BuildOutput`、文件系统产物。 | [10-build-module-detail-design.md](10-build-module-detail-design.md) |

## 1.3 强制单向依赖规则

`tests/architecture.rs` 使用仅测试依赖的 Rust 语法解析检查显式 `crate::` 路径与 imports，忽略 `#[cfg(test)]` item、注释和字符串；文件前部声明测试模块不会跳过后续生产代码。该 guard 不执行名称解析，也不展开宏，不替代 compiler / review 对其他路径形式与生成代码的依赖判断。

模块之间必须保持**单向依赖**，禁止形成循环依赖。任何新增 API、re-export 或 helper 都必须先判断是否会让下层模块反向依赖上层模块。

模块公共入口必须遵循**最小公开 API**原则：目录拆分是内部实现组织，不代表子模块都需要公开。
默认使用私有 `mod`，再由模块根按稳定契约选择性 `pub use`。只有配置 schema、跨模块输入/输出、
插件 trait / registry、用户可依赖的 facade 才应暴露为 `pub`；纯 builder helper、格式实现文件、
运行时中间产物和测试辅助不应因为位于独立文件而变成公共 API。

目标依赖方向（代码已从历史 `codegen` / `exporter` 分类迁移到 generator-first 结构；toolkit facet 只供 concrete generator 内部复用，Build 不按 toolkit 分类调度）：

```text
main / cli
  ├─ config_schema → validation catalog / generator registry
  └─ build
      ├─ project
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

- `diagnostic` 的基础类型只能依赖标准库和通用 serde 等底层库，不能依赖 `meta`、`data`、`validation`、`exporter`、`codegen`、`project`、`build`。
- `diagnostic::error` 作为 crate 错误桥接层可以引用稳定诊断类型和各模块诊断集合，但不能承载业务逻辑，也不能让业务模块为了错误格式化反向依赖上层模块。
- `meta` 不依赖 `project`、`data`、`validation`、`exporter`、`codegen`、`build`。Meta 只描述 schema 与 link/validate 结果。
- `data` 可以依赖 `meta` 做 resolver，但 source reader 层应保持 source-neutral；CSV reader 不能读取 data artifact / code artifact / validation 语义。
- `runtime_contract` 可以依赖 `meta` 表达 target-visible runtime schema，但不能依赖 `data`、`validation`、`data_artifact`、`code_artifact`、`generator`、`project`、`build`。
- `asset` 可以依赖 `meta` 与 `project` 的资产配置模型，不能依赖 `data`、`validation`、`exporter`、`codegen`、`build`。
- `validation` 可以依赖 `meta`、`data`、`diagnostic`、`asset`，不能依赖 `data_artifact`、`code_artifact`、`generator`、`build`。
- `artifact` 可以依赖标准库、`diagnostic::error` 等底层能力，不能依赖 `meta`、`data`、`validation`、`data_artifact`、`code_artifact`、`generator`、`project`、`build`。
- `artifact_info` 是轻量共享 facade，只依赖标准库；`project` 可从 `ProjectConfigMeta` 构造它，code-like / doc / report / manifest generator 可消费它，避免互相依赖专属 Project 类型。
- `generator` 是 build-facing facade 与具体 artifact generator 的归属层，可以依赖满足 generator requirements 所需的共享输入类型，也可以按需依赖 `code_artifact` / `data_artifact` 工具箱；不能让工具箱或下层领域模块反向依赖 build。`MetaOnly` / `MetaAndData` 在此层只是 `GeneratorRequirements` 派生出的调度属性。
- `data_artifact`（当前 `src/data_artifact/`）可以依赖 `meta`、`data`、`artifact`、`diagnostic`、`runtime_contract` 和 code artifact option facet，不能依赖 `validation`、`generator` 或 `build`；导出前校验由 build 编排层调用 validation。Build-facing data-backed 执行通过具体 generator 暴露为 requirements 包含 Data 的 artifact generator。
- `schema_doc` 已位于 `src/generator/schema_doc/`，作为 requirements 只含 Meta 的 doc artifact generator；它可以依赖 `meta`、`artifact`、`artifact_info` 和 `generator` trait，但不能依赖 `data`、`validation`、`data_artifact`、`code_artifact` 或 `build`，也不能读取 source data。
- `code_artifact`（当前 `src/code_artifact/`）可以依赖 `meta`、`artifact` 和 `runtime_contract`；生成代码使用逻辑 table name 作为 runtime load key，不依赖 data artifact toolkit 真实写出的 runtime data artifact path / format；不能依赖 `data_artifact`、`data`、`validation`、`generator`、`build`。`CodeGenerator` 表达 code artifact 能力，不应长期承担 doc/report/manifest 等非代码 generator 的统一基类职责。
- `project` 只解析 `TargetExportConfig` 这一统一 Project TOML 结构，不引用 data/code artifact toolkit 内部 task 配置，也不能依赖 `build`。
- `build` 是顶层业务编排层，可以依赖 `project`、`meta`、`data`、`validation`、`generator`、`runtime_contract` 和 `artifact`；不应新增对具体 code/data artifact toolkit 的直接调度依赖。测试场景也应优先构造 stub `ArtifactGenerator`，而不是绕过 registry facade 调用 toolkit trait。
- `cli` 只能调用 `build` 和展示错误；不能绕过 build 直接串联底层模块。

如果一个新增能力需要跨模块协作，优先选择：

1. 把共享数据结构下沉到更底层模块；
2. 由上层 build 编排组合多个模块；
3. 使用 trait / input model 反转具体实现，而不是让下层模块引用上层模块。

## 1.4 执行流水线与模块边界

以下按模块列出职责。实际调度顺序见[单目标与多目标流程](../Design/02-execution-pipeline.md#21-总体流程)。

1. **CLI / Options**：`cli` 解析命令和参数，转换为 build options。
2. **Project Load / Merge**：`project` 加载 `ConfigForge.toml`，递归展开 imports，归一化工程路径。
3. **Meta Extract / Link / Validate**：`project` 抽取 `MetaModel`，`meta` 构造 `LinkedMetaModel<'meta>` 并输出结构诊断。
4. **Target Normalize**：`build` 归一化 target 与统一 export task，并根据 generator requirements 构造执行视图。
5. **Data Load**：`data` 根据 target 可见表和 source declaration 生成加载计划并读取 `DataSet`。
6. **Data Normalize / Resolve**：`validation` 调用 DataResolver 应用 default、struct JSON / expanded value、fragment 等规则，形成可校验输入。
7. **Target-aware Validation**：`data` 准备 `TypedExportView`，`validation` 执行字段、索引、FK、validator 和资源校验。成功返回 `ValidatedExportView` 和报告，失败保留阻塞报告。
8. **Data-backed Generators**：生成器消费校验阶段已完成资源补齐的视图，按需复用数据制品工具箱生成运行时数据、POT、Lua 或资源清单。
9. **Meta-only Generators**：requirements 只含 Meta 的 generator 在 MetaOnly 分支基于 `LinkedMetaModel<'meta>`、Project info 与 target tags 生成代码、Schema Docs 或其他结构产物；不触发 data load / validation。
10. **Artifact Write**：build 在任何 generator 生成前统一收集所有任务的输出路径，由共享 sink 检查并预留；`artifact` 是路径规则的唯一 authority，执行 dry-run / direct / temp-commit 写入并检查计划与实际输出一致。

## 1.5 当前 Implementation 文档目录

| 文档 | 类型 | 内容 |
| --- | --- | --- |
| [01-module-outline.md](01-module-outline.md) | 总览 | 模块职责、依赖方向、流水线和测试分层。 |
| [02-diagnostic-module-detail-design.md](02-diagnostic-module-detail-design.md) | 模块 | 统一诊断与 crate 错误桥接。 |
| [03-project-module-detail-design.md](03-project-module-detail-design.md) | 模块 | Project Config schema、imports、路径归一化和 Meta 抽取。 |
| [04-meta-module-detail-design.md](04-meta-module-detail-design.md) | 模块 | Meta 模型、Load-then-Link、结构校验和 Meta 诊断。 |
| [05-data-module-detail-design.md](05-data-module-detail-design.md) | 模块 | Data load、CSV/XLSX reader、DataSet、RowSourceInfo、DataResolver、ObjectTable source layout。 |
| [06-validation-module-detail-design.md](06-validation-module-detail-design.md) | 模块 | Validation 主流程、TypedExportView、ValidationReport、validator registry。 |
| [07-artifact-module-detail-design.md](07-artifact-module-detail-design.md) | 模块 | Artifact model、writer、dry-run、direct/temp-commit 策略和写入结果。 |
| [08-exporter-module-detail-design.md](08-exporter-module-detail-design.md) | toolkit 说明 | 当前 data artifact toolkit 边界、runtime payload、`RuntimeTableFormat` 逐表序列化接口、JSON / MessagePack / `bin` helper、ObjectTable payload。文件名保留历史 `exporter` 标签以维持链接稳定。 |
| [09-codegen-module-detail-design.md](09-codegen-module-detail-design.md) | toolkit 总览 | 当前 code artifact toolkit 边界、concrete language generator 布局、CodeModel / CodeWriter / options、专题索引和 backend capability matrix；详细设计见 `09a`~`09l`。文件名保留历史 `codegen` 标签以维持链接稳定。 |
| [09a-codegen-runtime-reader-contract.md](09a-codegen-runtime-reader-contract.md) | Codegen 专题 | Runtime reader contract、eager/lazy loading、TypeScript sync API、逻辑 table name 与 schema revision。 |
| [09b-codegen-rust-backend.md](09b-codegen-rust-backend.md) | Codegen 专题 | Rust backend generated API 与 lazy loading。 |
| [09c-codegen-cpp-backend.md](09c-codegen-cpp-backend.md) | Codegen 专题 | C++ backend generated API、namespace/ownership 与 lazy loading。 |
| [09d-codegen-typescript-backend.md](09d-codegen-typescript-backend.md) | Codegen 专题 | TypeScript backend generated API、async/sync loading 与 lazy loading。 |
| [09e-codegen-runtime-adapters.md](09e-codegen-runtime-adapters.md) | Codegen 专题 | 标准 runtime adapters、C++ CMake、TS packages、Rust templates 与 compliance fixtures。 |
| [09f-codegen-core-model-and-options.md](09f-codegen-core-model-and-options.md) | Codegen 专题 | 核心输入输出模型、CodeModel IR、命名策略、类型映射、`CodeWriter` 与文件头模板。 |
| [09g-codegen-index-and-relation-helpers.md](09g-codegen-index-and-relation-helpers.md) | Codegen 专题 | CollectionTable index lookup、`linked_field` relation helper、row-index cache 与 `link_all`。 |
| [09h-codegen-generator-api-and-tests.md](09h-codegen-generator-api-and-tests.md) | Codegen 专题 | `CodeGenerator` 接口、新语言接入、文件组织、诊断和测试计划。 |
| [09i-lua-embedded-data-generator.md](09i-lua-embedded-data-generator.md) | Mixed generator 专题 | Lua data+code 合一导出；作为 `type = "lua_table"` 的 MetaAndData export task 消费 Meta + Data，生成每表 `.lua`、root facade、row array/metatable 和索引。 |
| [09j-codegen-cpp-unreal-backend.md](09j-codegen-cpp-unreal-backend.md) | Codegen 专题 | Unreal C++ backend generated API、containers / Blueprint 支持、shim 测试和与标准 C++ backend 的复用边界。 |
| [09k-codegen-csharp-backend.md](09k-codegen-csharp-backend.md) | Codegen 专题 | C# backend generated API、runtime reader contract、index/relation/text/lazy 设计和测试策略。 |
| [09l-codegen-java-backend.md](09l-codegen-java-backend.md) | Codegen 专题 | Java backend generated API、单文件嵌套 public API、runtime reader contract、index/relation/text/lazy 设计和测试策略。 |
| [10-build-module-detail-design.md](10-build-module-detail-design.md) | 模块 | 构建编排、target/task binding、并行执行边界和 artifact 写入策略。 |
| [11-foreign-key-detail-design.md](11-foreign-key-detail-design.md) | 专项 | 外键 raw/link model、引用完整性校验、target 语义、codegen staging。 |
| [12-struct-expanded-value-detail-design.md](12-struct-expanded-value-detail-design.md) | 专项 | Struct source layout 自动判定和 expanded source field-path。 |
| [13-runtime-binary-format-detail-design.md](13-runtime-binary-format-detail-design.md) | 专项 | `bin` runtime data 紧密二进制格式、schema revision、编码规则和 reader 方案。 |
| [14-schema-doc-html-relationship-diagrams.md](14-schema-doc-html-relationship-diagrams.md) | 专项 | Schema Doc HTML 阅读体验、meta bar、关系图例、source map、fragment composition 与 normalized graph model 实现设计。 |

## 1.6 测试分层

| 测试层级 | 位置 | 覆盖内容 |
| --- | --- | --- |
| 模块单元测试 | `src/<module>/tests.rs` 或模块内 `#[cfg(test)]` | 单模块数据结构、边界条件、错误诊断。 |
| 跨模块单元测试 | build / generator / data artifact / code artifact 模块测试 | target normalization、export task dependency 分发、runtime data artifact 与 code artifact 解耦。 |
| 集成测试 | `tests/cli_integration.rs` | CLI 从工程配置到执行结果的跨模块流程。 |
| fixture 回归测试 | `tests/fixtures/standard_project/` | 标准工程样例稳定输出、runtime reader 编译与读取。 |

新增模块或专项能力时，应同时明确其单元测试归属和至少一个端到端回归入口；如果能力只影响模块内部，不应为了测试方便突破单向依赖规则。

## 1.7 后续结构简化方向

当前保持单 crate、单向模块依赖、统一 GeneratorRegistry、局部 Rayon pool 和共享 ArtifactSink。下一步优先减少重复准备与规则分叉，不引入通用 DAG executor、插件框架或所有语言共用的渲染 DSL。

| 顺序 | 目标 | 实施边界 |
| --- | --- | --- |
| 已完成 | 统一可见 Asset 字段路径遍历，覆盖普通 struct child。 | 校验、canonical ref 补齐和 Manifest 共用 `asset::asset_field_paths`；expanded / JSON cell、fragment、default、override 与 target 过滤有回归覆盖，保持 raw key / cell source trace。 |
| 已完成 | 统一未知配置字段处理。 | 封闭 schema 拒绝未知键，generator / validator 的动态区域由各自 parser 消费并检查剩余项；保持现有合法配置与明确扩展能力。 |
| 已完成 | 删除 build 中无实际验证作用的 task output 包装。 | 单任务直接返回 `Result<()>`，分支只聚合 warnings / diagnostics；实际产物由 `ArtifactSink` 验证，保留并行重叠、声明顺序、路径规划屏障与错误优先级。 |
| 已完成 | 统一 Asset 校验与补齐。 | 单次校验内按 kind 和输入缓存资源解析结果，逐位置附加诊断，更新解析后的字符串并保留来源。 |
| 已完成 | 统一 validation 串并行 target table view 构造。 | 共用 `target_table_view`；indexed Rayon collect 保持声明顺序，无需附加 index 排序，来源信息和缺失表的错误顺序一致。 |
| 已完成 | 明确 validation 的 resolve 失败状态。 | 内部区分尚未准备、解析成功、部分字段失败与整表失败，保留原始错误代替失败后重试；维持 raw fallback、多错误收集和现有诊断 gate，公开构造与 accessor 保持兼容。 |
| 按调用需求整理 | 收敛 validation 内部请求入口。 | 保留公开入口作为兼容 facade；仅在新增具体 scope / option 或准备逻辑确有复用收益时统一，避免只为减少函数数量引入新抽象。 |
| 已完成 | 复用 target-scoped resolved data。 | 数据任务从 `ValidatedExportView` 借用可见行、类型化值和来源。`tests/architecture.rs` 检查生成器、数据工具和 Build 不再直接解析表、重新计算行过滤或重新查找资源。 |
| 按调用需求整理 | 隔离未接入生产 build 的 provider scheduler / resource policy，收敛 codegen 默认值、准备逻辑和 build 中重复的 context 转交。 | 公开 API 先审计再弃用；planning 和 generation 共用已解析选项，仍分别执行必要的路径安全检查；context 仅在具体调用确有复用收益时合并。 |

评估证据、复现和取舍见 [2026-10-31 整体设计评估](../DevLogs/2026-10-31-architecture-review.md)。这组方向不改变当前配置或 runtime 契约，具体重构前须在前项修改后重新判断收益和边界。
