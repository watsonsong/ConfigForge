# ConfigForge 产品设计

按能力查当前边界。配置和示例见[专题索引](../README.md#产品专题)，离线阅读用 [HTML](html/index.html)。

## 当前实现状态矩阵

状态按当前实现范围划分。

- **Stable**：已实现并有常规测试覆盖，可作为当前用户契约。
- **Implemented MVP**：已形成最小闭环，但后续 API、诊断或生成器能力仍可能扩展。
- **Partial**：只实现了目标能力中的明确子集，未实现部分必须显式报错或在文档中标注。

| 能力 | 当前状态 | 当前实现边界 |
| --- | --- | --- |
| Project / Meta 加载 | Stable | TOML、领域 YAML 和 CFS 按注册后缀解析。可跨格式直接导入，按声明文件检查可见性，再合并、链接和校验。见[配置规则](03-configuration.md#文件导入与可见性)。 |
| CSV source provider | Stable | [CSV 布局和行号](03-configuration.md#34-source-declaration)。仅支持本地来源，远端表格服务尚未实现。 |
| `sources` 多源 | Stable | 当前稳定支持同一逻辑表多个 CSV/XLSX source（允许混用）：CollectionTable variant source mode 按声明顺序追加 records；ObjectTable 多 base source 按互斥 field path split merge 为一个 singleton object。通用 CollectionTable split merge、base source `export_when` 和远端 provider 仍未实现并会显式拒绝。 |
| `override_sources` | Stable | 当前稳定支持 CSV/XLSX override：CollectionTable 按 primary index 匹配整行覆盖；ObjectTable 按 exact field path patch 已存在字段。二者均支持 `override_sources[].export_when` 绑定 effective target tags，且按声明顺序后者覆盖前者。override insert/upsert、base source `export_when` 和远端 provider 仍未实现并会显式拒绝。 |
| XLSX source provider | Stable | 已支持本地工作簿、显式 sheet（唯一 sheet 可省略）、物理行列定位、稀疏行列、自定义 header/data 起点、公式缓存校验、CSV/XLSX 混用、CollectionTable/ObjectTable 和 override。日期/时长要求文本，公式不重算。见 [配置语义](03-configuration.md#341-本地-xlsx-输入)。 |
| ObjectTable | Stable | [单例表](04-meta-model.md)按字段路径组织，可作为外键来源，不能作为外键目标。 |
| primitive / enum fields | Stable | 支持 primitive、enum link、default 校验和数据值校验。 |
| struct/list fields | Stable | 支持 JSON 单元格和[字段路径展开](../Implementation/12-struct-expanded-value-detail-design.md)。标量和[结构体列表](04-meta-model.md#结构体列表)从 0 连续编号，支持逐元素字段校验、[组合唯一、列表求和和关联查询](09b-validator-recipes.md#掉落组合与权重)，嵌套混写限制见[数组路径](04-meta-model.md#array-fieldpath)。 |
| scalar/list default | Stable | 支持 primitive / enum scalar default；支持 primitive / enum list default。复杂 struct/table default 当前不支持。 |
| target tags / export_when / row_export | Stable | 已接入 validation、runtime export 和 codegen target-aware 视图。 |
| asset validation / completion / manifest | Implemented MVP | [资源专题](08-asset-validation-and-manifest.md#82-当前状态)涵盖目标可见性、引用补齐、嵌套字段和 JSON / Unreal CSV 清单。 |
| 编辑器支持 | Implemented MVP | [跨格式类型导航、重命名和 CFS 编辑](03-configuration.md#310-yaml-与-cfs-编辑器配置)、 [本地 JSON Schema 与 Taplo](03-configuration.md#39-toml-编辑器配置)、[可运行校验示例](../Manual/first-project.md#运行校验器示例) |
| 校验器目录 | Implemented MVP | [离线查询、JSON 元数据和 Markdown 参考手册](06-export-cli.md#662-查询内置校验器) |
| validators | Implemented MVP | 已注册规则见 [按作用域分类的清单](09-builtin-validators.md#94-当前规则分层)；基础 required/type/enum/unique/FK 仍由 validation 主流程或专门模块执行，尚未全部迁移为 registry implicit validators。专题设计见 [`09-builtin-validators.md`](09-builtin-validators.md)。 |
| [跨表关联计数与序列覆盖](09c-expected-groups.md) | Implemented MVP | `group_count` 沿命名外键检查每条可见主记录，包括没有明细的组。`continuous` 按主记录的固定或动态边界检查完整序列。两者共享复合唯一索引和报告模板。见[实现设计](../Implementation/15-expected-group-validation.md)。 |
| 列表与报告模板 | Implemented MVP | [列表、集合、分组、关系和外键分派](09a-validator-extensions.md)已实现，34 个内置规则支持 [report 模板](10-designer-validation-report.md#1013-可配置的校验说明与修改建议)。 |
| 策划增强校验 | Implemented MVP | 已接入 [Struct 子字段、列表、字段组合、连续性、环、深度、可达性、孤立校验和反向查询](09-builtin-validators.md#917-策划增强校验)、[时间与区间校验](09-builtin-validators.md#918-时间与区间校验)以及[占位符、跨表比较与加权求和](09-builtin-validators.md#919-占位符跨表比较与加权求和)。 |
| fragments | Stable | 已稳定支持 polymorphic variant source mode，包括 source `fragments` 声明、Fragment 字段规则、同一实例内比较、依赖与互斥、条件外键及整数算术校验、target-aware validation、runtime nested object export 和 code artifact 类型生成；fragment join mode 不实现。 |
| foreign keys | Stable | [外键语义](05-data-validation.md#58-foreign-key-validation)支持字段、复合键和标量数组引用。生成代码的关联查询见[后端矩阵](../Implementation/09-codegen-module-detail-design.md#941-codegen-backend-capability-matrix)。 |
| [跨语言索引能力矩阵](04a-index.md#跨语言索引能力矩阵) | Partial | 七个后端均有精确查找。范围端点随语言不同。分组排序、抽样、区间、倒排、条件索引、反向关联和存储优化见 Rust 列。 |
| runtime data export | Stable | JSON、MessagePack、bin 支持运行时表数据。其他聚合与混合类型见[生成器索引](../Implementation/10-build-module-detail-design.md#内置生成器索引)。 |
| [顺序访问](04-meta-model.md#source-order-collection-access) | Partial | Rust、C++ 和 TypeScript 根据 `preserve_source_order` 生成顺序访问接口。其他后端不保证同样的开关行为。 |
| codegen backends | Implemented MVP | 内置 backend、type id、输出形态、核心能力和测试/adapter 状态以 [`Codegen backend capability matrix`](../Implementation/09-codegen-module-detail-design.md#941-codegen-backend-capability-matrix) 为准。 |
| generated runtime loader contract | Stable | [`Codegen backend capability matrix`](../Implementation/09-codegen-module-detail-design.md#941-codegen-backend-capability-matrix) 中的 format-agnostic backend 使用 Meta-agnostic `open + RuntimeDataReader + generated parser` 契约；用户 loader 新增表/字段时不变。Eager facade 一次加载所有表后释放 loader；Lazy facade 保留 loader，首次访问 table/object 时加载并缓存。 |
| TypeScript sync loading | Stable | 已稳定生成 `GameData.loadSync()`、lazy sync accessor、`preloadAllSync()` 与 `linkAllSync()`；sync API 要求 loader 同步返回 reader，遇到 Promise 应报错。 |
| standard runtime helpers | Stable | Rust、TypeScript、C++、C#、Java 均有标准 reader。各格式支持等级见[适配器矩阵](../Implementation/09e-codegen-runtime-adapters.md#当前目录与支持矩阵)，部署和验证见[运行时接入](../Manual/runtime-integration.md)。 |
| 项目环境检查 | Implemented MVP | [cargo doctor](06-export-cli.md#68-项目环境检查) 根据工程导入、所选 target 和导出任务检查环境，提供 Windows、macOS、Linux 修复提示。 |
| diagnostics | Stable | [结构化诊断](../Implementation/02-diagnostic-module-detail-design.md)支持来源、关联位置和上下文，CLI 提供版本 1 JSON。 |
| [多 Target 构建](06-export-cli.md#66-cli-总体形式) | Implemented MVP | 重复 `--target` 或指定 `--all-targets`，共享来源读取，独立校验，默认统一发布。 |
| designer validation report | Implemented MVP | [策划报告](10-designer-validation-report.md)支持 CLI 附加报告和工程任务，输出 HTML、Markdown、JSON 或 CSV。分组和统计能力见专题限制。 |
| schema / table docs | Stable | [表文档](11-schema-doc-generator.md)只需 Meta，可输出 Markdown 或 HTML，HTML 支持关系图。 |
