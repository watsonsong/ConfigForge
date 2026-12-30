# 05. Data 模块详细设计

相关文档：[Source 配置](../Design/03-configuration.md#34-source-declaration)、[数据视图与校验](../Design/05-data-validation.md)、[Struct / Expanded Value](12-struct-expanded-value-detail-design.md)。本文描述当前实现，不维护已经完成的迁移步骤。

## 5.1 职责与边界

`data` 负责 source 计划、CSV/XLSX 读取、多源组合、来源追踪和 Meta-aware resolved value。依赖 `meta`、`diagnostic`，不依赖 `validation`、`generator` 或 `build`。Reader 解释物理表格；Resolver 解释 linked Meta、类型、default、fragment 与 target visibility。

```text
raw Meta + effective target tags
  -> SourceReadPlan
  -> DataLoader -> RawSourceData / DataSet
  -> validation::normalize_data_set_with_pool
  -> TypedExportView + DataResolver::resolve_table_rows
  -> validation / data-backed generators
```

Source read 可与 Meta link 并行；normalize 和 resolve 等两者完成。调度屏障、失败顺序和共享范围见 [Build 实现](10-build-module-detail-design.md)。

## 5.2 当前模块结构

| 文件 | 职责 |
| --- | --- |
| [mod.rs](../../src/data/mod.rs) | 私有模块声明和选定 API re-export。 |
| [plan.rs](../../src/data/plan.rs) | owned source 计划、provider、layout 和兼容 DataLoadPlan。 |
| [loader.rs](../../src/data/loader.rs) | 路径检查、reader 分发、多 source / override 合并与稳定顺序。 |
| [csv.rs](../../src/data/csv.rs) | CSV record/header 与 ObjectTable key/value 读取。 |
| [xlsx.rs](../../src/data/xlsx.rs) | calamine、sheet 选择、稀疏物理坐标、公式缓存与 workbook cache。 |
| [model.rs](../../src/data/model.rs) | Raw DataSet / DataTable 与 row/cell 来源。 |
| [row.rs](../../src/data/row.rs) | DataRow 共享字段名、原始文本值、字段查找和有序区间遍历。 |
| [export_view.rs](../../src/data/export_view.rs) | TypedExportView、ExportTableView、可见行映射、字段错误与来源。 |
| [resolved.rs](../../src/data/resolved.rs) | ResolvedTable / ResolvedValue / DataValue 和值来源。 |
| [resolver.rs](../../src/data/resolver.rs) | 按表和行调度解析，维护来源、可见性与诊断上下文，处理 fragment。 |
| [resolver/schema.rs](../../src/data/resolver/schema.rs) | 校验列路径、展开布局及混用冲突。 |
| [resolver/structure.rs](../../src/data/resolver/structure.rs) | 分派字段，递归处理 JSON 和展开结构体，判断嵌套值是否存在。 |
| [resolver/cells.rs](../../src/data/resolver/cells.rs) | 选择显式值或默认值，组装列表和向量，调用 typed_value 解析。 |
| [source_path.rs](../../src/data/source_path.rs) | Resolver 与 Validation 共享展开向量分量识别和列表路径解析。按字段名加 `[` 在 DataRow 中做前缀范围查询，借用原值和路径，按数字下标稳定排序。仅判断存在性时命中首个合法下标即返回，空单元格仍算来源。 |
| [typed_value.rs](../../src/data/typed_value.rs)、[value_conversion.rs](../../src/data/value_conversion.rs) | 共享 typed parse 与 JSON/TOML/cell 转换。 |

## 5.3 加载计划

`SourceReadPlan` 从 raw Meta 或 tables + effective tags 构造，不借用 linked Meta。每个 `DataSourcePlan` 保存 table、provider、path、可选 sheet、header/data 行号、layout、fragments、base/override role 和覆盖匹配字段。

- `DataProvider` 仅 `Csv` / `Xlsx`；sources 每项必须为对象，省略 provider 时使用 CSV，XLSX 必须显式指定 provider。
- source path 受 data root containment 检查；行号为 1-based。
- 不可见 table 和 inactive override 在计划阶段排除，不访问其文件。
- `DataLoadPlan` 包装 SourceReadPlan，兼容仍返回 DataSet 的 `load*` 入口。
- 通用 CollectionTable split merge、base source `export_when`、override insert/upsert、fragment join 和远端 provider 不支持。

## 5.4 Raw 与 Resolved 模型

Raw 数据保留源文本、诊断位置与显式 key policy：

- DataRow 的 field path 保持扁平。CSV / XLSX Collection 每个来源的表头只排序一次，预先计算从物理列序到字段名字典序的交换步骤。读取按物理列序检查，按块用 `Arc<Vec<String>>` 保存原始文本，行用偏移量和字段数定位切片，保留空值、空白和前导零。
- 同一表头的行共享有序字段名，按名称二分查找，范围查询直接遍历对应的切片。修改已有值保持共享，新增或删除字段会按需复制该行的字段名。因此补齐缺失列的默认值可能降低共享率。ObjectTable 先用有序映射收集不同物理行的键值，再转成一条 DataRow。
- Rust API 中 DataRow 是独立类型。DataTable 构造函数接受 `Vec<DataRow>` 或 `Vec<BTreeMap<String, String>>`，空集合可写为 `Vec::<DataRow>::new()`。直接传递单行映射时可调用 `.into()`。
- DataTable 包含 rows、等长 row_sources / cell_sources；ObjectTable 的 key/value 多行合成一条 logical row。
- [row_source.rs](../../src/data/row_source.rs) 中的 `RowSource` 按行保存物理行号和 `Option<Box<RowSourceTrace>>`。只有覆盖已有行时才分配被替换行的来源记录。来源序号、路径、工作表、Fragment 列表和角色通过 `Arc<RowSourceMetadata>` 共享。写共享字段时由 `Arc::make_mut` 分离当前行。CellSourceInfo 仍保存字段的物理行列与列名。
- Rust 调用方可继续传 `Vec<RowSourceInfo>` 给 `DataTable::new_with_sources` 和 `new_with_sources_and_cells`。相邻且来源字段完全相同的记录共享元数据，保留路径原始写法。`DataTable.row_sources` 的类型改为 `Vec<RowSource>`，`row_source()` 和 `ResolvedFieldSource.row_source` 返回 `Option<&RowSource>`。直接字段访问可用，显式类型标注和构造表字面量时需更新。用 `RowSource::from(info)` 转入，或 `RowSourceInfo::from(row)` 将借用的行来源还原为独立记录。用 `row.replaces.as_deref()` 获取 `Option<&RowSourceTrace>`。
- CSV / XLSX Collection 按来源共享路径、sheet 和字段到物理列号的映射，CellSourceRow 记录物理行号。覆盖行整体替换来源，合并时统一改用计划路径，每个来源复用最近一个匹配的列布局与路径。ObjectTable 和显式传入的来源保留逐字段映射。
- 诊断按字段或最近的父路径读取单个位置。DataTable::cell_source 仍返回借用引用，首次借用时通过 `OnceLock<Arc<Cells>>` 缓存该行完整映射。未访问的行无需内嵌映射结构。克隆后共享已缓存映射，直接修改时通过 `Arc::make_mut` 分离当前行。公开的 cell_sources 元素类型变为 CellSourceRow，使用结构体字面量的 Rust 调用方可对原有映射调用 .into()，或继续使用 new_with_sources_and_cells。
- `RawSourceData` 拥有读取后的 `DataSet`，不持有 Meta 引用。[归一化与校验](06-validation-module-detail-design.md)继续使用 `DataSet`，由入口选择[全量或目标范围](../Design/05-data-validation.md#51-数据视图)。

Resolved 数据提供共享类型解释：

- ResolvedTable 保存与可见行对齐的 structured rows。ExportTableView 通过可见行索引借用原表的行来源，field_source 同时提供行来源、单元格来源和解析记录。Collection 合并时原地更新 base 行来源，首个非空 base 直接移交 rows、row_sources 和 cell_sources 三组数组。后续 base 按声明顺序追加，主键索引使用追加前行数加源内下标。override 按全局索引替换并保存被覆盖来源。单元格保留物理位置，路径按计划更新。
- 顶层 ResolvedRow 使用按字段名排序的连续切片，复用 ValueSourceTrace.raw_field_path 作为键。每表预先筛选并排序可见字段，只保存该行实际存在的值。活跃 Fragment 并入后重新排序，Struct 和 Fragment 的成员由 [ResolvedStruct](../../src/data/resolved.rs) 按完整路径排序并紧凑存储。兄弟成员的路径共享相同前缀，按父路径的 UTF-8 字节长度跳过前缀和点号即可查找局部键。未出现的成员不占槽位，显式空对象与缺失父字段仍可区分。解析失败按 Meta 声明顺序交给诊断回调。
- Rust 调用方可用 `get`、索引、`contains_key`、`iter`、`keys` 和 `values` 读取顶层行，键按 `&str` 借用。依赖具体 BTreeMap 类型或专有方法的代码需要适配。生成器仍按 Meta 规定的顺序输出，二进制布局不依赖切片顺序。
- 每次 `resolve_table_rows` 调用在当前表和 target 内创建字段及可见 Fragment 的路径。Struct 和内联 Fragment 第一次展开时通过 `OnceCell` 保存可见子字段的声明下标和完整路径。缓存按字段出现位置组织，不同前缀下的相同 Struct 各有自己的子路径。行值、布局及活跃 Fragment 列表仍逐行决定。[结构体列表](../../src/data/resolver/struct_list.rs)在同一次表解析中按需缓存下标 0 至 15 的元素路径和子路径。JSON 与展开列共用同一位置的路径，其他下标使用临时路径。缓存不限制列表长度，也不保存值。
- 在同一解析批次内，无 Fragment 的表若连续两条可见记录的同一顶层 Struct 都有完全相同的非空 JSON 原文，可复制上一条已成功解析的值。每行先做来源结构检查，当前值保留本行原始单元格，子值独立。展开列、空单元格、失败值和变化的文本仍逐行解析，不跨表、目标或批次保存值。
- `ValueSourceTrace.raw_field_path` 从 `Arc<str>` 改为 `Arc<String>`，将每个值内的路径引用缩为一个指针。路径的 String 和内容由同一位置的各行共享。显式标注旧类型的 Rust 调用方需更新类型，读取文本可用 `.as_str()`。行键迭代及查找继续使用 `&str`。
- ResolvedValue 包含 DataValue 与 ValueSourceTrace；DataValue 支持 typed scalar、struct、array、color、vector，scalar 支持 string/int/float/bool/enum。
- 结构体内的 JSON 数组可直接使用父对象已解析的元素。叶结构体列表沿用必填检查、路径和诊断顺序，保留整个列表的来源文本。含嵌套结构体、列表、整数向量的元素仍解析原始片段。普通标量数组复用已解析值，含浮点数或用字符串表达的数组继续沿用原转换。默认结构体列表仍解析生成的文本。对于 int 和 int64 数组，在 i64 范围内的 JSON 整数直接构造类型值，保留规范十进制文本。字符串、浮点数和越界值沿用原解析与带下标的诊断。
- 整数向量的 tuple 和 expanded 使用文本分量，JSON array / object 通过 serde_json 的 `raw_value` 特性保留数字字面量。Struct JSON 解析按需缓存当前对象子项的原文并向下传递。没有列表、嵌套对象或整数向量的叶对象可直接使用已解码成员。相邻显式对象即使其他成员改变，仍可在同一字段、同一目标内复用原始数组文本完全相同的结构体列表。缺省、展开列和失败结果不参加该复用。整数解析先尝试 i64，再按十进制有效位与指数判定整除性和安全范围，全程不经 f64 舍入。
- ValueSourceTrace 记录 field path 和显式值/default/空 object 类型。来源路径和行号按行保存，字段不单独复制。POT 用 VisibleRow.row_index 查询原表的 RowSource。精确单元格定位继续使用 DataTable 的物理列映射或 ObjectTable 逐键来源。
- 显式单元格的 RawText 通过共享行值和列下标保留原文，使用 `raw_value.as_deref()` 读取。派生的 JSON 子值、拼接文本及解析时生成的默认值独立持有文本。显式结构体的短字符串和有符号整数来源可在 RawText 内保存至多 22 个 UTF-8 字节。长文本仍独立分配。解析后的字符串值可单独修改，资源路径补齐不改变来源记录。
- 行值采用写时复制。修改或释放原始表不影响已有的来源快照。一个单元格引用会保留所属块中的原文，包括相邻行和未导出的列。每块最多 64 行、1,024 个单元格、64 KiB 文本。单行超出任一容量时独占一块。修改时只复制当前行。RawText 的比较和调试输出仅使用当前单元格。
- 默认按表解析，在 TypedExportView 持有 resolved companion。整份 ResolvedDataSet 与 dataset-level resolver 仅作 `#[cfg(test)]` 辅助，不是生产 public API。

Validation 和 generator 优先读 resolved values；FK、unique/index、record key 遵守 [key policy](../../src/validation/key_policy.rs)，不能隐式改成 typed key canonicalization。

### 表内并行解析

[目标视图](../../src/data/export_view.rs)在构建池线程数超过模型表数时，允许至少 4,096 条可见行的表并行解析。完整解析按 2,048 行切块，每块只读借用原始行，用自己的解析上下文和字段错误表。按块序移交结果，保留物理行号、原字段诊断顺序和最先出现的 Schema 失败。各块完成后仍执行全表检查。分块不改变完整视图的生命周期。

[标量读取](../../src/data/resolver/cells.rs)使用顶层字段的词典序位置作为提示。每行先比较实际键名，稀疏、隐藏或展开字段改变位置时仍按名称查找。列表标量解析仅在构造诊断时才格式化元素下标，数字拼写和失败位置保持原样。

### 标量大表的分批校验

[构建入口](10-build-module-detail-design.md#105-metaanddata-export-task-编排)仅选用 JSON、MessagePack、二进制数据输出时，[校验入口](../../src/validation/entry.rs)允许普通外键和内置表级 `sum`。模型中存在字段校验器或其他显式校验器时，保留完整视图供规则读取。其余情况按表判定。

1. [目标视图](../../src/data/export_view.rs)沿用可见行和字段过滤。至少 4,096 条可见行的 Collection 才尝试分批。允许普通索引和字段唯一约束。dense、区间索引、Fragment、默认值、资源或复杂字段仍需完整解析。
2. 串行每批最多 2,048 行。表内并行时，每批行数为 2,048 除以池线程数并向上取整。可见列均为无布局、非嵌套路径的整数、浮点或布尔时，按字段名字典序与原始行逐列核对。长度、键名完全匹配且每个值非空并通过同一类型解析器时，可直接保留原文。其他批次仍解析成类型化行，检查可见性、字段和输出原文。批次验证失败时按原路径重建整表诊断，保留分组和物理位置。
3. 全部批次通过后，视图仅保留可见行索引、字段和原表引用。再对整张可见表执行唯一性与索引检查，随后执行跨表外键和求和。需使用类型化数字时按原字段声明重新解析该值，保留整数宽度、符号和浮点语义。[命名字段序列化](../../src/data_artifact/named.rs)按可见行顺序借用已核对的文本。[二进制编码](13-runtime-binary-format-detail-design.md#1321-collectiontable-payload)按 Schema 顺序逐字段解析和写入。原始数据、来源与可见行仍随数据量增长，回退时还需要完整解析表。公开的视图构造入口保持完整解析。

## 5.5 CSV/XLSX reader

CSV 保持既有 record/header 语义。CollectionTable 默认 header 第 1 行、data 第 3 行起；ObjectTable 默认 `key,value` / `key,title,value`，data 第 2 行起，title 仅供人工说明。起点、空行列与参数约束见 [Source 配置](../Design/03-configuration.md#34-source-declaration)。

XLSX 使用 calamine，不依赖 Excel，不生成临时 CSV：

- 多 sheet 必须指定名称，唯一 sheet 可省略；保留真实 sheet 和物理行列，偏移起点不重编号。
- 跳过空 header 列和整行空值；文本保留前导零，bool/有限数字转为与区域无关的文本，不使用显示格式。
- 日期/时长要求业务文本；Excel error 与不支持的值报错。
- 公式只读缓存，不计算；缺缓存/缓存错误报错，缓存空字符串合法。

单工作表的内存快照可尝试[受限的流式读取](../../src/data/xlsx/numeric.rs)。calamine 先检查工作簿、工作表和维度，再确认 ZIP 路径与关系唯一，按行列递增读取标准坐标。无样式单元格可使用最多 15 位的规范整数、含小数点的有限浮点值、布尔 0 或 1、简单 UTF-8 内联文本、字符串缓存和共享字符串。共享字符串部件的额外读取限 4 MiB、65,536 项。普通公式仅使用已有的非空缓存，不执行计算。小数沿用 calamine 的解析器和原有单元格文本转换。

复用表头、稀疏列、ObjectTable、位置和诊断逻辑。遇到样式、富文本、转义、缺失缓存、共享公式、乱序或不支持的编码时，丢弃试读结果并由 calamine 读取同一份字节。末尾才遇到不支持的内容会增加成本。多工作表和超出快照预算的文件沿用通用路径。

按物理坐标递增的工作表直接归并表头与当前行的单元格，缺列补空，移动字符串，保留结果行和来源。遇到倒序或重复坐标会重读该 sheet，按坐标排序并保留最后一次出现的值。发现语义错误后继续检查 XML 读取错误，维持原诊断优先级。数值仅在转为 i32 并转回 f64 后位模式一致时使用整数格式化，负零、小数及越界值保留浮点文本。

DataLoader 每次 `read_sources*` 创建 workbook cache，独立 `load_source` 使用一次性 cache。同一物理工作簿按 canonical path 复用打开结果并用单独 Mutex 保护，不同工作簿可并行。cache 不跨 build。三方库选择和版本约束只在 [开发环境](../Tech/development-environment.md#xlsx-读取库)维护。

多目标构建的 `DataLoader::read_shared` 在同一输入根目录内按完整 `DataSourcePlan` 去重，包括表、路径、sheet、布局、行号、字段、fragment、来源角色和主键。局部线程池按首次出现顺序收集结果，XLSX 共用本次构建的 workbook cache。相邻目标的完整计划相同时，由首个目标合并并归一化，后续目标共用同一数据集。其他目标按自己的计划顺序和来源序号合并，最后一次使用时移交原表所有权。

## 5.6 多源与覆盖

CSV Collection 用同一个 `StringRecord` 反复接收记录，保留的字段值各自拥有字符串。读完后根据最终行数一次分配行来源数组。每条数据记录对应一行，沿用 CSV 记录序号，带换行的引号字段仍占一条记录。常规 CSV 与 XLSX 在合并时切换到计划路径和来源序号。增量 CSV 快照直接用计划路径标记行和单元格。整个计划只有一份无片段、无覆盖键的普通 CSV 基础表时，来源序号已为零，可直接构造 DataSet。超过快照上限时也能流式填入计划路径，此时不探测复用。文件访问和读取错误使用实际路径。

CSV/XLSX 在 DataTable 边界汇合，共用合并规则：

| 场景 | 当前行为 |
| --- | --- |
| CollectionTable 多 base | 仅 polymorphic variant append；每个 source 提供完整 record，按声明顺序追加，合并后校验全局主索引。 |
| CollectionTable override | 按 primary index 匹配既有 row，整行替换；不 insert/upsert/join。 |
| ObjectTable 多 base | 互斥 field-path split merge 为 singleton object。 |
| ObjectTable override | exact field path patch 已存在字段，保留其他字段。 |

后声明 override 覆盖前者。结果保留最终 cell 来源和替换 row trace，不能仅保存整个逻辑表的一个文件名。

## 5.7 来源与诊断

DataTable 的 `enrich_location` / `enrich_error_location` 补齐 shared DiagnosticLocation；嵌套 path 优先匹配最长 source path，ObjectTable 定位到每个 field 的 value cell。source_sheet 独立于文件路径，JSON 缺省省略。

CSV 语法/I/O 使用 ParseCsv；XLSX、source schema、resolver 使用现有 shared diagnostic code，不引入另一套 DataDiagnostic。稳定 code 以 [catalog](../../src/diagnostic/code.rs)和 [Diagnostic 设计](02-diagnostic-module-detail-design.md)为准。

## 5.8 读取并发与顺序

本地读取、normalize 和 CPU 工作复用 build 局部 Rayon pool，由 jobs 控制；结果按 plan 顺序合并，完成时间不改变 override 或错误顺序。

## 5.9 测试边界

- [Data tests](../../src/data/tests.rs)：计划、CSV、ObjectTable、merge/override、resolver、typed value 与错误来源。
- [XLSX tests](../../src/data/xlsx/tests.rs)：sheet、稀疏坐标、值/公式、混合 merge/override、构建间刷新。
- [Validation tests](../../src/validation/tests.rs)：required/default、可见性、struct/list/fragment、index/FK 和诊断。
- [CLI integration](../../tests/cli_integration.rs)、[XLSX integration](../../tests/cli_integration/xlsx.rs)：真实工程、写入模式、串并行等价、报告与定位贯通。

命令、profile 和 coverage 要求见 [测试矩阵](../Tech/test-ci-matrix.md)、[代码规范](../code-style.md)，不保留单次测试数字。
