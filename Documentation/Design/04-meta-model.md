# 04. Meta 模型设计

## 文档导航

| 要解决的问题 | 章节 |
| --- | --- |
| 理解模型与支持状态 | [状态来源](#40-状态来源)、[MetaModel](#41-metamodel)、[描述字段](#42-desc-描述字段) |
| 定义表与字段 | [Table](#43-table)、[Field](#44-field)、[缺失、默认与必填](#48-missingdefaultrequired)、[字段类型](#49-字段类型) |
| 控制导出范围 | [目标标签](#45-target-tags-与-exportview-过滤)、[行过滤](#46-row-export-policy)、[不支持导出的字段](#47-unsupported-导出字段) |
| 组织复杂数据 | [复合值](#410-复合值书写方式)、[多源与覆盖](#413-multi-source-与-override)、[多态 Fragment](#414-polymorphic-fragment) |
| 建立表间关系 | [索引与主索引](#411-index-与-primary-index)、[外键](#412-foreign-key) |

声明完成后，见[数据校验](05-data-validation.md)。实现细节见 [Meta 模块](../Implementation/04-meta-module-detail-design.md)、[外键](../Implementation/11-foreign-key-detail-design.md)和[结构体展开](../Implementation/12-struct-expanded-value-detail-design.md)。

## 4.0 状态来源

本文档描述 Meta 模型的目标语义和当前约束，不再维护独立的实现状态矩阵。全局能力状态以 [`Design/README.md`](README.md) 的 implementation status matrix 为准；涉及 codegen backend 覆盖范围、relation helper 支持和 runtime harness 状态时，以 [`Codegen backend capability matrix`](../Implementation/09-codegen-module-detail-design.md#941-codegen-backend-capability-matrix) 为准。

## 4.1 MetaModel

MetaModel 是所有 Meta 文件 import、parse、merge 后得到的 canonical 模型。

包含：

- tables；
- enums；
- named structs；
- builtin type options；
- validators；
- source declarations；
- target references 或内联 target；
- imports metadata。

MetaModel 不包含 target-specific engine 类型名，例如 `UnityEngine.Vector3`、`FLinearColor`。这些属于 target type mapping。

## 4.2 `desc` 描述字段

Meta 支持在各个定义层级声明 `desc`，用于描述该定义的业务含义、使用方式或注意事项。

`desc` 的用途：

1. 作为 Meta 配置中的原生文档说明，替代只能依赖 TOML/XML 注释的做法。
2. 被代码生成器转换为目标语言中的文档注释，例如 TypeScript `/** ... */`、C# XML doc、Lua annotation 注释等。
3. 被 POT 等聚合 data exporter 或辅助文档生成器用作 translator comment、字段说明或配置文档内容。

支持 `desc` 的推荐层级：

| 层级 | 示例 |
| --- | --- |
| enum | 枚举整体说明。 |
| enum value | 单个枚举值的说明。 |
| named struct | 结构体整体说明。 |
| struct field | 结构体字段说明。 |
| table | 表整体说明。 |
| table field | 表字段说明。 |
| fragment | 多态 fragment 说明。 |
| fragment field | fragment 字段说明。 |
| index | 索引用途说明。 |
| foreign key | 引用关系说明。 |
| validator / export filter | 业务规则说明。 |

规则：

- `desc` 是可选字段，不参与数据解析、校验结果和 runtime data，除非某个 exporter 明确把它作为生成注释或辅助文档输入。
- `desc` 可以是单行字符串，也可以是多行字符串；实现应保留换行。
- `desc` 内容不应包含 target language 专属语法；代码生成器负责按目标语言转义和格式化。
- 如果 TOML/XML 本身还有普通注释，普通注释只用于人读源文件；`desc` 才是进入 MetaModel 和生成代码的结构化说明。
- `desc` 在 import/merge 后随定义一起保留。若同一逻辑定义被重复声明且 `desc` 不一致，应按重复定义冲突处理，除非未来设计明确的扩展/覆盖机制。

TOML 示例：

```toml
[[enums]]
name = "ItemRarity"
desc = "物品稀有度，影响掉落表现和 UI 颜色。"

[[enums.values]]
name = "common"
desc = "普通物品。"

[[enums.values]]
name = "epic"
desc = "史诗物品，通常有特殊表现。"

[[tables]]
name = "items"
kind = "collection"
desc = "所有可获得物品的基础配置。"

[[tables.fields]]
name = "display_name"
type = "text"
required = true
desc = "物品在背包和详情界面展示的名称。"
```

XML 示例：

```xml
<enum name="ItemRarity" desc="物品稀有度，影响掉落表现和 UI 颜色。">
  <value name="common" desc="普通物品。" />
  <value name="epic" desc="史诗物品，通常有特殊表现。" />
</enum>

<table name="items" kind="collection" desc="所有可获得物品的基础配置。">
  <field name="display_name" type="text" required="true" desc="物品在背包和详情界面展示的名称。" />
</table>
```

## 4.3 Table

ConfigForge 支持两类表。

### ObjectTable

ObjectTable 表示一个整体配置对象，例如全局游戏规则、经济参数、服务器开关。

特点：

- 导出一个 object。
- 不需要 index。
- 多 source 时，不同 source 可提供不同 field path。
- override source 以 field path 为单位覆盖。

当前 ObjectTable 支持 CSV/XLSX `key,value` 行式常量表。ObjectTable 的一行就是一个 field path，因此策划标题/说明默认使用额外列而不是额外行；当前支持 `key,value` 和 `key,title,value` 两种 header，其中 `title` 列被读取器忽略。每个数据行表示一个 field path，而不是一条 record。默认约定如下：

```csv
key,title,value
max_level,最大等级,100
start_gold,初始金币,500
economy,经济参数,"{""gold_rate"":""1.2"",""drop_rate"":""0.8""}"
start_item,初始物品,"{""id"":""1"",""count"":""10""}"
```

当前语义：

- `key` 列保存 Meta field path；既可以是 top-level field name，也可以是 struct expanded value 的 dotted path，list child 也可以使用 `field[0]` / `field[1]` 这类 element-level path。
- `value` 列保存该 field 的 raw cell value；scalar runtime export 保持与 CollectionTable 一致，仍输出 string。
- named struct 可写 JSON object 或按 CSV/XLSX field path 展开；标量和结构体列表支持 JSON array 与 element-level path；map 尚未实现。
- 同一个 ObjectTable source 归一化为一个逻辑 object row，runtime data 导出为单个 object，而不是 records array。
- 即使 source 只有 header、没有数据行，也必须归一化为一个 empty logical row `{}`，确保 required/default 在单对象上执行。
- table-level `export/export_when` 和 field-level `export/export_when` 对 ObjectTable 生效；table 可见但所有字段被过滤时导出 `{}`。
- ObjectTable 当前 不支持 index、primary index、row_export、作为 foreign key target、variant source fragments；可以作为 foreign key source，字段值引用 CollectionTable 的 unique / primary index。
- ObjectTable 支持 `source = "...csv"` 的兼容单 source 写法，也支持 CSV/XLSX `sources` 以互斥 field path split merge 为一个 singleton object，并支持 CSV/XLSX `override_sources` 按 exact field path patch 已存在字段。
- ObjectTable 当前支持 struct field path 展开和列表元素路径展开；仍不支持独立明细子表或跨格区域式展开。

示例 Meta：

```toml
[[tables]]
name = "game_config"
kind = "object"
source = "game_config.csv"

[[tables.fields]]
name = "max_level"
type = "int"
required = true

[[tables.fields]]
name = "economy"
type = "EconomyConfig"

[[tables.fields]]
name = "start_item"
type = "RewardItem"
```

### CollectionTable

CollectionTable 表示多条记录，例如 items、quests、levels。

特点：

- 每行 source data 通常对应一条 record。
- 可定义一个或多个 index。
- 可定义 `primary_index`。
- 可定义 `row_export`，按 target tags 裁剪集合记录。
- override source 以整条 record 为单位覆盖，必须通过 primary index 匹配。
- 可选择 `preserve_source_order = true` 暴露源顺序数组访问。

#### Source-order collection access

Rust、C++ 和 TypeScript 根据 `preserve_source_order` 生成顺序访问接口。其他后端不保证同样的开关行为。例如，随机姓氏表可以只声明一个字符串字段，启用顺序访问后由业务选择下标。
`preserve_source_order` 的语义：

- 只适用于 CollectionTable；ObjectTable 没有 collection row 顺序。
- 表示生成代码必须保留当前 target 导出视图中的 row 顺序，并提供 `len` / `row_at(index)` / `rows()` 或目标语言等价 API。
- 顺序以 DataLoader materialized 后的行顺序为准：base sources 按声明顺序 append；variant source rows 按 source 声明与文件行顺序 append；CollectionTable override 替换已有 row 时保留被替换 base row 的位置，不把 override row 移动到末尾；`row_export` 过滤后，数组顺序为剩余 visible rows 的稳定顺序。
- `preserve_source_order = true` 不创建 index，也不让 source-order 成为 foreign key target；FK target 仍必须引用显式 unique / primary index。
- 单独开启 `preserve_source_order` 只增加顺序访问。Rust 可另行声明分组或加权索引，由生成代码按票号抽样和去重。业务提供随机数并管理保底、历史记录和其他动态状态。

这三个后端默认不公开顺序访问接口。开启后仍可使用索引查询，运行时数据格式不变。

### Shared table schema / reusable field groups（目标态）

实际配置中常见“多张 source 表共享基础字段，进入同一运行时逻辑表”的建模方式。例如标准参考游戏中，策划侧可拆成 `materials.csv` / `weapons.csv` / `armors.csv` 三个 source，但它们都属于 `items` 运行时表，共享 `id`、`name`、`price`，并要求全局 ID 不重复；weapons / armors 还都拥有 attributes fragment。当前 variant source mode 已能表达“多个 source 合并为同一 polymorphic table”。Meta 仍没有 field group、mixin 或 reusable common field schema，因此 common fields 仍需要在 `items` table 内手工声明；fragment payload 复用则通过 typed fragment 引用标准 `AttributeSet` struct 表达。

目标态可考虑新增 reusable field group：

```toml
[[field_groups]]
name = "ItemCommonFields"

[[field_groups.fields]]
name = "id"
type = "int"
required = true

[[field_groups.fields]]
name = "name"
type = "text"
required = true
export_when = { any = ["client"] }

[[field_groups.fields]]
name = "price"
type = "int"
required = true

[[tables]]
name = "weapons"
use_fields = ["ItemCommonFields"]
```

field group 展开后应等价于在 table 中内联声明字段，并继续参与 duplicate field、index、foreign key、target filtering 和 codegen。该能力与 variant fragments 不同：field group 是 schema 复用机制，不表达 record 的 runtime presence。

当前优先级判断：field group 仍保持 Planned，不作为 typed fragment payload 之前的近期实现项。若未来实现，建议采用最小保守规则：

- `field_groups` 只包含 fields，不包含 index、foreign key、fragment、row_export 或 table-level validators；
- 展开发生在 Project Config / Meta imports 全部 merge 完成之后、link 之前；
- 多个 group 按 table `use_fields` 声明顺序稳定展开，再追加 table 本地 fields；
- group field 与 table 本地 field 或其他 group 展开字段重名直接报错，不支持局部 override；
- 展开后复用现有 duplicate field、index/FK 引用、target filtering、validation 和 codegen 逻辑；
- group 名称使用全局 Meta namespace，重复 group name 按 duplicate meta definition 报错；
- group 不被 struct 或 fragment typed payload 直接引用；fragment payload 复用标准 struct，而不是 field group。

### Typed fragment payload（Stable）

当前 fragment 是一组局部字段，runtime payload 输出为：

```json
{ "attributes": { "attack": "12", "defence": "3" } }
```

如果希望 `attributes` fragment 复用 named struct `AttributeSet`，当前实现允许 fragment 直接声明 `type = "AttributeSet"`；不需要重复声明 `max_health/max_stamina/attack/defence` 四个 fragment fields，也不会引入额外 wrapper field。

推荐方案：**不新增一套专门的 fragment struct 类型**。fragment 的 payload shape 直接复用标准 `[[structs]]`；`[[tables.fragments]]` 仍然需要存在，但它的职责是声明“这个 fragment 名称、激活条件、导出策略和 payload 类型”，而不是再定义一套独立结构系统。

当前实现允许 fragment 直接声明标准 struct 作为 payload type：

```toml
[[structs]]
name = "AttributeSet"

[[structs.fields]]
name = "max_health"
type = "int"
default = 0

[[structs.fields]]
name = "attack"
type = "int"
default = 0

[[tables.fragments]]
name = "attributes"
type = "AttributeSet"
```

其语义是：

- fragment object 的字段由 named struct `AttributeSet` 提供，source header 使用 `attributes.max_health`、`attributes.attack` 等平铺路径；
- validation / resolver 对 fragment payload 复用 struct JSON / expanded value、child default、target-aware child filtering；
- runtime payload 仍是 fragment name 对应的 object，不额外包裹 wrapper field；
- codegen 可以复用 `AttributeSet` 类型，避免为每张表重复生成等价 fragment shape。
- `type` 指向已有标准 struct；不引入 `[[fragment_structs]]` / `[[tables.fragment_structs]]` 之类的新顶层概念，避免 struct 与 fragment struct 两套 schema 规则漂移。

为了兼容非常小的一次性 fragment，`[[tables.fragments.fields]]` 可继续作为 inline payload 的简写；但推荐准则是：只要 payload 有复用可能、需要 codegen 命名稳定、或会被文档/工具单独理解，就定义标准 struct 并在 fragment 上引用 `type`。同一个 fragment 不应同时配置 `type` 和 `fields`，Meta validation 应明确拒绝这种混用。

typed fragment payload 的详细规则：

| 维度 | 规则 |
| --- | --- |
| Raw TOML | `[[tables.fragments]] type = "StructName"` 通过 serde rename 映射到 `FragmentMeta.type_name`；`type` 与 `fields` 互斥。 |
| Link | `type` 必须能链接到标准 named struct；linked model 中 payload 表达为 `LinkedFragmentPayload::Struct`。 |
| Empty fragment | inline fragment 可继续允许空 fields 以表达纯 presence；typed fragment 的 struct 可以没有 visible child，但 raw struct definition 仍必须合法。 |
| Source parent path | fragment name 是 struct occurrence parent path。例如 `attributes` + `type = "AttributeSet"` 可读取 parent JSON cell `attributes = "{...}"`，也可读取 expanded descendant `attributes.attack`。 |
| Nested path | typed fragment 复用 recursive struct path 规则，允许 `attributes.offense.attack` 这类 nested struct child path；旧的“fragment path 仅两段”限制只适用于 inline fragment fields。 |
| Layout mixing | 同一 typed fragment occurrence 不允许同时出现 parent JSON cell 与任一 descendant expanded path，例如同一 row/source 中 `attributes` 与 `attributes.attack` 同时出现应报 mixing error。 |
| Required/default | source 激活 typed fragment 时，该 fragment occurrence 被视为 active。struct child required/default 按普通 struct occurrence 规则执行；visible child default 可以构成 effective value。fragment 本身不新增 required 字段，presence 由 source fragments 决定。 |
| Target filtering | 先判断 row 是否 visible，再判断 fragment `export_when`，最后判断 struct child `export_when`。fragment hidden 时跳过其 payload value validation/export/codegen；fragment visible 但某 child hidden 时跳过该 child。 |
| Runtime payload | 输出仍是 `fragment_name -> struct children`，不增加 wrapper。source 激活且 fragment 对当前 target 可见时，即使没有 effective child value，也默认保留空 object 以表达 presence，与 inline fragment 行为一致。 |
| Codegen | row 字段应使用 optional presence：`attributes: Option<AttributeSet>`（Rust）、`attributes?: AttributeSet`（TypeScript）、`std::optional<AttributeSet>`（C++）。target filtering 后如果 struct child 被裁剪，生成 target-specific 的可见 shape；若语言生成器无法生成 partial named struct，应生成 target-specific projected type，不能把 hidden child 暴露到该 target API。 |

## 4.4 Field

字段定义逻辑数据形状和工具策略。

示例：

```toml
[[tables.fields]]
name = "price"
type = "int"
required = true
default = 0
desc = "商店购买价格。"
```

核心属性：

| 属性 | 含义 |
| --- | --- |
| `name` | 字段名。 |
| `desc` | 字段描述，可用于 Meta 文档和生成代码注释。 |
| `type` | 字段逻辑类型。 |
| `required` | 当前验证视图中是否必须有值。 |
| `default` | 数据未提供值时使用的默认值。 |
| `layout` | 复合值 source layout 的历史字段；named struct 字段不再通过 Meta 指定 JSON cell 或 expanded value，必须由 CSV/source 中实际出现的是 parent path 还是 child paths 自动决定。 |
| `export` | 是否允许进入 runtime ExportView；`false` 表示强制不导出。 |
| `export_when` | 按 target tags 判断是否进入当前 ExportView。 |
| `data_exports` | 是否允许特定聚合 data exporter 读取。 |

字段路径相关命名规则：

- table field name、struct field name、fragment name 是 canonical field path 的组成部分，第一阶段均不允许包含 `.`, `[`, `]`。
- `.` 保留为 struct / fragment field path 分隔符；`[`、`]` 预留给未来固定槽 array path，例如 `rewards[0].item_id`。
- 如果需要在 CSV 中展示更友好的表头，例如 `Attributes.Attack`、`属性.攻击`，应通过后续 header alias / source mapping 解决，不应进入 canonical name。
- Meta validation 应在加载/校验阶段阻断包含保留字符的名称，避免 source path parser 产生歧义。

## 4.5 Target Tags 与 ExportView 过滤

Target 使用 `tags` 描述导出上下文，例如 `client`、`server`、`debug`、`shipping`。这些 tag 不内建业务语义，只作为匹配条件。Meta 中表、字段和索引通过 `export_when` 匹配 target tags。

`export_when` 结构：

```toml
export_when = { any = ["client"], all = ["shipping"], none = ["debug"] }
```

匹配规则：

1. `any` 非空时，target tags 至少命中其中一个。
2. `all` 非空时，target tags 必须包含全部 tag。
3. `none` 非空时，target tags 不能包含其中任何 tag。
4. 三类条件都为空时表示不限制 target。
5. `export = false` 优先级最高，表示永不进入 runtime ExportView。

表级示例：

```toml
[[tables]]
name = "client_ui"
source = "client_ui.csv"
export_when = { any = ["client"] }

[[tables]]
name = "server_drop"
source = "server_drop.csv"
export_when = { any = ["server"] }
```

字段级示例：

```toml
[[tables]]
name = "skill"
source = "skill.csv"

[[tables.fields]]
name = "id"
type = "int"
unique = true

[[tables.fields]]
name = "icon"
type = "asset"
export_when = { any = ["client"] }

[[tables.fields]]
name = "damage_formula"
type = "string"
export_when = { any = ["server"] }
```

普通 index 在当前 target 中只有满足以下条件才进入 ExportView：

```text
index.exported_for(target)
  = index.export_when matches target.tags
  AND every index field is exported_for(target)
```

只要集合表在目标中可见，数据校验和代码生成都要求其主索引及全部键字段可见。无论通过 `primary_index` 还是 `primary = true` 指定，隐藏主索引都会报错。目标可以隐藏整张表或无需引用的次级索引。

## 4.6 Row Export Policy

CollectionTable 可以声明 `row_export`，由数据列控制某一行是否进入当前 target 的 ExportView。该机制用于替代旧的硬编码过滤字段，常见场景是 debug-only、shipping-only、平台、地区、渠道数据裁剪。

```toml
[[tables]]
name = "item"
source = "item.csv"

[tables.row_export]
required_tags_field = "export_tags"
excluded_tags_field = "exclude_tags"
match = "any"

[[tables.fields]]
name = "export_tags"
type = "string"
export = false

[[tables.fields]]
name = "exclude_tags"
type = "string"
export = false
```

语义：

| 字段 | 含义 |
| --- | --- |
| `required_tags_field` | 行要求 target 具备的 tags。空值表示不限制。 |
| `excluded_tags_field` | target 命中任一排除 tag 时该行不导出。空值表示不排除。 |
| `match = "any"` | `required_tags_field` 多个 tag 命中任一即可。 |
| `match = "all"` | `required_tags_field` 多个 tag 必须全部命中。 |

行数据示例：

```csv
id,name,export_tags,exclude_tags
1,Potion,,
2,Debug Sword,debug,
3,Shipping Gift,shipping,
4,Internal Test Item,,shipping
5,Server Reward,server,
6,Client Preview Item,client,
```

`export_tags` / `exclude_tags` 字段通常设置 `export = false`，因为它们只用于形成 ExportView，不进入 runtime data。字段是否可被行过滤引用不再需要额外 `filter_field` 开关。

## 4.7 Unsupported 导出字段

Meta 导出机制使用 `export`、`export_when` 与 `row_export`；以下字段在当前设计中不作为有效配置：

| 字段 | 推荐表达 |
| --- | --- |
| `tool_only = true` | `export = false`，或通过工具专用 target tags 单独导出。 |
| `validator_only = true` | `export = false`；校验范围见[全量与目标视图](05-data-validation.md#51-数据视图)。 |
| `filter_field = true` | `row_export.required_tags_field` / `row_export.excluded_tags_field` 显式引用字段。 |

实现应对这些字段输出 unsupported 诊断，避免用户误以为它们会参与 ExportView 构造。

## 4.8 Missing、Default、Required

> 实现状态：Partial。当前实现已支持 primitive / enum 字段的 scalar `default` 校验，并会在数据验证/导出前把 Missing 或 Empty 值替换为 default；同时支持 primitive / enum list 字段的 TOML array default。struct、table 等复合 default 暂未实现。

字段值状态：

| 状态 | 含义 |
| --- | --- |
| Missing | source 中没有提供该字段或 field path。 |
| Empty | 提供了空字符串、空数组、空对象等值。 |
| Null | source 明确写入 null，通常仅 JSON cell 中出现。 |
| Value | 成功解析出的 typed value。 |

规则：

1. 如果字段 Missing 且配置了 `default`，使用 default。
2. 如果字段 Missing 且 `required = true` 且无 default，报 required error。
3. 如果字段 Empty 是否满足 required，由类型决定：
   - string/text：空字符串默认不满足 required，除非字段允许 empty；
   - array：空数组默认不满足 non-empty 要求，但是否满足 required 由 field policy 决定；
   - struct：空对象缺少 required child 时错误。
4. Null 默认不满足 required。
5. default 必须能按字段类型解析和校验。

## 4.9 字段类型

### Primitive Types

| 类型 | 含义 |
| --- | --- |
| `int` | 默认有符号自然整数。原有 `i64` 拼写保留原行为。 |
| `uint` | 无符号自然整数，源数据范围 0 到 2⁶⁴−1。 |
| `int32` / `uint32` | 显式 32 位有符号 / 无符号，分别为 −2³¹ 到 2³¹−1、0 到 2³²−1。 |
| `int64` / `uint64` | 显式 64 位有符号 / 无符号，分别为 −2⁶³ 到 2⁶³−1、0 到 2⁶⁴−1。 |
| `float` | 浮点数。 |
| `bool` | 布尔值。 |
| `string` | 普通字符串。 |
| `text` | 国际化文本逻辑值。 |
| `asset` | 资源引用逻辑值。 |

`text` 与 `string` 的 runtime 基础表示第一阶段相同，都是 UTF-8 字符串；差异在语义层：`text` 会被国际化相关 validation、`type = "gettext_pot"` export task 和生成代码翻译 helper 识别。默认模型为“原文驱动”：source cell 直接写默认语言原文，POT exporter 使用它作为 `msgid`。未来可通过字段 option 或 target policy 扩展为 key-driven text、富文本、复数文本等，但这些扩展必须显式建模，不应让普通 `string` 隐式参与国际化导出。

### Builtin Value Types

优先使用 builtin value type 表达通用游戏值：

| 类型 | 含义 / 状态 |
| --- | --- |
| `color` | 颜色值。逻辑通道固定为 RGBA；是否允许省略 alpha、source channel 范围与默认 alpha 由字段选项决定。 |
| `vector2` / `vector3` / `vector4` | 浮点向量。 |
| `vector2_int` / `vector3_int` / `vector4_int` | 整数向量。 |
| `rotation` | Planned / Not implemented：Euler 旋转。 |
| `datetime` / `date` / `time` / `duration` | Planned / Not implemented：时间相关值。 |
| `int_range` / `float_range` | Planned / Not implemented：范围。 |
| `rect` / `bounds3` | Planned / Not implemented：区域和包围盒。 |

> 当前实现状态：Implemented MVP。当前代码已支持 `color`、`vector2`、`vector3`、`vector4` 及其 int 变体的 Meta 声明、数据解析、runtime artifact 输出、schema doc 展示、validation report schema metadata、builtin validator 与主流 codegen mapping。项目仍不应把 `Color`、`Vector3` 等引擎类型名直接写入 Meta；目标语言 / 引擎类型属于 codegen target mapping。

确认规则：

- `vector3` 等数学类型优先作为 builtin value type。
- 项目不应使用 named struct 重新定义同名 builtin 类型。
- `color_channel` 必须显式为 `byte` 或 `normalized`，禁止 `auto`。`byte` 表示 source 中数值通道范围为 `0..255`；`normalized` 表示 source 中数值通道范围为 `0.0..1.0`。
- 未来 rotation 若引入，再定义 rotation_unit、单位与项目覆盖；当前不存在该配置。
- 未来 datetime 若表示 instant，必须定义 timezone policy；当前不是 builtin 类型。

### 4.9.1 Color 原始数据表达

`color` 是语言和引擎无关的逻辑值，canonical 语义为 RGBA 四通道。Meta 不保存 `UnityEngine.Color`、`System.Drawing.Color`、`FLinearColor` 等目标类型名；这些属于 codegen target type mapping。

字段配置示例：

```toml
[[tables.fields]]
name = "tint"
type = "color"
required = false
color_format = "hex_rgba"
color_channel = "byte"
default = "#FFFFFFFF"
desc = "UI 展示叠色。"
```

建议字段级选项：

| 字段 | 默认值 | 说明 |
| --- | --- | --- |
| `color_format` | `hex_rgba` | source cell 的颜色写法。可选 `hex_rgb`、`hex_rgba`、`rgb_tuple`、`rgba_tuple`、`object`。 |
| `color_channel` | 必填 | `rgb_tuple` / `rgba_tuple` / `object` 中数值通道的范围，必须为 `byte` 或 `normalized`。hex 写法天然是 byte，但仍建议显式声明以避免团队误读。 |
| `color_space` | `srgb` | 颜色空间。可选 `srgb` / `linear`。导出与生成代码是否转换由 target policy 决定；默认只记录语义，不隐式转换。 |
| `alpha` | `required` | 是否允许省略 alpha。可选 `required` / `default_opaque`。`hex_rgb` / `rgb_tuple` 通常配合 `default_opaque`。 |

source cell 推荐写法：

| `color_format` | 示例 | 说明 |
| --- | --- | --- |
| `hex_rgb` | `#FFAA00` | RGB hex，alpha 由 `alpha = "default_opaque"` 补为 1。 |
| `hex_rgba` | `#FFAA00CC` | RGBA hex。 |
| `rgb_tuple` | `255,170,0` 或 `[255,170,0]` | tuple / JSON array；通道范围由 `color_channel` 决定。 |
| `rgba_tuple` | `255,170,0,204` 或 `[255,170,0,204]` | tuple / JSON array；通道范围由 `color_channel` 决定。 |
| `object` | `{ "r": 1.0, "g": 0.5, "b": 0.0, "a": 1.0 }` | JSON object，适合 ObjectTable 或需要可读字段名的 CSV cell。 |

Runtime data canonical 建议：JSON / MessagePack 使用 object shape：`{"r":...,"g":...,"b":...,"a":...}`，数值按 `color_channel` 和 target export option 决定是否输出 normalized；`bin` 使用 schema-aware packed channel layout。生成代码读取 canonical RGBA 后再映射为目标语言 / 引擎类型。

### 4.9.2 Vector 原始数据表达

`vector2` / `vector3` / `vector4` 表示浮点向量；`vector*_int` 表示整数向量。字段可声明 source 写法和维度别名，但 canonical 维度由类型决定。

```toml
[[tables.fields]]
name = "spawn_position"
type = "vector3"
required = true
vector_format = "tuple"
vector_components = ["x", "y", "z"]
desc = "场景出生点，单位米。"
```

建议字段级选项：

| 字段 | 默认值 | 说明 |
| --- | --- | --- |
| `vector_format` | `tuple` | source cell 写法。可选 `tuple`、`array`、`object`、`expanded`。 |
| `vector_components` | 类型默认 | 组件名，`vector2` 默认 `x/y`，`vector3` 默认 `x/y/z`，`vector4` 默认 `x/y/z/w`。颜色不要复用 vector 表达。 |
| `unit` | 无 | 可选业务单位说明，例如 `meter`、`centimeter`、`degree`。只进入 schema/doc，不隐式转换，除非 target policy 显式要求。 |

source cell 推荐写法：

| `vector_format` | CollectionTable 示例 | ObjectTable 示例 | 说明 |
| --- | --- | --- | --- |
| `tuple` | `1.0,2.0,3.0` | `spawn_position,出生点,"1.0,2.0,3.0"` | 人读最短写法，按维度顺序解析。 |
| `array` | `[1.0,2.0,3.0]` | `spawn_position,出生点,"[1.0,2.0,3.0]"` | JSON array，适合工具自动生成。 |
| `object` | `{"x":1.0,"y":2.0,"z":3.0}` | `spawn_position,出生点,"{...}"` | JSON object，字段名清晰。 |
| `expanded` | 列：`spawn_position.x` / `.y` / `.z` | 行：`spawn_position.x` / `.y` / `.z` | 与 struct expanded value 相同方向，适合表格编辑。 |

解析规则：

- 维度数量必须与类型匹配；`vector3` 不接受 2 或 4 个组件。
- 浮点向量要求 finite float；整数向量要求整数并拒绝小数。
- 整数向量按原始十进制文本判断，允许数学值为整数的 `1.0`、`1e3`，拒绝 `1.00000000000000001`、`4503599627370496.5` 等小数。字符串默认值和嵌套 Struct JSON 沿用同一规则。XLSX 数值单元格只能校验读取时已保存的值，需保留原始数字时请使用文本单元格。
- `vector*_int` 的每个分量必须在 `[-9007199254740991, 9007199254740991]` 内。运行时向量和部分 reader 使用双精度数值传递分量，超出安全整数范围会触发 `CF_DATA_INVALID_TYPE`。此限制适用于 tuple、array、object 和 expanded 写法，不改变标量 `int` 的契约。
- 空值语义遵守普通 optional/default 规则；部分组件缺失视为该字段值不完整，除非未来显式支持 component-level default。
- `expanded` 与 parent cell 不能混用，混用错误沿用 struct expanded value 的诊断口径。

### Enum

Enum 定义允许值集合。

```toml
[[enums]]
name = "ItemRarity"
desc = "物品稀有度。"

[[enums.values]]
name = "common"
desc = "普通。"

[[enums.values]]
name = "rare"
desc = "稀有。"

[[enums.values]]
name = "epic"
desc = "史诗。"
```

### Named Struct

Named struct 用于业务复合对象，例如 Reward、Cost、Condition、StatBlock。

```toml
[[structs]]
name = "Reward"
desc = "奖励条目，表示获得指定数量的物品。"

[[structs.fields]]
name = "item_id"
type = "int"
required = true
desc = "奖励物品 ID，引用 items 表。"

[[structs.fields]]
name = "count"
type = "int"
default = 1
desc = "奖励数量。"
```

Named struct 不能形成直接或间接循环引用，除非未来引入显式 indirection 类型。

### List / Array

数组字段语法为 `T[]` 或 `list<T>`，其中 `T` 可为受支持的标量、枚举或命名 Struct。CSV / ObjectTable cell 使用 JSON array 写法：

```toml
[[tables.fields]]
name = "starter_item_ids"
type = "int[]"
required = true
foreign_key = { target_table = "items", target_index = "by_id" }
```

```csv
key,title,value
starter_item_ids,初始道具,"[2001,2002]"
```

规则：

- JSON / MessagePack runtime payload 中数组元素仍遵循当前 scalar string-compatible contract，例如 `int[]` 输出为 `["2001", "2002"]`；`bin` 使用 schema-aware typed layout，写入 length prefix 后按元素类型写入。
- 代码生成映射为 Rust `Vec<T>`、TypeScript `T[]`、C++ `std::vector<T>`；optional list 为对应语言的 optional 容器。
- list default 必须是 TOML array，且每个元素都必须匹配元素类型。
- 当前支持标量 list 作为 JSON cell，也支持 `items[0]` / `items[1]` 这类 element-level expanded path；expanded list 下标必须从 0 开始连续。结构体列表使用下述成员路径。
- 不接受直接嵌套数组（如 `int[][]`）和 map。结构体内可以继续声明列表。整体结构体默认值不支持，成员默认值按实例生效。

### 结构体列表

`QuestCost[]` 与 `list<QuestCost>` 等价。一个元素对应一个对象。以[标准任务表](../../tests/fixtures/standard_project/meta/gameplay.toml)为例，同张表中的不同记录可以使用不同输入布局。两种输入生成相同的运行时数据。

- JSON 单元格 `costs` 填 `[{"item_id":2001},{"item_id":2002,"amount":3}]`。元素不能是 null、标量或数组。未声明的对象成员报错，缺少的成员先应用默认值，再检查必填。
- 展开列从 `costs[0].item_id` 开始。每个有值的下标生成一个元素，尾部空列不创建元素，中间缺号报错。字段路径使用十进制下标，不加前导零。ObjectTable 使用同样的路径作为 key。
- 同一行不能同时给父数组和展开元素填值。用 `[]` 表示显式空数组。可选列表留空表示缺失。元素顺序按下标保留，隐藏成员不应导致后续元素换号。
- 结构体字段的校验器逐项执行，错误位置保留零基路径。单键引用可在元素成员上声明 `foreign_key` 或使用同名校验器。`foreign_key.cases` 的判别字段从当前元素的同级成员取值。可通过 [refs](06-export-cli.md#69-反向引用查询) 反查元素位置。Rust、C#、Java、C++、Unreal C++ 和 TypeScript 为固定目标的单键引用生成[索引查询方法](../Guides/runtime-integration.md#从结构体列表查询关联记录)，并为 `cases` 生成[多态查询方法](../Guides/runtime-integration.md#按元素类型查询不同的目标表)。
- `list_length` 和 `same_length` 可用于结构体列表。可用 `unique_within_list.by` 按一个或多个成员去重，用 `compare`、`required_when` 校验同一元素中的成员，见[奖励示例](09b-validator-recipes.md#奖励列表成员校验)。`sum` 可按列表求成员之和，见[掉落示例](09b-validator-recipes.md#掉落组合与权重)。成员集合比较未开放。JSON 与 MessagePack 的对象成员继续遵循标量字符串契约，二进制按元素结构顺序编码。示例见[策划填写指南](../Guides/README.md#填写结构体列表)。

## 4.10 复合值书写方式

这里描述的是 **struct / array 等复合值如何在二维数据表中书写**，而不是固定使用“列展开”或“行展开”这样的物理名词。

ObjectTable 和 CollectionTable 的基础组织方式不同：

- ObjectTable 通常是一行表示一个 field path，例如 `key,title,value` 布局中每行写一个字段，`title` 列仅用于说明。
- CollectionTable 通常是一列表示一个 field path，每行写一条 record。

因此，同一个复合值的“展开书写”在不同表类型中会落到不同物理方向上：

- 在 CollectionTable 中，展开后的 field path 通常表现为多个列。
- 在 ObjectTable 中，展开后的 field path 通常表现为多行 field/value 项。

为避免把逻辑书写方式绑定到物理方向，本文档使用以下术语：

| Layout | 用途 |
| --- | --- |
| `scalar_cell` | primitive、builtin value 或简单值写在一个 cell 中。 |
| `json_cell` | struct、array、深层嵌套数据聚合写入一个 JSON cell。 |
| `expanded_value` | struct 或固定槽 array 按 field path 展开书写；具体表现为列还是行由 table kind 和 source mapping 决定。 |

当前不要求支持“独立子表式明细布局”，即不要求把某个 array 的元素放在另一张明细表中再通过 parent key / child key 关联回来。

### Struct Source Layout Auto Detection

Named struct 字段不要求在 Meta 中固定声明使用 JSON cell 还是 expanded value。具体写法由每个 CSV/source 中实际出现的 field path 决定：如果出现 parent field path 本身，则该 occurrence 按 JSON cell 解析；如果出现 child field paths，则该 occurrence 按 expanded value 解析。同一个 named struct type 可以在不同 table、不同父级字段、甚至同一 table 的不同字段 occurrence 中采用不同写法。

Field path 使用 **字段名** 逐级拼接，而不是使用 struct type name。比如 table field 名为 `attributes`，它的 child field 名为 `attack`，则展开路径是：

```text
attributes.attack
attributes.max_health
```

这里的 `attributes` 是 table field name，不是 `Attributes` 类型名。如果同一个 `Attributes` struct type 在同一个父级中出现多次，应使用不同父级字段路径区分，例如：

```csv
id,base_attributes.attack,growth_attributes.attack
1001,10,2
```

在 CSV header 中推荐使用 canonical dotted path。列名比较应按字段名大小写敏感；如果项目或表格作者更偏好 PascalCase header，例如 `Attributes.Attack`，应通过后续显式 header alias / source mapping 解决，不应改变 canonical field path。当前 canonical 规则仍是 Meta 中声明的各级 `field.name`。

CollectionTable 中，struct expanded value 表现为同一 record 的多个列：

```csv
id,name,attributes.attack,attributes.max_health
1001,Warrior,10,120
1002,Mage,4,70
```

ObjectTable 当前支持 `key,value` 或 `key,title,value`；struct expanded value 表现为多个 key rows：

```csv
key,title,value
max_player_level,最大玩家等级,60
default_attributes.attack,默认攻击,10
default_attributes.max_health,默认生命,120
```

Struct source layout 判定规则：

- 判定单位是 struct field occurrence 的完整 parent field path，而不是 struct type。例如 `base_attributes` 和 `growth_attributes` 是两个独立 occurrence，即使它们类型相同，也分别扫描和判定。
- 如果某个 occurrence 在当前 source 中出现 parent path，例如 `attributes`，且没有出现 `attributes.*` child paths，则按 JSON cell 解析。
- 如果某个 occurrence 在当前 source 中没有 parent path，但出现一个或多个 `attributes.*` child paths，则按 expanded value 解析。
- 不支持同一个 occurrence 同时使用 JSON cell 和 expanded value；如果同一 source 中同时出现 `attributes` 与 `attributes.attack`，必须报 source schema error。
- nested struct occurrence 使用同样规则递归判定。某一级选择 expanded value 后，其内部 struct child 可以继续选择 JSON cell 或继续 expanded value；某一级选择 JSON cell 后，该 JSON cell 内部被视为 opaque object，source 中不允许再提供它的展开子项。
- 例如 `attributes.offense` 可以是 JSON cell；如果没有 `attributes.offense` 但出现 `attributes.offense.attack`，则 `offense` 这个 occurrence 按 expanded value 解析；如果同时出现 `attributes.offense` 与 `attributes.offense.attack`，则属于同一 nested occurrence 混用，必须报错。
- required/default/type/enum 校验作用于 child field path；child 未提供且有 default 时使用 default；child required 且没有有效值时报 `field.child is required`。
- parent struct field 自身的 `required = true` 表示该 nested object 在当前验证视图中必须“有效存在”：至少一个当前可见 child path 提供非空值，或至少一个当前可见 child 有 default 被应用。child 是否必填仍由 child 自己的 `required` 控制。如果 parent 可见但当前 target 没有任何 visible child，parent required 不触发失败，runtime payload 可输出 empty object。
- 第一阶段不支持 whole-struct parent default；struct field 不能通过 `default` 提供整个 object。expanded value 中仅支持 struct child fields 自己的 default。
- target-aware export 先判断 parent field 是否可见，再判断 child field 是否可见；parent 可见但所有 child 被过滤时 runtime payload 输出 empty object。
- runtime data shape 与 `json_cell` 保持一致，仍输出 nested object，例如 `{ "attributes": { "attack": "10", "max_health": "120" } }`；scalar child 第一阶段仍保持 string contract。

Struct expanded value 与 fragment dotted key 相似但语义不同：fragment key 的第一段是 table fragment name，表示 polymorphic presence；struct expanded key 的每一段都是从当前 table field 或 struct field 继续解析得到的字段名路径。解析时必须先用 table meta 判定第一段属于 common field、fragment 还是未知名称，再沿 struct field schema 逐级解析，不能把 `attributes` 当作 type name 处理，也不能只根据是否包含 `.` 做统一处理。

Nested struct 示例：

```toml
[[structs]]
name = "Offense"

[[structs.fields]]
name = "attack"
type = "int"

[[structs]]
name = "Attributes"

[[structs.fields]]
name = "offense"
type = "Offense"
```

如果 source 中出现 direct child `attributes.offense`，且没有出现 `attributes.offense.*`，则 `offense` occurrence 按 JSON cell 解析：

```csv
id,attributes.offense
1001,"{""attack"":""10""}"
```

如果 source 中没有 `attributes.offense`，但出现 `attributes.offense.attack`，则 `offense` occurrence 按 expanded value 解析。递归展开仍按每一级字段名判定，不能按 `Offense` 类型名判定。若同一 source 同时提供 `attributes.offense` 和 `attributes.offense.attack`，表示 `offense` 既作为 JSON cell 又继续展开，必须报混用错误。

Layout 归属规则：

- struct 是可复用类型，JSON cell / expanded value 是某个 source 中某个 field occurrence 的书写方式。为了让同一 struct type 能根据不同表格的编辑习惯复用，默认由 CSV/source 实际 field paths 决定。
- 自动判定需要扫描当前 source 的 header/key 集合。只出现 parent path 时是 JSON cell；只出现 child paths 时是 expanded value；两者同时出现是混用错误。
- Meta 仍负责定义字段类型、required/default/export_when 等逻辑 schema，不负责把某个 struct type 或 field occurrence 固定为展开或 JSON。
- named struct 字段上的 `layout = "json_cell"` / `layout = "expanded_value"` 不再提供任何 source policy 语义；新设计要求省略该字段，避免 Meta 与 source header/key 之间出现第二套控制来源。

### Array FieldPath

列表可以使用单格 JSON 或带显式下标的展开路径。标量写作 `items[0]`，结构体写作 `rewards[0].item_id` 和 `rewards[0].count`。下标从 0 开始且必须连续。见[结构体列表](#结构体列表)。

同一层级不要同时提供父级 JSON 和展开子列。已知限制是结构体列表元素内的嵌套结构混写时，展开值可能被忽略，不能依赖校验拦截。

## 4.11 Index 与 Primary Index

CollectionTable 可定义多个 index。普通索引和加权索引均可用 `export_when` 按目标 Tag 过滤。主索引必须对导出该表的所有目标可见。

```toml
[[tables.indexes]]
name = "by_pool"
fields = ["pool_id"]
kind = "weighted"
weight = "weight"
export_when = { any = ["server"] }
```

加权索引是非唯一二级索引，支持复合分组键。`weight` 引用本表必填整数字段。目标隐藏分组键或权重字段时，代码生成跳过整个索引。省略 `kind` 和 `weight` 保持普通索引行为。

Rust 保留 `find_by_pool` 和 `iter_by_pool`，增加 `total_weight_by_pool(pool_id) -> Option<i64>` 和 `choose_by_pool(pool_id, draw)`。其他语言仅提供原有分组查询。调用方提供 `FnOnce(i64) -> i64`，按传入上界从半开区间 `[0, total)` 抽取。空组、非正权重或总和超出 i64 时两种加权方法都返回 `None`，不调用 draw。合法组即使只有一行也调用一次，越界返回 `None`。

Rust 的非唯一索引还提供下列抽样方法。调用方负责均匀生成半开区间内的整数，生成代码不保存随机状态。

| 方法 | 行为 |
|---|---|
| `random_by_pool(pool_id, draw)` | 按行等概率抽取，传入 `usize` 行数，返回 `Option<&Row>`。即使索引声明了权重，该方法也忽略权重。空组不调用 draw，越界返回 None。 |
| `choose_filtered_by_pool(pool_id, keep, draw)` | 仅加权索引。按组内顺序对每行调用一次谓词，使用保留行的权重抽一次。无候选或保留行权重非法时不调用 draw。 |
| `choose_unique_by_pool(pool_id, count, draw)` | 仅加权索引。返回 `Option<Vec<&Row>>`，每次用剩余总权重调用 `FnMut(i64) -> i64`，移除命中行，按抽取顺序返回。默认按行去重，声明 `distinct_by` 后按互斥组移除。零次返回空列表，数量超过组大小时返回 None，两者均不调用 draw。非法权重或任一次抽取越界返回 None，已发生的回调不会回滚。 |

**Rust 全表有序查询与组内排序**

```toml
[[tables.indexes]]
name = "by_role_level"
fields = ["role_type_id", "level"]
unique = true
ordered = true

[[tables.indexes]]
name = "by_role"
fields = ["role_type_id"]
order_by = ["level"]
```

`ordered = true` 按完整索引键升序查询全表。单列边界传标量，复合边界传元组，如 `levels.floor_by_role_level((role, level))`。全表查询可能跨职业。若需要限定职业，用 `levels.floor_by_role(role, level)`，未找到时返回 None。

`order_by` 适用于不设 `ordered = true` 的非唯一索引。先按 `fields` 定位组，再按指定列稳定排序。可混写 `order_by = [{ field = "priority", direction = "desc" }, "id"]`，字符串简写为升序，方向可选 `asc` 或 `desc`。排序列必须是不同的必填可索引标量，不能重复分组键。目标隐藏排序列时跳过该索引。Rust 的 find、iter 和随机票号映射都遵循组内顺序，同值保持原行序。其他后端目前不执行组内排序，建议用 `export_when` 限定依赖该顺序的目标。

| Rust 方法示例 | 按声明的排序顺序解释 |
|---|---|
| `first_by_role(role)`、`last_by_role(role)` | 首行、末行 |
| `floor_by_role(role, x)`、`prev_by_role(role, x)` | 最后一条键 ≤ x、< x 的行 |
| `ceil_by_role(role, x)`、`next_by_role(role, x)` | 第一条键 ≥ x、> x 的行 |
| `lower_bound_by_role(role, x)`、`upper_bound_by_role(role, x)` | 从第一条键 ≥ x、> x 的行开始直到组尾的借用迭代器 |
| `range_by_role(role, lo, hi)` | 半开区间 [lo, hi) 的借用迭代器，反向或相等边界返回空 |

单行查询返回 `Option<&Row>`。组内复合排序的边界也传元组，降序列按反向比较解释上述关系。全表接口去掉分组参数即可，例如 `levels.first_by_role_level()`。

```toml
[[tables.indexes]]
name = "by_id"
fields = ["id"]
unique = true
primary = true
ordered = false
desc = "按物品 ID 精确查找。"
```

规则：

- 取消 `primary_key` 概念。
- `primary_index = "by_id"` 和 index 上 `primary = true` 都可表达主索引；如果两者同时存在必须一致。
- Primary index 必须是 unique index。
- Foreign key 默认指向目标表 primary index。
- Override source 对 CollectionTable 的行替换依赖 primary index。
- `ordered = false` 是默认值，保留精确查询。Rust 可另用 `order_by` 指定组内顺序，或用 `storage = "dense"` 优化整数唯一键。
- `ordered = true` 请求按 `fields` 的声明顺序做字典序边界查询。TypeScript 和 Lua 只提供精确查询。
- ordered index 的推荐运行时结构是一次构建后排序的数组（`Vec<(Key, RowHandle)>` / `std::vector<std::pair<Key, RowHandle>>` / array），而不是红黑树或其它以频繁插入删除为目标的在线结构。ConfigForge 生成数据加载后默认只读，构建阶段一次性 sort 更符合读取多、修改少的场景。

Index cardinality：

- `unique = true`：一个 key 至多对应一条 record。
- `unique = false`：一个 key 可对应多条 record。

Index order：

- 未声明 `ordered` 时等价于 `ordered = false`。
- ordered index 的排序 key 由 `fields` 顺序定义；复合索引按第一个字段、第二个字段……依次比较，第一阶段只定义升序。若未来需要降序或自定义 collation，应扩展为独立字段（例如 `order = [{ field = "level", direction = "desc" }]`），不能改变 `fields` 的现有含义。
- ordered index 的 exact lookup 语义与 unordered index 相同：unique 返回 0/1 条，non-unique 返回所有同 key rows。对于 non-unique ordered index，同 key rows 应保持当前 target visible row 的稳定相对顺序。
- 边界查询的 lower bound 从第一个键 ≥ 输入值的位置开始，upper bound 从第一个键 > 输入值的位置开始。范围查询是否包含上界取决于后端，见[跨语言索引能力矩阵](#跨语言索引能力矩阵)。
- 复合 ordered index 的边界 key 第一阶段使用完整 key（例如 `by_class_level(class_id, level)`）；后续可在保持兼容的前提下为 leftmost prefix 生成便捷 API（例如 `range_by_class(class_id)`），本质仍由完整 key 的 lower/upper bound 推导。

### 跨语言索引能力矩阵

表中列出显式声明的 CollectionTable 索引。标准 C++ 与 Unreal C++ 分列。Lua 指 `lua_table` 内嵌数据模块。以下按目标可见、字段类型可用、使用默认命名说明。

| 查询或声明 | Rust | C++ | Unreal C++ | C# | Java | TypeScript | Lua |
|---|---|---|---|---|---|---|---|
| 单列或复合键、主键及唯一精确查询 | 支持 | 支持 | 支持 | 支持 | 支持 | 支持 | 支持 |
| 非唯一精确分组 | 支持 | 支持 | 支持 | 支持 | 支持 | 支持 | 支持 |
| `ordered` 的 lower / upper bound | 后缀迭代器 | 行指针 | 行指针 | 位置 | 位置 | 仅精确 | 仅精确 |
| `ordered` 的 range | [lo, hi) | [lo, hi) | [lo, hi] | [lo, hi] | [lo, hi] | 无 | 无 |
| floor / ceil、prev / next、first / last | 支持 | 无 | 无 | 无 | 无 | 无 | 无 |
| `order_by` 组内排序及边界查询 | 支持 | 仅分组 | 仅分组 | 仅分组 | 仅分组 | 仅分组 | 仅分组 |
| 非唯一索引等概率随机 | 支持 | 无 | 无 | 无 | 无 | 无 | 无 |
| `weighted` 总权重、单抽、过滤、无放回和 `distinct_by` | 支持 | 仅分组 | 仅分组 | 仅分组 | 仅分组 | 仅分组 | 仅分组 |
| `interval` 区间、`inverted` 倒排、非空 `where` | 支持 | 跳过 | 跳过 | 跳过 | 跳过 | 跳过 | 跳过 |
| 外键 `reverse_field` 反向方法 | 支持 | 无 | 无 | 无 | 无 | 无 | 无 |
| `dense`、`prefix_sum` 与相容索引存储复用 | 支持 | 默认存储 | 默认存储 | 默认存储 | 默认存储 | 默认存储 | 默认存储 |

- **仅精确 / 仅分组** 表示仍能按完整键取行或行组，不提供该行所述增强。Lua 统一通过 `get_<索引名>` 返回一行或行数组，未命中为 `nil`。其他后端一般按唯一性分别生成 get 和 find。
- **跳过** 表示整个索引及其查询方法都不生成。该规则优先，例如带非空 `where` 的 weighted 索引在非 Rust 后端连普通分组也不生成。**默认存储**表示保留原查询接口，导表仍检查 Meta 和数据约束。
- 主索引或主键列隐藏会报错。二级索引自身不可见，或键、排序、权重、互斥、过滤、端点任一依赖列隐藏，均跳过该索引。跨端共用 Meta 时，可用 `export_when` 限定索引目标。
- **端点示例**：键为 1、2、3 时，范围参数 (1, 3) 在 Rust 和标准 C++ 返回 1、2，在 Unreal C++、C# 和 Java 返回 1、2、3。请传入 lo ≤ hi。`kind = "interval"` 的 `bounds` 只控制点落入区间的规则，不改变 ordered 的范围查询。

验证见[六种代码生成器对照](../../src/generator/index_tests.rs)和 [Lua 导出与执行测试](../../src/generator/lua/tests.rs)。

### Rust 索引存储选择

默认精确查询使用哈希表，默认加权单抽按组内顺序线性扫描。需要优化时给索引增加 `storage`，查询方法和返回值保持不变。其他语言沿用各自的存储实现。存储选择不改变数据文件内容。

```toml
[[tables.indexes]]
name = "by_level"
fields = ["level"]
unique = true
storage = "dense"

[[tables.indexes]]
name = "by_pool"
fields = ["pool_id"]
kind = "weighted"
weight = "weight"
storage = "prefix_sum"
```

| 选择 | 适用情况 | 成本与限制 |
|---|---|---|
| `dense` | 等级、连续编号等单列必填整数唯一键，可作主键，也可叠加 ordered | 按最小键偏移做 O(1) 查询，每个槽位一个 usize。支持负数、非零起点和少量空洞，空洞与范围外均返回 None。 |
| `prefix_sum` | 反复对同一个静态权重池单抽或读取总权重 | 组定位后总权重 O(1)，单抽 O(log n)，n 是组大小。构建前缀和时每份缓存按全表行数额外分配每行 8 字节，含被 where 排除的行。 |

稠密索引按当前目标可见行计算跨度 `max - min + 1`。跨度不能超过行数的 4 倍，也不能超过 16,777,216 个槽位。空表允许加载。导表及 Rust 加载都会检查上限。稀疏 ID 请省略 storage。仅需要访问连续的行序号时可使用 preserve_source_order。

前缀和保留排序、过滤后的票号映射。空组、非正权重、总权重超出 i64 或票号越界的处理与线性单抽一致。动态过滤和无放回抽取会改变候选集合，仍按当次候选求和。

同一张表内，键列、唯一性、存储形式、过滤、排序、列表展开和区间配置相同的索引自动复用底层行号，每个名字仍生成各自的方法。普通分组可以和加权分组共用行号。只有权重列也相同的前缀和索引才会共用累计值。详见[性能测试方法](../Tech/build-benchmarks.md#rust-运行时索引基准)。

### 区间、倒排与条件索引

以下运行时查询由 Rust 后端生成。其他代码后端跳过 interval、inverted 和带非空 where 的索引，普通 weighted 索引仍保留分组查询。若索引依赖的字段在目标中隐藏，跳过该二级索引。可用 `export_when` 限定目标。所有示例均使用默认命名。

```toml
[[tables.indexes]]
name = "by_level"
kind = "interval"
start = "min_level"
end = "max_level"
bounds = "closed"
overlap = "forbid"

[[tables.indexes]]
name = "by_region_time"
kind = "interval"
fields = ["region_id"]
start = "begin_time"
end = "end_time"
bounds = "left_closed"
overlap = "allow"
```

- 省略 `fields` 时全表共用一组。指定时按字段精确分组，支持复合键。两端必须是同类型必填整数。默认 `left_closed` 表示左闭右开，`closed` 包含两端。左闭右开要求起点小于终点，闭区间允许两端相等。
- 默认 `forbid` 禁止组内重叠，导表和 Rust 加载都会检查。调用 `drops.match_by_level(23)` 返回包含 23 的行，落在空档时为 None。允许空档。
- `allow` 允许重叠，调用 `activities.iter_active_by_region_time(region_id, now)` 返回所有命中行，按起点升序，同起点保持源行相对顺序。调用方负责时间单位与时区。
- 区间和倒排均为非唯一二级索引，不能声明 `ordered = true` 或非空 `order_by`。

```toml
[[tables.indexes]]
name = "by_tag"
kind = "inverted"
fields = ["tags"]

[[tables.indexes]]
name = "by_sale"
fields = ["item_type"]
where = { sellable = true, region = 1 }
```

`items.iter_by_tag(tag)` 按数组元素查询。只接受一个必填标量键数组，支持整数、布尔、字符串、文本、资源和枚举。单行重复元素只收录一次，空数组不入索引。也可用 `find_by_tag` 和 `random_by_tag`。

`items.iter_by_sale(item_type)` 只返回可售且地区为 1 的配置。`where` 对必填布尔、整数、字符串、文本和资源列做类型匹配的等值比较，多个条件全部满足才进入索引。整数常量须能用 TOML 的有符号 64 位整数表示，并符合字段取值范围。仅支持非唯一索引。条件应用于该索引的全部查询及区间检查，不改变导出行、其他索引或外键。动态条件请在业务层处理。

### 加权互斥组

```toml
[[tables.indexes]]
name = "by_pool"
fields = ["pool_id"]
kind = "weighted"
weight = "weight"
distinct_by = ["affix_group"]
```

`affixes.choose_unique_by_pool(pool_id, 2, draw)` 先按所有候选行各自的权重抽一行，再移除相同互斥键的所有行。例：攻击类两行权重 2、3，防御类一行权重 4，第一次总权重为 9。命中任一攻击行后，下次上界为 4。若要求抽取 3 行，只有两组，直接返回 None 且不调用 draw。可指定多个不同的必填标量键列，按完整元组分组。此选项只影响无放回抽取，单抽、过滤抽取、总权重保持原义。


## 4.12 Foreign Key

外键声明字段值引用另一张表的 unique index。

单字段外键推荐直接写在字段上，作为便捷语法：

```toml
[[tables.fields]]
name = "item_id"
type = "int"
required = true
foreign_key = { target_table = "items", target_index = "by_id" }
```

字段级外键可以额外声明 `linked_field`，用于生成不改变 runtime data shape 的关联访问 API。例如标准项目中希望保留原始 ID 字段，同时生成一个指向目标行的辅助 getter：

```toml
[[tables]]
name = "game_rules"
kind = "object"
source = "game_rules.csv"

[[tables.fields]]
name = "default_class_id"
type = "int"
required = true
foreign_key = {
  target_table = "classes",
  target_index = "by_id",
  linked_field = "default_class",
}
```

生成代码中，`default_class_id` 仍作为普通整数字段存在并参与 runtime data 读写；`default_class` 只是一层 generated relation helper，不进入 runtime data payload，也不改变 CSV/source 字段名。

如果省略 `target_index`，默认引用目标表 primary index：

```toml
[[tables.fields]]
name = "item_id"
type = "int"
foreign_key = { target_table = "items" }
```

多字段外键或需要引用复合 unique index 时，使用 table-level 配置：

```toml
[[tables.foreign_keys]]
name = "item_in_region"
fields = ["item_id", "region"]
target_table = "items"
target_index = "by_id_region"
linked_field = "item"
```

规则：

- 结构体列表的 `[[structs.foreign_keys]]` 用 `fields` 指定同一元素内至少两个不同的标量成员。固定目标填写 `target_table` 和可选的 `target_index`。按条件选择目标时改填 `discriminator` 和非空 `cases`，每个分支声明唯一的 `value`、目标表和可选索引。判别成员必须是必填的整数、字符串或枚举，分支值须与之匹配。各分支共用有序源成员，目标唯一索引的列数、类型须逐项匹配，省略索引时使用对应表的主索引。见[按条件选择目标复合索引](../Guides/runtime-integration.md#按条件选择目标复合索引)。
- 单字段外键优先使用字段级 `foreign_key` 语法糖；table-level `[[tables.foreign_keys]]` 主要用于复合外键。
- 字段级外键只允许引用目标表的一字段 unique / primary index；如果要引用复合 unique index，必须使用 table-level 配置。
- 标量数组字段可声明外键，语义是数组中的每个元素独立引用目标表的一个 key；数组外键只支持一个 source list field 引用一个单字段 unique / primary index。
- 数组字段不能参与复合 FK，例如 `fields = ["item_ids", "region"]` 或多个数组字段组成 tuple 都不支持。需要逐元素引用复合键时，使用结构体列表和 `[[structs.foreign_keys]]`。同一元素的至少两个不同标量成员按 `fields` 顺序分别对应目标唯一索引的各列，类型和枚举定义需逐列匹配。[声明和查询示例](../Guides/runtime-integration.md#用同一元素的多个成员查询复合索引)。
- 字段级外键是否可为空默认由字段 `required` 决定：`required = true` 时不允许空，`required = false` 时允许空；也可以通过 `allow_empty` 显式覆盖。
- table-level 外键省略 `allow_empty` 时，默认按 source fields 的 `required` 派生：所有 source fields 都是 optional 时允许全空，否则不允许全空；也可以通过 `allow_empty` 显式覆盖。
- required foreign key 缺值时报 required error。
- optional foreign key 全空时跳过 FK resolution。
- composite foreign key 仅在 `allow_empty = true` 或默认派生为允许空时，全空可跳过；部分为空始终报 partial key error。
- foreign key target 必须是 unique index 或 primary index。
- FK source table 可为 CollectionTable 或 ObjectTable；ObjectTable source 按其 singleton logical row 执行引用完整性校验。
- FK target table 必须是 CollectionTable，且 target index 必须是 unique 或 primary；ObjectTable 仍不能作为 FK target，因为它没有 index / primary index 语义。

`linked_field` 规则：

- `linked_field` 是可选的 API 名称。未声明时，外键只参与校验和 CodeModel 关系记录，不生成关联 getter，也不生成 cache slot。
- `linked_field` 使用 Meta 语义名，进入代码生成时按目标语言命名规则转换。例如 `linked_field = "default_class"` 在 Rust 中生成 `default_class(...)`，在 TypeScript 中生成 `defaultClass(...)`，在 C++ 中生成 `GetDefaultClass(...)`。
- `linked_field` 必须在 source table 的 row/object API scope 内唯一；不能与已有字段、fragment、索引 lookup、表级 helper 或同一表其他 `linked_field` 经目标语言命名后冲突。Meta validate 可先检查 raw name 为空、重复、与 source field/fragment name 直接重复；语言级最终冲突由 Codegen naming validate 兜底。
- 字段级 FK 的 `linked_field` 放在 `[tables.fields.foreign_key]` 内；table-level FK 的 `linked_field` 放在 `[[tables.foreign_keys]]` 内。两者语义相同，只是 source fields 来源不同。
- 单字段 / 复合字段 FK 都可以声明 `linked_field`。生成 getter 的 key 来自 `fields` 中的 source field 当前值，查询目标表的唯一 / primary index。
- 标量 list 外键如果声明 `linked_field`，生成 getter 返回与 source list 顺序一致的目标 row 列表；元素为空值的处理遵循 list element 类型规则，若 list FK 已通过 validation，则非空元素应都能解析到目标 row。该能力只适用于当前已支持的“单个 list source field -> 单字段 target index”。
- `allow_empty = true` 或默认推导为允许空时，生成 helper 必须表达 nullable relation：source key 全空返回 `None` / `null` / `std::nullopt`，且 cache 应记录“已解析为空”，避免后续重复查询。部分为空仍是数据错误，应由 validation 阶段阻断；运行时 defensive check 可抛错或返回错误结果。
- `export = false` 或 `export_when` 不匹配当前 target 的 FK 不生成 `linked_field` helper。若 source fields、target table、target index 或 target index fields 在当前 target 不可见，该 relation 也不得进入当前 target 的 generated API；应在 CodeModel 构建阶段过滤或报清晰诊断。
- `linked_field` 不参与 runtime data artifact、binary schema revision、row_export 或 index 唯一性计算。它只影响 generated code API 和 generated code 内部 cache/link 逻辑。

生成代码关系语义：

- 关联 helper 是 **many-to-one**：source row/object 通过 FK key 获取 target CollectionTable unique index 对应的一条 target row/object。
- 第一次访问 helper 时，如果该 relation 尚未 link/cache，则使用所属 `GameData` / repository facade 调用目标表 index lookup；查询成功后把 target row index（不是借用引用）缓存到 source row/object 自身，之后再次访问只通过缓存 index 取目标 row，不再做 hash/map 查询。
- cache 应区分三种状态：未解析、已解析为空、已解析到 target row index。这样 optional FK 或缺省空值不会在每次访问时重复查询。
- cache 存储 target row index 而不是直接存储跨表引用，避免 Rust 生命周期、自引用结构、C++ 指针失效和 TypeScript 序列化循环问题。返回 API 可以在调用时用 index 从目标 table rows 中取得只读引用 / 指针 / object。
- 每个 Table repository 和整个 DataSet facade 都应提供 `link` / `link_all` 能力：预先遍历当前 table 或所有 tables 的 rows/object，填充所有可见 `linked_field` cache。调用后再访问 relation getter 不应执行 index lookup，只做 cache index 读取。
- `link_all` 应是幂等的；多次调用不得改变语义。若 target row 不存在，理论上表示 runtime data 未经过对应 validation 或数据/代码版本不匹配，生成代码应返回错误 / throw，而不是静默缓存空值。
- 关系 cache 属于 generated typed object，不写回 runtime data，也不影响 JSON/MessagePack/bin reader。

### Rust 反向关联

在商品表的外键中声明目标道具行上的反向方法。

```toml
[[tables.foreign_keys]]
name = "goods_item"
fields = ["item_id"]
target_table = "items"
linked_field = "item"
reverse_field = "shop_goods"
```

`item.shop_goods(&data)?` 返回引用此道具的所有商品行，类型为 `Vec<&GoodsRow>`（假设来源表名为 goods）。没有引用时返回空列表，来源表加载错误向调用方传播。可单独声明 `reverse_field`，无须先调用 link。字段内联外键也可声明它。支持 CollectionTable 的必填单列、复合键和单列标量数组外键。数组中多次引用同一目标只返回一次来源行。目标行方法名应避开字段和其他生成方法。结构体成员、可选来源字段和 ObjectTable 不提供反向方法。


## 4.13 Multi-source 与 Override

> 实现状态：Stable（CSV/XLSX 的已定义组合规则）。当前版本已支持 fragment variant source mode 这一受限多源能力：polymorphic CollectionTable 可声明多个 CSV/XLSX `sources`，但至少一个 source 必须声明 `fragments`；同时已支持 CollectionTable CSV/XLSX `override_sources` 按 primary index 匹配整行覆盖，并支持 source-level `export_when` 按 effective target tags 启用。ObjectTable CSV/XLSX multi-source / override 已稳定支持 base split merge + field-path-level override patch。base source `export_when`、通用 CollectionTable split merge 与远端 provider 仍会在 Meta 校验或 DataLoadPlan 构造阶段报错，避免静默忽略。

本节的 multi-source split merge / override 已稳定落地 CSV/XLSX ObjectTable 与 CollectionTable primary-index override 这两个子集。通用 CollectionTable split merge 仍为 Planned / Not implemented；下一节的 polymorphic variant source mode 是 CollectionTable 多源能力的受限子集：仅允许 `polymorphic = true` 的 CollectionTable 声明多个 variant sources，且每个 source 追加完整 records。

Base `sources` 用于 split merge：

- CollectionTable：多个 source 的 records 追加为一个集合。
- ObjectTable：多个 source 提供同一对象的不同字段。
- 唯一索引冲突在最终组合视图中检查。
- ObjectTable 多个 base source 中的 field path 默认必须互斥；重复 field path 应报 source schema error，并提示如需替换应使用 `override_sources`。

`override_sources` 用于覆盖：

- ObjectTable：按 field path 覆盖。
- CollectionTable：按 primary index 匹配整条 record 并替换。
- 按列表顺序应用，不使用 priority。
- `override_sources[].export_when` 使用 effective target tags 匹配，未匹配的 override source 视为不存在。该能力用于赛季、热修、地区灰度等临时覆盖；例如 `materials_s1.csv` 只在包含 `s1` tag 的构建中覆盖 Oak 材料售价。
- CollectionTable override source 必须提供 primary index 所需字段，并且默认只能覆盖已存在的 base row；找不到 base row 应报错，避免把覆盖表误用为追加表。
- ObjectTable override source 是 patch：只替换 override source 中出现的 exact field path 的 value 与 cell source；未出现的 sibling path 保持原值。默认只能覆盖已存在的 base field path，找不到目标 field path 应报错；未来若需要新增 field path，必须引入显式 upsert 策略。

## 4.14 Polymorphic Fragment

> 实现状态：Stable。当前版本已按 **variant source mode** 稳定支持 polymorphic fragments，包括 `FragmentMeta`、source `fragments` 声明、按行 source/fragments 元数据、fragment scoped required/default/type 校验、target-aware validation、runtime nested object export，以及 Rust / TypeScript / C++ fragment 类型生成。fragment join mode 仍不实现。

多态表用于表达“同一逻辑集合中，不同 record 拥有不同附加字段集合”的场景，例如物品表中的 weapon、equipment、usable。ConfigForge 的多态模型使用 composition，不使用继承：record 始终由 table common fields 加零个或多个 fragment fields 组成。

### 4.14.1 配置形态

variant source mode 中，每个 source 声明自己贡献的 fragment 集合：

```toml
[[tables]]
name = "items"
kind = "collection"
polymorphic = true
primary_index = "by_id"
sources = [
  { provider = "csv", path = "materials.csv", fragments = ["stack"] },
  { provider = "csv", path = "weapons.csv", fragments = ["attributes", "skill"] },
  { provider = "csv", path = "armors.csv", fragments = ["attributes"] },
]
```

当前实现中 fragment payload 只能定义为 table 内的 inline 字段组，复用 `FieldMeta` 的字段属性：

```toml
[[tables.fragments]]
name = "stats"
desc = "战斗属性 fragment。"

[[tables.fragments.fields]]
name = "attack"
type = "int"
default = 0

[[tables.fragments.fields]]
name = "defence"
type = "int"
default = 0

[[tables.fragments]]
name = "usable"

[[tables.fragments.fields]]
name = "cooldown"
type = "float"
required = true
```

> 说明：当前代码已落地 `FragmentMeta` / `LinkedFragmentMeta`，`TableMeta` 包含 `fragments: Vec<FragmentMeta>`，link 阶段会把 table-local fragments 链接为可查询结构。`SourceRef.fragments` 保留为每个 source 的 active fragment 名称集合，由 DataLoader 写入同一来源的各行共享的 `RowSourceMetadata`，再由 Validation 阶段按行解释。

目标态中，fragment payload 可以改为引用标准 struct，而不是继续重复 inline fields：

```toml
[[structs]]
name = "ItemStack"

[[structs.fields]]
name = "max_stack"
type = "int"
required = true

[[structs]]
name = "SkillGrant"

[[structs.fields]]
name = "skill_asset"
type = "asset"
required = true
export_when = { any = ["client"] }

[[tables.fragments]]
name = "stack"
type = "ItemStack"

[[tables.fragments]]
name = "attributes"
type = "AttributeSet"

[[tables.fragments]]
name = "skill"
type = "SkillGrant"
export_when = { any = ["client"] }
```

这里 `[[tables.fragments]]` 不是“专门的结构体定义”，而是 polymorphic presence 的声明：source 通过 `fragments = ["attributes"]` 激活该 fragment，运行时 payload key 仍为 `attributes`，payload shape 来自标准 struct。这样保持一套 struct 规则，同时保留 fragment 的按行 presence、source variant、target policy 和 runtime wrapper key 语义。

目标 Rust schema：

```rust
#[derive(Debug, Clone, Deserialize, Serialize, PartialEq)]
pub struct FragmentMeta {
    pub name: String,
    #[serde(default, rename = "type")]
    pub type_name: Option<String>,
    #[serde(default)]
    pub desc: Option<String>,
    #[serde(default = "default_export")]
    pub export: bool,
    #[serde(default)]
    pub export_when: ExportCondition,
    #[serde(default)]
    pub fields: Vec<FieldMeta>,
}
```

当前 fragment 只表达一组可 target-filter 的字段，不引入完整 table 能力：

- 不支持 fragment-level validators。
- 内联字段可用 `[[tables.fragments.fields.validators]]`，typed Fragment 复用 Struct 字段规则。记录级约束写入 `[[tables.validators]]`，见 [Fragment 校验](09-builtin-validators.md#920-fragment-与整数算术)。
- 不支持 fragment indexes。
- 不支持 fragment row_export；`row_export` 仍只作用于整条 record。
- 不支持 fragment fields 作为 primary/unique index key。

### 4.14.2 语义规则

规则：

- variant source mode 只允许 `polymorphic = true` 的 CollectionTable 使用多个 sources，且至少一个 source 必须声明非空 `fragments`，避免把无 fragment 的多 source append 与未来通用 multi-source merge 语义混淆。
- 每个 source 贡献完整 record 加声明的 fragments。
- base sources 中同 ID 冲突，即使 fragments 不同也冲突。
- 不支持多个 source 按 ID 拼接 fragment。
- source 声明了某 fragment，则该 source 的每行都必须满足该 fragment schema。
- source 未声明的 fragment 字段即使在 CSV 中出现也应报错，避免把 weapon-only 字段静默带入 usable 记录。
- common fields 对所有 source 生效；fragment fields 只对声明了对应 fragment 的 source 生效。
- `required` / `default` 在 fragment schema 内按普通字段规则处理：声明了 fragment 的 source 中，缺失 fragment required field 且无 default 时失败；缺失但有 default 时补齐。
- fragment 字段可以使用 `export` / `export_when`，运行时 ExportView 按 target tags 过滤 fragment 字段；如果某个 fragment 在当前 target 下没有任何可导出字段，仍可保留 fragment presence 信息供代码访问。
- target validation 只对当前 target 的 visible rows 生效；但 visible row 中出现的 `fragment.field` 仍必须引用已存在、且被该行 source 激活的 fragment field。`export_when` 只影响 required/type/export/codegen 是否参与当前 target，不表示 CSV 中可以出现任意 hidden dotted key。
- CollectionTable 的 primary/unique index 第一阶段只允许引用 common fields，不允许引用 fragment fields。这样可以保证不同 variant source 之间使用同一套主键冲突规则。
- `polymorphic = true` 的 table 才允许 source 声明 `fragments`；非 polymorphic table 配置 fragments 应报 Meta validation 错误。

命名空间与 CSV header 规则：

- fragment 是 table record 中的一个具名结构体，拥有自己的字段命名空间；runtime payload 使用 fragment name 作为 nested object key，例如 `"stats": { "attack": "10" }`。
- fragment names 在 table scope 内唯一。
- fragment name 不能与 table common field name 冲突，因为 runtime payload 的同一层级需要区分 common scalar/object field 与 fragment object。
- fragment field names 只要求在所属 fragment 内唯一；不同 fragments 之间可以复用相同 field name，例如 `stats.value` 与 `cost.value`。
- fragment field name 可以与 common field name 相同，因为 CSV header 和 runtime payload 都通过 fragment name 隔离该字段，例如 common field `value` 与 fragment field `stats.value` 可以同时存在。
- CSV header 中 inline fragment field 使用 `fragment.field` 形式，例如 `stats.attack` / `stats.defence`；common field 仍使用裸 field name，例如 `id` / `name`。
- Inline fragment fields 第一阶段不支持多级 fragment path；`stats.attack` 中 `stats` 必须是当前 table 的 fragment name，`attack` 必须是该 fragment 内的直接 field name。
- Typed fragment payload 复用 struct occurrence path 规则，因此允许 `fragment.child.grandchild`。source path classifier 应先匹配 table common field，再匹配 active fragment name；若 fragment payload 是 inline fields，则按 direct field 匹配；若 payload 是 struct，则把剩余 path 作为 struct child path 递归解析。

### 4.14.3 与 fragment join mode 的边界

第一阶段明确不支持 fragment join mode：

```text
items_base.csv      提供 id/name/kind
items_weapon.csv    只提供 id/attack/skill
items_usable.csv    只提供 id/cooldown
```

上述多个 source 按同一 ID 拼成一条 record 的能力不在本阶段范围内。variant source mode 要求每个 source 自己提供一条完整 record 所需的 common fields 和声明 fragments 的字段。这能降低 merge、诊断和代码生成复杂度，也更适合先服务“不同物品类型拆不同 CSV 文件”的需求。


## 整数选型与跨端精度

普通数值默认声明 `int`，用 `range` 等校验器表达数量下限和上限。只有无符号属于数据契约时才用 `uint`。协议编号、位域等有明确位宽的字段可直接选固定位宽类型。零属于无符号类型的合法值。固定选项用枚举，跨表业务身份用外键，不新增 `semantic_type`。

自然整数和固定位宽整数分开建模。TypeScript 的自然整数必须落在安全整数范围内，需要精确传递 64 位值时显式写 `int64` 或 `uint64`。旧 `i64` 是 `int` 的兼容别名。见[语言映射](13-engine-mappings.md)。字段、列表元素、默认值和索引使用相同类型约束。修改主键类型时同步更新引用字段并重新生成数据和代码。

Excel 中长整数应在录入前将单元格设为文本。已由工作簿舍入的数字无法还原。TOML 整数字面量最大为 2⁶³−1，超过它的无符号默认值使用十进制字符串，例如 `default = "18446744073709551615"`。字段可存储的范围与各校验器的算术范围分别定义，原有 i64 加权求和等规则仍检查溢出。
