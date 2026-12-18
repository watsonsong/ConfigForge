# 09. 游戏常用内置 Validators 设计

## 文档导航

- [跨表主从完整性和多维组合覆盖（关联计数已实现，动态连续性待实现）](09c-expected-groups.md)

[基础规则的 29 个应用示例](09b-validator-recipes.md) · [P0 与 P1 详细设计](09a-validator-extensions.md) · [可配置报告](10-designer-validation-report.md#1013-可配置的校验说明与修改建议)

- [9.1 当前状态](#91-当前状态)
- [9.2 设计目标](#92-设计目标)
- [9.3 总体设计原则](#93-总体设计原则)
- [9.4 当前规则分层](#94-当前规则分层)
- [9.5 通用配置约定](#95-通用配置约定)
- [9.6 共享条件模型：`when`](#96-共享条件模型when)
- [9.7 `regex` validator](#97-regex-validator)
- [9.8 `string_length` validator](#98-string_length-validator)
- [9.9 `sum` validator](#99-sum-validator)
- [9.10 `monotonic` validator](#910-monotonic-validator)
- [9.11 `required_when` validator](#911-required_when-validator)
- [9.12 `compare` validator](#912-compare-validator)
- [9.13 `range` 的增强建议](#913-range-的增强建议)
- [9.14 诊断与可测试性要求](#914-诊断与可测试性要求)
- [9.15 测试关注点](#915-测试关注点)
- [9.16 当前决策与后续边界](#916-当前决策与后续边界)
- [9.17 策划增强校验](#917-策划增强校验)
- [9.18 时间与区间校验](#918-时间与区间校验)
- [9.19 占位符、跨表比较与加权求和](#919-占位符跨表比较与加权求和)
- [9.20 Fragment 与整数算术](#920-fragment-与整数算术)

[Meta 模型](04-meta-model.md)定义字段与表，[数据校验](05-data-validation.md)定义校验范围。本文说明显式规则的组合约束和业务语义，编译与执行流程见[校验模块](../Implementation/06-validation-module-detail-design.md)。

## 9.1 当前状态

显式规则通过 `ValidatorMeta` 和注册表启用，见[按作用域查询](#94-当前规则分层)。基础必填、类型、枚举、唯一性及外键完整性由校验主流程或专门模块检查。支持状态见[能力矩阵](README.md#当前实现状态矩阵)。

## 9.2 设计目标

### 9.2.1 要解决的问题

这些 validator 主要服务游戏配置中的高频场景：

- 资源 key、文本 key、逻辑 ID、命名规范；
- UI 文本、昵称、描述、道具名长度；
- 抽卡池、掉落池、随机事件、AI 权重总和；
- 等级经验、成长曲线、关卡难度、技能升级消耗；
- 按类型驱动的条件字段必填；
- 跨字段上下界、时间窗口、等级区间等比较关系。

### 9.2.2 非目标

当前不做以下事情：

- 不引入通用表达式语言。
- 不支持任意 SQL/脚本式 group/aggregate/filter。
- 不支持跨表聚合 validator；跨表规则仍优先通过 FK 或后续 dataset-level validator 设计解决。
- Fragment 的存在由 source 声明决定，校验规则不改变激活状态。
- 不把外键关系重新建模为普通 validator。

## 9.3 总体设计原则

### 9.3.1 继续使用 `kind`，不切回 `type`

当前 canonical TOML 形态已经是：

```toml
[[tables.fields.validators]]
kind = "range"
```

因此 本文中的 canonical 配置统一继续使用 `kind`，不改为 `type`。如果后续为了兼容用户习惯考虑给 `type` 增加 alias，应作为**解析兼容层**讨论，而不是改变设计文档主口径。

### 9.3.2 默认仍运行在当前 target ExportView 上

所有新增 built-in validators 默认遵守当前 target ExportView：

- 被 table `export_when` 排除的表不参与；
- 被 `row_export` 排除的行不参与；
- field-scope validator 默认只检查当前 target 可见字段；
- record/table validator 默认只遍历当前 target 可见 rows。

但对 record/table validator，需要额外允许**显式引用 support fields**：

- 某些 validator 虽运行在 visible rows 上，但可以显式读取同一 row 中被当前 target 隐藏的辅助字段；
- 这些辅助字段不会因为被 validator 读取而自动进入 runtime export；
- 这种能力只对显式列在 validator 参数里的字段生效，不能隐式读取所有 hidden fields。

典型例子：

- `required_when` 用隐藏的 `type` / `category` 字段判断另一个字段是否必填；
- `sum` 使用隐藏的 `pool_id` 分组；
- `monotonic` 使用隐藏的 `level` 做排序。

### 9.3.3 保持 typed config，而不是把逻辑塞进 `params`

对用户来说仍写 flatten TOML；但实现层每个 validator factory 必须把参数编译成 typed config：

- compile 阶段检查必填参数；
- compile 阶段检查参数类型；
- compile 阶段拒绝 unknown parameters；
- compile 阶段解析字段引用、group_by、order_by、条件表达式；
- run 阶段不再重复解析 TOML。

### 9.3.4 优先做“少而硬”的结构化能力

当前不追求一下子覆盖所有业务规则，而是优先提供：

- 语义稳定；
- 需求高频；
- 可清晰诊断；
- 不需要脚本解释器；
- 可在 code review 中看懂。

## 9.4 当前规则分层

使用安装版本的 [CLI 生成参数手册](06-export-cli.md#662-查询内置校验器)，可获得当前规则、参数类型、必填项、默认值、枚举和 TOML 示例。按声明位置缩小查询范围：

| 检查范围 | 声明位置 | 查询当前版本 |
| --- | --- | --- |
| 字段 | `[[tables.fields.validators]]` 或[普通 Struct 子字段](#9173-struct-子字段) | `config-forge validators list --scope field` |
| 同一行内的字段关系 | `[[tables.validators]]` | `config-forge validators list --scope record` |
| 跨行、分组与关系图 | `[[tables.validators]]` | `config-forge validators list --scope table` |

```bash
config-forge validators describe weighted_sum
config-forge validators list --format markdown > validators.md
```

[参考工程运行方法](07-user-manual-and-qa.md#运行校验器示例)覆盖各显式规则。新增规则时同步检查[规则目录](../../src/validation/catalog.rs)、[可运行示例](../../tests/fixtures/standard_project/Validators.toml)和[校验器集成测试](../../tests/cli_integration/validators.rs)。

## 9.5 通用配置约定

所有新增 built-in validators 都复用现有公共字段：

```toml
[[tables.fields.validators]]
kind = "regex"
name = "item_id_snake_case"
severity = "error"
message = "item id must be lowercase snake_case"
export_when = { any = ["client"] }
pattern = "^[a-z0-9_]+$"
```

公共约定：

- `kind`：validator 类型。
- `name`：可选稳定标识，推荐用于 group/table validator，便于诊断和测试断言。
- `desc`：规则说明。
- `severity`：`error` / `warning`。
- `message`：用户自定义诊断消息；未提供时使用内置默认文案。
- `export_when`：控制 validator 在哪些 target tags 下执行。

专属参数约定：

- field validator 放在 `[[tables.fields.validators]]`；
- record/table validator 放在 `[[tables.validators]]`；
- 参数名优先使用直观短名，例如 `field`、`group_by`、`order_by`、`equals`；
- 同一 validator 内，字段引用统一使用 field path 字符串，不引入额外路径语言。

### 数值精度与转换

`range` 和 `sum` 保留 TOML 整数参数的 i64 精度。与浮点边界比较时按已解析的有限 f64 值比较，保留整数的全部有效位。需要精确表达大整数的参数请使用整数字面量，带小数点或指数的 TOML 数值在读取时已按 f64 舍入。浮点区间、向量、颜色和浮点加权求和使用 f64，无法无损转换的整数参数会触发配置错误。普通字段比较和区间端点仍要求类型匹配。

## 9.6 共享条件模型：`when`

`required_when` 不是唯一需要条件表达式的 validator。未来很多 record-level 规则也会复用条件判断，当前已使用一个**受限的行内条件模型**，供 `required_when` 和后续 built-in 共享。

### 9.6.1 叶子条件

首版建议支持：

```toml
when = { field = "type", equals = "active" }
```

可选叶子操作：

| 字段 | 含义 |
| --- | --- |
| `field` | 参与判断的 field path。 |
| `equals` | 等于某个字面值。 |
| `not_equals` | 不等于某个字面值。 |
| `in` | 值在给定列表中。 |
| `not_in` | 值不在给定列表中。 |
| `is_empty` | 字段为空或缺失。 |
| `not_empty` | 字段非空。 |

约束：

- 同一个叶子条件只允许声明一种比较操作；
- `equals` / `not_equals` / `in` / `not_in` 的字面值类型必须与字段类型兼容；
- `field` 可以引用 support field；
- 不支持任意函数调用。

### 9.6.2 组合条件

建议支持轻量布尔组合：

```toml
when = { all = [
    { field = "type", equals = "active" },
    { field = "enabled", equals = true }
  ] }
```

支持字段：

- `all`：全部满足；
- `any`：任意满足；
- `none`：全部不满足。

组合规则：

- 叶子条件和组合条件不能在同一层混用；
- 允许递归嵌套，但不引入脚本语言；
- compile 阶段要检测空组合、未知字段、类型不兼容。

## 9.7 `regex` validator

### 9.7.1 定位

- **scope**：`Field`
- **典型用途**：资源 key、文本 key、逻辑 ID、配置名称、外部系统对接 key。

### 9.7.2 Canonical 配置

```toml
[[tables.fields.validators]]
kind = "regex"
pattern = "^[a-z0-9_]+$"
```

可带自定义消息：

```toml
[[tables.fields.validators]]
kind = "regex"
pattern = "^[A-Z][A-Za-z0-9_]*$"
message = "skill class name must use UpperCamelCase"
```

### 9.7.3 参数

`pattern` 使用 Rust regex 语法。`allow_empty` 默认跳过空白值，字段必填检查仍独立生效。参数与示例见 `config-forge validators describe regex`。

### 9.7.4 支持类型

首版建议支持：

- `string`
- `text`
- `asset`
- enum 的 raw string 表示

不支持：

- `int` / `float` / `bool`
- `struct`
- `list<T>`

### 9.7.5 执行规则

- 空值且允许跳过时，不报错；
- `full` 模式下，执行语义等价于“整串匹配”；
- `search` 模式用于检查“必须包含某段模式”的场景，但不应作为默认；
- compile 阶段必须预编译 regex；
- invalid regex 是配置错误，不是数据错误。

### 9.7.6 诊断

推荐 code：`validator.regex_mismatch`

诊断应包含：

- table
- field_path
- record_key
- validator name/kind
- pattern
- value

## 9.8 `string_length` validator

### 9.8.1 定位

- **scope**：`Field`
- **典型用途**：UI 文本、昵称、道具名、描述字段长度限制。

### 9.8.2 Canonical 配置

```toml
[[tables.fields.validators]]
kind = "string_length"
max = 32
```

或：

```toml
[[tables.fields.validators]]
kind = "string_length"
min = 1
max = 64
unit = "unicode_scalar"
```

### 9.8.3 参数

至少设置一项长度限制。`exact` 与 `min`、`max` 互斥。`allow_empty` 默认跳过空白值，`trim_before_count` 控制计数前是否裁掉首尾空白。参数与示例见 `config-forge validators describe string_length`。

### 9.8.4 长度单位选择

首版建议：

- 默认用 `unicode_scalar`，即 Unicode scalar value 数量；
- 不默认用 grapheme cluster，因为它需要更重的文本语义依赖，且跨语言运行时一致性更难保障；
- 如确实有包体、协议或存档长度限制，可用 `utf8_bytes`。

这意味着：

- `string_length` 主要用于**配置层稳定校验**；
- 如果项目需要严格面向“用户感知字符数”的 UI 规则，可在后续扩展 `grapheme_cluster`，但不属于当前能力。

### 9.8.5 支持类型

首版建议仅支持：

- `string`
- `text`
- `asset`

### 9.8.6 诊断

推荐 code：

- `validator.string_too_short`
- `validator.string_too_long`
- `validator.string_length_mismatch`

## 9.9 `sum` validator

### 9.9.1 定位

- **scope**：`Table`
- **典型用途**：抽卡池、掉落池、随机事件、AI 权重、概率分布。

### 9.9.2 Canonical 配置

```toml
[[tables.validators]]
kind = "sum"
field = "weight"
group_by = ["pool_id"]
equals = 10000
```

也允许范围式：

```toml
[[tables.validators]]
kind = "sum"
field = "probability"
group_by = ["pool_id", "region"]
min = 0.999
max = 1.001
epsilon = 0.000001
```

### 9.9.3 参数

省略分组时整表为一组。`epsilon` 控制浮点比较容差，`skip_empty` 控制是否跳过空值。参数与示例见 `config-forge validators describe sum`。

约束：

- `equals` 与 `min`/`max` 可二选一；
- `equals` 与 `min`/`max` 同时存在时，`equals` 优先视为非法配置，避免歧义；
- `group_by` 可以引用 support fields。

### 9.9.4 支持类型

- `field` 必须是 `int` 或 `float`；
- `group_by` 字段必须是可稳定转字符串 key 的标量类型；
- 不支持 `struct` / `list<T>` 分组键；
- 不支持多字段求和表达式，如 `weight * rate`。

### 9.9.5 执行规则

- 只遍历当前 target visible rows；
- 先按 `group_by` 构造稳定 group key；
- 再把 `field` 的 normalized numeric value 累加；
- `skip_empty = false` 时，空值由 sum validator 直接报错，不静默按 0 处理；
- 整数按可见行顺序执行 i64 检查加法，任意中间结果越界均报错。浮点累加要求结果有限；
- 总和与边界均为整数时精确比较。任一为浮点时，允许绝对误差 `epsilon`，默认零；
- 空值、解析错误或溢出定位到当前单元格。该组继续收集输入问题，跳过总和比较，其他组独立校验。只有分组总和不符合要求时才关联整组记录；
- diagnostics 必须包含 group key，便于定位某个 pool。

### 9.9.6 为什么不命名为 `weight_sum`

首版更建议统一命名为 `sum`：

- 规则本质是聚合求和，不只适用于权重；
- 抽卡概率、AI 分数、经济参数都可以复用；
- `weight_sum` 可以保留为未来 alias，但 canonical name 建议仍是 `sum`。

### 9.9.7 诊断

推荐 code：

- `CF_VALIDATION_SUM_INPUT`（空值或运算溢出，已有类型错误沿用原诊断）
- `validator.sum_mismatch`
- `validator.sum_too_small`
- `validator.sum_too_large`

## 9.10 `monotonic` validator

### 9.10.1 定位

- **scope**：`Table`
- **典型用途**：等级经验、养成曲线、关卡难度、技能升级消耗。

### 9.10.2 Canonical 配置

```toml
[[tables.validators]]
kind = "monotonic"
field = "exp"
group_by = ["class_id"]
order_by = "level"
direction = "increasing"
strict = true
```

### 9.10.3 参数

省略分组时整表为一组。方向默认递增，降序检查使用 `direction = "decreasing"`。参数与示例见 `config-forge validators describe monotonic`。

### 9.10.4 支持类型

- `field`：首版建议支持 `int`、`float`、`string`、`text`、`asset`、enum；
- `order_by`：首版建议支持能稳定排序的标量类型；
- 最常见场景仍是 `order_by = int`、`field = int/float`。

### 9.10.5 执行规则

- 先按 `group_by` 分组；
- 再按 `order_by` 做稳定排序；
- 若同组中出现重复 `order_by` 且 `skip_equal_order_key = false`，应报配置/数据错误，因为单调顺序不唯一；
- `strict = true` 时：
  - `increasing` 要求后值 `>` 前值；
  - `decreasing` 要求后值 `<` 前值；
- `strict = false` 时：
  - `increasing` 要求后值 `>=` 前值；
  - `decreasing` 要求后值 `<=` 前值。

### 9.10.6 为什么默认 `strict = true`

游戏成长曲线的大多数实际需求是“不能倒退，且通常必须递增”。默认 `strict = true` 更能尽早发现配置异常；如果业务确实允许平级平台期，应显式写 `strict = false`。

### 9.10.7 诊断

推荐 code：

- `validator.monotonic_violation`
- `validator.monotonic_duplicate_order_key`

诊断应包含：

- group key
- 当前 row 与前一 row 的 order/value
- direction
- strict

## 9.11 `required_when` validator

### 9.11.1 定位

- **scope**：`Record`
- **典型用途**：
  - `type = active` 时必须填 `skill_id`；
  - `type = shop_item` 时必须填 `price`；
  - `type = quest` 时必须填 `unlock_condition`。

### 9.11.2 Canonical 配置

```toml
[[tables.validators]]
kind = "required_when"
field = "skill_id"
when = { field = "type", equals = "active" }
```

复合条件：

```toml
[[tables.validators]]
kind = "required_when"
field = "price"
when = { all = [
    { field = "type", equals = "shop_item" },
    { field = "currency_type", not_empty = true }
  ] }
```

### 9.11.3 参数

`field` 指定条件成立时必须填写的字段，`when` 采用[共享条件模型](#96-共享条件模型when)。参数与示例见 `config-forge validators describe required_when`。

### 9.11.4 执行规则

- 对当前 target visible rows 逐行执行；
- `when` 可读取 support fields；
- 若条件不满足，validator 不做任何要求；
- 若条件满足，则 `field` 必须存在且非空；
- 若 `field` 本身有 type/enum/range 等错误，这些错误仍应独立报告，不被 `required_when` 吞掉；
- 如果 `field` 在当前 target 被隐藏，但 validator 在该 target 仍 active，应视为配置错误，建议用户用 `export_when` 对齐 validator 与 field 可见性。

### 9.11.5 诊断

推荐 code：`validator.required_when_missing`

## 9.12 `compare` validator

### 9.12.1 定位

- **scope**：`Record`
- **典型用途**：
  - `min_level <= max_level`
  - `start_time < end_time`
  - `unlock_level >= recommend_level`

### 9.12.2 Canonical 配置

```toml
[[tables.validators]]
kind = "compare"
left = "min_level"
op = "<="
right = "max_level"
```

### 9.12.3 参数

`left` 和 `right` 均为字段引用，`op` 指定比较运算符。参数与示例见 `config-forge validators describe compare`。

### 9.12.4 支持类型

首版建议支持：

- `int`
- `float`
- `string`
- `text`
- `asset`
- enum

要求：

- 两侧必须类型兼容；
- `<` / `<=` / `>` / `>=` 只允许用于可稳定排序的类型；
- 若后续引入 datetime/builtin date 类型，可自然接入 compare。

### 9.12.5 执行规则

- 按 row 执行；
- 如果 `skip_if_either_empty = true` 且任一侧为空，则跳过；
- 如果 `skip_if_either_empty = false`，任一侧为空时报错；
- compare 不负责做复杂类型转换；它应复用字段本身的 normalized typed value。

### 9.12.6 诊断

推荐 code：

- `validator.compare_failed`
- `validator.compare_operand_missing`

## 9.13 `range` 的增强建议

range 当前支持边界和空值检查；后续扩展须保持以下规则：

1. 保持当前 `min` / `max` / `exclusive_min` / `exclusive_max` / `allow_empty` 设计。
2. 允许更清晰的默认消息模板，便于 QA 与用户定位。
3. 统一与其他 built-in validator 的 compile error 风格：
   - unknown param
   - invalid bound type
   - `min > max`
   - scope mismatch
4. 后续如确有强需求，再讨论：
   - `multiple_of`
   - `non_zero`
   - 百分比/概率专用 alias

不建议把这些增强拆成新的 validator 名称，避免用户面对多个高度重叠的 numeric validators。

## 9.14 诊断与可测试性要求

新增 built-in validators 必须满足：

### 9.14.1 稳定诊断 code

建议统一前缀：

- `validator.regex_*`
- `validator.string_*`
- `validator.sum_*`
- `validator.monotonic_*`
- `validator.required_when_*`
- `validator.compare_*`

### 9.14.2 诊断内容

至少包含：

- `table`
- `field_path` 或相关 fields
- `record_key`（field/record validator）
- `group_key`（group/table validator）
- `validator kind`
- `validator name`（若提供）
- `target`
- 相关 value / expected / actual

### 9.14.3 确定性

- group_by 输出顺序必须稳定；
- monotonic 的组内排序必须稳定；
- 并行执行不能改变 report 顺序；
- diagnostics 中的“前一条记录”必须按稳定排序语义确定，而不是按线程完成顺序决定。

## 9.15 测试关注点

### 9.15.1 `regex`

- pattern 合法/非法；
- full/search 模式差异；
- empty + allow_empty；
- string/text/asset/enum 支持与非支持类型拒绝。

### 9.15.2 `string_length`

- `min` / `max` / `exact`；
- `unicode_scalar` 与 `utf8_bytes`；
- `trim_before_count`；
- 中文、emoji、组合字符边界样例。

### 9.15.3 `sum`

- 空 group_by 与多字段 group_by；
- int 精确比较；
- float + epsilon；
- hidden support field 分组；
- row_export 过滤后分组结果变化。

### 9.15.4 `monotonic`

- increasing/decreasing；
- strict / non-strict；
- duplicate order key；
- target 过滤后序列变化。

### 9.15.5 `required_when`

- 简单叶子条件；
- `all` / `any` / `none`；
- hidden support field；
- target 中 field hidden 但 validator active 的配置错误。

### 9.15.6 `compare`

- 数值比较；
- 字符串/enum 比较；
- 空值处理；
- 类型不兼容错误。

## 9.16 当前决策与后续边界

- 配置标识使用 `kind`；当前不提供 `type` 或 `weight_sum` alias。
- `string_length` 默认采用 `unicode_scalar`，`monotonic.strict` 默认为 `true`。
- record/table validator 可以显式引用 hidden support fields，但不改变导出可见性。
- `compare` 当前比较 field-vs-field；literal operand、grapheme 长度和跨表聚合均为未来扩展，需独立定义配置和测试契约。

## 9.17 策划增强校验

**已接入四种关系图规则、反向查询、普通 Struct 子字段、列表、字段组合、连续性、时间与区间、占位符、跨表比较和加权求和校验。** 以下 TOML 是配置片段，需补齐表、字段和主索引声明。所有规则显式启用，沿用公共参数、严重度和报告机制。已有项目不自动开启图检查。

### 9.17.1 先选择业务关系

Schema 图展示表之间允许建立的关系。配方表引用自身很常见，只有沿实际配方逐行追踪，才能判断某个产品是否最终依赖自己。每条规则只选同一业务含义的命名 FK，避免把配方、图鉴跳转和奖励引用混在一起。

假设每个物品一行，主索引为 `by_id`，`ingredient_ids` 是材料 ID 列表。原材料允许空列表。

```toml
[[tables.foreign_keys]]
name = "ingredients"
fields = ["ingredient_ids"]
target_table = "items"
target_index = "by_id"
allow_empty = true

[[tables.validators]]
kind = "no_cycle"
relations = ["ingredients"]

[[tables.validators]]
kind = "max_depth"
relations = ["ingredients"]
max = 5

[[tables.validators]]
kind = "reachable"
relations = ["ingredients"]
roots = [30, 40]
direction = "forward"

[[tables.validators]]
kind = "no_isolated"
relations = ["ingredients"]
severity = "warning"
```

以上四条可独立启用。示例从成品 30、40 出发寻找所需材料。若从原材料出发找能沿引用链到达的成品，改用 `direction = "reverse"` 并换成原材料的主键。根列表不可重复，默认方向为正向。按 FK 原始键匹配，带前导零的键请用字符串保留原文。

按产品指向材料建边。若木材需要木板、木板需要木箱、木箱又需要木材，三条 FK 都能命中。报告应给出一条可复查的闭环，例如：

```text
items.csv 第 8 行 ingredient_ids[0] · 木材(10) → 木板(20) → 木箱(30) → 木材(10)
关联位置：第 12 行 ingredient_ids[1]、第 19 行 ingredient_ids[0]
请核对这三份配方中的材料 ID。
```

以上为理想展示示例。当前输出记录键闭环（如 `10 → 20 → 30 → 10`）和相关行位置，暂不拼接显示名。若每行代表一条“产品 ID、材料 ID”明细，两列都引用物品表，后续需显式选择起点 FK 和终点 FK，投影成物品间的边。首版拒绝这种配置，避免把明细行当成产品。

| 能力 | 判定和输出 |
| --- | --- |
| `no_cycle` | 单点自环或包含多个节点的强连通分量均失败。每个有环分量报告一条真实闭环，共享材料和重复边本身不成环。 |
| `reachable` | 必填非空 `roots`，首版使用单列主键值。沿 `direction = "forward"` 从所有根取可达并集，根自身计入。检查从初始科技可解锁的节点时，若边指向前置科技，使用 `reverse`。根不存在时报根错误，停止该次遍历。 |
| `no_isolated` | 入度与出度同时为零才失败，叶子和有出边的根合法。自环由环规则处理。 |
| `max_depth` | 对全图计算最长依赖链的边数，叶子为 0。严格大于非负整数 `max` 才失败，附最长路径。有环时报告无法计算及闭环，与同图的环错误去重。 |
| 反向引用查询 | 输入表和记录键，列出直接引用者、FK、字段、元素下标及来源。默认只读，无引用返回空列表，不触发导出失败。 |

四条校验规则限定 CollectionTable 主键和本表自引用 FK，可选多条，目标均为该主索引。多列键按索引顺序匹配，列表沿用单列 FK 限制。跨表图后续显式声明参与表与有向关系，节点身份始终包含表。可达性只说明存在路径，无法证明所有前置条件均满足或材料可实际生产。

同一组关系在当前目标内共享图数据。若主键不唯一、依赖字段解析失败或有悬空引用，保留基础错误与可证明的环，跳过依赖完整图的三项结论。规则启用时对应 FK 也必须可见。多个规则遇到相同的环时，优先保留错误级别的诊断，同级优先保留 `no_cycle`。

反查命令 [config-forge refs](06-export-cli.md#69-反向引用查询) 支持跨表直接引用，不要求事先配置上述规则。

### 9.17.2 列表、字段组合和连续性校验

以下规则使用当前视图中完成默认值处理的类型化值。缺失的可选操作数跳过，必填交给 required。显式空列表长度为 0。字段组规则单独判断有无值，解析失败不得当成空值。非法参数、未知字段、类型不兼容在编译时拒绝。

| 规则与位置 | 建议参数与判定 |
| --- | --- |
| `unique_within_list` · 字段 | 每行独立检查标量列表或按 `by` 指定的结构体成员去重，按类型化键相等判断，报告首次和重复下标。例如整数列表的 `007` 与 `7` 等价，字符串列表保留原文。 |
| `list_length` · 字段 | `min`、`max` 至少一个，非负整数闭区间，按实际元素数计，保留重复项。 |
| `mutually_exclusive` · 记录 | `fields` 至少两个不同字段，已填数量 ≤ 1。缺失、空串、空列表算未填，0、false 和非空默认值算已填。 |
| `at_least_one` · 记录 | 同一计数规则，已填数量 ≥ 1。 |
| `exactly_one` · 记录 | 同一计数规则，已填数量必须为 1。 |
| `continuous` · 表 | 按可选 `group_by` 分组，整数 `field` 升序，相邻差必须等于正整数 `step`（默认 1）。可指定 `start`、`end` 校验首尾。重复值单报，缺段报告相邻行和期望值。空组不推断缺失等级。 |

以下是独立的声明片段。前两条紧跟 `ids` 列表字段，也可以写在普通 Struct 的列表子字段下。每个重复元素关联到首次出现的下标，展开列和 JSON 单元格均保留逻辑路径。

```toml
[[tables.fields.validators]]
kind = "unique_within_list"

[[tables.fields.validators]]
kind = "list_length"
min = 1
max = 10
```

例如奖励行在物品列表和金币之间二选一。将 kind 改成 `mutually_exclusive` 可允许两项都空，改成 `at_least_one` 可允许同时填写。

```toml
[[tables.validators]]
kind = "exactly_one"
fields = ["ids", "coins"]
when = { field = "enabled", equals = true }
message = "启用奖励时请在物品和金币中选择一项"
```

三种字段组合规则共用可选 `when`。只含空白的字符串算空。显式提供的对象按解析结果是否存在计数。操作数解析失败时保留原始错误，跳过该行组合判断。

```toml
[[tables.validators]]
kind = "continuous"
field = "level"
group_by = ["hero_id"]
start = 1
end = 60
step = 1
```

等级无需按文件顺序排列。若同时指定两端，终点必须能从起点按步长到达。缺失的可选等级跳过，等级解析失败的组不推断缺口，其他组继续检查。若每行都必须填写等级，给字段设置 `required = true`。

所有规则仅检查当前视图的行。列表字段隐藏时跳过。字段组合的 `fields` 和连续性的 `field` 必须是当前目标可见的顶层字段，隐藏时应通过 `export_when` 同步关闭规则，否则报配置错误。`when` 和 `group_by` 可引用隐藏辅助字段。六条规则均支持 `name`、`message` 和 `severity`，自定义消息不覆盖结构化实际值、期望值和关联位置。

### 9.17.3 Struct 子字段

```toml
# 在已声明的 Reward.count 字段下
[[structs.fields.validators]]
kind = "range"
min = 1
```

当前支持 9.4 中的所有 Field 规则。在普通 Struct 定义上声明字段规则，所有使用该类型的实例共享约束。分别报告 `first_reward.count` 和 `bonus_reward.count`。可选父对象缺失时跳过整棵子树，父对象存在但子字段缺失时沿用子字段的 required/default。JSON 单元格定位到原格并附逻辑路径，展开列定位到具体列。兄弟字段可通过完整路径比较，[结构体列表](04-meta-model.md#结构体列表)中的字段规则逐元素执行，例如 `costs[1].amount`。

结构体列表上的 `unique_within_list` 必须用 `by` 指定一个相对标量路径或非空、无重复路径的数组，可穿过普通结构体。组合键逐分量比较，任一成员缺失时跳过该元素，默认值参与去重。报告定位重复项的首个键，关联首次出现的位置及双方的其他键。每个列表实例单独计数，标量列表不接受 `by`。

表级 `sum` 可指定 `field="pools[].drops[].weight"`。按最内层列表独立汇总每条记录，禁止同时设置 `group_by`。缺失列表跳过，显式空列表合计为 0。缺失成员按 `skip_empty` 处理，默认报告输入错误并停止该组的总额判定。复用 `equals` 或 `min` / `max`、`epsilon` 和溢出检查。见[掉落组合与权重](09b-validator-recipes.md#掉落组合与权重)。

表级 `compare` 的默认模式和 `required_when` 可用 `[]` 逐元素引用标量成员。所有参与字段（含 `all`、`any`、`none` 内的条件）到最内层 `[]` 为止的前缀必须完全相同。禁止跨列表配对或混入行字段。空列表不产生检查，当前目标隐藏的成员不参与检查。比较失败定位左值并关联右值。三条规则的 `{index}` 是最内层第几项，从 1 开始，`{field}` 保留从 0 开始的完整路径。见[奖励示例](09b-validator-recipes.md#奖励列表成员校验)。

### 9.17.4 交付顺序

1. 已接入 `no_cycle` 和 Struct 子字段规则。用自环、三节点环、菱形依赖、重复使用同一 Struct 和 target 隐藏字段做验收。
2. 已接入列表、互斥、至少一个、恰好一个和连续性规则。共享关系图已支持深度、孤立、可达与反向引用查询。
3. 已接入时间与区间规则。
4. 已接入占位符、跨表比较与加权求和，见 9.19。

实现与测试见 [Validation 模块](../Implementation/06-validation-module-detail-design.md#68-共享关系图)。

## 9.18 时间与区间校验

全部声明在 `[[tables.validators]]`，`start` 和 `end` 指向同表两个不同的同型标量字段。按当前 target 的可见行检查。

| 规则 | 用途 | 默认模式 |
| --- | --- | --- |
| `date_range` | 逐行要求开始时刻早于结束时刻 | `datetime` |
| `no_overlap` | 检查组内重叠，关联此前结束最晚的冲突行 | `numeric` |
| `no_gap` | 合并重叠区间后检查内部空档 | `numeric` |
| `interval_coverage` | 检查每组是否覆盖指定范围，必填 `min`、`max`，包括首尾缺口，允许超出范围 | `numeric` |

活动按渠道排期，允许前一场结束时下一场立即开始。

```toml
[[tables.validators]]
kind = "date_range"
start = "begin_at"
end = "end_at"

[[tables.validators]]
kind = "no_overlap"
start = "begin_at"
end = "end_at"
mode = "datetime"
group_by = ["channel"]
```

排行榜要求前 100 名都有奖励，每个名次只能属于一档。

```toml
[[tables.validators]]
kind = "interval_coverage"
start = "first_rank"
end = "last_rank"
bounds = "closed"
min = 1
max = 100
group_by = ["season"]

[[tables.validators]]
kind = "no_overlap"
start = "first_rank"
end = "last_rank"
bounds = "closed"
group_by = ["season"]
```

- `mode = "datetime"` 使用带时区的 RFC 3339 字符串，如 `2026-12-16T08:00:00+08:00`。日期与时间用 T 或 t 分隔，小数秒最多 9 位。按绝对时刻比较。覆盖范围中的时间也要加引号。
- `unix_seconds` 和 `unix_millis` 使用整数秒或毫秒，显式指定单位，范围参数同单位。`numeric` 使用整数或有限浮点数，浮点比较无容差。`date_range` 只接受时间模式。
- 三条表规则可选 `group_by`，默认全表一组。默认 `bounds = "left_closed"` 表示 [start, end)，要求 start < end。`closed` 表示 [start, end]，允许单点，两段共用端点算重叠。覆盖范围沿用相同边界。仅整数数值按离散名次处理，闭区间 [1,10] 和 [11,20] 连续。浮点和时间模式在两者之间有空档。
- 只检查内部空档时用 `no_gap` 即可。已知范围时用 `interval_coverage`，两者同时启用会各自报告内部缺口。空表未分组时整个要求范围缺失，分组时只检查实际出现的组。
- 两端都空时跳过该行，只填一端时报错。相同字段和模式的无效端点按行合并诊断，优先保留错误，同级优先 `date_range`。含无效区间的组暂停缺口和覆盖检查，仍检查有效行之间的重叠。修复后应重新执行校验。

## 9.19 占位符、跨表比较与加权求和

以下片段分别加入对应表。三条规则均支持 `name`、`severity`、`message` 和 `export_when`。只检查当前目标可见行。启用规则时，参与比较或求和的字段及选用的 FK 必须可见。用 `export_when` 让规则和字段同时生效，例如仅在客户端检查译文。

### 9.19.1 同行译文占位符

```toml
[[tables.validators]]
kind = "placeholder"
source = "zh_cn"
translations = ["en_us", "ja_jp"]
```

原文与至少一个译文必须是互不重复的 `string` 或 `text` 字段。逐列比较名称及出现次数，允许换序，区分大小写。标识符匹配 `[A-Za-z_][A-Za-z0-9_]*` 或纯 ASCII 数字，`{0}` 与 `{00}` 分别计数。用 `{{`、`}}` 表示字面花括号。

- 原文 `获得 {count} 个 {item}`，译文 `{item} × {count}` 合法。若写成 `{Count}`，报告缺少 count、多出 Count。
- 空文本含零个占位符。需要非空译文时另设 `required = true`。原文语法错误只报一次，译文错误关联原文列。语法位置按从零开始的 UTF-8 字节偏移报告。
- 首版只处理表内列。ICU、printf、外部翻译文件不在解析范围内。

### 9.19.2 沿外键比较字段

```toml
[[tables.validators]]
kind = "cross_table_compare"
relation = "item"
left = "purchase_limit"
op = "<="
right = "max_stack"
```

`relation` 填当前表声明的 FK 名。例如商品的 item 指向道具表，检查商品购买上限是否超过对应道具的堆叠上限。支持单列或复合键连接到唯一索引，拒绝列表引用。两侧沿用 `compare` 的可比较标量类型与运算符 `==`、`!=`、`<`、`<=`、`>`、`>=`。

空引用按 FK 的 `allow_empty` 处理。未命中或目标键重复时由 FK 或索引校验报告。命中后任一参与比较的字段为空时默认跳过，配置 `skip_if_either_empty = false` 可使其失败。失败时主位置指向左列，关联位置指向目标行右列。

### 9.19.3 分组加权求和

```toml
[[tables.validators]]
kind = "weighted_sum"
value = "amount"
weight = "weight"
equals = 340
group_by = ["pool_id"]
tolerance = 0
```

每组检查 `abs(Σ(value × weight) - equals) <= tolerance`。例如 2 × 30 + 4 × 70 = 340。只检查权重总和是否为 100 时使用 `sum`。加权求和不除以总权重。

- 两列均须填写，权重非负。可用隐藏辅助列分组，省略 `group_by` 时全表一组，仅检查有可见行的组。
- `equals` 必填，容差非负，默认 0。两列均为整数时，目标和容差也用整数，乘法和累加都检查 i64 溢出。
- 有浮点列时按可见行顺序以 f64 计算，拒绝非有限数。整数操作数必须能无损转换为 f64。乘加运算仍有浮点舍入，金额等精确计算建议使用整数。输入或运算异常时定位问题行，跳过该组总和比较。

## 9.20 Fragment 与整数算术

内联 Fragment 在字段下声明规则。复用 Struct 时把相同规则写在 `[[structs.fields.validators]]`，每个激活实例独立执行。下面的示例假设当前 Fragment 是 `upgrade`，材料必须是可堆叠的非装备道具。

```toml
[[tables.fragments.fields]]
name = "material_id"
type = "int"
required = true

[[tables.fragments.fields.validators]]
kind = "foreign_key"
target_table = "items"
requires = ["stack"]
excludes = ["equipment"]
target_when = { field = "enabled", equals = true }
```

- 只检查引用是否存在时，直接在字段上写 `foreign_key = { target_table = "items" }` 即可。两种形式选用一种。省略 `target_index` 使用主索引，索引必须唯一且仅含一个与源同类型的标量字段。默认仅非必填字段允许空引用，可用 `allow_empty` 覆盖。
- `requires` 要求目标行激活列出的全部 Fragment，`excludes` 禁止其中任何一个激活。`target_when` 对目标行的普通字段使用 9.6 的条件语法。三个参数均可省略，同时配置时必须全部满足。引用仅查找当前目标可见行。结构体成员的运行时索引查询只按键查找，不重复执行目标业务条件。对于 `cases`，六个后端在同一元素上读取必填判别字段，按整数、区分大小写的字符串或枚举值选择唯一分支。查询只访问选定分支的目标仓库和索引。返回类型和示例见[条件分派查询](../Guides/runtime-integration.md#按元素类型查询不同的目标表)。
- 在当前表上用 `fragment_presence` 约束同一行的组合。触发 Fragment 可见且激活时才检查依赖和互斥；至少配置一个非空列表。不可见的依赖或外键目标条件会报配置错误，可用规则的 `export_when` 限制适用目标。

```toml
[[tables.validators]]
kind = "fragment_presence"
fragment = "upgrade"
requires = ["equipment"]
excludes = ["stack"]

[[tables.validators]]
kind = "compare"
left = "equipment.min_value"
op = "<="
right = "equipment.max_value"
skip_if_either_empty = false

[[tables.validators]]
kind = "arithmetic"
fields = ["upgrade.growth", "upgrade.max_level"]
op = "product"
add_field = "equipment.base_durability"
min = 0
max = 4294967295
```

最后一条验证基础耐久加上每级成长乘以最高等级的结果能否存入 u32。`fields` 至少包含两个整数路径，按顺序求和（默认 `sum`）、连乘（`product`）或逐项相减（`difference`），最后加上可选的 `add_field`。至少指定一个含边界的整数上下限。中间运算使用受检 i128，溢出和缺少整数均报错。比较与算术跳过未激活或不可见的 Fragment 及缺失的父对象。

## 9.21 列表校验与关系规则

具体配置以 [P0 与 P1 详细设计](09a-validator-extensions.md) 为准。下表的 edge_compare 表示业务需求，由 cross_table_compare 扩展承接。P0 已实现，另可使用 `compare.mode = "pairwise"` 逐项比较。P1 已实现，集合使用 `compare.mode = "set"`，每组条数使用 `group_count`，首尾行筛选使用 `range.position`，类型分派使用 `foreign_key.cases`。所有比较限定在当前 target 的可见数据内。

| 优先级 | 候选规则 | 验收边界 |
| --- | --- | --- |
| P0 | `same_length` | 同行两列以上列表按元素数比较。商品、原价、现价长度为 2/2/1 时一次列出所有长度。全空通过，非空要求用 `list_length`。 |
| P0 | `list_contains` | 以同行标量为查找值，支持要求包含或禁止包含。套装禁止直接包含自身，允许两个不同套装互引。需要禁止间接环时另用 `no_cycle`。 |
| P0 | `unique_across_lists` | 以物品分组，展开区服列表检查每个区服只出现一次，报告双方行号和元素位置。允许不同物品复用区服。空列表可显式映射为组内唯一的默认项，与专属项共存。 |
| P1 | `symmetric_relation` | 在同一场次内，A 排斥 B 且 B 有配置时要求 B 排斥 A。区分非法枚举与合法但未开放的节点。每对只报一次。 |
| P1 | `edge_compare` | 仅沿指定关系比较端点字段。互斥事件优先级必须不同，无边的事件可同优先级。分组键参与定位目标。 |
| P1 | 分组末行条件 | 按组内显式排序键定位末行，供范围规则使用。非满级经验大于零，满级允许零。单行即末行，空表跳过，排序键冲突先报错。等级连续性独立校验。 |

列表解析失败时保留原始错误，跳过依赖该值的推断。跨行冲突应能从报告定位双方。用独立小型夹具验证，覆盖不同 target 下关系可见性变化。涉及运行时裁决顺序、奖励来源传播等项目算法，保留项目检查器，优先评估如何将其诊断合入报告。

### 结构体列表的复合外键

建议用 [`[[structs.foreign_keys]]`](../Guides/runtime-integration.md#用同一元素的多个成员查询复合索引) 声明复合关系。需要自定义报告时也可在第一个成员上使用 `foreign_key` 校验器，按顺序列出同一结构体的直接成员。以下示例紧接在 `required_class_id` 字段下。两种方式任选其一。

```toml
[[structs.fields.validators]]
kind = "foreign_key"
name = "class_level"
fields = ["required_class_id", "required_level"]
target_table = "class_levels"
target_index = "by_class_level"
allow_empty = true
report = { hint = "请核对 {field} 所在消耗项的职业和等级组合 {actual}，确保职业等级表存在该记录。" }
```

`fields` 至少包含两个不同的标量字段，第一项必须是当前成员。以最内层列表元素为单位，按位置和类型匹配一个唯一索引。部分键缺失时定位首个空成员，完整键未命中时定位第一项，其他键列为关联位置。查询参数使用有序元组，报告的逗号分隔文本仅用于显示。需要按条件选择目标时，在首个成员下声明以下校验器。它与[结构体级写法](../Guides/runtime-integration.md#按条件选择目标复合索引)二选一。各分支共享 `fields`。

```toml
# 放在 origin_id 的 [[structs.fields]] 定义下
[[structs.fields.validators]]
kind = "foreign_key"
name = "origin"
fields = ["origin_id", "origin_step"]
discriminator = "origin_kind"
allow_empty = true
cases = [
  { value = 1, target_table = "class_levels", target_index = "by_class_level" },
  { value = 2, target_table = "loot_pools", target_index = "by_pool_entry" },
]
report = { hint = "核对 {field} 所在元素的来源类型、编号和阶段，确认三者对应同一条目标记录。" }
```
