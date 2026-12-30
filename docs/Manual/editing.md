# 改表与排错

已有工程时，先确认实际入口、目标和标签。使用发布包时见[安装、三种入口与 VS Code 练习](first-project.md#从下载包开始)。第一次使用可以照着[最小工程](first-project.md#最小用户工作流)创建 CSV、Meta、工程文件和图标。以下例子使用仓库里的[标准工程](../../tests/fixtures/standard_project/ConfigForge.toml)，从仓库根运行。

要按业务场景选择索引，可先看 [Index Cookbook](index-cookbook.md)，再打开[进阶互动实验](html/index.html#lab-lookup)验证查询边界。存储选择、性能实测及常见错误见[索引排错](index-operations.md)。

<!-- review -->
[任务 5001 改表案例](../../tools/distribution/cases/README.md)可以单独运行，验证把第一笔消耗从铁矿石换成药草后的客户端读回。
<!-- /review -->

## 策划改表

1. 查清列名、单位、必填项和外键。已有表文档时先查表名和关联索引。需要重新生成时可运行下方的 `schema_docs` 命令，结果在工程目录的 `out/schema_docs_html/index.html`。此目标只生成文档，不能验证表中数值。
2. 按[常见操作](first-project.md#用户常见任务)修改数据或字段。使用 [XLSX](first-project.md#使用-xlsx-工作簿) 时确认工作表名、数据起始行和公式缓存。
3. 改动或删除主索引值前，先用 `refs` 查询当前目标中的直接引用。例子查询铁矿石 2001，检查初始道具、掉落池和任务消耗，核对任务记录的来源行。若有多个交付目标，分别查询，隐藏记录不会出现在当前目标的结果中。
4. 对包含数据任务的目标运行预览。出现问题时按下表排查，再用相同目标和标签复验。

```bash
cargo run -- --project tests/fixtures/standard_project/ConfigForge.toml --target schema_docs
cargo run -- refs --project tests/fixtures/standard_project/ConfigForge.toml --target client --table items --key 2001
cargo run -- --project tests/fixtures/standard_project/ConfigForge.toml --target client --dry-run
```

## 填写结构体列表

掉落表可按多个成员去重、逐列表核对权重合计，修改道具前也可以反查引用，见[掉落组合与权重](../Design/09b-validator-recipes.md#掉落组合与权重)。

需要限制道具重复、最小和最大数量、按类型必填时，参考[奖励列表成员校验](../Design/09b-validator-recipes.md#奖励列表成员校验)。

[标准工程的任务表](../../tests/fixtures/standard_project/data/quests.csv)把每种消耗的道具和数量放在同一个元素中。任务 5001 和 5002 的消耗相同，可以对照两种填法。下表只展示道具和数量。标准工程还需填写 [scope 和 scope_id](runtime-integration.md#按元素类型查询不同的目标表)，需要限制职业等级时，另填[复合外键](runtime-integration.md#用同一元素的多个成员查询复合索引)的两个成员。完整数据见上方 CSV。

| 任务 ID | costs | costs[0].item_id | costs[0].amount | costs[1].item_id | costs[1].amount |
|---|---|---|---|---|---|
| 5001 | `[{"item_id":2001},{"item_id":2002,"amount":3}]` | | | | |
| 5002 | | 2001 | 1 | 2002 | 3 |
| 5003 | `[]` | | | | |

在 Excel 中可直接把 JSON 填入单元格。手写 CSV 时，含逗号的单元格要用双引号包围，内部双引号写两次。经常修改的消耗项可以拆成展开列。下标从 0 开始，删除中间项后把后面的道具和数量一起前移。不要在同一行同时填写两种布局。

5001 的第一项未填写数量，[任务 Meta](../../tests/fixtures/standard_project/meta/gameplay.toml) 将它默认设为 1。若第二项填 0，校验报告显示 `costs[1].amount`。对于 5001，打开 `costs` 单元格修改第二个对象；对于 5002，直接修改 `costs[1].amount` 列。5003 明确填写空列表。可选列表整行留空时该字段缺失。

### 为列表成员配置规则

下列片段摘取了任务消耗中的主要字段，假设项目已定义 `items` 表。把 `costs` 字段放在需要使用该结构的表下。

```toml
[[structs]]
name = "QuestCost"

[[structs.fields]]
name = "item_id"
type = "int"
required = true

[[structs.fields.validators]]
kind = "foreign_key"
target_table = "items"

[[structs.fields]]
name = "amount"
type = "int"
required = true
default = 1

[[structs.fields.validators]]
kind = "range"
min = 1
report = { title = "任务消耗数量无效", hint = "将 {field} 的数量调整为正整数，当前填写了 {actual}。" }

[[tables]]
name = "quests"
sources = [{ path = "quests.csv" }]

[[tables.fields]]
name = "costs"
type = "QuestCost[]"

[[tables.fields.validators]]
kind = "list_length"
max = 8
```

如果同一列表同时支持道具与货币，可以在结构体中增加必填字符串成员 `kind`，将上面的固定外键替换为[分派外键](../Design/09a-validator-extensions.md)。设置 `discriminator = "kind"` 后，每个编号按同一元素里的类型检查。

## 排查错误

根据 CLI 或报告中的标识查[错误码字典](errors.md)，再核对字段和来源。

| 现象 | 第一步 | 继续查阅 |
| --- | --- | --- |
| 找不到表或工作簿 | 用 `doctor --scope export` 配合工程与目标参数检查导入链、输入根目录和工作表配置 | [环境检查](../Design/06-export-cli.md#68-项目环境检查) |
| 重复键或悬空引用 | 对照诊断中的表、记录键、列和关联位置，检查覆盖行及目标过滤 | [索引](../Design/05-data-validation.md#57-index-validation)和[外键](../Design/05-data-validation.md#58-foreign-key-validation) |
| 不清楚校验规则 | 用 `cargo run -- validators describe range` 查询安装版本，把 range 换成诊断对应的规则名 | [可运行示例](first-project.md#运行校验器示例) |
| 数据预览成功却没看到报告 | 预览不会写报告。查看终端诊断，实际构建时再检查报告路径和本次退出码 | [策划报告](../Design/10-designer-validation-report.md) |
| 某端少了一行 | 核对目标标签、额外标签、覆盖来源及行过滤字段 | [导出视图](../Design/05-data-validation.md#52-exportview-过滤规则) |

## 交付与验收

客户端与服务端按[运行时接入](runtime-integration.md)选择匹配的代码和数据。QA 从[验收清单](../Design/12-qa.md)选择输入维度，记录工程版本、目标、标签、退出码及诊断。需要追溯实现时回到[文档地图](../README.md)。
