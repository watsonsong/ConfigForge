# 配置参数速查

先找配置块，再查字段。工程入口写在根目录的 ConfigForge.toml 中，表可以直接声明，也可以通过 imports 引入。以下按 TOML 工程 Schema 列出键、值类型、静态必填项和显式默认值。YAML 的映射键缩写和 CFS 语法见[文件导入与语法](../Design/03-configuration.md)。编辑器可用 `config-forge schema project` 获取同版 Schema。

- `project` 设置输入目录，`table` 绑定数据源，`field` 声明列，`target` 选择标签与输出任务。
- 静态可省略的参数仍可能受其他字段、任务类型和校验规则约束。未列出默认值时查对应专题。动态语言选项见[导出任务](../Design/06-export-cli.md)，字段类型、外键和缺省行为见[数据定义](../Design/04-meta-model.md)。
- 校验规则中 `field` 级规则放在字段下，记录和整表规则放在表下。用 `config-forge validators describe range` 查看单个规则。对实际数据执行 `--dry-run` 检查条件组合。

<!-- reference -->
