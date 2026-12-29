# 未采纳的设计草案

以下仅记录备选方案和取舍。示例不属于当前配置，支持范围见[设计索引](../Design/README.md)。

## 复用字段组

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

## 国际化扩展

未来国际化扩展路径：

1. **原文驱动 text（当前目标）**：`text` cell 是默认语言原文，POT 使用它作为 `msgid`。runtime data 仍保留字符串，生成代码可提供翻译访问 helper。
2. **key-driven text**：字段增加 `text_key` / `text_context` 策略，runtime data 可存稳定 key，POT 从 key + default text 生成；适合原文频繁改动但不希望打断已有翻译的项目。
3. **富文本 / 带参数文本**：新增 `rich_text`、`format_text` 或 text option，记录占位符 schema、plural category、gender/select 等规则；POT exporter 生成 flags 和 placeholder comments，validation 检查占位符一致性。
4. **复数与变体**：支持 gettext plural `msgid_plural`、ICU MessageFormat 或引擎自定义 catalog。此阶段不应把所有能力塞入 primitive `text`，而应引入明确的 field type 或 field option。
5. **多 catalog/domain**：按 target、table、模块或字段策略输出多个 POT/domain，artifact plan 必须保证多文件路径稳定且不冲突。

## 诊断归属映射

当前 owner/domain 来自 producer 并提供 fallback；以下 Meta/Project 映射仅为 Planned，不是当前配置：

1. 未来显式字段：`tables.owner`、`tables.domain`、`tables.fields.owner`、`tables.fields.domain`。
2. 现有 `desc` 中不解析 owner，只用于展示。
3. Project 级可选映射文件或后续配置，例如：

```toml
[validation_report.owners]
classes = "system-design"
class_levels = "combat-design"
items = "economy-design"
```

4. 未配置时归入 `<unassigned>` / `<uncategorized>`。

报告层 owner/domain 字段和 fallback 已存在；Meta schema / Project 映射为后续扩展。
