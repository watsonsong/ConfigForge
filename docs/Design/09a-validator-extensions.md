# 09a. 列表、分组和引用校验

本页补充[内置规则说明](09-builtin-validators.md)，各示例可以作为项目配置片段。现有语法见[应用示例](09b-validator-recipes.md)，输出见[报告设计](10-designer-validation-report.md#1013-可配置的校验说明与修改建议)。每段独立，省略宿主表和字段。

## 选型

| 需求 | 对外配置 | 作用域与理由 |
|---|---|---|
| 多列等长 | `same_length` | Record。比较多个动态长度，保留 Field 的 `list_length` 静态上下限 |
| 包含或排除同行值 | `list_contains` | Record。两个不同形状的操作数，直接自引不等同于环 |
| 展开后唯一 | `unique_across_lists` | Table。跨行索引需要全组数据，保留 `unique_within_list` 的字段作用域 |
| 逐项比较 | `compare` | Record。沿用操作数、算符和标量比较器 |
| 子集、互斥 | `compare` | Record。集合模式限定两种关系，不改变字段是否填写的 `mutually_exclusive` |
| 每组条数 | `group_count` | Table。统计匹配行，`sum` 仍要求数值列 |
| 首末行 | `range` | Field。按表预计算位置，仅限制该字段规则的适用行 |
| 双向关系 | `symmetric_relation` | Table。分组建图并查反向边 |
| 端点比较 | `cross_table_compare` | Record。按边复用标量比较，保留现有单目标路径，沿用原工厂声明位置 |
| 按类型引用 | `foreign_key` | Field。分派到现有单键目标检查，区别于 Fragment 的目标行条件 |

## 逐项检查任务消耗

在标准工程副本的 `data/quests.csv` 第 4 行，单独把任务 5002 的 `costs[1].item_id` 从 2002 改为 404，客户端应报告 `CF_VALIDATION_FOREIGN_KEY`。恢复后再将 `costs[1].amount` 从 3 改为 0，检查 `CF_VALIDATION_RANGE_VIOLATION`，最后恢复 3。两次都用[改表指南](../Manual/editing.md)中的客户端预检命令，核对诊断里的数组下标。读回方式见[关联查询](../Manual/runtime-integration.md#从结构体列表查询关联记录)。

## 检查任务前置环

任务 5002 的前置任务是 5001。若再让 5001 依赖 5002，两个 ID 都存在，却会形成环。用[任务案例](../../tools/distribution/cases/README.md)的 `quests` 命令复现 `CF_VALIDATION_NO_CYCLE`，修复后再查可解锁任务。

## 公共约定

默认在当前 target 的 ExportView 上，沿用 `export_when`、`severity` 和已有字段路径规则。集合和逐项比较使用标量列表。`same_length` 也支持结构体列表，结构体成员上的字段校验器逐元素执行。长度可跨类型。成员、集合和关系节点键按同一逻辑类型精确相等，枚举须同定义，这三种用途不接受浮点值。顺序比较沿用标量算符类型检查。分组键沿用 `sum`，省略表示全表一组，显式空数组、重复路径和不兼容类型在编译期拒绝。

读取缺省值应用后的数据。显式空列表是有效值。操作数缺失、父对象未激活或解析失败时跳过相应比较，必填与解析错误由基础校验负责。启用规则引用不可见字段时报配置错误。下文位置从 1 开始，报告保留原始行列。冲突以首个来源为关联位置，按源顺序稳定输出。

## 商品包与套装

```toml
[[tables.validators]]
kind = "same_length"
fields = ["goodsList", "originalPrice", "price"]

[[tables.validators]]
kind = "compare"
mode = "pairwise"
left = "price"
op = "<="
right = "originalPrice"
```

- `fields` 必须为至少两个不同列表。每行最多一条错误，列出全部长度，以第一个字段作为对照。三列全空通过，需要至少一个商品时另加 `list_length`。
- `compare.mode` 缺省为原标量模式。逐项模式只接受两列列表，长度不等就停止逐项检查并报长度错误。若同一行已有同级或更严重的等长错误覆盖两列，仅展示后者，保留规则来源和修改建议。若只配逐项比较，长度不等时同样产生 `CF_VALIDATION_SAME_LENGTH`。两列等长时逐项失败沿用 `CF_VALIDATION_COMPARE_FAILED`。不得用短列截断后判成功。两列都空通过。每个失败位置报告序号、两值和算符。
- 原价 [80, 60]，现价 [70, 65]，提示“第 2 件商品现价 65 高于原价 60，请核对第二项价格或商品顺序”。若商品数量为 3，还需独立提示两列价格均缺一项。

### 套装不能包含自身 · `list_contains`

```toml
[[tables.validators]]
kind = "list_contains"
field = "fullSetPart"
value_field = "id"
expected = false
```

`field` 为列表，`value_field` 为同行标量，均必填。布尔 `expected` 默认 true。套装 42 含 [7,42] 时指出第 2 项，建议移除自身。反向用途为默认武器必须在可用武器中。空列表只通过禁止包含，重复命中只报首次。A 包含 B、B 包含 A 不触发本例。

## 区服定价

同一道具的两行定价若分别覆盖 [CN,JP] 和 [JP,US]，请从第二行移除 JP，使每个区服只采用一行价格。

```toml
[[tables.validators]]
kind = "unique_across_lists"
field = "servers"
group_by = ["itemId"]
empty_as_default = true
```

必填列表 `field`，可选布尔 `empty_as_default` 默认 false，空列表通常不贡献键。开启后空列表贡献独立的默认键，与任何实际区服可共存。物品 8 先配 [CN,JP] 再配 [JP,US]，定位第二行第 1 项及第一行第 2 项。另一物品可继续配 JP。同组第二条默认行失败。组键缺失或解析失败的行跳过。行内先去重，行内重复由 `unique_within_list` 负责。每个后续冲突行、每个冲突值各报一次。

## 集合关系

```toml
[[tables.validators]]
kind = "compare"
mode = "set"
left = "startingSkills"
op = "subset"
right = "learnableSkills"

[[tables.validators]]
kind = "compare"
mode = "set"
left = "allow"
op = "disjoint"
right = "deny"
```

集合忽略顺序与重复。子集允许相等，报告左差集；互斥报告交集。每行一次，按左列首次出现顺序附元素位置。初始 [2,5]、可学 [2,3] 时提示核对技能 5。空左集两种均通过，空右集仅在左集非空时违反子集。新模式不接受标量专用的 `skip_if_either_empty`，拒绝模式与算符混用。

## 每组数量与末级经验

职业已有武器却没有默认武器时，将其中一把的 `isDefault` 改为 true，确保该职业恰有一把默认武器。

```toml
[[tables.validators]]
kind = "group_count"
group_by = ["classId"]
when = { field = "isDefault", equals = true }
min = 1
max = 1
```

先按所有可见行建组，再用已有 `when` 筛选计数，省略条件即统计全部。上下限为非负整数闭区间，至少一个且 min ≤ max。职业有武器但零把默认武器时定位组首行，超过上限定位首个超额行并关联已匹配行。每组一条。使用 `group_by` 时不推测未出现的职业；要检查零行职业，改用[外键关联分组](09c-expected-groups.md)。未分组空表计 0。条件无法求值时，仅在已知命中超上限或加上未知行仍低于下限时报错。分组键无法确定且可能命中的每行，最多为任一组补足一条。复合条件仍利用已知结果，例如 `any` 已有一项为真时按命中统计。

```toml
# 放在升级经验字段下
[[tables.fields.validators]]
kind = "range"
min = 0

[[tables.fields.validators]]
kind = "range"
min = 1
position = { group_by = ["classId"], order_by = "level", select = "not_last" }
```

`position` 可选。必填单一整数排序键与 `select`（first、last、not_first、not_last），可选分组。按键升序，先确定成员位置再检查值。单行同时为首尾，空组不报错。重复排序键报告双方并跳过该组位置判断，缺失或解析失败也跳过该组判断。普通范围仍执行。等级 1、2、3 的经验 [10,0,0] 仅第 2 级失败。起点与断档另用 `continuous`。首版不改变通用行条件的求值范围。

## 同场次事件互斥

同场次 A 排斥 B 而 B 未排斥 A 时，在 B 的 `exclusiveTags` 中补入 A，让关系双向成立。

```toml
[[tables.validators]]
kind = "symmetric_relation"
group_by = ["matchId"]
key = "eventTag"
field = "exclusiveTags"
missing = "ignore"

[[tables.validators]]
kind = "cross_table_compare"
edges = { group_by = ["matchId"], key = "eventTag", field = "exclusiveTags", missing = "ignore" }
left = "priority"
op = "!="
right = "priority"
```

两处使用同一组内自引用定义。必填标量 `key`、同类型列表 `field`，可选 `group_by`。节点由组键和 key 唯一确定。可选 `missing` 默认 error，ignore 仅跳过本组未配置的合法目标，枚举非法仍报错。重复节点报告冲突，跳过涉及歧义端点的推断。双向规则检查 A→B 时要求 B→A，定位 A 的元素并关联 B 的列表。自环满足双向性，禁止自环另配包含规则。重复边只算一次。

比较规则必须二选一使用既有 `relation` 或新 `edges`。后者只比较同表中实际存在的有向边，左取源、右取目标。相同字段的 ==、!= 对互逆边只报一次，方向敏感比较分别执行。A 与 B 互斥且同优先级时建议调整一方，C 与 A 同优先级但无边则通过。缺少反向边不妨碍检查已知方向。此处组内列表无需构造虚假的全局唯一 FK。

## 奖励类型决定引用目标

```toml
# 放在 rewardId 字段下，rewardType 为同行字符串
[[tables.fields.validators]]
kind = "foreign_key"
discriminator = "rewardType"
cases = [
  { value = "Item", target_table = "items" },
  { value = "Currency", target_table = "currencies" }
]
allow_empty = false
```

沿用固定目标语法，或成对提供 `discriminator` 和非空 `cases`，两套参数互斥。判别字段限同行必填字符串、枚举或整数。每项必填同型常量及目标表，可选 `target_index`、`target_when`、`requires`、`excludes`，按现有单键规则逐分支编译。拒绝重复常量、非法枚举、不可见目标和异型索引。共用外层空引用策略，允许空时先跳过。未知分支报判别字段错误，不逐表试探。判别值解析失败只留基础错误。

例如 Item/7 只在货币表存在，仍提示“道具表找不到 7，请核对奖励类型和编号”。仅做校验，不改变生成代码、静态 FK 反查和关系图。结构体列表中可对元素内的标量成员使用分派外键，判别字段取自同一元素。直接按两个并行数组分派和跨表联合返回类型不支持。

## 报告模板实例

在局内事件表中，同场次内允许多个事件共用优先级。只有实际声明互斥的两个事件需要不同的优先级。下面的两个规则共享关系索引，各自使用独立的修改建议。

```toml
[[tables.validators]]
kind = "symmetric_relation"
group_by = ["matchId"]
key = "eventTag"
field = "exclusiveTags"
missing = "ignore"
report = { title = "事件互斥配置不完整", explanation = "{group} 中，{source_key} 排斥 {target_key}，对方没有反向配置。", hint = "检查第 {related_row} 行，补齐反向互斥或取消原关系。" }

[[tables.validators]]
kind = "cross_table_compare"
edges = { group_by = ["matchId"], key = "eventTag", field = "exclusiveTags", missing = "ignore" }
left = "priority"
right = "priority"
op = "!="
report = { title = "互斥事件优先级相同", explanation = "{source_key} 与 {target_key} 的优先级都是 {left_value}。", hint = "核对两个事件的触发顺序，调整其中一项优先级。" }
```

例如场次 10 中事件 3 和 5 双向互斥，两者的优先级均为 7，报告只列出一次冲突并关联双方位置。若同场次的事件 8 也使用 7，但未声明与上述事件互斥，则不会触发这条比较。

## 诊断与回归验证

| 场景 | 报告中的错误码 | 可使用的业务变量 |
|---|---|---|
| 子集或互斥冲突 | `CF_VALIDATION_COMPARE_FAILED` | `{op}`、`{conflicts}` |
| 匹配行数越界 | `CF_VALIDATION_GROUP_COUNT` | `{group}`、`{actual}`、`{expected}` |
| 首末行数值越界或排序键重复 | `CF_VALIDATION_RANGE_VIOLATION`、`CF_VALIDATION_POSITION_DUPLICATE` | `{group}`、`{order_value}` |
| 双向关系或端点比较失败 | `CF_VALIDATION_SYMMETRIC_RELATION`、`CF_VALIDATION_CROSS_TABLE_COMPARE` | `{group}`、`{source_key}`、`{target_key}` |
| 奖励分派失败 | `CF_VALIDATION_FOREIGN_KEY` | `{discriminator}`、`{target_table}` |

关系索引中的结构错误按来源合并，保留严重度最高的声明及其模板。同级时保留首条。未知类型没有目标表，依赖目标表的模板会回退。

可运行案例见 [CLI 集成测试](../../tests/cli_integration/validation.rs) 中的 `p1_group_graph_and_reward_reports_block_then_recover`。同一份配置同时检查活动事件和两种奖励，覆盖串并行诊断一致性、错误阻断与修复后导出。
