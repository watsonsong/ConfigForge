# 错误码字典

先看错误码，再用报告中的目标、表、行和字段定位数据。修复后用相同目标与标签重新预检。找不到源码位置时，参考[改表与排错](editing.md)和[生成校验报告](../Design/10-designer-validation-report.md)。

例如[铁剑工程](README.md#用-cfs-导出一把铁剑)提示 `CF_VALIDATION_RANGE_VIOLATION`，检查 items.csv 第 2 行的 attack，把 150 改回 15，再执行以下命令。

```sh
config-forge --project sword/ConfigForge.cfs --target client --dry-run
```

条目来自[内置诊断注册表](../../src/diagnostic/code.rs)。插件自行定义的代码请查对应插件文档。

<!-- diagnostics -->
