# 11. Foreign Key 专项实现详细设计

本文档描述 ConfigForge 外键（Foreign Key / FK）能力的实现方案。产品语义以 `docs/Design/04-meta-model.md` 与 `docs/Design/05-data-validation.md` 为准；本文档聚焦 Rust 类型、模块边界、Link/Validation/Codegen 接入点、当前边界和测试策略。

## 11.1 入口

[声明与示例](../Design/04-meta-model.md) · [校验契约](../Design/05-data-validation.md#58-foreign-key-validation) · [关系回归](../../tests/cli_integration/relations.rs)

## 11.2 非目标与阶段边界

当前已实现 Meta / Link / Validation 与 generated relation helpers；并非通用关系数据库模型。

当前支持：

- 单字段 FK；
- 复合 FK；
- 指向 target table 的 primary index；
- 指向 target table 的 explicit unique index；
- `allow_empty`；
- `export` / `export_when`；
- target-aware validation；
- source table 为 CollectionTable 或 ObjectTable 的常规关系校验；
- target table 为 CollectionTable unique / primary index。
- 标量数组字段作为 FK source，通过共享视图的数组值逐元素引用单字段 target key。未能取得数组时保留单元格解析以收集诊断。

当前不支持：

- fragment field 作为表级关系的 source field 或 target index field；
- struct child path，例如 `reward.item_id`；
- 跨多个独立列表拼接的复合键，以及 map 内引用；
- 指向非 unique index 的一对多关系；
- cross-target full-dataset FK 模式；
- ObjectTable 作为 FK target table；
- 自动 codegen helper；
- reverse relation / back reference；
- cascade、override、join 等数据库式关系操作。

## 11.5 从声明到关系

[原始配置](../../src/meta/model/raw.rs)保留表级声明和字段简写。[链接](../../src/meta/link.rs)将表级关系统一为[已解析引用](../../src/meta/model/linked.rs)。结构体成员引用按实际出现位置校验，见下文。

### 11.5.2 Link 流程

在 `src/meta/link.rs` 中：

1. table fields 链接完成后，收集 table-level `table.foreign_keys` 与 field-level `field.foreign_key` 展开结果。
2. 对每个 FK：
   - source `fields` 通过当前 table 的 linked field lookup 解析；
   - 字段级 FK 的 source `fields` 固定为当前字段名；
   - 字段级 FK 的 `name` 为空时派生为当前字段名，并直接借用 `FieldMeta.name`；
   - 字段级 FK 的 `allow_empty` 为空时派生为 `!field.required`；
   - table-level FK 的 `allow_empty` 为空时，根据已解析 source fields 派生：所有 source fields 都是 optional 则为 `true`，否则为 `false`；
   - `target_table` 暂先保存名称，真正存在性可在 validate 中确认，也可在 link 中通过 `model.table()` fail-fast；
   - `target_index` 为空时解析为目标表 primary index 名称；
   - explicit `target_index` 保存原始名称。
3. 将 linked foreign keys 传入 `LinkedTableMeta::new(...)`。

是否在 Link 阶段直接失败：

- 当前项目 Link 对未知 field type / index field 等会返回 `Result`；
- 因此外键 target table/index/source field 也建议在 Link 阶段 fail-fast；
- Meta validate 仍保留面向用户的多诊断检查，便于一次性报告多个结构错误。

## 11.6 Meta Validation

`src/meta/validate/foreign_key.rs` 中的 `validate_foreign_keys()` 负责外键结构校验。

检查规则：

1. FK name 非空。字段级 FK 未配置 `name` 时，派生 name 使用字段名。
2. FK names 在 table scope 内唯一，table-level 与 field-level FK 共同参与去重。
3. `fields` 非空。字段级 FK 展开后固定为单字段。
4. `fields` 内字段名不重复。
5. source fields 必须存在于当前 table common fields。
6. source fields 不允许使用 dotted fragment path；Fragment 字段引用见 11.9。
7. `target_table` 非空且存在。
8. source table 可以是 CollectionTable 或 ObjectTable；target table 必须是 CollectionTable，ObjectTable 作为 target 报 unsupported。
9. `target_index`：
   - 为空时，target table 必须存在 primary index；若不存在，应提示“请在 target table 配置 primary index，或显式指定 target_index”；
   - 非空时，target table 必须存在该 index。
10. target index 必须 unique 或 primary。
11. source fields 数量必须等于 target index fields 数量。
12. source field type 与 target index field type 必须兼容。
13. `export_when` tag 合法。
14. 字段级 FK 展开后 target index fields 数量必须为 1；若目标是复合 primary/unique index，应提示“字段级 FK 只能引用单字段 index；请改用 table-level `[[tables.foreign_keys]]` 并列出多个 source fields”。

当前类型兼容规则：

| source / target | 兼容规则 |
| --- | --- |
| primitive | 必须是同一种 `PrimitiveFieldType`。 |
| enum | 必须引用同一个 enum 类型名。 |
| struct | 不支持作为 FK key。 |
| fragment field | 单列校验见 11.9，不生成关系 helper。 |

[链接错误](../../src/meta/link.rs)区分缺失的字段引用和非法外键声明。后者使用 `InvalidForeignKeyDeclaration`，对应 `CF_META_INVALID_FOREIGN_KEY_DECLARATION`。

## 11.7 Validation 执行设计

[foreign_key.rs](../../src/validation/foreign_key.rs) 保留 full 与 target 两个入口。[visibility](../../src/validation/foreign_key/visibility.rs) 检查源和目标字段可见性，[cache](../../src/validation/foreign_key/cache.rs) 在一次校验内按目标表、索引和视图范围复用键集合。Target 缓存只包含可见行。[rows](../../src/validation/foreign_key/rows.rs) 调度单键和复合键检查。目标键集合按可见行数预留容量。单键和复合键各分量均借用归一化表中的原文，缓存只存活于本次校验。源端用相同的文本顺序查询，仅判空时去除首尾空白。[list](../../src/validation/foreign_key/list.rs) 处理列表元素，[diagnostics](../../src/validation/foreign_key/diagnostics.rs) 构造错误。

### 11.7.1 接入位置

表级链接关系由 validation::foreign_key 的专门逻辑执行，不通过 Registry 编译为 CompiledValidator。Entry 在基础 table report 后调用 full/target FK 校验，并把返回错误桥接为结构化 ValidationIssue，合并到 ValidationReport；当前不要求先把 FK 迁移到 registry 才能输出报告。

FK 内部仍可能在首个引用错误处返回；entry 会继续合并 asset / registered validator 报告，再统一执行 error gate。不要把基础规则的报告聚合能力与是否 registry 化混为一谈。

### 11.7.2 Full validation 与 target validation

[校验入口](../../src/validation/entry.rs)根据[校验范围](../Design/05-data-validation.md#51-数据视图)构建视图。

库级全量校验：

- 使用 `ExportValidationView::full_with_pool(...)`；
- source table 所有 rows 参与；
- ObjectTable source 以归一化后的 singleton logical row 参与；
- target table 所有 rows 参与；
- FK `export` / `export_when` 不过滤，除非未来定义 full validation 也按 target 执行。

Target validation：

- 使用 `ExportValidationView::for_target(...)` 或 `for_target_with_pool(...)`；
- FK 本身 `is_exported_for(target_tags)` 为 false 时跳过；
- source table 当前 target 不可见时，该 table 不在 view 中，因此无需执行其 FK；
- ObjectTable source 当前 target 可见时，以 ExportView 中的 singleton logical row 参与；
- FK 自身可见但 target table 当前 target 不可见时，返回 validation error；
- FK 自身可见但 target index 当前 target 不可见时，返回 validation error；
- FK 自身可见但 source fields 或 target index fields 当前 target 不可见时，返回 validation error；
- source table 只有 visible rows 参与；
- target key set 只从 target table 当前 target visible rows 中构建，被 `row_export` 排除的 target row 不可被引用。

### 11.7.3 Key 构造

定义内部 key：

```rust
type ForeignKeyValue = Vec<String>;
```

构造规则：

1. 按 `fields` / `target_index.fields` 顺序取值。
2. 每个 cell 使用 normalize 后的 `DataTable` raw string cell 值。
3. `trim().is_empty()` 视为空。
4. 单字段 FK：
   - 全空：按 `allow_empty` 处理；
   - 非空：查 target key set。
5. 复合 FK：
   - 全空：`allow_empty = true` 时跳过，否则报 required-like FK error；
   - 部分为空：总是报 partial key error；
   - 全非空：查 target key set。

target key set：

```rust
let mut target_keys = HashSet<Vec<String>>;
```

target index 已保证 unique，因此如果目标数据本身重复，会由现有 unique index validation 先报错；FK 校验不需要重复诊断 target duplicate。

外键匹配保留 raw cell key 语义，例如 int 源值 `01` 不匹配目标值 `1`。唯一性检查额外保证类型化标量键不冲突，因此二者不能同时出现在同一可见唯一索引中。详见[校验设计](../Design/05-data-validation.md)。

### 11.7.4 诊断信息

缺引用错误：

```text
table `monsters` row 3 foreign key `drop_item` references missing `items.by_id` key `["1001"]`
```

部分空 key：

```text
table `shops` row 5 foreign key `item_in_region` has partial empty key `["1001", ""]`
```

不允许空 key：

```text
table `monsters` row 3 foreign key `drop_item` is empty but `allow_empty = false`
```

target-aware 字段不可见错误：

```text
table `monsters` foreign key `drop_item` references non-exported source field `drop_item_id` for current target
```

target table / index 不可见错误：

```text
table `monsters` foreign key `drop_item` references target table `items` which is not exported for current target
table `monsters` foreign key `drop_item` references target index `items.by_id` which is not exported for current target
```

字段级 FK 默认 target index 诊断：

```text
field `monsters.drop_item_id` foreign key omits `target_index`, but target table `items` has no primary index; configure a primary index or specify `target_index`
field `monsters.drop_item_id` foreign key references composite index `items.by_id_region`; field-level foreign key only supports single-field index, use [[tables.foreign_keys]] for composite keys
```

row number 优先使用 `RowSource.source_row_number`，与当前 fragment / ExportView 行号策略一致。

### 11.7.5 与现有 validation 顺序

当前主路径：

1. normalize defaults；
2. table-level基础校验：required / type / enum / fragment / unique；
3. foreign key referential integrity 与可选 asset validation；
4. registry validators。

理由：

- FK key 应使用 default 后的值；
- source/target key 类型必须先通过 type validation；
- target unique index 冲突应优先报告；
- 业务 validator 可以依赖外键已经通过的前提。

## 11.8 Codegen 与关系 helper

CodeModel 已包含 CodeForeignKey，并由语言生成器生成关联查询、linked_field 与 eager/lazy link helper。当前 API、ownership/lifetime 和语言差异以 [关系 helper 专题](09g-codegen-index-and-relation-helpers.md)和 [backend 能力矩阵](09-codegen-module-detail-design.md#941-codegen-backend-capability-matrix)为准，不在 FK 校验文档维护另一套假想 API。

普通 FK、复合 FK、标量 list FK 与 target visibility 共享同一 linked relation；runtime data 保留 key 值，不序列化目标记录副本。

## 11.9 与 Fragment 的关系

表级关系的 source fields 与目标索引仍使用顶层字段。Fragment 的直接字段支持 `foreign_key = { target_table = "items" }`，链接时转换为绑定实例路径的字段校验。需要目标条件时使用 [foreign_key 字段规则](../Design/09-builtin-validators.md#920-fragment-与整数算术)。两者均不生成 relation helper，不接受 `linked_field`。

检查目标视图中的单列唯一索引，按标量导出值构建查找表，逐行跳过未激活的源实例。命中但目标条件不满足时附带目标记录位置。此路径独立于普通表级关系的 raw cell key 语义。

## 11.10 当前接入点

Meta raw/link/validate、validation::foreign_key、CodeModel 与 backend helpers 已接通。新增关系能力需同时检查结构约束、target view、raw key policy、helper 和 schema docs，避免只修改 validation 一端。

## 11.11 测试计划

### Meta tests

1. parse 字段级 `foreign_key = { ... }`。
2. parse `[[tables.foreign_keys]]`。
3. `target_index` 为空时允许配置进入 raw meta。
4. 字段级 FK 未配置 `name` 时派生字段名。
5. 字段级 FK 未配置 `allow_empty` 时按 `required` 派生。
6. table-level FK 未配置 `allow_empty` 时按 source fields `required` 派生。
7. 重复 FK name 报错，包括字段级派生 name 与 table-level name 冲突。
8. source field 不存在报错。
9. source field 写 `stats.item_id` 报错。
10. source table 为 ObjectTable 可通过；target table 为 ObjectTable 报 unsupported。
11. target table 不存在报错。
12. 省略 `target_index` 但 target table 无 primary index 时报错。
13. target index 不存在报错。
14. target index 非 unique 报错。
15. 字段级 FK 指向复合 target index 报错，并提示改用 table-level FK。
16. source/target field 数量不一致报错。
17. source/target field 类型不兼容报错。

### Validation tests

1. 单字段 FK 引用存在，通过。
2. 单字段 FK 引用缺失，失败。
3. 字段级 FK 引用存在，通过。
4. 字段级 FK 对 `required = false` 字段默认允许空值。
5. 字段级 FK 对 `required = true` 字段默认不允许空值。
6. table-level 单字段 FK 对 optional source field 默认允许空值。
7. table-level 复合 FK 全部 source fields optional 时默认允许全空。
8. table-level 复合 FK 任一 source field required 时默认不允许全空。
9. `allow_empty = true` 且 key 为空，通过。
10. `allow_empty = false` 且 key 为空，失败。
11. 复合 FK 全非空且存在，通过。
12. 复合 FK 部分为空，失败。
13. 复合 FK 缺引用，失败。
14. raw string key 语义：`"01"` 不匹配 `"1"`。
15. target validation 中 source row 被 `row_export` 排除，不校验该 row。
16. target validation 中 target row 被 `row_export` 排除，source 引用该 row 失败。
17. FK `export_when` 不匹配当前 target，跳过。
18. FK 可见但 target table `export_when` 不匹配，报 validation error。
19. FK 可见但 target index `export_when` 不匹配，报 validation error。
20. FK `export_when` 不匹配时，即使 target table/index 不可见也跳过。
21. ObjectTable source 单字段 FK 引用存在，通过。
22. ObjectTable source 单字段 FK 引用缺失，失败。
23. ObjectTable source optional FK 空值跳过；显式 `allow_empty = false` 时空值失败。

### Integration tests

1. CLI export 前发现 FK 缺引用并失败。
2. 修复数据后 JSON / MessagePack export 成功。
3. target tags 下 FK 与 row_export 行为一致。

## 11.12 当前边界与扩展

- Full validation 检查完整 FK；target validation 使用 ExportView。可见 FK 引用不可见 table/index/field 时严格报错。
- ObjectTable 只作 FK source；singleton target 需要另行设计索引/引用语义。
- Fragment 字段引用支持校验。结构体列表成员查询独立于表级关系缓存。
- FK 错误已走结构化 CF_DATA_* producer 和来源 enrichment；更完整的关联位置仍可逐步补齐。
- 若未来修改 FK 匹配规则，应同时评估 override、唯一性、生成代码与既有项目的兼容性。

### 结构体列表成员的关联查询

- `refs` 在当前目标的可见视图上读取 `nested_validators` 和 `fragment_references` 中的列表路径。复用 `foreign_key` 的 Spec 编译目标和分派表，按目标记录的单列唯一键核对元素值。查询只识别引用关系，不执行目标业务断言。
- `ListReference` 在每张源表内缓存目标键的唯一性结果，按可见行逐项访问。复用普通引用的位置补全和记录键脱敏逻辑。
- 共享 CodeModel 在目标过滤后为结构体成员收集 `MemberLookup`。固定和分派查询共享索引选择、字段类型检查与可见性过滤。六个后端生成从数据访问接口读取目标仓库、调用唯一索引的方法，详见[成员查询生成](09g-codegen-index-and-relation-helpers.md#结构体成员查询)。保持结构体的序列化布局，不分配行级 LinkCache，也不改变表级 `link_all` 行为。参见[运行示例](../Design/09b-validator-recipes.md#运行时从消耗项查道具)。

### 结构体复合外键

- `StructMeta.foreign_keys` 复用 `ForeignKeyMeta`。`resolve` 按源成员的 required 状态推导 allow_empty，`validate_target` 与表级外键共享目标表、索引、字段数量、标量类型和枚举校验。结构体另要求至少两个不同的直接标量成员。
- `collect_nested_validators` 为每个使用位置生成一条以第一个成员为入口的 `foreign_key` 规则。`Target` 保存按声明顺序展开的路径。遍历具体元素时用同一个父路径替换各个成员的前缀。以完整字符串向量查询目标索引，判空时才去除首尾空白。
- `ListReference` 以目标索引名缓存唯一性结果，比较选定目标行的全部键分量。只有完整匹配才返回一个引用位置。目标键有歧义时拒绝反查。源字段或引用不导出时整条关系跳过。
- `MemberLookup.fields` 按源声明顺序保存可见键列，代码生成逐项判空后调用已有多参数索引接口。显式 `linked_field` 优先于关系名，均使用各语言的 lookup 命名规则。复合键也可按条件分派。结构体声明经 `StructForeignKeyMeta::validator` 归一到首成员的校验器。每个分支保留完整的源键字段列表。校验和反查共用分支选择和元素路径解析。反查先从目标记录读取分支指定的索引列，再匹配源元组，因此目标主键和分支索引可以不同。

## 快照中的依赖

[CLI 约定](../Design/06-export-cli.md#691-比较目标快照与多跳反查)由 `build::inspect_target` 复用直接反查的目标加载流程。[批量关系采集](../../src/validation/relation_graph/links.rs)对普通外键沿用原始单元格查找，字段规则与直接反查共用可见声明、成员路径和分派选择，按目标索引建立查找表。生成器把目标行号转换成主键数组，保留字段、关系名及命中索引。结果不参与运行时生成。

[快照比较](../../src/generator/review/compare.rs)分别建立两侧逆向邻接表，按表名、主键和边排序。多源广度优先遍历保留命中边，以距任一变更记录的最短层级展开，每一侧独立去重。单条记录的完整影响可通过 impact 查询。回归见[关系集成测试](../../tests/cli_integration/relations.rs)。
