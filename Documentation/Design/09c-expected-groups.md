# P0 跨表完整性与组合覆盖

`group_count` 和 `continuous` 均已支持关联分组、`parent_when` 和三个关系报告变量。可运行的复合键示例见[掉落池规则](../../tests/fixtures/pool_counts.toml)和 [CLI 测试](../../tests/cli_integration/validators.rs)。

## 1. 选择规则

| 策划问题 | 建议 | 理由 |
|---|---|---|
| 明细指向不存在的池，或不允许引用已关闭的池 | 现有 `foreign_key` 及 `target_when` | 从每条明细检查目标是否合法 |
| 启用的池至少有一条有效明细，每个职业恰有一件默认武器 | 扩展 `group_count` | 保留条件计数、上下限及未知值处理，补足零行的组 |
| 每个合法职业与流派组合必须覆盖 1 到各自的满级 | 扩展 `continuous` | 沿用有序整数、起止、步长与重复值判断，补主表给出的范围 |
| 合法的地区、商品、货币组合恰好各一条 | 组合主表 + 复合外键 + `group_count` | 逐条声明合法组合，无需为枚举成员求笛卡尔积 |
| 每个池的权重合计 100 | 已有分组 `sum`，配合本页的最少条数 | 空池由计数检查，已有组交给求和 |

**P0 不新增公开 Validator。** 两项扩展共享“由主表给出预期组”的能力。独立的 `relation_count` 会重复已有计数语义，`combination_coverage` 暂无独立需求。若未来要从多个独立集合生成允许组合、检查任意离散子集，再单独评估。主表是业务上定义预期的表，外键方向始终为明细 → 主表。

## 2. 共同约定

所有示例都是 Meta 片段，省略数据源和无关字段。规则放在**明细表**的 `[[tables.validators]]` 下，和 `cross_table_compare` 一样引用该表已命名的外键。明细表有两个外键指向同一张表时必须按关系名明确选择。

| 参数 | 约束 |
|---|---|
| `relation` | 明细表上的单值、固定目标外键名。支持字段简写展开后的命名外键、表级复合外键，目标可为主索引或其他唯一索引。按外键声明顺序对应，源列名可与目标不同 |
| `group_by` | 与 `relation` 互斥，两者都省略时保持现有全表行为 |
| `parent_when` | 只能与 `relation` 同用。在主表编译，决定哪些可见主记录必须检查，省略时全选 |
| `when` | 保留 `group_count` 的明细行筛选语义。P0 不给 `continuous` 新增明细条件 |
| 公共参数 | 沿用 `export_when`、`severity`、`report` 及现有作用域规则 |

每条选中的主记录都形成一组，包括零明细。使用当前目标完成覆盖和过滤后的视图。规则自身不生效时跳过。明细表可见但关系、主表或依赖列不可见时，生效中的规则给出一次配置错误，提示用 `export_when` 限定目标。可见空表和不可见表必须区分。

`parent_when` 只影响完整性检查，不能禁止明细引用未选中主记录。要禁止引用请在外键上声明约束。外键的 `target_when`、`requires` 和 `excludes` 不充当计数过滤器。未绑定的可选空键不计入任何组，非法键由外键负责。P0 不展开数组、Struct List、分派外键或多跳关系，避免一条记录对应多个计数单位。

## 3. 启用掉落池必须有有效明细

主表 `pools` 有唯一键 `id` 和布尔字段 `enabled`。明细表 `entries` 有独立主键 `entry_id`，并声明以下字段和规则。

```toml
# entries 的字段
[[tables.fields]]
name = "pool_id"
type = "int"
required = true
foreign_key = { name = "pool", target_table = "pools" }

[[tables.fields]]
name = "active"
type = "bool"
required = true

[[tables.validators]]
kind = "group_count"
relation = "pool"
parent_when = { field = "enabled", equals = true }
when = { field = "active", equals = true }
min = 1
max = 8
report = { title = "掉落池 {group} 的有效条目数量异常", explanation = "{detail_table} 中有效条目为 {actual}，要求 {expected}。", hint = "核对池编号和启用状态，再补充或移除有效条目。" }
```

|min/max|语义|
|---|---|
|`min = 1`|每个选中主记录至少有一条命中明细|
|`min = 1, max = 1`|恰好一条，例如每个职业一件默认武器|
|`max = 0`|禁止命中，例如已关闭商店不能存在上架商品|

上下限均为非负整数，至少指定一端，包含端点。按明细行数计数，不按来源文件或不同字段值去重。

| 池 | 启用 | 明细 | 结果与定位 |
|---|---|---|---|
| 1001 | 是 | 2 条有效 | 通过 |
| 1002 | 是 | 无 | 主表 1002，实际 0 |
| 1003 | 否 | 无 | 跳过 |
| 1004 | 是 | 2 条均关闭 | 主表 1004，实际 0，附一条未命中明细 |
| 1005 | 是 | 9 条有效 | 第 9 条有效明细，关联主表 1005 |

示例报告（1002）：

> **掉落池 id=1002 的有效条目数量异常**
> entries 中有效条目为 0，要求 1–8 条。
> 核对池编号和启用状态，再补充或移除有效条目。

### 用复合键示例验证零明细

在仓库根目录运行以下测试。它会把 [pool_counts.toml](../../tests/fixtures/pool_counts.toml) 放入临时工程，并生成两张 CSV。

```bash
cargo test --test cli_integration pool_counts_report_physical_parent_and_detail_rows_then_publish_after_fix
```

示例要求每个启用的地区掉落池恰有一条有效明细。主表主键是 `id`，关联使用唯一索引 `(region, pool)`，明细对应列为 `(area, pool_id)`。

1. 明细仅有表头时，报告指向主表第 4 行的 `region`。记录键是 `id=9`，标题中的组键为 `region=2,pool=7`。
2. 依次写入有效、停用、有效三条明细后，报告指向明细表第 5 行的 `area`，关联主表第 4 行。
3. 仅保留第一条有效明细后，校验通过并发布。

若明细条件或键值解析失败，计数只报告能确定的不足或超限。复合键仍可识别的部分会缩小可能受影响的组。源数据错误仍需修复。

## 4. 职业 × 流派 × 等级覆盖

让 `class_styles` 定义游戏实际开放的组合。即使法师和狂暴流派分别存在，也不自动要求“法师 × 狂暴”。主表每行有必填整数 `class_id`、`style_id`、`max_level`。以下索引声明放在主表下。

```toml
[[tables.indexes]]
name = "by_class_style"
fields = ["class_id", "style_id"]
unique = true
```

明细表 `growth` 的 `profession`、`style`、`level` 为必填整数。建议在明细表上另设三列唯一索引，便于运行时精确查询。完整性规则只依赖主表唯一索引。

```toml
# growth
[[tables.foreign_keys]]
name = "progression"
fields = ["profession", "style"]
target_table = "class_styles"
target_index = "by_class_style"

[[tables.validators]]
kind = "continuous"
relation = "progression"
field = "level"
start = 1
end_field = "max_level"
step = 1
report = { title = "成长配置 {group} 不完整", explanation = "应为 {expected}，实际为 {actual}。", hint = "对照 {parent_table} 的等级上限，核对 {detail_table} 中该流派的等级和重复行。" }
```

- `field` 在明细表取必填整数。每端恰选一个来源，起点用 `start` 或 `start_field`，终点用 `end` 或 `end_field`。带 `_field` 后缀的参数引用主表必填整数列。普通模式仍允许只给起点或不设边界。
- 步长为正整数常量，默认 1。闭区间必须升序或单点，首尾差能整除步长。静态错误拒绝配置，动态错误指向出错的主表边界并跳过该组覆盖判断。
- 明细无须按等级排序。要求每个预期值恰好一次，拒绝越界、步长错位和重复。整组缺失只发一条问题，无须再配同范围 `group_count(min=1)`。显式同时声明两条规则时独立执行。

| 主表组合 | 上限 | 实际等级 | 期望结果 |
|---|---:|---|---|
| 战士、狂暴 | 3 | 3, 1, 2 | 通过 |
| 战士、防御 | 3 | 无 | 缺整组 1–3，定位主表 |
| 法师、火焰 | 4 | 1, 3 | 缺 2 和 4，分别定位相邻记录和末行 |
| 法师、冰霜 | 3 | 1, 2, 2, 4 | 重复 2，越界 4，缺 3 |
| 主表未定义的组合 | — | 1 | 由外键报错，不新增预期组 |

示例报告（防御流派，假设主表键为 1、2）：

> **成长配置 class_id=1,style_id=2 不完整**
> 应为 1–3（步长 1），实际为整组缺失。
> 对照 class_styles 的等级上限，核对 growth 中该流派的等级和重复行。

### 每个流派使用独立的起始等级和等级上限

有些流派从 1 级开始，有些进阶流派从 3 级开始。为 `class_styles` 增加必填整数 `min_level` 和必填布尔值 `enabled`。用下方配置替换上一例的校验器，保留外键声明。

```toml
[[tables.validators]]
kind = "continuous"
relation = "progression"
parent_when = { field = "enabled", equals = true }
field = "level"
start_field = "min_level"
end_field = "max_level"
step = 1
report = { title = "{relation} {group}", explanation = "{expected}，{actual}", hint = "核对 {parent_table} 与 {detail_table} 的等级范围" }
```

[完整示例](../../tests/fixtures/growth_coverage.toml)使用主键 `id` 定位主记录，按 `(class_id, style_id)` 匹配成长表。用以下命令运行包含空表、过滤和修复流程的 CLI 测试。

```bash
cargo test --test cli_integration growth_coverage_reports_missing_styles_filtered_levels_and_dynamic_bounds
```

- 组合 (1,1) 要求 1 到 3 级。若 2 级被当前目标过滤，报告为“缺少 2”，定位 3 级并关联 1 级和主记录。
- 组合 (1,2) 要求 3 到 4 级。全部明细不可见时，只报一次“整组缺失”，定位主表。未启用的 (1,3) 不参与检查。
- 若改为每两级一个档位，设置 `step = 2`。起点 3、终点 7 时期望 3、5、7。填 4 会报步长错位，不能替代 5。终点填 6 时先修正主表范围。
- 连续缺失值按步长合并。若明细等级或关联键解析失败，受影响组暂不推断缺失段，仍报告能确定的重复、越界和错位。修复源数据后再检查完整性。

## 5. 非连续维度的合法组合

例如商店按“地区、商品、结算货币”定价。用 `offers` 唯一索引 `by_offer` 声明允许售卖的三元组。下面的规则要求每个组合恰有一条当前生效的价格，允许保留历史记录。

```toml
# prices
[[tables.foreign_keys]]
name = "offer"
fields = ["region_id", "goods_id", "currency_id"]
target_table = "offers"
target_index = "by_offer"

[[tables.validators]]
kind = "group_count"
relation = "offer"
when = { field = "active", equals = true }
min = 1
max = 1
report = { title = "商品定价 {group} 异常", hint = "检查该地区与货币下是否漏配价格，或有多条历史价格仍在生效。" }
```

不要在允许保留历史的明细表上仅以三元组做唯一约束。若主表只列出了商品，没有给出允许的地区与货币，就没有足够信息推导哪些价格缺失。

## 6. 报告契约

复用[公共模板](10-designer-validation-report.md#1013-可配置的校验说明与修改建议)的三个字段及默认文案回退。配置错误、类型错误、外键错误仍用各自的报告。示例文案展示语义，具体数字格式由默认格式化器统一。

| 变量 | 取值 |
|---|---|
| `table`、`field`、`row`、`record_key`、`related_row` | 沿用实际主定位和第一关联位置，主定位可能在任一表。记录键取该行主键 |
| `group` | 固定为主表被引用索引的有序列名与值，即使主定位是明细、外键指向备用索引也保持一致 |
| `actual`、`expected` | 计数与数量范围，或序列偏差与期望值段。缺整组时明确写“整组缺失” |
| `relation`、`parent_table`、`detail_table` | 新增，在 `group_count` 和 `continuous` 的关系模式开放，分别为关系名、主表名和明细表名 |
| `rule`、`target` | 保持公共语义 |

空组默认提示补明细或核对关系键，过滤后为零提示检查启用条件，超限提示核对多余行。断档提示缺失区间，重复提示核对重复的两条记录，动态上限无效提示先修主表。没有可用关联行时不虚构源行。所有输出格式使用同一条问题及其关联位置。

参见[实现与测试设计](../Implementation/15-expected-group-validation.md)。
