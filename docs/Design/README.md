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

## 用户文档的统一发布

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
