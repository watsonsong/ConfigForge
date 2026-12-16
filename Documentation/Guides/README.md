# 使用指南

已有工程时，先在工程根目录找出 `ConfigForge.toml` 中要交付的目标。第一次使用可以照着[最小工程](../Design/07-user-manual-and-qa.md#71-最小用户工作流)创建 CSV、Meta、工程文件和图标。以下例子使用仓库里的[标准工程](../../tests/fixtures/standard_project/ConfigForge.toml)，从仓库根运行。

## 策划改表

1. 查清列名、单位、必填项和外键。已有表文档时先查表名和关联索引。需要重新生成时可运行下方的 `schema_docs` 命令，结果在工程目录的 `out/schema_docs_html/index.html`。此目标只生成文档，不能验证表中数值。
2. 按[常见操作](../Design/07-user-manual-and-qa.md#72-用户常见任务)修改数据或字段。使用 [XLSX](../Design/07-user-manual-and-qa.md#76-使用-xlsx-工作簿) 时确认工作表名、数据起始行和公式缓存。
3. 改动或删除主索引值前，先用 `refs` 查询当前目标中的直接引用。例子查询职业 1。若有多个交付目标，分别查询，隐藏记录不会出现在当前目标的结果中。
4. 对包含数据任务的目标运行预览。出现问题时按下表排查，再用相同目标和标签复验。

```bash
cargo run -- --project tests/fixtures/standard_project/ConfigForge.toml --target schema_docs
cargo run -- refs --project tests/fixtures/standard_project/ConfigForge.toml --target client --table classes --key 1
cargo run -- --project tests/fixtures/standard_project/ConfigForge.toml --target client --dry-run
```

## 排查错误

| 现象 | 第一步 | 继续查阅 |
| --- | --- | --- |
| 找不到表或工作簿 | 用 `doctor --scope export` 配合工程与目标参数检查导入链、输入根目录和工作表配置 | [环境检查](../Design/06-export-cli.md#68-项目环境检查) |
| 重复键或悬空引用 | 对照诊断中的表、记录键、列和关联位置，检查覆盖行及目标过滤 | [索引](../Design/05-data-validation.md#57-index-validation)和[外键](../Design/05-data-validation.md#58-foreign-key-validation) |
| 不清楚校验规则 | 用 `cargo run -- validators describe range` 查询安装版本，把 range 换成诊断对应的规则名 | [可运行示例](../Design/07-user-manual-and-qa.md#运行校验器示例) |
| 数据预览成功却没看到报告 | 预览不会写报告。查看终端诊断，实际构建时再检查报告路径和本次退出码 | [策划报告](../Design/10-designer-validation-report.md) |
| 某端少了一行 | 核对目标标签、额外标签、覆盖来源及行过滤字段 | [导出视图](../Design/05-data-validation.md#52-exportview-过滤规则) |

## 交付与验收

客户端与服务端按[运行时接入](runtime-integration.md)选择匹配的代码和数据。QA 从[验收清单](../Design/12-qa.md)选择输入维度，记录工程版本、目标、标签、退出码及诊断。需要追溯实现时回到[文档地图](../README.md)。
