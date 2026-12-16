# 07. 用户手册与 QA 输入

## 7.1 最小用户工作流

### 1. 编写数据表

此示例不预留第 2 行说明，因此下方显式设置 data_start_row = 2。

`Data/items.csv`：

```csv
id,name,icon,export_tags,exclude_tags
1001,Iron Sword,assets/icons/iron_sword.png,,
9001,Debug Sword,assets/icons/debug_sword.png,debug,shipping
```

### 2. 编写 Meta

`Meta/items.toml`：

```toml
[[asset_kinds]]
name = "texture"
search_paths = ["game"]
extensions = [".png"]
path_style = "relative"
extension_policy = "required"

[[tables]]
name = "items"
kind = "collection"
desc = "所有可获得物品的基础配置。"
source = { provider = "csv", path = "items.csv", data_start_row = 2 }
primary_index = "by_id"

[[tables.fields]]
name = "id"
type = "int"
required = true
desc = "物品唯一 ID。"

[[tables.fields]]
name = "name"
type = "text"
required = true
desc = "物品展示名称。"

[[tables.fields]]
name = "icon"
type = "asset"
asset_kind = "texture"
required = true
desc = "物品图标资源路径。"

[[tables.fields]]
name = "export_tags"
type = "string"
export = false
desc = "行级导出要求的 target tags，逗号分隔；空值表示所有 target。"

[[tables.fields]]
name = "exclude_tags"
type = "string"
export = false
desc = "命中这些 target tags 时排除该行，逗号分隔。"

[tables.row_export]
required_tags_field = "export_tags"
excluded_tags_field = "exclude_tags"
match = "any"

[[tables.indexes]]
name = "by_id"
fields = ["id"]
unique = true
primary = true

```

### 3. 编写 Project Config

`ConfigForge.toml`：

```toml
imports = ["Meta/items.toml"]

[project]
name = "sample"
input = "Data"

[assets]
require_existing = true

[[assets.search_paths]]
name = "game"
root = "."
kind = "filesystem"

[[targets]]
name = "client_json_shipping"
tags = ["client", "shipping"]

[[targets.exports]]
output = "Generated/Data"
type = "json"

[[targets.exports]]
type = "typescript"
output = "Generated/Client"

```

在工程根目录放置示例引用的 assets/icons/iron_sword.png。该文件用于存在性校验；shipping 过滤的 Debug Sword 无需提供对应资源。

### 4. 校验与产物预览

先用 [doctor](06-export-cli.md#68-项目环境检查) 核对导入的 Meta、目标可见的数据源和输出目录。若还要检查生成代码的工具链，省略 `--scope export`。预检不读取数据行，仍需执行下一步验证。

```bash
config-forge doctor --project ConfigForge.toml --target client_json_shipping --scope export
```

`--dry-run` 仍执行生成和序列化，但不写产物，也不写报告文件：

```bash
config-forge --project ConfigForge.toml --target client_json_shipping --dry-run
```

### 5. 导出

```bash
config-forge --project ConfigForge.toml --target client_json_shipping
```

预期：

- `Debug Sword` 因 `exclude_tags = "shipping"` 被 shipping target 排除。
- `export_tags` / `exclude_tags` 字段不进入 runtime data。
- debug sword 的 icon 不进入 asset manifest。

## 7.2 用户常见任务

### 添加新字段

1. 在 source 表格添加列。
2. 在 Meta 中添加 field。
3. 为 field 添加 `desc`，说明字段业务含义和使用限制。
4. 如旧数据未填写，配置 `default` 或保持 `required = false`。
5. 运行对应 target 的 `--dry-run` 构建。

### 添加描述

1. 在 enum、enum value、struct、struct field、table、field、fragment、index 等定义上添加 `desc`。
2. 生成目标语言代码或辅助文档，检查合并后的 MetaModel 描述是否被保留。
3. 运行目标构建检查生成代码中的注释是否符合目标语言风格。

### 添加索引

1. 在 CollectionTable 添加 `[[tables.indexes]]`。
2. 如果作为主索引，声明 `primary = true` 或 table-level `primary_index`。
3. 运行目标的 --dry-run 构建检查重复 key。

### 添加 override source

1. 在表中添加 `override_sources`。
2. CollectionTable 必须有 primary index，override source 行必须能提供完整 primary key，并且只能覆盖已存在的 base row。
3. ObjectTable override source 使用 `key,value` / `key,title,value` 布局，只能按 exact field path 覆盖 base materialized object 已存在的字段。
4. 后声明的 override source 覆盖先声明的结果；可用 `override_sources[].export_when` 绑定赛季、热修或灰度 tag。

### 添加 shipping 过滤

1. 在 collection 表中添加 `export_tags` / `exclude_tags` 等行级 tag 字段，并设置 `export = false`。
2. 添加 `[tables.row_export]`，通过 `required_tags_field` 和 `excluded_tags_field` 引用这些字段。
3. 在 target 中配置 `tags = ["client", "shipping"]` 等上下文。
4. 通过不同 target tags 验证行级过滤效果。

## 7.3 QA 测试维度

### 配置解析

- Project Config 不存在。
- Project Config 中 meta 路径不存在。
- import 路径不存在。
- import 循环。
- TOML / XML 语法错误。
- TOML 与 XML equivalent semantics。

### Source Provider

- CSV 正常读取。
- CSV 文件不存在。
- CSV header 缺失。
- CSV 重复 header。
- 空行、空列和未映射注释列不会进入 DataSet。
- XLSX 多 sheet 未指定 sheet。
- 远程 provider 缺少 auth_ref。

### Field Type

- int/float/bool/string 正常解析。
- required 缺失报错。
- default 补齐成功。
- default 类型错误报错。
- color channel byte / normalized 成功。
- color_channel = auto 报 Meta error。
- vector3 正常解析。
- datetime 缺 timezone policy 的错误场景。

### Multi-source

- 多 base sources 正常合并。
- base sources unique index 冲突。
- ObjectTable override field path 成功。
- ObjectTable base sources 重复 field path 报错。
- ObjectTable override field path 找不到 base target 报错。
- CollectionTable override 整行替换成功。
- override source 找不到 base row 报错。
- 后声明 override source 覆盖先声明结果。

### Index / Foreign Key

- unique index 无重复。
- unique index 重复报错。
- `primary_index` 指向不存在 index 报错。
- `primary = true` 多个 index 报错。
- FK 指向存在记录成功。
- required FK 缺失报 required error。
- optional FK 空值跳过。
- composite FK 部分为空报错。

### 运行校验器示例

[标准工程](../../tests/fixtures/standard_project/ConfigForge.toml) 保留原有运行时表集合。[校验器示例](../../tests/fixtures/standard_project/Validators.toml) 复用同一组 Meta 和数据，再导入 [showcase.toml](../../tests/fixtures/standard_project/meta/showcase.toml)。在仓库根目录执行以下命令。

```bash
cargo run -- --project tests/fixtures/standard_project/Validators.toml --target showcase --dry-run
```

去掉 `--dry-run` 可以生成 `out/showcase/data` 和 `out/showcase/reports/validation.html`。校验示例使用 client 标签。建议在副本中每次只改一项，检查失败报告后恢复原值。

| 示例 | 业务规则与验证方法 |
| --- | --- |
| class_levels | 按职业从 1 连续升级，正常增加 3 级可通过，只剩 3 级应失败 |
| quests、FixedReward | 主线任务需职业，前置不能成环。推荐等级随展示顺序不下降。固定奖励经验和金币非负，道具不重复且最多八项 |
| loot_pools、rarity_levels、game_rules | 掉落池内条目编号从 1 连续、权重总和 100。品质色为不透明 sRGB，逻辑网格各维度为正 |
| events | 同渠道排期无重叠、无空档，允许等价时区衔接。译文占位符匹配，至少一种奖励，优惠券和直减互斥 |
| rank_rewards | 前 100 名按整数闭区间分档，金币和道具二选一。把第三档起点 11 改为 12，检查缺失排名 11 |
| talents | 菱形前置图由 1 反向可达、深度至多 2，不能出现孤点或环。清空 3 的前置会使其不可达 |
| prize_pool | 30 × 2 + 70 × 4 = 340。结合权重总和 100，期望数量为 3.4。回收价不能高于关联道具的基础价 |

### 校验器目录回归

在无工程文件的空目录运行 [validators](06-export-cli.md#662-查询内置校验器)。检查默认列表顺序、作用域筛选、JSON 列表与详情一致性，以及 Markdown 示例。未知 kind 返回 1，非法 scope 返回 2。目录中不应产生新文件。

### 策划校验与关系图回归

配置示例见 [增强校验](09-builtin-validators.md#917-策划增强校验)。以下检查应在相同目标下分别使用单线程和多线程执行，比较 issues 的顺序、键、主位置与关联位置。

| 输入 | 验收条件 |
| --- | --- |
| 带偏移的起止时间表示同一时刻，或缺失时区 | `date_range` 报错，检查原始列及关联列 |
| 同组闭区间排名 1–10、10–20、25–100，要求覆盖 1–200 | `no_overlap` 关联前两行，`no_gap` 报 21–24，`interval_coverage` 另外报告 101–200 |
| 不同组排期重合，或同组左闭右开排期首尾相接 | 均允许。排除中间一行后重新检查目标下的缺口 |
| 原文含两个 `{n}`，译文含 `{N}`、`{n}` | 报缺一个 n、多一个 N，关联原文列。换序及双花括号转义合法 |
| 商品数量超过道具堆叠上限，另有一条外键缺失 | 比较失败关联道具表上限所在行和列。缺键行只报 FK 错误 |
| 数量 2、4，权重 30、70 | 组内加权和为 340。负权重、乘加溢出应定位到行，不再报告该组总数不符 |
| 整数列表 7、007、7 | `unique_within_list` 报两处重复，均关联下标 0。检查 JSON、展开列和 Struct 子列表。 |
| 可选列表缺失、空数组、长度刚好等于上下界 | `list_length` 跳过缺失值，空数组长度为 0，边界允许。 |
| 备选字段分别填 0、1、2 项 | `mutually_exclusive` 仅拒绝 2 项，`at_least_one` 仅拒绝 0 项，`exactly_one` 仅允许 1 项。数字零、false 和非空默认值计入，空白和空数组不计入。 |
| 同一英雄等级乱序、重复、过滤后缺级 | `continuous` 按组排序，检查首尾、步长和重复值，关联实际来源行。 |
| A→B、A→C、B→D、C→D，另有 E | `max_depth` 设为 2 时通过，设为 1 时给出两条边的路径。从 A 正向或 D 反向遍历均只有 E 不可达，孤立记录只有 E。 |
| 根缺失、悬空 FK、自环 | 根缺失时不批量报告不可达。悬空引用保留 FK 错误。环与深度规则共同启用时同一闭环只报一次。 |
| [反查](06-export-cli.md#69-反向引用查询) D | 返回 B、C 的来源；另测列表重复、复合键、跨表唯一索引、无引用与目标过滤。工程中不产生输出文件。 |

### Export Filtering

- shipping tag 排除 `exclude_tags` 包含 `shipping` 的行。
- debug target 导出 `export_tags` 包含 `debug` 的行。
- client/server target 分别只导出匹配对应 tag 的表、字段和行。
- `export = false` 字段不进入 runtime data，但可以被 `row_export` 显式引用。
- `row_export` 引用不存在字段时报错。
- 过滤后 collection validator 只检查剩余记录。

### 聚合 Data Exporter

- POT 只包含 ExportView 中 text。
- Asset manifest 只包含 ExportView 中 asset。
- 被 shipping filter 排除的记录不进入 POT / asset manifest。
- POT source reference 使用 source 表名和行列号。
- text 字段的额外注释列/行能进入 translator comments。
- 聚合 data exporter 输出路径冲突报错。

### Artifact Writer

- 默认 `temp-commit`。验证人工修改冲突、未变化文件时间戳、撤下旧产物、失败回滚和下次启动恢复。显式 `--write-mode direct` 会直接覆盖计划文件且不清理旧产物。
- `direct` 模式下按项目配置直接写目标路径；已有最终文件会被截断并覆盖。
- 路径冲突在任何写入前报错。
- 并行 artifact 生成不影响 manifest 稳定排序。

### CLI

- 构建或 dry-run 成功退出码 0。
- 构建或 dry-run 有 error 退出码 1。
- CLI 参数错误退出码 2。
- `--diagnostic-format json` 输出可解析 JSON。
- `--target` 多 target 选择。
- `--tag` 与 target 默认 tags 合并为 effective target tags，并驱动 table/field/index `export_when`、`row_export`、`override_sources[].export_when`、runtime export 和 codegen。
- 对 S1 赛季覆盖用例，未传 `--tag s1` 时 Oak 材料保持 base 售价 3；传入 `--tag s1` 时 `materials_s1.csv` 覆盖 Oak row，售价变为 5。

### Desc / Code Comments

- table `desc` 出现在生成的表类型或访问模块注释中。
- field `desc` 出现在生成字段、属性或 getter 注释中。
- enum `desc` 出现在生成 enum 类型注释中。
- enum value `desc` 出现在生成 enum member 注释中。
- named struct / struct field `desc` 出现在生成结构体和成员注释中。
- 多行 `desc` 被正确拆分和转义。
- 包含目标语言注释结束符的 `desc` 不应生成非法代码。
- 修改 `desc` 不应改变 runtime data 内容，只影响生成代码注释或辅助文档。

## 7.4 QA 断言建议

QA 测试不应只断言文本 message，应优先断言：

- exit code；
- diagnostic code；
- severity；
- table；
- field_path；
- record_key；
- artifact path；
- output manifest 内容；
- runtime data 中是否包含/排除某 record/field。

## 7.5 用户可见错误质量要求

错误必须尽量回答：

1. 哪里错了？表、字段、行列、source 文件。
2. 为什么错？类型、required、重复、引用不存在等。
3. 应该怎么修？提供 hint。
4. 是否还有关联位置？例如重复 key 的另一行。

示例：

```text
error[index.unique_duplicate]: duplicate key "1001" for unique index items.by_id
  first: Data/items_base.csv:12:1
  second: Data/items_event.csv:8:1
  hint: keep item IDs unique across all base sources, or move replacement rows to override_sources
```

## 7.6 使用 XLSX 工作簿

将工作簿放入 project.input 目录，Meta 显式选择 provider 和 sheet：

```toml
[[tables]]
name = "items"
source = { provider = "xlsx", path = "game.xlsx", sheet = "物品", header_row = 1, data_start_row = 3 }

[[tables.fields]]
name = "id"
type = "int"
required = true
```

第一行填字段名，第二行可填中文说明，第三行起填数据；可用 header_row/data_start_row 改位置。单 sheet 可省略 sheet，多 sheet 必须指定名称。其他表继续用 CSV；同表混用仍须满足既有 variant / ObjectTable / override 规则。

字符串 ID（如 0012）在 Excel 中保存为文本；日期/时长也以约定文本填写。公式在保存前重算，工具只读缓存。空 header 列及整行空数据跳过；诊断和报告保留原始 Excel 行列，不因空行列压缩而改变位置。

QA 应验证：中文 sheet、多 sheet 未指定/名称不存在、偏移表头、空行列、文本前导零、布尔和数字、公式有效缓存/空字符串/缺失缓存/错误值、ObjectTable value 单元格定位、CSV/XLSX 双向覆盖、inactive override、source 路径逃逸、并行与串行输出一致。
