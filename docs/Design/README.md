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
| [跨语言索引能力矩阵](04a-index.md#跨语言索引能力矩阵) | Partial | 各后端均有精确查找。范围端点随语言不同。分组排序、抽样、区间、倒排、条件索引、反向关联和存储优化见 Rust 列。 |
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

## 生成器策略评审

[生成器策略](03-configuration.md#生成器策略)按导出任务生效。公共选项控制能力缺失的处理，语言专用选项控制数据表示。保留现有 keyword_conflict、runtime_interface、profile 和 type_mappings 的职责。验证入口见[策略测试](../../tests/policies.rs)和 [Godot 探针](../../tools/godot_probe.py)。

## Godot GDScript

**Partial**。独立的 `type = "gdscript"` 任务生成类型和查询接口。纯脚本 Runtime 支持 JSON 与 bin 的全量和按表同步读取。uint 和 uint64 默认使用十进制字符串，选择 int 时拒绝越界值。现有 C# Godot profile 继续独立使用。见[接入手册](../Manual/runtime-integration.md#godot-gdscript)、[实现边界](../Implementation/09m-codegen-gdscript-backend.md)和[验证进度](../Tech/gdscript-plan.md)。

## Go 后端

**Partial**。使用 `type = "go"` 按目标生成只读 Go 包。纯 Go Runtime 支持 JSON、bin 和 ConfigForge MessagePack 子集，提供全量、并发按表读取、精确查询与基础正向关联。仅导出无需 Go。高级索引、热更新和公开模块发布未覆盖。

[接入手册](../Manual/runtime-integration.md#go) · [验证记录](../Tech/go-plan.md) · [生成器与 Runtime](../Implementation/09n-codegen-go-backend.md)

## Python 后端规划

**Partial**。`type = "python"` 已在 Windows、Linux 和 macOS 上通过 Python 3.9 与 3.12 的[运行时验收](../Tech/python-plan.md#三平台验收)。按目标生成带类型提示的只读行与查询模块，纯 Python 运行时支持 JSON、bin 和 ConfigForge MessagePack 子集的全量及按表同步加载、精确与分组查询、正向关联。仅导出无需 Python。支持同版 Runtime 和 examples 包。并发首次加载合并和热更新未覆盖。见[运行时接入](../Manual/runtime-integration.md#python)和[开发计划](../Tech/python-plan.md)。

## Kotlin/JVM 接入

**Implemented MVP**。Kotlin/JVM 使用 `type = "java"`，共享 Java 表、索引、关联和读取器。标准工程可直接写 `data.items.getById(2001L)?.name`。唯一索引未命中返回 `null`，调用方需显式处理。示例覆盖 bin、JSON 和 MessagePack 的全量与按表加载。暂不生成 Kotlin 扩展。Android 游戏和应用开发不在支持范围内，非 JVM 平台未验证。

服务端的 Java 和 Kotlin 共享同一份 `ServerConfig.GameData`。一批配置对应一个 Root，加载、索引和关联全部完成后才发布。请求开始时取得快照，整个请求沿用该版本。可选的 `SnapshotStore` 串行加载候选，校验发布清单、关联和业务条件后原子替换完整 Root。旧版本、缺表、混批或校验失败都保留当前快照。主动回滚时给历史数据分配更高的发布版本。标准 server 目标导出 bin 和 MessagePack 读取适配器。

[接入手册](../Manual/runtime-integration.md#kotlinjvm) · [复用边界与验证](../Tech/kotlin-plan.md)

## Unreal AngelScript 规划

**Partial**。`angelscript_unreal` 的 [SDK 配置](../Tech/angelscript-plan.md#p2-标准-sdk-自动加载)可独立加载 JSON，支持[唯一索引、普通分组和正向关联](../Tech/angelscript-plan.md#p3-标准-sdk-索引与关联)。默认 Unreal 配置由调用方提供行数据，原生绑定仍在规划中。 [公共读表逻辑](../Tech/angelscript-plan.md#p0-原型验证)已在标准 AngelScript 虚拟机验证，真实引擎编译和打包待验证。面向 [Hazelight 的 UnrealEngine-Angelscript](https://angelscript.hazelight.se/)，项目可以独立选择两个导出目标。优先交付纯脚本读表，两者使用相同的目标可见性和查询语义。

- **独立脚本**　生成强类型 `.as` 代码，配套脚本运行时直接读取配置、创建索引并查询。项目无需编译 ConfigForge C++ 产物。
- **C++ 绑定**　由 [Unreal C++ 后端](../Implementation/09j-codegen-cpp-unreal-backend.md)额外生成脚本可见的只读接口。C++ 持有数据和索引，脚本沿用宿主已加载的实例。

首版建议共用现有客户端 JSON，以同一组实际查询验证两条路径。配置名称、首版范围、引擎验证和工期见[双目标开发计划](../Tech/angelscript-plan.md)。现有 `cpp_unreal` 默认行为保持不变。

## 性能测量与公开展示

[独立 Criterion 工程](../../tools/microbench/Cargo.toml)已覆盖解析、编码、完整校验和规则组合。日常性能对照运行解析与编码，校验两组按需运行。微基准用来定位 CPU 热点。Excel 导出时间包含进程启动和写盘，真实游戏工程再按平台分别看首次构建、零变更和单字段修改。判定提速时同一场景的墙钟中位数与 P90 应同时下降。

[微基准方案](../Tech/build-benchmarks.md#criterion-微基准) · [本轮数据与复测命令](../Tech/build-benchmarks.md#更新公开样本)

<!-- public-measurements -->

## 用户文档的统一发布

### 首页信息顺序

首次访问者先判断工具是否适合自己的项目。首句说明 ConfigForge 是游戏导表工具，接着说明 Excel 和 CSV 输入、客户端与服务端的数据和查询代码。语言与数据格式直接写出名称。C++ 与 Unreal C++ 合并展示，Lua 生成内嵌数据的查询模块。各语言支持的格式和查询能力以[接入手册](../Manual/runtime-integration.md)为准。

| 入口 | 首先帮助读者做什么 | 后续内容 |
| --- | --- | --- |
| README | 看一个双端用表的例子，决定从源码试用还是下载 | 铁剑的约束与查询代码、性能对照、按需展开的规则和导出清单 |
| Wiki | 根据改表、排错、导出或游戏接入查步骤 | 本地示例、性能摘要与完整章节目录 |
| Pages | 在线试改铁剑或在本地导出 | 查引用、校验两端数据、验证游戏读取和性能 |

首次导出和输入无改动的重建并列比较，整数表和混合表分开标明规模。README 与 Wiki 提供表格，Pages 和单文件首页用同一刻度的条形图。保留测试环境、统计口径和复测入口。校验器与导出类型总数只在查阅对应清单时展示。

### 发布渠道

用户手册按任务组织，Markdown、示例工程和课程各维护一份。独立编写 Wiki 会让参数、步骤与版本逐渐分叉，只给下载链接又使 GitHub 访客无法直接阅读。采用共享目录生成两种载体，三处发布。

- GitHub Pages 是对外分享入口。第一阶段根地址直接打开最新稳定版互动手册，章节和实验使用稳定锚点。
- Release 平台包和 docs.zip 提供同版单文件 HTML，离线保留互动、检索和打印。Pages 使用同一份发布 HTML。
- GitHub Wiki 按同一目录提供静态章节和课程，每节链接到对应在线实验。修改正文请向主仓库提交变更。设计版与内部实现不整本发布。

第一阶段在 CI 验证并预览，正式发布后同步，草稿不更新线上文档。验收包括目录和实验链接、同版 HTML 一致性、发布失败可重试。后续可增加历史版本导航、双语与面向搜索引擎的分章页面。操作见[文档维护](../Tech/documentation-maintenance.md)。

### 第二阶段 · 产品首页与互动体验

网站和下载包继续使用同一份 HTML。通过 HTTP(S) 打开根地址先看产品首页，直接打开本地文件先看快速开始。显式章节和实验地址优先，点击 ConfigForge 标志返回首页。无脚本时仍能阅读手册。

首页从药剂行演示双端导出。切换目标和字段可见性后，进入目标过滤课沿用选择。课程里的无效上限也会暂停首页模拟，避免同一数据出现矛盾的结果。首页只模拟字段投影，不执行 CLI。课程按道具与导表、查询与掉落、存储与性能分组，标题、顺序和章节入口随手册构建更新。独立维护范围限于首页介绍、交互布局与分组。

### 第三阶段 · 双语指南、游戏案例与分章阅读

用户从搜索或分享链接直接进入某个问题，首次响应就应有正文、代码和相邻主题入口。Pages 在同版单文件手册之外，按共享目录输出 `/en/` 和 `/zh-CN/` 两组静态页面。切换语言保持主题，正文无需执行脚本即可阅读。页面使用固定 slug、规范地址、对应语言链接与站点地图。实际索引由搜索服务决定。已有互动锚点继续可用。

中文章节复用手册正文，英文覆盖同一目录，以操作指南形式说明任务和结果。命令、工程声明和读取代码从原有讲义提取。英文不逐段翻译内部设计参考。原有 14 节完整互动课与单文件离线手册保留中文。Wiki 从同一次构建提供双语阅读入口，不另写章节。

案例取自发行包的标准工程。升级案例按职业查询累计经验门槛，掉落案例按闭区间筛选候选。两种语言共用示例 CSV、声明、Rust 断言和浏览器查询逻辑。交互只读，改表验证使用独立工程副本执行真实 CLI。示例不包含在线玩家状态或商业游戏数据。

### 第四阶段 · 从首次体验到工程查阅

首页让用户看到导出、检查、引用追踪和性能的实际证据。教程每次只引入一个关键概念，案例从真实游戏需求走到工程验证，手册提供可检索的当前用法。正文、CLI 示例、Schema、标准工程和测试各保留一个维护来源。

- P0：按公开配置和命令检查手册覆盖，补齐 Project、Meta、类型、目标、资源与导出参考，分离设计过程和用户操作。新增零基础体验，首页与目录允许独立进入，连续学习保留实验输入，错误时可直接恢复本节有效起点。
- P0：用同一份输入展示双端视图、过滤后失效的外键、反查与修复。导出和校验能力按实际声明展示。性能注明工作负载、环境、测量边界与复现方式，避免把浏览器演示或历史数据当作本版本承诺。
- 后续：扩展道具、成长、掉落与任务案例，补充各语言接入、迁移、FAQ 与进阶英文说明。覆盖检查区分结构收录、操作样例和已验证行为，不以篇数推断完整性。

验收包括从无前置状态直达课程、连续操作与错误恢复，下载包和源码命令分离，双语分章链接、配置项和 CLI 对照，以及真实工程导出验证。

#### P1 · 可独立运行的游戏系统

五个入口分别从分堆与背包容量、双端任务可见性、职业经验门槛、掉落互斥与权重、前置任务与职业限制出发。每个入口直接提供输入、错误与修复、导出配置、生成代码位置和可执行断言。浏览器可先试一组参数，实际验收使用 CLI 和 Rust 读取器。案例采用标准工程的游戏规则，属于可复现的教学示例，不代表线上游戏源码。

标准工程保留一份。每次运行只在新副本里改错，恢复后生成代码和数据。中英文章节和 Wiki 复用同一份案例描述、表格和可编译的业务代码。首页单独展示编辑器工程里的 ConfigForge DSL 与 VS Code 跨文件导航，避免让用户误以为使用案例前必须安装扩展或转换 TOML。

### 第五阶段 · 以 ConfigForge DSL 为核心的用户文档

新用户先在浏览器修改铁剑，再用 CSV 和单文件 CFS 导出同一条记录，触发范围错误并修复。需要接入既有工程时再查其他格式。保留 CLI 默认入口与旧工程行为，CFS 命令明确指定项目文件。

- 5.1 统一 README、产品首页、快速开始和教程入口。新手路径只要求 CLI。区分预检、实际写出、游戏加载，明确工作目录。公开文档中的源码引用随发布标签定位。
- 5.2 按用户任务组织手册，保留章节标识。DSL 参考覆盖声明、类型、数据源、约束、索引、规则和目标，把读者引到已有的详细说明。中英文、在线与离线共享目录和可运行样例。
- 5.3 提供全文搜索、错误码字典、代码复制与更多语言高亮。
- 5.4 增加建模互动课和五个系统案例的业务可视化。
- 5.5 增加 C# 与 C++ 独立读取器，扩展英文运行时和引擎映射章节。
- 5.6 规划性能场景、迁移指南、常见问题与版本差异。

5.1 与 5.2 的验收范围如下。检查从空目录复现成功、失败、恢复和产物内容，核对语法与解析器、编辑器和真实工程，检查多端目录、旧链接、离线访问与窄屏交互。保留标准工程用于复杂案例，不手工维护平行工程。

#### 5.3 · 搜索、诊断和代码阅读

读者可以从任意章节查找错误码、字段、命令和源码。单文件手册在本地检索所含章节和课程，分章站点按语言检索章节及游戏案例。结果显示出处与命中片段，按错误码查找时优先直达字典。保留原先的目录筛选。诊断条目使用编译器注册表，区分当前标识和兼容旧码，关联可复现的案例。复制只取代码原文。CFS 复用编辑器语法，其他语言在构建时渲染，离线文件不依赖 CDN。Wiki 保留原生 Markdown 与错误码锚点。

#### 5.4 · 游戏数据建模与案例可视化

沿用旧课号，增加可从第 00 课直达的建模专题。三节分别处理任务类型拼写、同一笔消耗的物品与数量、不同道具片段的依赖和互斥。示例投影取自标准工程，课堂只演示选定规则，真实验收使用 CLI。五个案例分别可观察背包原子发放、双端差异、升级进度、带互斥的加权抽取以及任务前置与玩家条件。图形旁保留文字结果，支持独立重置。测量环境和方法用次级字号分行说明，限制与结果同屏保留。

#### 5.5 · 多语言运行时接入与英文手册

让不同技术栈的读者用同一个游戏问题验证接入。C# 和 C++ 从任务 5001 的第一项消耗查到道具 2001，再检查品质关联。下载包和发行版共用标准工程、读取器与集成测试源码，按语言选择工具链。五个 Rust 业务案例保持独立。中英文页面从运行时测试抽取代码，英文复用中文命令和复合外键声明。验收覆盖实际解压、导出、编译和断言，独立运行时验证不代表引擎内验证。

### 第六阶段 · 让读者从任一入口完成任务

6.1 至 6.4 已在本地实施。保留首页展示、教程实验、手册查阅的分工。Pages 提供可分享的独立章节和互动体验，Wiki 便于仓库内查阅与跳转，离线 HTML 随版本交付。继续共用章节目录、标准工程、代码和用例。用读者在指定环境下能否完成任务衡量覆盖度。

#### 6.1 · P0 让下载内容与文档命令匹配

两个包共用 `sword/`、`standard/`、`cases/`。网页包可直接预检标准工程，完整发行包额外提供 YAML 和编辑器对照工程。发布时生成 `examples.json`，列出版本、工作目录、可用工程与读取入口。独立运行器在创建输出前拒绝版本错配。

正式版单文件手册和 Wiki 引用同一标签的完整示例，Pages 独立章节使用同一次构建的网页包。CI 开发版手册指回构建记录。命令按包拆分，英文从中文提取。检查器在解压副本执行固定参数，验证成功、错误和恢复，额外核对当前表数据源语法。维护入口见[文档生成流程](../Tech/documentation-maintenance.md)。

#### 6.2 · P0 从第一把铁剑走到游戏查询

铁剑使用同一份 CFS 和 CSV。按 ID 1001 读回攻击力 15，尝试越界值 150，再改成 16 验证新产物。只读脚本对比期望值，不能代替 CLI 退出状态检查。保留只安装 CLI 的导出路径，Python 读回和各语言示例按需选择。

快速开始提供继续建模和游戏接入两条路径。运行时章明确标准工程使用独立副本，C# 和 C++ 从任务 5001 查到铁矿石 2001，Rust 背包直接查询道具。独立入口不依赖铁剑输出。首页从客户端反向引用、校验器声明和导出器目录提取亮点，链接到改表、校验和加载指南。性能保留测试条件和复测入口。

#### 6.3 · P1 按任务补齐英文和多语言接入

英文校验器目录从项目 Schema 生成，和参数手册共用说明。数据模型和关系章节使用标准任务表的枚举、结构体列表、外键与任务依赖。分组覆盖使用 CLI 的复合主表关联测试，零条、重复和修复三个结果都在解压副本验证。英文 Pages 支持铁剑攻击力、双端可见性、经验门槛、任务枚举、消耗成员和片段约束实验。Wiki 保留静态步骤、命令与在线入口，其余中文实验明确标注语言。离线单文件手册仍以中文为主。

TypeScript、Lua 和 Java 与 C#、C++ 共用示例运行器，每种语言只需配套 CLI、Python 与自身工具链。复用标准工程 harness、读取器源码和客户端导出。TypeScript 的 MessagePack 测试解码器只用于示例。独立编译与执行不覆盖引擎内接入。保留 `all` 仅运行五个 Rust 业务案例的行为，发布验收另外逐项执行读取器。

#### 6.4 · P2 让排错结果可检索、可分享

为错误码、字段名、命令选项和常用问法建立固定查询集。例如“删道具影响哪些表”应找到引用查询，“空池漏检”应找到分组覆盖。复用术语表和诊断定义扩充检索词，保留精确代码匹配优先级。

在 Pages 和离线手册验证目标小节进入前三项，错误码精确查询首项命中。增加章节链接复制、同一任务中英文切换和返回搜索位置。Wiki 使用原生锚点。记录页面大小和检索耗时的基线，再决定是否拆分资源，保留单文件离线使用方式。

本地实现复用术语表、诊断注册表和中英文分章内容。常用问法按任务组合关键词，精确错误码和粘贴日志中的已知错误码优先。搜索在浏览器本地执行，后退恢复查询和列表位置。标题旁的链接按钮只复制线上地址，单文件不暴露本机路径。相同锚点及明确配对的小节直接切换语言，其他位置回到对应章节。离线保留中文实验和英文讲义，英文交互控件由 Pages 分章提供。

README 面向首次访问者。中英文首屏共用快速开始的铁剑示例，演示 DSL 范围约束、错误定位、JSON 与 Lua 模块生成、游戏按主键查询。导出种类、校验器数量和构建实测与首页同源，区分单行示例和批量测试。读者再按改表、分组校验、错误定位、运行时接入跳转至相应章节。编辑器细节收起，避免挡住源码试用入口。检查范围及基线见[文档维护指南](../Tech/documentation-maintenance.md#搜索错误码与复制)。

### 第七阶段 · 从公开入口到可验证的游戏数据

**7.1 至 7.4 已在本地实施，公开部署待验证。** 评估基于 `cae6b39` 的 README、本地 Pages 与 Wiki 生成物、离线手册和匿名访问抽查。线上状态以发布时复测为准。继续复用[现有生成和发布流程](../Tech/documentation-maintenance.md#wikipages-与离线手册)。不增加独立教程副本。

| 入口 | 读者在这里完成什么 | 复用来源 |
| --- | --- | --- |
| README | 判断是否适合自己的游戏，找到能运行的版本 | 铁剑示例、导出与校验清单、同一组实测 |
| GitHub Pages | 体验一次错误和修复，下载匹配示例，分享具体操作 | 标准工程、互动课和双语分章 |
| Wiki | 在仓库中快速查命令、规则和错误，按需进入实验 | 同一任务目录、参数及诊断定义、稳定章节地址 |
| 离线 HTML | 无网络时完成阅读、查错和已下载工程的验证 | 与发行包逐字节一致的单文件手册、已内嵌的案例 |

#### 7.1 · P0 首次发布前也有可用入口

抽查时 [Pages 首页](https://watsonsong.github.io/ConfigForge/) 和双语分章样本返回 404，[Wiki](https://github.com/watsonsong/ConfigForge/wiki) 跳回仓库，[最新发行版](https://github.com/watsonsong/ConfigForge/releases/latest) 落在列表。公开 API 显示 Pages 尚未启用，Wiki 已启用，但没有验证到可读首页。README 的主要入口依赖这些地址。现有发布工作流只部署最新正式标签，主分支可能先于发布包加入新命令。

- 首先在两个 README 的铁剑命令前放置可用路径。开发版指向同一次成功的 main CI 产物和仓库内快速开始，提供源码构建备选。把后面的 Cargo 快速上手明确命名为源码开发入口。稳定版根据实际包内清单展示支持的命令。用缺少 `cases/read_sword.lua` 的旧包做反例。
- 复用[首次上线步骤](../Tech/documentation-maintenance.md)检查 Pages 来源、Wiki 初始化与发布权限。保留正式标签和手册一致性检查。部署后由独立检查验证最终 URL、页面标题、版本、示例包清单和章节锚点，识别返回 200 但落在仓库或下载列表的情况。外网检查与本地生成分离。
- **验收**　无正式版时，从中英文 README 各走通一条可用试用路径。正式发布后，匿名访问两种语言首页、Wiki、快速开始和下载，取同版 CLI 与示例，完成 15 → 越界 150 → 16。发布设置、推送和部署另行执行。

本地实现将 README 首屏指向同一次 main CI 的平台和示例附件、源码试用和仓库内手册。源码脚本复用打包测试的铁剑检查。两种语言的快速开始可在浏览器内读取 `examples.json`，核对手册版本并列出匹配的命令。发布后独立检查 Pages、Wiki 和最新发行版的实际落点，验证网页包和完整包。未替用户修改仓库设置或发版。

#### 7.2 · P0 让读者从铁剑进入完整游戏工程

中文产品页和中英文分章首页共用铁剑预览，支持越界、修复和按 ID 读取的浏览器模拟。第二个实验演示双端可见性。首页直接给出删除道具时的受影响行、空掉落池漏检和多语言接入入口。离线案例按页面标识跳入正文，切换语言后仍可返回原案例。

- 两种语言都以铁剑为默认新手路径。保留双端可见性作为第二个独立实验，入口明确写出任务。用同一份 CFS、CSV 和读取脚本展示范围错误、修复、生成模块和按 ID 取值。标明浏览器模拟与本地 CLI 实际执行的边界。
- 用现有章节目录和案例清单解析“当前环境能打开的目标”。断网时优先跳内嵌案例、语言版本和本地小节。下载、源码及复制线上链接保留明确标识。Wiki 给出可直接照做的静态步骤。将“已有数据但读到旧值”引到退出状态、产物路径、版本和重新加载检查。
- **验收**　桌面与窄屏分别从两种语言入口进入铁剑，再任选一个标准工程案例。禁用网络打开单文件，五个案例均能查到配置、预期错误、修复和运行结果。已有同版工具、示例与依赖时可在本地复跑。保留原有外部分享地址。

#### 7.3 · P1 让两种语言都能查到准确操作

改进前，以 `target/documentation-coverage.json` 中的 15 个构建选项逐一查询 Pages 索引，英文有 8 个没有结果，包括 `--jobs` 和 `--write-mode`。中文 `--jobs` 及 `--report-output` 首项落在错误字典。30 对分章中有 17 对没有显式小节配对，部分英文页只有章级摘要。先看读者能否完成任务，避免以翻译字数衡量覆盖。

- 从 CLI 帮助和现有选项表生成双语选项索引，复用参数含义、默认行为和示例。先补写盘保护、并发、报告、目标可见性和输入限制。精确选项先到定义，真实报错仍优先到错误码。不同标题按任务标识配对，明确没有对应小节时的回退。
- 扩充[固定查询集](../../tools/docs/check-search.mjs)，加入“改完表游戏里还是旧数据”“怎么安装 VS Code 插件”“Excel 公式没更新”及对应英文问题。答案尚缺时先补正文。复用本地检索，不引入在线服务。
- **验收**　中英文 Pages 和离线检索中，当前 CLI 的全部构建选项首项命中定义，常见问法前三项到达可操作小节。逐项保留诊断注册表的精确和粘贴查询测试。跨语言切换后可直接看到对应命令或步骤。

本地实现见[参数参考生成器](../../tools/docs/cli-reference.mjs)。中英文共用构建选项表和铁剑命令，英文说明取自 CLI 字段注释。参数名同时作为检索和双语切换的定位依据。已配对 VS Code、Excel、目标过滤、退出码及五个案例的运行、修复、导出和读回步骤。没有等价小节时回到对应语言章节开头。

#### 7.4 · P1 缩短 Wiki 查阅路径并复测分享体验

改进前，Wiki 共用侧栏以中文为主，英文读者主要靠 Home-en。参数页超过千行，CLI、数据模型、校验器等长页定位成本较高。Pages 分章已有规范地址和语言互链，可直接复用。

- 从任务目录生成紧凑双语侧栏和页内目录，优先列出导出、报错、查引用、运行时四类任务。中英文页脚都保留版本、返回目录和对应实验。先改善导航，再根据实际查找结果决定是否拆页，保持已分享地址有效。
- 复用品牌素材、章节标题和摘要生成分享预览信息。测试键盘导航、窄屏长命令与表格、复制失败时手动选择、后退恢复和打印。避免将单文件体积和交互脚本带到所有独立章节。
- **验收**　从任一语言的 Wiki 首页两次导航内到达常用任务，长页目录能定位具体小节。从离线复制出的链接在对应公开页面落到同一内容。发布后按相同任务复测，保留已有站点地图、版本一致性与重复同步检查。

本地实现保留 Wiki 页名和分章规范地址。两个首页和共享侧栏均可一步打开四项常用任务。长页沿用分章标题，参数目录每十二项折叠为一组。章节页脚按语言引导到目录、实验或同一游戏案例，公共页脚统一展示版本。分享卡片沿用章节标题、摘要和品牌横幅。离线复制仍指向对应 Pages 小节。生成规则和本地验收见[维护说明](../Tech/documentation-maintenance.md#wiki-导航与分享预览)。线上锚点和第三方分享卡片需在部署后复测。

### 第八阶段 · 从拿到项目到安全改表

**状态**　基于 `b343270` 的本地复查，8.1 至 8.4 已在本地实施，公开部署待验证。继续保留四个入口和现有地址。第七阶段已打通铁剑、五个游戏案例、参数定位和分享。下一步按读者能否独立完成一次操作验收，沿用[统一生成与发布流程](../Tech/documentation-maintenance.md#wikipages-与离线手册)。

#### 8.1 · P0 让仓库访客直接用得上

改进前匿名检查时，[仓库](https://github.com/watsonsong/ConfigForge)可打开，[Wiki](https://github.com/watsonsong/ConfigForge/wiki)回到仓库，[最新发行版](https://github.com/watsonsong/ConfigForge/releases/latest)回到发布列表，[Pages](https://watsonsong.github.io/ConfigForge/) 和[入门包](https://watsonsong.github.io/ConfigForge/game-systems.zip)返回 404。该结果仅代表抽查时的公开状态。中文快速开始仍直接链接入门包。英文 README 的查错入口打开 Rust 注册表，中文打开[字典源稿](../Manual/errors.md)，其中完整条目要到生成时才展开。两种 README 的游戏案例入口都打开按下载包目录编写的说明，在源码目录直接复制命令容易失败。

- [README 生成器](../../tools/docs/readme.mjs)共用一组任务链接。首屏遵循[首页信息顺序](#首页信息顺序)。把源码试用、已解压示例和只读手册分清，代码块前给出工作目录和辨认文件。编辑器长篇操作迁回手册，README 保留最短步骤及链接。性能表折叠时仍保留负载、线程、测量范围和复测入口。
- 首发前用本地手册的实际检索步骤承接查错，示例包指向同次 CI 和源码备选。将仓库源稿中的下载意图与最终 URL 分开。正式入口经[发布检查](../../tools/docs/verify_publication.py)验证后再切换，保留稳定版标签和旧包说明。普通文档构建无需访问网络。
- **验收**　中英文读者从 README 都能在不登录 GitHub 的情况下完成源码试用，并在下载的手册中查到 `CF_VALIDATION_RANGE_VIOLATION` 的原因和修复步骤。复用[源码试用脚本](../../tools/distribution/try_sword.py)和[打包测试](../../tools/docs/check-public.py)，覆盖开发包、正式包、缺少读取器的旧包和重定向到错误落点的情形。正式发布和仓库设置单独执行。

本地实现由同一段生成逻辑提供铁剑、试用命令、查错、案例和基准数据。两种 README 指向已有扩展说明与离线手册。仓库源稿可从 CI 获取开发包，Pages 分章使用同批次示例 ZIP，正式 Wiki 和手册固定到对应发行版。源码试用覆盖 15 → 150 越界 → 16 → 恢复 15。

#### 8.2 · P0 查命令时直接抵达可执行步骤

[检索测试](../../tools/docs/check-search.mjs)已覆盖 15 个构建参数和 109 个诊断码。改进前用同一检索器查询 Pages 索引，英文 `impact`、`snapshot`、`lsp` 无结果，`diff` 首项是建模教程，双语 `doctor` 首项是错误码。两种语言输入 `config-forge refs --help` 均无结果。当前[CLI 测试](../../tools/docs/check-cli.mjs)会检查子命令帮助能否执行，还需验证读者能从搜索找到相同操作。

- 在现有 CLI 章内提供八个子命令的双语入口。复用[命令定义](../../src/cli.rs)、[已有说明](06-export-cli.md#66-cli-总体形式)、标准工程和 CLI 测试。每项给出适用场景、前置文件、最小命令、输出位置或退出状态、下一步。长驻语言服务单列编辑器启动与单次检查的区别。
- 搜索识别带程序名的命令、子命令与局部参数组合。单独搜重名参数时列出适用命令，粘贴完整诊断仍先找错误码。Wiki 目录和中英文切换沿用同一小节标识。
- **验收**　Pages 和单文件按两种语言测试全部八个命令名及带 `--help` 的完整写法，首项为可操作小节。增加 `refs --table`、`validators list` 和 `schema project` 等组合查询。命令示例由实际 CLI 或现有 LSP 测试验证，保留既有查询集。

[子命令生成器](../../tools/docs/cli-commands.mjs)从 clap 定义提取说明与参数。`doctor` 和 `refs` 使用标准工程，`snapshot`、`diff`、`impact` 和 `lsp` 使用铁剑。`schema` 和 `validators` 可独立运行。选用铁剑的原因是标准工程 client 目标中的 `character_male_given_names` 缺少可见主索引，不能直接生成该目标快照。追加 DSL 教程的掉落定义后，`impact` 可定位 `drops.csv` 第 2 行。后续若需将标准工程用于快照，先解决主索引前提，保留现有数据模型和校验规则。

#### 8.3 · P1 用一次真实改表串起排错与交付

[标准工程](../../tests/fixtures/standard_project/)已有铁矿石 2001 的引用和多目标数据。首页演示、改表指南、错误字典及运行时各自可用，适合增加一条贯穿路径。Wiki 的错误页有 109 个条目，页内目录仅列八类。8.2 已支持“如何比较两个版本”，引擎读取类问法仍待补充。

- 从标准工程副本建立基线，查道具引用和间接影响，刻意破坏一条引用，定位来源并修复，比较前后快照，最后用生成代码读回。先用[现有案例](../../tools/distribution/cases/README.md)和集成测试证实每一步的输入输出与适用范围。区分原始表变更、目标可见性和实际导出结果。
- 首页只呈现影响和修复结果。Wiki 在错误分类下增加紧凑码表，链接定义、可复现案例和复检命令。手册补充细节，离线链接留在文件内。新增“版本比较”“Unity 读取”等双语问法，指向实际支持的快照比较、引擎映射与读取器，标注还需在引擎内完成的步骤。
- **验收**　沿用案例清单和标准工程，临时目录独立执行，断言引用来源、预期失败码、修复后的差异和读回值。新问法前三项命中对应任务。中途进入任一步都有前置条件或重建基线的命令，无需先读完其他教程。

**本地实现**　[任务 5001](../../tools/distribution/cases/README.md)将第一笔消耗从铁矿石换成药草。客户端有 4 处直接引用，服务端有 3 处。客户端两条二跳路径不等于两条数据变更。写入 404 时定位到 `quests.csv` 第 3 行，改为 2003 后对比客户端快照，仅 `costs[0].item_id` 变化。Lua 从新生成的模块解析出 `Health Herb`。两张名字表只有序号，快照需要可见主索引，故在独立审查副本中复用姓氏表的唯一索引，保持实际导出和标准工程不变。

#### 8.4 · P1 保持双语和离线阅读位置

改进前，本地 30 对分章中有 14 对未输出小节配对，包含仅有概述的页面。已有 274 对配对中 202 对来自错误码和参数页。三组教程都缺少小节配对。离线英文案例的返回链接指向中文演示区。现有单文件约 1.4 MiB，可继续保留单文件交付。

- 优先按任务补齐教程、关联查询、校验器和引擎接入的对应步骤。复用[语言映射](../../tools/docs/reading.mjs)及现有讲义，避免按标题顺序强行配对。没有等价步骤时提示回到章首。英文案例提供同语言返回路径，中文互动实验单独标注。
- 区分文件内跳转、复制在线链接和联网下载。增加断网打开、搜索、返回、刷新和语言切换的回归测试。记录单文件体积、首次搜索耗时和窄屏表现，再决定是否需要性能优化。
- **验收**　[浏览器测试](../../tools/docs/check-index-labs.mjs)在 390 和 1280 像素宽度覆盖两种语言。五个案例可同语言往返，已配对步骤双向切换后仍在同一步。断网仍可查错、读代码与手动复制。联网分享链接与相同版本的 Pages 锚点一致。

**本地实现**　30 对分章中有 24 对包含明确对应的小节，共 312 对小节。三组教程的 18 个实验通过讲义标识双向定位。关联查询、校验器与引擎接入按任务配对。没有对应步骤时切换入口提示将回到章首。五个英文案例均可返回英文案例列表，中文互动实验另列。

刷新时优先恢复当前历史记录的小节和偏移。重新打开不带锚点的离线文件时，若浏览器允许本地存储且原小节仍存在，快速开始提供继续阅读入口。显式链接优先。只在本机保存小节标识，不保存表格输入或搜索词到本地存储。体积、耗时和验收条件见[阅读位置与双语映射](../Tech/documentation-maintenance.md#阅读位置与双语映射)。

### 第九阶段 · 从公开试用到接入自己的工程

**状态**　基于 `cf0b6e9` 规划。9.1、9.2 已推送，9.3 已提交，9.4 已在本地实施。公开部署仍待验收。保留 README、Pages、Wiki、离线手册的分工和稳定地址。继续使用[统一生成流程](../Tech/documentation-maintenance.md#wikipages-与离线手册)。以下把首次上线、同版下载和游戏接入分开验收。

#### 9.1 · P0 让公开入口与可用构建一致

规划时匿名检查发现，[公开英文 README](https://github.com/watsonsong/ConfigForge/blob/main/README.md)和[中文 README](https://github.com/watsonsong/ConfigForge/blob/main/README.zh-CN.md)首屏仍指向未上线的站点。[Pages 首页](https://watsonsong.github.io/ConfigForge/)、英文首页、中文快速开始、站点地图和游戏案例 ZIP 返回 404。[Wiki](https://github.com/watsonsong/ConfigForge/wiki)跳回仓库，[最新版](https://github.com/watsonsong/ConfigForge/releases/latest)跳到发布列表。本地 README 已提供源码路径，铁剑脚本读回 JSON 和 Lua 均通过。提交和线上可用分开记录。

[规划时的 main 推送构建](https://github.com/watsonsong/ConfigForge/actions/runs/52573467680)的 Windows x64 打包步骤失败，仍有部分附件。仅凭步骤名无法确定根因。[当时的成功构建](https://github.com/watsonsong/ConfigForge/actions/runs/52544853573)对应 `d73ec017`，该提交的打包代码尚无当前 `examples.json` 和铁剑读回脚本。只引导读者寻找绿色构建会选到旧包。

- 先核对 Windows 打包日志与当前分支差异，复验所有目标平台。复用[试用脚本](../../tools/distribution/try_sword.py)从无 Git 元数据的源码包运行。README 首屏在首发前保留源码、下载和本地查错，英文入口明确下载原文件后切换 English 的步骤。
- 在现有 CI 摘要展示同一提交实际产出的平台、示例、运行时、手册与扩展。失败、过期、缺少目标平台或清单时给出源码路径。旧包只按随包说明操作。README 不固化临时附件地址。
- 沿用[首次启用步骤](../Tech/documentation-maintenance.md#首次启用与重试)，授权发布前只做只读检查。保持正式标签发布策略。补充部署前检查和分渠道结果，Pages 与 Wiki 任一失败仍报告另一侧状态。发布后用[匿名检查](../../tools/docs/verify_publication.py)逐项确认最终地址、语言、版本和锚点，再启用对应 README 入口。
- **验收**　未登录用户从两份 README 均可走通源码铁剑。登录用户能选中同批产物，缺包、错误跳转、版本混用都有明确提示。正式上线后匿名从首屏进入对应语言教程、Wiki 和下载，完成 15 → 150 报错 → 16 读回。单独记录本地、CI、公开部署三种结果。

**本地进展**　Windows 日志指向打包前的 VS Code 语法测试。CRLF 残留的回车使文档注释断言失败，已复现并覆盖两种换行。[另一轮 CI](https://github.com/watsonsong/ConfigForge/actions/runs/52663752258)暴露的范围错误码旧锚点也已同步修正。源码 ZIP 已可匿名下载，无 Git 目录的本地归档通过铁剑试用。[`a38992b` 的 Windows x64 原生构建](https://github.com/watsonsong/ConfigForge/actions/runs/52665160345/job/162984572267)已通过编译、平台测试、打包和上传，附件版本为 `dev-a38992b04adc`。分渠道验证待正式部署。Pages 预检返回 404，Wiki 跳回仓库，尚未确认正式发布入口可用。

#### 9.2 · P0 从示例包走到自己的游戏

规划时两份 README 和中文接入章已有独立 Runtime 包说明。英文接入章和英文 Wiki Runtime 尚未解释 `runtime.json`。现有浏览器清单检查以铁剑示例为主，示例运行通过仍不足以说明游戏工程已链接正确的读取器。

- README 只保留最短选择。Pages、Wiki 和离线手册共用一张按任务选择的表，列出试用、改表、集成游戏、只读文档分别需要的附件、解压目录标志、版本判断、下一条命令。讲清 Pages 轻量案例、完整 examples 和独立 runtime 源码的差异。Lua 直接加载生成模块。
- 复用[运行时包说明](../../tools/distribution/runtime.md)、[打包清单与测试](../../tools/distribution/runtime_bundle.py)、现有读取器示例和手册的本地清单检查。优先展示 C#、C++ 如何从运行示例过渡到复制依赖、选择格式、生成代码和数据、编译并读取任务 5001。区分独立编译和需要在 Unity、Unreal 内验证的步骤。
- **验收**　两种语言分别从空目录和同版本解压包完成 C#、C++ 读取。缺少读取器、误选包、版本不一致时给出具体修复路径。只读检查清单，不上传文件。扩展公开包校验至 Runtime 和 `review` 的必要文件，复用分发测试，网页生成不引入 SDK 依赖。

**本地进展**　双语手册和 Wiki 复用选包说明与示例命令。可在手册本地检查两个清单，再用 [运行脚本](../../tools/distribution/cases/run.py) 的 `--runtime` 指定独立包。已从临时副本移除内置 C#、C++ 读取器，分别编译并读回任务 5001。Unity、Unreal 工程内的加载和打包仍需由具体项目验证。

#### 9.3 · P1 让查阅结果直接落在操作步骤

规划时在本地生成的 Pages 索引上复用[实际检索器](../../tools/docs/reader.mjs)，中文“下载哪个包”“升级版本”“怎么新增一列”“公式没更新”未命中，英文 `runtime.json`、`which package should I download`、`how to add a new column` 无结果。两种语言单搜铁剑时首页目录占据前三项。配置、资源、索引、索引排错、校验报告和表字典六对章节尚无小节配对。

- 先补可执行的短步骤，再补搜索词。按用户任务复用 CLI 参数、教程、标准工程和已有错误码。将“加一列”做成小型练习，覆盖 DSL、CSV、重新生成及读回，说明旧生成代码为何没有新字段。将 Excel 缓存问题和游戏仍读旧数据分开。
- 复用[小节映射](../../tools/docs/reading.mjs)补齐上述六章有实际对应内容的段落。Wiki 首页在标题前已有多组链接，优先展示试用、下载、查错和接入，案例与完整任务目录留在下方。长页为常见任务提供直达链接，沿用现有码表、参数索引和分章标识。
- **验收**　[检索回归](../../tools/docs/check-search.mjs)新增正反例，Pages 和无网络的单文件都在前三项命中具体步骤，错误码和限定子命令的精确结果不退化。两种语言从 Wiki 首页两次点击内找到选包、任务改表和运行时示例。验证缺少等价小节时的章首提示。

**本地进展**　Pages 和离线手册共用任务检索与双向小节映射。新增铁剑价格列的步骤由示例包验证 JSON 和 Lua，区分公式缓存与游戏读取旧文件。六对章节补齐对应小节。Wiki 先展示试用、选包、查错和接入，再提供改表与工具快捷入口。CFS 编辑说明覆盖 VS Code 与 [Zed 预编译扩展](../../editors/zed/INSTALL.md)，两者共用 CLI 语言服务，资源管理器操作仅按各自能力说明。

#### 9.4 · P1 让首页亮点可体验、可复核

保留铁剑作为首个练习。中文根页已有引用分组和游戏案例，英文首页提供铁剑和双端任务预览。把任务 5001 的改表和导出结果作为两种语言共享的下一步，避免继续堆叠功能表。

- 使用[改表案例](../../tools/distribution/cases/review.py)已验证的输入输出，展示客户端 4 处、服务端 3 处直接引用，修复前后的单字段差异和 Lua 读回。交互预览说明数据来源，真实执行留给同版 CLI。案例标题、字段和输出从公共数据提取，Wiki 与离线手册直接链接相同步骤。
- [公开样本](../../tools/docs/benchmark.json)包含整数和混合 Excel 工作表，三种格式一次导出，并列展示[跨平台真实项目](../Archive/2026-12-30-paired-publication.md)的结果。历史 CSV 样本与[宽表和多格式实测](../Archive/2026-12-30-throughput.md)保留在归档。用候选发布版本按[统一口径](../Tech/build-benchmarks.md#更新公开样本)复测。区分单格式、混合导出和长文本负载，展示版本、线程数、波动及内存。仅在同负载同统计口径下对比，沿用同一份数据生成双语首页与 README。
- **验收**　390 和 1280 像素宽度都能从首页看到一次影响分析、定位故障、打开修复和读回步骤。预览与下载包的实际输出核对一致。首屏保留一个可复现样本，详情按需展开，发布构建不自动重跑性能测试。

**本地进展**　双语首页和单文件手册使用[同一组件](../../tools/docs/review.mjs)。用户可切换客户端和服务端，选择原值、失效 ID 或修复值，逐步查看外键错误、快照差异、写盘清单和 Lua 结果。错误码直达字典，复现入口直达任务 5001。浏览器只回放由 CLI 和 Lua 核验的有限状态，不执行本地命令。

**统计边界**　任务案例只统计 `out/client_data` 和 `out/client_lua`。成功构建后按内容摘要识别变更，用时间戳核对其他文件未被改写。单字段变更只说明记录差异。不能据此推断只做了单表解析或跳过了跨表校验。Excel 的独立单表重建性能按[基准方法](../Tech/build-benchmarks.md#更新公开样本)单列。

### 第十阶段 · 让用户找到可用版本并完成一次真实操作

**状态**　基于 `e54a7f1` 评审。10.1 至 10.3 已提交，10.4 已在本地实施。首次正式发布及远端工作流待验收。第九阶段的任务 5001 互动已提交。此次检查时，远端 main 的 `ab9b60a` 在 HTML 一致性检查失败，较早的 `c92e71a` 仍提供试用附件。仓库没有正式 Release，Pages 未启用，Wiki 已开启但匿名访问返回仓库首页。以上只记录评审时的观测，用户入口应读取实际发布结果，不固定到这两个提交。

#### 10.1 · P0 首次发布与失败恢复

- **试用入口**　README 保留无需登录的源码路径，预编译包优先引导至成功的 main 推送记录，核对同次摘要和附件是否过期。正式发布前保持仓库手册可达。公开验收通过后再切换稳定版下载、Pages 和双语 Wiki 入口。保留开发版与正式版的区别。
- **发布演练**　复用[既有工作流](../../.github/workflows/documentation.yml)和[同步脚本](../../tools/docs/sync-wiki.py)。按[维护流程](../Tech/documentation-maintenance.md#wikipages-与离线手册)确认 Pages 来源、Wiki 首页标记、写权限与生成文件冲突。预检增加只读差异摘要，列出新增、更新、清理和冲突。发布前从干净检出复现 CI，生成物过期时指出文件和刷新命令。
- **验收**　同一份输入再次同步无差异，手写页不变、同名冲突停止。正式版匿名核验同版手册、两种语言的 Wiki 首页和任务锚点、Pages 及下载。单渠道失败能用当前最新正式标签重试，无需重发二进制。首次上线需另行执行仓库设置和正式发布。

**本地进展**　源码试用匿名可达，CI 入口筛选 main 的成功推送。构建摘要按同次运行的附件 ID 提供下载链接，预检按平台清单核对最新成功构建。文档工作流从 main 手动运行时留空标签可只读演练，填写最新正式标签才进入部署。仓库手册、开发包和正式包分别使用成功构建列表、同次运行和同版 Release。[演练与上线步骤](../Tech/documentation-maintenance.md#首次启用与重试)。

#### 10.2 · P0 从能力清单到可运行示例

- 评审时 README 已能逐项跳转，英文入口仍指向中文配置。英文规则总表覆盖 34 项，英文配方页只有 arithmetic、range、sum 三个独立示例。Pages、Wiki 和离线手册的参数分类表仍以纯文本列举名称。
- 复用[分类目录](../../tools/docs/catalog.mjs)、校验器注册表、已有配方与测试夹具。每项直达同语言的适用场景、最小配置、错误输入和修复结果。共享配置代码，只补说明与缺失的用例。导出类型按用途直达配置、产物和读取或消费方式。保留 DSL 主路径，明确其他配置格式的适用范围。
- **验收**　按实际注册项遍历双语目标，核对目标段落包含对应标识和示例，避免只检查页面存在。既有测试可验证的示例直接复用，新增用例检查成功和预期失败。单文件断网可读，Wiki 纯文本步骤完整。

**本地进展**　中英文 README、Pages、Wiki 与单文件分类表均可逐项打开示例。英文规则配方沿用中文声明，错误码链接在手册中直达对应语言的字典。14 项导出共享标准工程的 client 任务，读者可一次构建并核对产物。测试核对声明、跳转、目标段落和实际产物。示例中的业务数据用于说明规则，独立运行请使用标准工程。

#### 10.3 · P1 缩短从首页到第一次成功的路径

- README 按[首页信息顺序](#首页信息顺序)介绍用途和支持语言，保留铁剑练习。性能区默认显示两类 Excel 工作表的首次导出和无改动重建结果，真实工程与微基准详情可展开。保留现有分享锚点。
- Pages 首屏突出“在线改一次”和“本地跑一次”。串联铁剑、任务 5001 和 C# / C++ 读取，按任务进入手册。明确浏览器回放与本地 CLI 验证范围。Wiki 首页与侧栏复用相同任务顺序，长 CLI 页按命令直达，静态示例保留在线实验入口。
- **验收**　中英文、390 和 1280 像素下从入口能找到错误定位、修复与读回结果。复用现有浏览器检查和案例脚本，核对示例包路径、版本及实际输出。

**本地进展**　README 将完整基准折叠，保留首轮 Excel 导出和无改动重建中位数。首页可直达 `#try-sword`、`#try-quest`、`#try-readers`。铁剑输入合法时可继续，任务 5001 的 Lua 回放展示修改后的副本。切换 C# / C++ 可查看命令、运行环境和标准工程断言，继续到独立 Runtime 接入。Wiki 首页、侧栏和下一步链接指向相应静态小节。

**结果边界**　`review` 的 Lua 读回为药草 2003。`csharp` 与 `cpp` 在各自的新目录重新导出原始标准工程，验证第一笔消耗指向铁矿石 2001。读者无需先执行上一条命令。页面只展示本地测试中的代码和预期结果，运行示例需在自己的环境执行。

#### 10.4 · P1 离线阅读与跨渠道回归

- 在已有搜索、位置保持和语言映射上补齐“规则 → 错误码 → 修复 → 返回原段”的往返路径。区分当前文件内可用、需要下载包和需要联网的操作。Wiki 与 Pages 链接复用稳定章节标识，保留旧锚点。
- **验收**　以发行包解压的单文件断网打开，检索规则、复制代码、切换语言、返回并刷新，仍能定位到对应内容。在线检查覆盖 README 数字链接、Wiki 深链与 Pages 目标，区分生成错误、渠道不可达和版本不一致。

**本地实施**　从 34 条规则的配方提取代表性错误和修复方法，生成双语错误码索引、手册和 Wiki 的回链。搜索规则名优先定位配方，粘贴诊断优先定位错误码。中文分散在两个章节的配方可以直接切到英文对应小节。离线手册标注需要示例包和联网的操作，重新打开文件时由读者决定是否继续阅读。浏览器禁用存储时仍可使用小节链接。

**本地验证**　用同一组目标核对 README、Wiki、Pages 和发行版单文件。断网浏览器回归覆盖宽窄屏、历史前进后退、跨文件返回和语言切换。发布后另查线上版本及 `range` 的双向链接。
