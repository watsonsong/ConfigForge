# 创建工程与校验数据

新项目先[用 CFS 导出铁剑](README.md#用-cfs-导出一把铁剑)，再查 [DSL 语法](dsl.md)。下方[兼容工程](#最小用户工作流)展示已有 TOML 工程的资源与标签，也可直接查看[常见操作](#用户常见任务)、[校验器示例](#运行校验器示例)或 [XLSX](#使用-xlsx-工作簿)。

## 从下载包开始

解压适合当前平台的包，将可执行文件所在目录加入 PATH，用 `config-forge --version` 核对版本。已有工程时先看团队构建命令，沿用入口、目标和标签。新建项目推荐使用 ConfigForge DSL，命令中显式指定入口。

| 工程入口 | 如何选择 | 编辑辅助 |
| --- | --- | --- |
| [ConfigForge DSL](../Design/03-configuration.md#configforge-dsl) | 用 `--project ConfigForge.cfs` 指定 | ConfigForge CFS 扩展提供语法高亮和片段，语言服务需要配套 CLI |
| TOML | 默认读取当前目录的 ConfigForge.toml | Taplo 关联 project 或 meta Schema |
| [领域 YAML](../Design/03-configuration.md#领域-yaml) | 用 `--project ConfigForge.yaml` 指定，也支持 .yml | YAML 扩展关联 yaml-project 或 yaml-meta Schema |

每个文件按自身后缀解析。跨格式导入时保留扩展名，检查使用处能否直接看到声明。改入口格式无需同时改写所有导入文件。

### 在 Zed 中编辑 CFS

从同一次 CI 下载 `configforge-zed-*.zip` 和平台 CLI。核对 `BUILD.txt`，退出 Zed，按[安装说明](https://github.com/watsonsong/ConfigForge/blob/main/editors/zed/INSTALL.md)将整个 `configforge` 目录复制到 Zed 的 `extensions/installed/` 下。把 CLI 加入 PATH，再启动 Zed，打开受信任的 `sword/` 工程。

打开 `ConfigForge.cfs`，确认语言为 CFS，在 `by_id(id)` 的 `id` 上执行 Go to Definition。若只有语法高亮，检查 CLI 路径和语言服务器参数 `lsp --stdio`。

### 在 VS Code 中修复一处数据错误

使用包含 `editor/` 的示例包。在扩展面板选择「… → 从 VSIX 安装」，选择独立下载的 `configforge-cfs-<version>.vsix` 或示例包中的 `configforge-cfs.vsix`。用 VS Code 单独打开示例包的 `editor/` 文件夹，在受信任的工作区打开 `ConfigForge.cfs`。若只有高亮、无法跳转，在用户设置中将 `configforge.languageServer.path` 指向 CLI 的绝对路径。

1. 在 `state: State;` 的类型名上按 F12，查看 Types.yaml 中的 Ready 和 Busy。
2. 将 items.csv 最后一行的 Busy 改为 Bsy 并保存。运行命令面板中的 `ConfigForge: Validate Project Data and Assets`，在「问题」里定位错误。用快速修复或手动恢复 Busy，保存后重新检查。
3. 在终端切回示例包根目录（editor 的上一级），执行下方命令。预期 client 预检成功，计划中包含 out/items.json，文件不会写出。要实际导出，确认输出位置后去掉 `--dry-run`。

```sh
config-forge --project editor/ConfigForge.cfs --all-targets --dry-run
```

编辑器中的 Excel 预览为只读。复制候选值后，在原工作簿核对工作表、行和列，粘贴并保存，再运行校验。编辑器跳转只覆盖已加载的范围，交付前按实际目标和标签执行 CLI 预检。

## 最小用户工作流

本节使用 TOML 演示多文件布局、图标和标签过滤。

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
sources = [{ provider = "csv", path = "items.csv", data_start_row = 2 }]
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

先用 [doctor](../Design/06-export-cli.md#68-项目环境检查) 核对导入的 Meta、目标可见的数据源和输出目录。若还要检查生成代码的工具链，省略 `--scope export`。预检不读取数据行，仍需执行下一步验证。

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

## 用户常见任务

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

验收、诊断断言和用户可见错误要求见 [QA 手册](../Design/12-qa.md)。

## 使用 XLSX 工作簿

将工作簿放入 project.input 目录，Meta 显式选择 provider 和 sheet：

```toml
[[tables]]
name = "items"
sources = [{ provider = "xlsx", path = "game.xlsx", sheet = "物品", header_row = 1, data_start_row = 3 }]

[[tables.fields]]
name = "id"
type = "int"
required = true
```

第一行填字段名，第二行可填中文说明，第三行起填数据；可用 header_row/data_start_row 改位置。单 sheet 可省略 sheet，多 sheet 必须指定名称。其他表继续用 CSV；同表混用仍须满足既有 variant / ObjectTable / override 规则。

字符串 ID（如 0012）在 Excel 中保存为文本；日期/时长也以约定文本填写。公式在保存前重算，工具只读缓存。空 header 列及整行空数据跳过；诊断和报告保留原始 Excel 行列，不因空行列压缩而改变位置。
