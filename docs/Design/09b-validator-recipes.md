# 09b. 内置校验器应用示例

以下为[现有规则](09-builtin-validators.md)的独立片段，参数取自内置目录。字段规则紧跟相应字段，其他规则放到目标表。使用前将示例路径换成实际字段。存在性示例使用可空字段。图示例中 `item` 代表已声明的自引用关系，方向从本行指向引用目标。每例给出失败数据与人工修改建议，文案仅作示范。[另五个内置规则及 compare、range、cross_table_compare、foreign_key 扩展案例见列表、分组与关系专题](09a-validator-extensions.md)。

## 强化总消耗 · `arithmetic`

每级 50000，累计 100000 级，乘积超过 u32。若每级误多写一个零，改为 5000，乘积为 500000000，可在 u32 中表示。

```toml
[[tables.validators]]
kind = "arithmetic"
fields = ["amount", "level"]
op = "product"
max = 4294967295
```

## 奖励至少填一种 · `at_least_one`

道具数量和金币都未填。补任意一项，同时填两项也允许。

```toml
[[tables.validators]]
kind = "at_least_one"
fields = ["amount", "coins"]
```

## 队伍标记颜色 · `color`

队伍色要求红色通道至少为 20，实际为 12。提高红色通道或核对队伍配色。

```toml
[[tables.fields.validators]]
kind = "color"
channels = ["r"]
min = 20
```

## 限购数量 · `compare`

购买量 12，同行上限 10。把购买量降至 10，与上限相等即可通过。

```toml
[[tables.validators]]
kind = "compare"
left = "amount"
op = "<="
right = "limit"
```

## 等级缺档 · `continuous`

等级只有 1、3。补齐第 2 级或修正错填的等级编号。

```toml
[[tables.validators]]
kind = "continuous"
field = "level"
start = 1
```

## 礼包堆叠限制 · `cross_table_compare`

礼包数量 12，沿 item 外键查到堆叠上限 10。拆包或核对道具编号。

```toml
[[tables.validators]]
kind = "cross_table_compare"
relation = "item"
left = "amount"
op = "<="
right = "limit"
```

## 活动起止时间 · `date_range`

两个带时区的时间换算到同一时刻。延后结束时间。

```toml
[[tables.validators]]
kind = "date_range"
start = "begin_at"
end = "end_at"
```

## 奖励二选一 · `exactly_one`

道具数量和金币同时填写。保留一种，两个都留空也会失败。

```toml
[[tables.validators]]
kind = "exactly_one"
fields = ["amount", "coins"]
```

## 上线道具引用 · `foreign_key`

奖励道具 ID 存在，但 enabled 为 false。改用可发放的道具。

```toml
[[tables.fields.validators]]
kind = "foreign_key"
target_table = "items"
target_when = { field = "enabled", equals = true }
```

## 装备不可堆叠 · `fragment_presence`

同一实例同时激活 equipment 和 stack。移除不适用的 Fragment。

```toml
[[tables.validators]]
kind = "fragment_presence"
fragment = "equipment"
excludes = ["stack"]
```

## 排行榜奖励覆盖 · `interval_coverage`

奖励仅覆盖第 2 至 100 名。补第 1 名，单查内部空档发现不了此错误。

```toml
[[tables.validators]]
kind = "interval_coverage"
start = "lo"
end = "hi"
bounds = "closed"
min = 1
max = 100
```

## 队伍出战名单 · `list_length`

出战列表有 6 人。缩减至 1 至 5 人。

```toml
[[tables.fields.validators]]
kind = "list_length"
min = 1
max = 5
```

## 合成依赖深度 · `max_depth`

配方沿材料引用形成 7 条边的链。移除两层误引的中间产物，将最长路径缩短至 5 条边。

```toml
[[tables.validators]]
kind = "max_depth"
relations = ["item"]
max = 5
```

## 升级经验递增 · `monotonic`

按等级排序后经验为 100、120、110。若等级顺序正确，将第三级经验修正为 130，恢复递增。

```toml
[[tables.validators]]
kind = "monotonic"
field = "amount"
order_by = "level"
```

## 可选奖励互斥 · `mutually_exclusive`

道具数量与金币同时填写。最多保留一种，两者都空允许。

```toml
[[tables.validators]]
kind = "mutually_exclusive"
fields = ["amount", "coins"]
```

## 任务前置环 · `no_cycle`

任务 1 依赖 2，2 又依赖 1。删除或改正一条前置关系。

```toml
[[tables.validators]]
kind = "no_cycle"
relations = ["item"]
```

## 奖励档位空档 · `no_gap`

区间 [1,10) 和 [11,20) 漏掉 10。将第二段改为 [10,20)，使档位连续。

```toml
[[tables.validators]]
kind = "no_gap"
start = "lo"
end = "hi"
```

## 孤立天赋 · `no_isolated`

天赋 8 没有前驱也没有后继。将它接到预期的前置天赋上，消除孤立节点。

```toml
[[tables.validators]]
kind = "no_isolated"
relations = ["item"]
```

## 排期重叠 · `no_overlap`

时段 [8,12) 与 [11,14) 冲突。将交接时间统一为 12。

```toml
[[tables.validators]]
kind = "no_overlap"
start = "lo"
end = "hi"
```

## 译文参数 · `placeholder`

中文含 {count}，英文写成 {num}。统一变量名和出现次数。

```toml
[[tables.validators]]
kind = "placeholder"
source = "zh"
translations = ["en"]
```

## 暴击百分比 · `range`

数值 125 超出 0 至 100。若误填的是千分比，浮点百分比字段应填 12.5。

```toml
[[tables.fields.validators]]
kind = "range"
min = 0
max = 100
```

## 关卡可达性 · `reachable`

从入口 1 无法沿后继关系到达关卡 8。补连接或核对入口定义。

```toml
[[tables.validators]]
kind = "reachable"
relations = ["item"]
roots = [1]
```

## 资源短名 · `regex`

短名 Boss-A 含大写和连字符。按命名约定改为 boss_a。

```toml
[[tables.fields.validators]]
kind = "regex"
pattern = "^[a-z0-9_]+$"
```

## 启用后必填 · `required_when`

奖励已启用但未填数量。补数量或确认该行是否应停用。

```toml
[[tables.validators]]
kind = "required_when"
field = "amount"
when = { field = "enabled", equals = true }
```

## 称号长度 · `string_length`

称号超过 32 个字符。缩短显示文案。

```toml
[[tables.fields.validators]]
kind = "string_length"
max = 32
```

## 掉落权重 · `sum`

全表为一个池，三个权重 40、30、20 合计 90。核对漏项，补足到 100。

```toml
[[tables.validators]]
kind = "sum"
field = "weight"
equals = 100
```

## 重复技能 · `unique_within_list`

技能列表 [7,8,7]。若第三项应为技能 9，改为 [7,8,9] 即可消除重复。

```toml
[[tables.fields.validators]]
kind = "unique_within_list"

```

## 出生点偏移 · `vector`

偏移向量 (80,80,0) 各分量都小于 100，长度却超过 100。改为 (60,80,0)，长度为 100。

```toml
[[tables.fields.validators]]
kind = "vector"
magnitude_max = 100
```

## 奖池加权总量 · `weighted_sum`

同池数量与权重分别为 (10,20)、(5,20)，加权和 300，目标 340。将第二项数量从 5 改为 7，加权和为 340。计算时不除以总权重。

```toml
[[tables.validators]]
kind = "weighted_sum"
value = "amount"
weight = "weight"
equals = 340
group_by = ["pool_id"]
```

## 奖励列表成员校验

[完整测试配置](../../tests/fixtures/reward_rules.toml)定义了一个 `Reward[]` 字段 `rewards`。道具编号不能重复，最小数量 `low` 默认 1，不能大于上限 `high`。当奖励类型为 Item 且已填写上限时，必须填写道具编号。把第一条规则放在 `rewards` 字段下，后两条放在所属表上。

```toml
[[tables.fields.validators]]
kind="unique_within_list"
by="item"
report={hint="第 {index} 项重复，请检查 {field} 的值 {element}"}
[[tables.validators]]
kind="compare"
left="rewards[].low"
op="<="
right="rewards[].high"
skip_if_either_empty=true
report={hint="第 {index} 项请将 {field} 从 {left_value} 调低至 {right_value} 以内"}
[[tables.validators]]
kind="required_when"
field="rewards[].item"
when={all=[{field="rewards[].kind",equals="Item"},{field="rewards[].high",not_empty=true}]}
report={hint="第 {index} 项请补填 {field}"}
```

例如以下一行会得到三条修改建议。

```json
[{"item":7},{"item":7,"low":9,"high":3},{"kind":"Item","high":4}]
```

- 第 2 项重复，请检查 rewards[1].item 的值 7。关联位置为 `rewards[0].item`。
- 第 2 项请将 rewards[1].low 从 9 调低至 3 以内。关联位置为 `rewards[1].high`。
- 第 3 项请补填 rewards[2].item。

将第二项改为 `{"item":8,"low":2,"high":3}`，给第三项补上 `"item":9` 即可通过。展开列也使用相同规则。若所有道具都要求编号，可将条件简化为 `when={field="rewards[].kind",equals="Item"}`。

## 掉落组合与权重

[完整的测试配置](../../tests/fixtures/drop_rules.toml)使用 `drops: Drop[]`。每条掉落记录中，同一道具可以有不同品质，同一道具和品质的组合只能出现一次。各项权重合计应为 100。将第一条规则紧接在 `drops` 字段后，第二条放在所属表上。

```toml
[[tables.fields.validators]]
kind="unique_within_list"
by=["item","quality"]
report={hint="第 {index} 项重复，请检查 {element}"}
[[tables.validators]]
kind="sum"
field="drops[].weight"
equals=100
report={hint="{group} 权重合计为 {actual}，请调整至 100"}
```

下面这组数据会同时触发两条提示。

```json
[{"item":7,"quality":"A","weight":40},{"item":7,"quality":"A","weight":50}]
```

- 第 2 项重复，请检查 item=7, quality=A。点击报告中的关联位置可核对两项的道具和品质。
- drops 权重合计为 90，请调整至 100。报告同时列出两个 weight 的位置。

若第二项应为另一种品质，可改成 `{"item":7,"quality":"B","weight":60}`。若项目使用万分比，同时将 `equals` 和提示中的目标改成 10000。组合去重会跳过缺少任一键的元素，需要强制填写时给对应成员设置 `required=true`。

### 反查道具被哪些任务消耗

在[标准工程](../../tests/fixtures/standard_project/meta/gameplay.toml)中，`QuestCost.item_id` 用固定目标 `foreign_key` 指向 `items` 主索引。从仓库根目录执行以下命令。

```bash
cargo run -- refs --project tests/fixtures/standard_project/ConfigForge.toml --target client --table items --key 2001 --diagnostic-format json
```

结果包括任务 5001 和 5002 的 `costs[0].item_id`。两条记录都指向第一个元素，物理列分别是 `costs` 和 `costs[0].item_id`。同一个列表内重复引用会逐项保留。按类型分派时只返回实际指向所查表的分支。

### 运行时从消耗项查道具

Rust 生成代码使用目标表的唯一索引。以下代码放在返回 `RuntimeDataResult<()>` 的函数内，`data` 是 `&GameData`。

```rust
if let Some(quest) = data.quests.get_by_id(5001) {
    for cost in quest.costs.as_deref().unwrap_or_default() {
        if let Some(item) = cost.lookup_item_id(data)? {
            println!("{} × {}", item.name_text(), cost.amount);
        }
    }
}
```

固定单目标、单字段唯一键生成 `lookup_<字段名>`。成员缺失或索引未命中返回 `Ok(None)`，加载失败由 `?` 传播。按类型分派时同名方法返回可区分目标表的结果，见[条件分派示例](../Manual/runtime-integration.md#按元素类型查询不同的目标表)。同一元素组合多个键的查询见[复合外键示例](../Manual/runtime-integration.md#用同一元素的多个成员查询复合索引)。C#、Java、C++、Unreal C++ 和 TypeScript 的等价调用见[各语言查询示例](../Manual/runtime-integration.md#从结构体列表查询关联记录)。
