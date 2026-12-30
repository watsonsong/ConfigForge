# 06. Validation 模块详细设计

相关文档：[校验语义](../Design/05-data-validation.md)、[内置 validators](../Design/09-builtin-validators.md)、[诊断](02-diagnostic-module-detail-design.md)、[FK 实现](11-foreign-key-detail-design.md)、[Designer Report](../Design/10-designer-validation-report.md)。

专题：[主表预期组校验与动态连续性](15-expected-group-validation.md)。

## 6.1 职责与当前结构

validation 依赖 meta、data、diagnostic 和 asset resolver，不依赖 generator、artifact toolkit 或 build。负责 normalized data、target/full view、基础规则、显式 validator、报告模型与渲染；build 负责调度和失败后报告写入。

| 文件 | 当前职责 |
| --- | --- |
| [entry.rs](../../src/validation/entry.rs) | full/target 入口、串并行 report 收集、FK/asset/registry 顺序和 error gate。 |
| [context.rs](../../src/validation/context.rs) | ValidationContext。共享视图见 [data/export_view.rs](../../src/data/export_view.rs)。 |
| [defaults.rs](../../src/validation/defaults.rs) | table-local default 与 normalize，pool 版本稳定合并。 |
| [table.rs](../../src/validation/table.rs)、[struct_value.rs](../../src/validation/struct_value.rs) | required/type/enum、struct/fragment、unique/index 与 source schema。 |
| [foreign_key.rs](../../src/validation/foreign_key.rs)、[key_policy.rs](../../src/validation/key_policy.rs) | 引用完整性、raw/resolved key 策略。 |
| [asset/resolver.rs](../../src/asset/resolver.rs) | 入口持有资源搜索路径和有效 kind。[kinds](../../src/asset/resolver/kinds.rs) 合并继承，[paths](../../src/asset/resolver/paths.rs) 解析候选路径，[rules](../../src/asset/resolver/rules.rs) 校验规则，[errors](../../src/asset/resolver/errors.rs) 构造诊断。 |
| [asset.rs](../../src/validation/asset.rs) | 使用 `asset::asset_field_paths` 遍历普通 struct / active fragment 的 Asset；target 模式过滤祖先与 child，full 模式检查全部字段，来源由 DataTable 补齐。 |
| [registry.rs](../../src/validation/registry.rs)、[builtins/](../../src/validation/builtins/) | factory、compiled plan、typed config 和规则执行。 |
| [diagnostic.rs](../../src/validation/diagnostic.rs) | ValidationIssue / ValidationReport / ValidationOutcome。 |
| [report/](../../src/validation/report/) | Designer report model、enrichment 与四种格式 render。 |

## 6.2 入口与执行顺序

`validate_data_set*` 接受 raw data 并 normalize；`validate_normalized_data_set*` 接受已 normalized data。入口以 full/target、report、assets、pool 区分；签名以 [mod.rs](../../src/validation/mod.rs) 为准。

串行 `for_target` 与并行 `for_target_with_pool` 共用 `target_table_view` 构造单表视图，统一 table / field / row 过滤、resolved companion 与来源信息。并行入口的 indexed Rayon collect 保持 Meta 声明顺序，无需附加 index 排序；缺失可见表时，两种入口均按声明顺序报告首个错误。

Target 主路径：

1. 建立 ExportValidationView，按 tags/export_when/row_export 过滤 table、field、row，构建 resolved companion。
2. 收集各表基础报告，pool 版本稳定合并。
3. 在同一 target view 上执行 FK，编译并执行 registry validators。
4. 资源校验仍先构造解析器并验证配置。按表和目标计算一次基础资源路径，无资源且无 Fragment 时跳过行遍历。激活 Fragment 的行按其声明重新计算路径。按 kind 和引用文本复用解析结果，在类型化字段上补齐 canonical ref，保留原始来源。
5. 补充 source trace、raw record key 和关联声明位置，稳定排序，再执行 warning/error gate。

`validate_target_for_export` 将结果分为 `TargetValidation::Valid(ValidatedExportView)` 和 `Rejected(ValidationReport)`。只有成功分支可以构造数据任务输入。对外的校验入口保持原有 Result 与报告契约。前置配置和 source 错误不保证形成完整报告。

构建内部的 `validate_batched_export` 可将前两步合并为[分批解析与校验](05-data-module-detail-design.md#标量大表的分批校验)。只有逐批通过相同行级校验、无诊断且导出文本已核对的表才可释放解析值。类型支持、唯一性和索引检查仍在完整的可见行范围执行。其他表继续保留完整视图。后续步骤和成功、失败分支共用同一入口。

Full 入口用于库调用的完整数据集校验；普通 CLI 按选定 target 构建，没有独立 validate 子命令。

## 6.3 Raw / Resolved 视图

Build 和引用查询使用 `normalize_owned_data_set_with_pool` 消费原始 DataSet，移动行、单元格来源和已有默认值记录。按表并行执行后按输入顺序收集，保持首个错误和表顺序稳定。没有默认值且没有 Fragment 的表跳过逐行扫描。公开的借用式 normalize 入口保留调用方原始数据。

ValidationContext 持有 linked Meta、可选 owned tags、归一化后 DataSet 的借用和 ExportValidationView。Meta 与 Data 生命周期分开，避免绑定 owned source 数据的生命周期。

`ExportValidationView` 是 `TypedExportView` 的兼容名称。ExportTableView 借用归一化表，默认缓存与可见行对齐的 ResolvedTable。DataSet 按表和字段路径记录填入默认值的行号，视图用它恢复 DefaultValue 来源。顶层字段解析失败时记录该字段的错误，同一行其他成功值仍可查询，部分结果不能交给生成器。完整解析的非 Struct 列在逐行基础类型和必填检查前，先尝试首行的字段位置。位置存在且字段名相符时，可复用已成功解析的非空值。缺列、位置偏移、部分解析及 Struct 按原路径逐格检查。unique、FK 和显式校验器独立执行。

主要访问方式如下。

- visible_raw_row / raw_cell：显式 raw policy、来源或兼容 fallback。
- visible_resolved_row / resolved_value：默认的值读取路径。
- resolved_path_value：fragment / nested struct path。
- field_source：关联 resolved trace 和 raw cell location。

视图内部的 `TableResolution` 明确区分 `Unprepared`、`VerifiedScalars`、`Resolved`、`Partial` 与 `Failed`。full / target 构造保留首次 resolve 的成功结果或原始错误，不再通过 `.ok()` 丢弃失败。表级校验仍先收集基础字段错误；仅在这些检查无 error 时补充保存的 resolve 错误，避免同一失败被重复报告，并继续执行后续 table / FK / Asset / registry 检查。解析失败时仍允许 raw fallback 收集其他问题，不改成提前 `?` 阻断。

公开的 `ExportTableView::new(..., Option<ResolvedTable>)` 与 resolved accessors 保持兼容：`Some` 表示已准备，`None` 表示尚未准备；只有这类显式未准备视图在表级检查需要时调用 resolver，生产构造出的失败视图不会再次解析。对外的 `resolved_table()` 仍返回 `Option<&ResolvedTable>`，内部不再依靠这个 accessor 推断失败原因。

[单列外键](../../src/validation/foreign_key/cache.rs)严格匹配原始文本。目标有至少 4,096 个可见行且键均为规范的非负十进制整数时，可以用位图表示。位图每 8 行分配一个 u64，容量只随可见行数增长。任何非规范或稀疏越界的目标键均回到借用字符串的哈希集合。位图查找也拒绝前导零和正号，避免把不同拼写误认为同一外键。复合键保留原路径。单列非列表外键的源表达到 16,384 个可见行且有多线程池时，先在池内并行探测，最小拆分为 4,096 行。发现不匹配时按原顺序重新检查，保留全部诊断和物理位置。

VisibleRow.row_index 指向原始 DataTable 下标。full 和 target 共用表级检查。已完成标量分批校验或有完整解析结果的单列整数唯一键达到 4,096 行时，先用按可见行数分配的位图检测重复。编号按整数值比较，前导零和正号不改变唯一性。出现负数、缺值或超出位图范围时回退。通用路径将可见值写入临时 `Vec<u64>`，原地排序并检查相邻值，不改变原行序。每列只有一个整数域，符号位不影响相等性。遇到重复、缺值或类型不符时，释放数组，再按原行序生成诊断。常规唯一字段和复合索引通过 `unique_key` 读取解析后的标量，命中时跳过原始单元格查找，表解析失败时单独解析相应键分量，保留首条记录位置。值检查按行收集错误，内置向量和颜色复用 DataResolver 的字段解析。结构体、fragment、FK 通过 `ValidationErrors` 汇总独立检查的结构化诊断，统一补齐来源后稳定排序。

## 6.4 Registry 编译与执行

ValidatorMeta 使用公共 kind、name、desc、severity、message、export_when，其余 flatten TOML 参数由 factory 编译为 typed config。

- ValidatorFactory 提供 kind、scope、compile；CompiledValidator 使用 ValidationContext 和 issue collector，不重复解析 TOML。
- CompiledValidationPlan::compile 遍历 table、top-level field 和普通 Struct 的递归子字段显式配置；未知 kind、非法参数或 scope 错误显式拒绝。
- Field 使用 `[[tables.fields.validators]]`，Record/Table 使用 `[[tables.validators]]`。DataSet scope 是内部扩展形状，尚无通用 dataset validator 配置入口。
- Registry register 当前按 kind 替换 factory，不能把未来插件的冲突拒绝策略写成当前行为。

已注册规则见 [规则设计](../Design/09-builtin-validators.md#94-当前规则分层)。[constraints](../../src/validation/builtins/constraints/mod.rs) 统一注册六条规则，编译为三类参数，共用可见行定位、诊断 code、严重度和报告输出。

- [列表](../../src/validation/builtins/constraints/lists.rs) 从 resolved 路径读取数组，复用 unique key 的标量规范化，在每行保存首次出现的下标。列表长度按元素数计算，缺失和空数组分开处理。
- [字段组合](../../src/validation/builtins/constraints/presence.rs) 复用 RowCondition，按已填数量上下界判断，关联冲突项或所有缺失候选项。解析失败时跳过对应组合。
- [连续性](../../src/validation/builtins/constraints/continuous.rs) 复用 GroupByConfig 和 GroupedRows，按整数和可见行号排序。用 i128 计算下一项及首尾跨度，避免 i64 边界溢出。重复值关联首次出现行，缺口关联前一等级行。

required/type/enum/unique/FK 当前由基础流程或专门模块执行，不是从便捷字段生成的 registry implicit validators。`kind = "unique"`、`kind = "foreign_key"` 不是当前有效的显式配置。

[numeric.rs](../../src/validation/builtins/numeric.rs) 负责读取 resolved scalar、保留 TOML 数值类型、整数溢出检查和混合比较。未解析的视图可按字段声明读取 raw cell。`range` 与 `sum` 直接消费 Number。`compare`、`cross_table_compare` 和 `monotonic` 复用 ComparisonKey。每行只提取一次排序键，数字缺失排在有效数字之前，相同键按原行号排序。字符串、枚举、条件匹配和分组保留标量导出文本语义。GroupedRows 的单字段键通过 Cow 借用字段名对应的导出文本，缺少现成文本时才分配。顶层字段可回退到原始单元格，缺失的嵌套路径仍按空串处理。多字段分组和区间缓存继续持有完整键。

[标量求和](../../src/validation/builtins/sum.rs)在至少 4,096 条可见行时先按原顺序累计每组总数，已分批校验的顶层标量列在无分组或单列分组时只绑定一次数值字段，分组键借用原文。有完整解析结果时直接读取标量，分组沿用解析值的导出文本，保留默认值与原始拼写语义。空值处理、数值类型、加法顺序、溢出和边界判断保持一致。任何输入问题、溢出或阈值违反都重新执行原分组逻辑，以便收集所有错误、警告及关联位置。列表成员继续按原路径处理。仅当计划内有多条规则、全部为内置求和、视图包含分批校验表且有多个工作线程时，使用构建线程池按规则并行。每条规则独立生成诊断并套用模板，按声明顺序汇总，最后统一稳定排序。其他规则继续共享串行校验缓存。

## 6.5 Target-aware 规则

- table/field/index 可见性遵守同一 effective tags；collection 行由 row_export 过滤。
- field validator 检查可见字段；record/table validator 可显式读取 hidden support fields，不使其导出。
- fragment 只检查 active 且 target 可见的字段；typed fragment 复用标准 struct。LinkedTableMeta 保存字段实例路径，编译时按路径查找字段，执行时通过 resolved_path_value 区分未激活和空对象。compare 和 arithmetic 同样跳过缺失的父实例。fragment_presence 与 foreign_key 共用 Fragment 条件判断。
- 结构体成员按出现位置校验，列表成员逐元素执行。整结构默认值不支持，跨表计数与序列覆盖见[预期组](15-expected-group-validation.md)。
- FK 是 Meta 关系；ObjectTable 可作 source，target 必须是 CollectionTable unique/primary index。

ObjectTable 不支持 index、primary_index、row_export 或 fragments；其 CSV/XLSX split merge、exact path override 和 singleton 校验见 [Meta 语义](../Design/04-meta-model.md)与 [Data 实现](05-data-module-detail-design.md)。

## 6.6 诊断与报告

基础 producer 使用 catalog 的 CF_DATA_* 等 stable code；业务 validator 使用专属 validator.* code。旧 code 的 deprecated metadata 用于兼容。新 producer 提供 current/expected/hint 和 source path/sheet/row/column；规则见 [Diagnostic 设计](02-diagnostic-module-detail-design.md)。

`ValidationIssue` 保留 `related_locations`、`record_key` 和有序 `context`，与 `Diagnostic` 双向转换时不丢失 enrichment；缺失的 location 字段按字段回退，不覆盖 producer 坐标。unique/index 使用 key 到首条 row index 的映射，重复时附首条 cell source；FK 附 source 字段 / target 表声明和 target_index；sum 保持真实 field path，将 group 写入 context。单元格错误仅定位本行，组总和不符合要求时关联该组记录。无效组不比较部分和。每个 AssetResolver 按实际正则表达式共享 OnceLock，包括大小写修饰。首次命中规则时缓存编译结果或错误，避免未激活规则提前报错。每次校验仍按规则顺序、目标标签和当前来源生成诊断。Asset resolver 的 `resolve_for_target_with_diagnostics()` 返回规范化值及 warning，validation 将 warning 合并入报告；旧值返回 API 保持兼容。

ValidationReport 是原始 issue 集合；DesignerValidationReport::from_validation_report_with_schema 是 generator 主入口，负责 enrichment、summary/grouping 和报告模型，四种 renderer 共用。from_validation_report 可不带 schema enrichment；from_diagnostic_report 仅为通用 adapter/测试入口。

warning 不阻断构建，error 阻断数据产物。失败时报告写入边界见 [Build 实现](10-build-module-detail-design.md)。

## 6.7 测试与扩展边界

[Validation tests](../../src/validation/tests.rs)、[report tests](../../src/validation/report/tests.rs)与 [CLI integration](../../tests/cli_integration.rs)覆盖基础正常/异常路径、struct/list/fragment、target filtering、validator compile、hidden support fields、group/order、数值边界、稳定排序、CSV/XLSX 定位与失败报告。

是否把基础检查迁入 registry 按实际复用需求评估，不作为尚未完成的用户功能。跨表 normalize、nested validator、新 scope 或远端资源引入前，先更新产品语义与 Build 依赖。测试/coverage 以 [代码规范](../code-style.md)为准。

## 6.8 共享关系图

### 6.8.1 声明和视图

[图规则](../../src/validation/builtins/graph.rs) 在编译时解析命名 FK，按 Meta 声明顺序规范化选择。每次 CompiledValidationPlan::run 创建一个 ValidationCache，按表名和关系集合惰性建图。不同 target 或数据集不共享缓存。普通 validator 的 validate_cached 默认转发到 validate。

[relation_graph](../../src/validation/relation_graph/mod.rs) 读取已过滤的 ExportTableView。节点用可见行下标表示，定位通过原始行号和单元格 trace 还原。unique_targets 用 raw_cell_key 匹配 FK，用 unique_key 排除类型化后重复的身份。visit_keys 统一读取标量、复合键和 resolved 数组。可选空引用不产生边。FK 完整性检查仍先独立执行；不完整图只能用于已证实的环，避免推导出错误的孤立、深度和可达性结论。

### 6.8.2 遍历和诊断

[图算法](../../src/validation/relation_graph/algorithms.rs) 共用正向邻接表和反向边索引，每次遍历的时间和空间均为 O(V + E)。相同图缓存环和最长路径。

- 非递归 Kosaraju 在反图遍历时保留指向分量根的父边，将根的一条分量内出边和返回路径组合成真实闭环。深度规则也检查环。每个分量保留一个样例，错误优先于警告，同级优先显式 no_cycle。
- 最大深度从叶子反向剥离，按最长后继加一计算。相同深度取最早的可见行和声明顺序最早的边。context.depth 保存边数，current_value 保存路径。
- 多源 BFS 支持两种方向。根不存在时终止该次遍历。孤立检查要求两个方向的邻接表均为空。定位到主键列，路径错误指向第一条边并关联后续边。

### 6.8.3 只读反向查询

[refs 查询](../../src/validation/relation_graph/references.rs) 与图校验共享键解析和位置恢复。CLI 每次查一条记录，按涉及的目标索引定位唯一记录，再顺序扫描引用方的可见 FK，保留各次命中，不持久化跨表图。单次查询需要加载当前目标数据，并扫描相关索引及引用，不能按已有索引的入度估算整条 CLI 的成本。业务规则不阻止反查。查询入口见 [Build](10-build-module-detail-design.md#109-只读反向查询)。

[规则单测](../../src/validation/tests/graph.rs) 和 [CLI 测试](../../tests/cli_integration/relations.rs) 覆盖缓存、目标隔离、图遍历、报告和反查。上一批规则的边界用例见 [constraints 测试](../../src/validation/tests/constraints.rs)。

### 6.8.4 最小回归集

| 输入 | 预期 |
| --- | --- |
| A→B→C→A，另有 C→B | 一个有环分量，输出路径的每条边均可定位 |
| A→B、A→C、B→D、C→D，另有 E | 无环，深度 2，根 A 不可达 E，只有 E 孤立，D 有两个引用者 |
| target 排除 D，B、C 仍引用 D | FK 报缺失，避免误报孤立和深度通过 |
| 十万节点长链、空图、多个互不相交的环 | 无递归栈溢出，空图无环，各环分量分别报错 |
| 同类型双实例、空父对象、隐藏祖先、JSON 与展开列 | 独立定位，跳过缺失或隐藏父对象 |
| 列表重复、空列表、0 和 false、分组缺级、整数边界 | 验证下标、计数、缺口和数值边界 |
| [1,10)、[2,3)、[4,5)、[10,11) | 中间两行均与第一行冲突，末行合法 |
| 等价时区、闰日、无偏移时间 | 按 UTC 比较，拒绝非法日期及缺失偏移 |
| 占位符换序和重复、跨表缺键 | 保留占位符次数，缺键无重复业务错误 |

## 6.9 时间与区间

[区间模块](../../src/validation/builtins/constraints/interval/mod.rs) 编译字段、模式、分组、边界和覆盖范围。ValidationCache 在单次目标校验内按表、起止字段和模式缓存解析值及无效行的诊断位置。相同边界和分组复用分析结果，覆盖范围在查询时裁剪。基础字段解析失败沿用原诊断。

[扫描算法](../../src/validation/builtins/constraints/interval/analysis.rs) 按起点、原行顺序排序，保留合并段的首行和最远右端对应行。每个重叠行只关联一个冲突来源。求并集在目标范围内的补集时，整数端点通过 checked_add 和 checked_sub 转换为实际缺失名次。时间和浮点保留开闭边界。排序与扫描总时间 O(n log n)，空间 O(n)。报告通过 context.group 和 context.gap 携带组名和缺口。

参见[配置语义](../Design/09-builtin-validators.md#918-时间与区间校验)、[单测](../../src/validation/tests/interval.rs)和 [CLI 报告回归](../../tests/cli_integration/validation.rs)。

## 6.10 占位符、跨表比较与加权求和

三个模块复用 [Constraint](../../src/validation/builtins/constraints/mod.rs) 的目标过滤、诊断和源位置转换。配置与空值语义见 [9.19](../Design/09-builtin-validators.md#919-占位符跨表比较与加权求和)。

- [placeholder](../../src/validation/builtins/constraints/placeholder.rs) 逐行解析一次原文，以 BTreeMap 保存借用的标识符及次数。双向差集按名称稳定输出。语法错误使用字节位置。
- [cross_table_compare](../../src/validation/builtins/constraints/cross_table_compare.rs) 使用 FK 相同的 raw_cell_key。ValidationCache 按目标表名和唯一索引名保存原始键到可见行下标的映射，重复键标记为无唯一命中。每个目标视图独立建表，查找结果按来源行顺序消费。复用 CompareOp 和 compare_values，关联位置使用目标表的源行映射。
- [weighted_sum](../../src/validation/builtins/constraints/weighted_sum.rs) 使用 GroupedRows 和解析后的标量。纯整数路径用 checked_mul、checked_add 和 abs_diff。浮点候选和通过有限性检查后才写回。分组错误通过 context.group 标记。

[规则测试](../../src/validation/tests/constraints.rs) 覆盖语法、配置、目标过滤、复合键及数值边界。[CLI 回归](../../tests/cli_integration/validation.rs) 比对串并行 JSON 报告和跨表源位置，并验证修正后可导出。

## 6.11 内置校验器目录

[规则目录](../../src/validation/catalog.rs) 定义每个 kind 的摘要、参数和示例体。内置工厂通过 validate_allowed_params 从目录读取专属参数白名单，公共参数由 ValidatorMeta 解析。参数值、字段兼容性、默认值与组合约束仍由各工厂执行。外部注册工厂无需实现新的 trait 方法。

[命令行](../../src/cli/validators.rs) 查询 ValidatorRegistry 的有序内置工厂，从 scope 决定声明位置，拼接示例并渲染 human、JSON 或 Markdown。该路径不启动 build。新增内置规则需同步目录、工厂与测试样例。单测检查注册集合、参数名和默认选项，逐条将示例放入包含代表性字段及 FK 的 Meta 并编译校验计划。[集成测试](../../tests/cli_integration/validators.rs) 检查输出与错误契约。

## 6.12 配置文件 Schema

[生成入口](../../src/config_schema/mod.rs) 分别输出可独立加载的 Draft 7 JSON Schema。[配置模型](../../src/config_schema/model.rs) 显式映射 ProjectConfig、MetaModel 的 TOML 字段、别名、必填项与封闭对象策略。导出类型从 GeneratorRegistry 收集，目标专属参数保持开放。变更 serde 声明时应同步映射。

[规则生成](../../src/config_schema/validators.rs) 读取内置目录，按 scope 分派到 fieldValidator 或 tableValidator。kind 用 const 和单值 enum，oneOf 约束不同规则分支。公共参数、示例、枚举及类型化默认值来自目录。范围至少一个边界、等值与范围互斥、递归条件及区间模式的参数类型由附加约束描述。动态字段关系继续由编译计划检查。

[CLI 测试](../../tests/cli_integration/validators.rs) 比较生成内容与仓库文件，使用临时项目修改 CSV 验证业务失败。[Schema 检查脚本](../../tools/docs/check-schemas.mjs) 验证实际工程、示例及错误配置。更新流程见[文档维护](../Tech/documentation-maintenance.md)。
## 6.13 列表、关系规则与可配置报告

以[规则契约](../Design/09a-validator-extensions.md)和[报告契约](../Design/10-designer-validation-report.md#1013-可配置的校验说明与修改建议)为准。保持 Meta → Validation 的数据流，Meta 不依赖校验注册表或报告渲染器。

### 编译与调度

1. 在 `ValidatorMeta` 增加可选强类型 `report`，避免进入扁平 params。更新 `validation/catalog.rs` 的 COMMON、各模式参数、CLI 示例和 `config_schema/validators.rs`。旧模式与新增模式用互斥分支表达。Schema 校验形状，工厂检查类型、目标可见性及跨参数约束。
2. `ValidatorRegistry` 新注册 Record 的 same_length、list_contains 和 Table 的 unique_across_lists、group_count、symmetric_relation。扩展 compare、range 以及 constraints 中的 Reference、CrossTableCompare。保持每个 kind 一个 scope，位置筛选由 Field 工厂编译表级索引，端点比较继续用 Record。工厂编译为有类型的枚举分支，禁止逐行重解析 TOML。
3. `CompiledValidationPlan::run` 每次新建的 `ValidationCache` 增加位置、组内邻接索引。键包含表标识和有序的字段标识，位置再含排序键，邻接再含节点键和列表字段。缓存仅存行号、类型化键和元素偏移，不存严重度、文案或已过滤错误。missing 在消费时决定。未缓存入口使用同一算法和临时缓存。
4. 对缺少完整数据的判定保守处理。组内存在未解析节点键时不推断目标缺失，反向列表损坏时不推断缺反向边。可证实的重复和端点比较仍执行。共享结构错误按表、索引、原因与来源归并，优先 error，同级按声明顺序。长度去重只合并同表同行且覆盖相同操作数的失败，保留其他来源和自定义建议，原始诊断仍可追溯。

### 执行数据结构

| 路径 | 实现与代价 |
|---|---|
| 列表 | 长度读容器大小，逐项先比长度。集合用类型化哈希键，遍历原列表输出，禁止按哈希遍历顺序出报告。总元素数 E 下期望 O(E) |
| 跨行唯一 | (组键, Default 或 Value) → 首个行号、偏移。逐行局部去重，默认项不使用业务哨兵值。复用 GroupedRows 有序分组，期望 O(E + 行数 × log(组数 + 1)) |
| 组计数与位置 | 每组维护总数、命中、未知数和定位。位置模式一次扫描维护最小、最大与已见排序键，重复时标记组无效。复用有序分组，分组后期望 O(行数) |
| 双向与端点 | 先建 (组, 节点) → 唯一行或歧义，再建有向边集合与来源。反向查边，比较器复用标量比较逻辑。分组后期望 O(行数 + E)，不复制主键自引用图的环算法 |
| 分派外键 | 编译出判别值 → 单目标校验计划，一次扫描分桶，按分支调用固定目标的查找与条件逻辑。即使分支没有数据，也检查目标可见性。不得把所有分支注册为无条件 FK |

### 报告数据流

在工厂外包装编译结果，为一次 validate_cached 新增的 issues 绑定声明身份与文案。公共模板编译成 Literal、Slot 片段，按 kind 和模式校验白名单。原因码和参数以结构化数据传递，禁止解析英文 message。通用变量从 ValidationIssue 的 location、record_key、current_value、expected、related_locations 读取，专用变量从受控 context 读取。不得把未脱敏的隐藏字段写入 context。

沿用 hint、explanation，通过已有 context 的 report.title、report.explanation 键在 ValidationIssue 和通用诊断间传递展示覆盖，保证从 ValidationReport 或 DiagnosticReport 构造 DesignerValidationIssue 结果一致。报告 model 在目录回退前取覆盖值。模板插值在公共层完成，格式转义留给各渲染器。保留 message、code、validator 和原定位。排序沿用原始消息，不使用自定义标题。新 kind 各分配独立稳定错误码，旧模式保持原码，新增失败原因用稳定 reason 标识。参数错误与数据失败分开，模板不得覆盖配置错误。

### 回归检查

- 单元测试覆盖产品页每个正反例、空列表与缺失、枚举类型、重复键、极值、顺序变化、缓存隔离。按 target 改变可见行，验证组首尾与反向边重算。
- 为所有内置规则 做目录、注册、Schema、作用域一致性测试。逐个产生失败，分别断言默认建议和只覆盖 hint 的结果。另测非法模板、花括号、缺值回退、恶意标记、重复规则、warning 与 error 同时触发。
- CLI 集成夹具检查文件、工作表、行列、主键、双方关联位置和退出码。对照 JSON、HTML、Markdown、终端报告的事实与建议。无模板旧夹具保持兼容，分派外键不改变导出和运行时读取结果。
