# XLSX 测试与可执行示例

从仓库根目录运行：

```bash
cargo run -- --project tests/fixtures/xlsx/ConfigForge.toml --target client
```

输出位于本目录 `out/`（已忽略），包含 CollectionTable `items` 和 ObjectTable `settings`。

`sources.xlsx` 有意包含多个正常和错误 sheet；示例只选择正常 sheet。读取器单测和 CLI 测试按需选择中文名称、偏移 header、空行列、shared strings、前导零、布尔/数字、公式缓存（含有效空字符串与缺失缓存）、错误值、ISO/序列日期、ObjectTable 和覆盖来源。

`single.xlsx` 验证单 sheet 省略名称。二进制文件是有意提交的输入 fixture，不依赖用户安装 Excel。

使用 `node tests/fixtures/xlsx/generate.mjs` 可确定性重建工作簿。脚本只用 Node 标准库维护最小 OOXML 文件和 ZIP，便于精确控制普通表格写入库通常会自动修正的异常缓存。Node 不是 XLSX 功能或这些 Rust/CLI 测试的运行依赖。

`struct-list.xlsx` 的“消耗”工作表使用同一列表的 JSON 和展开列两种写法，分别在第 3 行和第 5 行验证元素路径、工作表、来源列和导出一致性。

`editor-errors.xlsx` 用于 VS Code 宿主测试，Links 第三行包含错误的外键、枚举与资源引用。生成脚本同时维护正常示例 `../editor_navigation/links.xlsx` 和嵌套数据示例 `../editor_navigation/bundles.xlsx`。

`nested-errors.csv` 和 `nested-errors.xlsx` 是 editor_navigation 的故障输入，用于验证重复列表元素、嵌套条件外键、枚举、资源、属性名和 JSON 尾逗号的定位与修复。工作簿由同一脚本生成，CSV 为手写输入。

`unordered.xlsx` 故意倒排行列并重复同一坐标，验证读取器按物理坐标排序、重复位置取最后一个值，且忽略被覆盖的无缓存公式。
