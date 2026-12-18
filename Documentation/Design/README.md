# ConfigForge Consolidated Design

本目录是 ConfigForge 的**收敛版设计说明**。它是当前唯一的产品设计入口，作为后续技术概要设计、详细设计、用户手册和 QA 测试用例设计的共同输入。

## 文档定位

- 本目录描述 ConfigForge 作为工具应具备的产品能力、配置模型、执行阶段和用户可见行为。
- 本目录表达**当前确认后的设计口径**；历史推导、临时方案和阶段记录放在 `../DevLogs/`。
- 本目录不是 Rust 模块设计，也不限定具体代码结构；技术概要设计和详细设计应在此基础上继续拆分实现方案。

## 阅读顺序

1. [01-overview.md](01-overview.md) — 工具目的、用户角色、要解决的问题、术语和范围。
2. [02-execution-pipeline.md](02-execution-pipeline.md) — CLI 从读取配置到生成产物的完整阶段、输入输出和阶段要求。
3. [03-configuration.md](03-configuration.md) — Project、Meta、Source、Target 的当前配置及未来插件边界。
4. [04-meta-model.md](04-meta-model.md) — 表、字段、类型、默认值、索引、外键、多源、Fragment 等 Meta 语义。
5. [05-data-validation.md](05-data-validation.md) — 数据视图、过滤、缺省值、校验规则、诊断和确定性要求。
6. [06-export-cli.md](06-export-cli.md) — Data export format、artifact、CLI 命令和参数设计。
7. [07-user-manual-and-qa.md](07-user-manual-and-qa.md) — 最小工程、常见操作和校验器示例。
8. [08-asset-validation-and-manifest.md](08-asset-validation-and-manifest.md) — Asset 引用校验、asset kind、target-aware 资源策略、导出补齐和 Asset Manifest 设计。
9. [09-builtin-validators.md](09-builtin-validators.md) — 字段、记录、列表、分组、依赖图校验及配置示例。[基础规则的 29 个应用示例](09b-validator-recipes.md) · [P0 与 P1 详细设计](09a-validator-extensions.md) · [可配置报告](10-designer-validation-report.md#1013-可配置的校验说明与修改建议)
10. [10-designer-validation-report.md](10-designer-validation-report.md) — 面向策划 / QA / CI 平台的 Designer Validation Report 设计，包括 CLI/build 报告导出入口、HTML/Markdown/JSON/CSV 输出、issue enrichment、owner/domain 分组和当前扩展边界。
11. [11-schema-doc-generator.md](11-schema-doc-generator.md) — 面向策划 / QA / 服务端 / 客户端协作的 Schema / Table 文档生成器设计，包括 `schema_doc` export task、Markdown / HTML 输出结构、target-aware 可见性、字段/index/FK/asset/POT 摘要和当前扩展边界。
12. [12-qa.md](12-qa.md) — 验收维度、诊断与回归测试。
13. [13-engine-mappings.md](13-engine-mappings.md) — 语言和引擎的值类型映射。

## HTML 阅读版

[`html/index.html`](html/index.html) 是本目录 Markdown 的静态完整阅读版，包含目录、状态矩阵和所有设计正文。Markdown 是唯一编辑源；使用 `npm ci --prefix tools/docs --include=dev`、`npm run docs:build --prefix tools/docs` 从仓库根刷新 HTML，使用 `npm run docs:check --prefix tools/docs` 检查同步状态。工具仅用于维护文档，HTML 离线阅读无需 Node 或网络。详见 [文档维护流程](../Tech/documentation-maintenance.md)。

## 当前明确的设计决策

- [配置与路径](03-configuration.md)定义工程导入、来源和目标。[Meta](04-meta-model.md)定义表、字段、索引与变体。
- [数据校验](05-data-validation.md)定义哪些行与字段可见，以及如何应用默认值、校验引用和生成诊断。
- [执行阶段](02-execution-pipeline.md)定义单目标与多目标的依赖关系。[导出与 CLI](06-export-cli.md)定义任务、输出和发布规则。

## 当前实现状态矩阵

本目录描述目标态设计与当前确认行为。为避免把目标态误解为已完成能力，当前实现状态按以下口径阅读：

- **Stable**：已实现并有常规测试覆盖，可作为当前用户契约。
- **Implemented MVP**：已形成最小闭环，但后续 API、诊断或生成器能力仍可能扩展。
- **Partial**：只实现了目标能力中的明确子集，未实现部分必须显式报错或在文档中标注。
- **Planned / Not implemented**：目标态保留，当前代码不应静默接受。

| 能力 | 当前状态 | 当前实现边界 |
| --- | --- | --- |
| TOML Project / Meta loading | Stable | 支持 Project imports、多个 Meta 文件 merge、link + validate。XML 当前未实现，也不作为当前配置契约。 |
| CSV source provider | Stable | [CSV 布局和行号](03-configuration.md#34-source-declaration)。仅支持本地来源，远端表格服务尚未实现。 |
| `sources` 多源 | Stable | 当前稳定支持同一逻辑表多个 CSV/XLSX source（允许混用）：CollectionTable variant source mode 按声明顺序追加 records；ObjectTable 多 base source 按互斥 field path split merge 为一个 singleton object。通用 CollectionTable split merge、base source `export_when` 和远端 provider 仍未实现并会显式拒绝。 |
| `override_sources` | Stable | 当前稳定支持 CSV/XLSX override：CollectionTable 按 primary index 匹配整行覆盖；ObjectTable 按 exact field path patch 已存在字段。二者均支持 `override_sources[].export_when` 绑定 effective target tags，且按声明顺序后者覆盖前者。override insert/upsert、base source `export_when` 和远端 provider 仍未实现并会显式拒绝。 |
| XLSX source provider | Stable | 已支持本地工作簿、显式 sheet（唯一 sheet 可省略）、物理行列定位、稀疏行列、自定义 header/data 起点、公式缓存校验、CSV/XLSX 混用、CollectionTable/ObjectTable 和 override。日期/时长要求文本，公式不重算。见 [配置语义](03-configuration.md#341-本地-xlsx-输入)。 |
| ObjectTable | Stable | [单例表](04-meta-model.md)按字段路径组织，可作为外键来源，不能作为外键目标。 |
| primitive / enum fields | Stable | 支持 primitive、enum link、default 校验和数据值校验。 |
| struct/list fields | Stable | 支持 JSON 单元格和[字段路径展开](../Implementation/12-struct-expanded-value-detail-design.md)。标量和[结构体列表](04-meta-model.md#结构体列表)从 0 连续编号，支持逐元素字段校验、[组合唯一、列表求和和关联查询](09b-validator-recipes.md#掉落组合与权重)，暂不支持 map。 |
| scalar/list default | Stable | 支持 primitive / enum scalar default；支持 primitive / enum list default。复杂 struct/table default 当前不支持。 |
| target tags / export_when / row_export | Stable | 已接入 validation、runtime export 和 codegen target-aware 视图。 |
| asset validation / completion / manifest | Implemented MVP | [资源专题](08-asset-validation-and-manifest.md#82-当前状态)涵盖目标可见性、引用补齐、嵌套字段和 JSON / Unreal CSV 清单。 |
| TOML 编辑器支持 | Implemented MVP | [本地 JSON Schema 与 Taplo](03-configuration.md#39-toml-编辑器配置)、[可运行校验示例](07-user-manual-and-qa.md#运行校验器示例) |
| 校验器目录 | Implemented MVP | [离线查询、JSON 元数据和 Markdown 参考手册](06-export-cli.md#662-查询内置校验器) |
| validators | Implemented MVP | 已注册规则见 [按作用域分类的清单](09-builtin-validators.md#94-当前规则分层)；基础 required/type/enum/unique/FK 仍由 validation 主流程或专门模块执行，尚未全部迁移为 registry implicit validators。专题设计见 [`09-builtin-validators.md`](09-builtin-validators.md)。 |
| 列表与报告模板 | Implemented MVP | [P0 列表、P1 集合、分组、关系和外键分派](09a-validator-extensions.md)已实现，34 个内置规则支持 [report 模板](10-designer-validation-report.md#1013-可配置的校验说明与修改建议)。 |
| 策划增强校验 | Implemented MVP | 已接入 [Struct 子字段、列表、字段组合、连续性、环、深度、可达性、孤立校验和反向查询](09-builtin-validators.md#917-策划增强校验)、[时间与区间校验](09-builtin-validators.md#918-时间与区间校验)以及[占位符、跨表比较与加权求和](09-builtin-validators.md#919-占位符跨表比较与加权求和)。 |
| fragments | Stable | 已稳定支持 polymorphic variant source mode，包括 source `fragments` 声明、Fragment 字段规则、同一实例内比较、依赖与互斥、条件外键及整数算术校验、target-aware validation、runtime nested object export 和 code artifact 类型生成；fragment join mode 不实现。 |
| foreign keys | Stable | [外键语义](05-data-validation.md#58-foreign-key-validation)支持字段、复合键和标量数组引用。生成代码的关联查询见[后端矩阵](../Implementation/09-codegen-module-detail-design.md#941-codegen-backend-capability-matrix)。 |
| runtime data export | Stable | JSON、MessagePack、bin 支持运行时表数据。其他聚合与混合类型见[生成器索引](../Implementation/10-build-module-detail-design.md#内置生成器索引)。 |
| codegen backends | Implemented MVP | 内置 backend、type id、输出形态、核心能力和测试/adapter 状态以 [`Codegen backend capability matrix`](../Implementation/09-codegen-module-detail-design.md#941-codegen-backend-capability-matrix) 为准。 |
| generated runtime loader contract | Stable | [`Codegen backend capability matrix`](../Implementation/09-codegen-module-detail-design.md#941-codegen-backend-capability-matrix) 中的 format-agnostic backend 使用 Meta-agnostic `open + RuntimeDataReader + generated parser` 契约；用户 loader 新增表/字段时不变。Eager facade 一次加载所有表后释放 loader；Lazy facade 保留 loader，首次访问 table/object 时加载并缓存。 |
| TypeScript sync loading | Stable | 已稳定生成 `GameData.loadSync()`、lazy sync accessor、`preloadAllSync()` 与 `linkAllSync()`；sync API 要求 loader 同步返回 reader，遇到 Promise 应报错。 |
| standard runtime helpers | Stable | Rust、TypeScript、C++、C#、Java 均有标准 reader。各格式支持等级见[适配器矩阵](../Implementation/09e-codegen-runtime-adapters.md#当前目录与支持矩阵)，部署和验证见[运行时接入](../Guides/runtime-integration.md)。 |
| 项目环境检查 | Implemented MVP | [cargo doctor](06-export-cli.md#68-项目环境检查) 根据工程导入、所选 target 和导出任务检查环境，提供 Windows、macOS、Linux 修复提示。 |
| diagnostics | Stable | [结构化诊断](../Implementation/02-diagnostic-module-detail-design.md)支持来源、关联位置和上下文，CLI 提供版本 1 JSON。 |
| [多 Target 构建](06-export-cli.md#66-cli-总体形式) | Implemented MVP | 重复 `--target` 或指定 `--all-targets`，共享来源读取，独立校验，默认统一发布。 |
| designer validation report | Implemented MVP | [策划报告](10-designer-validation-report.md)支持 CLI 附加报告和工程任务，输出 HTML、Markdown、JSON 或 CSV。分组和统计能力见专题限制。 |
| schema / table docs | Stable | [表文档](11-schema-doc-generator.md)只需 Meta，可输出 Markdown 或 HTML，HTML 支持关系图。 |

## 后续产品候选（待评审）

结构体列表的固定、条件分派、复合及复合分派查询已在六个后端实现。见[运行时示例](../Guides/runtime-integration.md#按条件选择目标复合索引)。

### 实际配置项目覆盖评估（2026-12-18）

以 SoulTarkov 的 cfg.xml 引用的 37 个模块为范围，统计 310 个 config、140 个 bean、154 个 enum。排除自定义 checker。以下数字衡量源数据形态和声明频率，不能换算成导出成功率。未将私有项目转换成 ConfigForge 工程或执行全量等价验证。

| 场景 | 观察结果 | 当前覆盖与缺口 |
|---|---|---|
| 物理列 | 292 个 config 声明 input，去重后 329 份 CSV。逐份读取，第一列都以 `##` 开头且每份都有带点的列名 | 支持 CSV/XLSX、标题行、展开路径、忽略无关列。需要显式映射源列，避免把带标记的主键静默当成无关列 |
| 列表与结构体 | 576 个 list 声明，526 处 sep，131 处 format。按模块限定名、忽略大小写匹配 bean，81 个 config 直接声明 191 个结构体列表字段 | 已有 JSON 和展开列、成员校验、组合唯一、聚合、关联查询。紧凑文本需要独立解析入口 |
| 索引和引用 | 434 处 ref，含 31 处 bean 内引用，28 个 primaryIndex 带加号 | 支持唯一和复合索引、固定与分派外键、直接反查。仍需按声明确认目标索引、空值和默认值语义。直接反查不能给出多跳路径 |
| 端和玩法版本 | 706 处 client、59 处 server 过滤，109 个 config 指定 pve，10 个指定 pvp | 已有标签可见性、多目标构建、整行覆盖和对象字段补丁。按目标切换整套基础来源和跨目标差异检查仍有缺口 |
| 资源与本地化 | 90 处 bp_path、72 处 resource_path，override.xml 中 22 项指向同一本地化表 | 已有资产检查、清单、反查和 POT。须验证蓝图路径规范、分片重复键及缺译策略，不能从声明次数推定合并语义 |
| 时间 | 8 个 datetime 字段，包含两种格式 | 可暂用字符串。缺少统一时间类型、时区策略、有效期和区间冲突检查 |

抽查方法与限制：对上述 191 个字段以表头末段匹配字段名，在 input 中寻找含逗号或冒号且去空白后不以左方括号开头的值。64 个 config 的 147 个字段命中，这是候选筛查，可能受同名列和普通文本影响。创建角色表初始消耗品采用带括号元组，匹配参数表采用无括号地区与数值对。99 组 input 与 pve 各含单文件的声明中，64 组字节不同，35 组完全一致。字节不同可能仅来自注释、行序或换行。

### 建议实施顺序（待评审）

1. **P0 显式列映射和导入预检**。按 source 绑定物理表头与规范路径，保留原列号。检查必需列未映射、同一路径多重绑定、未消费列与备注列。先用职业属性的复合主键和展开属性做样例，避免全局截断前缀导致同名冲突。
2. **P0 紧凑单元格解析**。先支持标量列表和固定成员顺序的单层结构体列表，如 `1;2`、`(1,3);(2,4)` 和 `cn,60;eu,30`。显式配置分隔符、括号和空项策略，区分尾分隔符、空成员、缺项及多项。复用现有类型转换和来源定位。验收要求三种写法（紧凑、JSON、展开列）产生相同数据、校验结果和 refs 逻辑路径。错误报告保留各自物理来源。
3. **P1 玩法版本来源选择，再做只读差异报告**。先支持互斥的基础来源组，拒绝多选和未选，明确回退规则。用两套职业等级表验证新增、删除和变更。按唯一键对齐目标视图，区分不可见字段、默认值和实际值差异，不影响单目标构建。
4. **P1 引用影响分析**。在 refs 上增加限深、环路终止、路径和截断提示，覆盖复合分派及重复列表元素。用同键异表验证隔离。无入边仅作清理线索。
5. **P2 专项校验和报告**。先验证资源路径与本地化分片，再按需求引入时间格式、时区和区间规则。积累可公开的脱敏回归样例与耗时数据，再评估缓存和增量构建。
