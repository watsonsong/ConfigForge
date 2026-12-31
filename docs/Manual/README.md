# ConfigForge 快速开始

**ConfigForge 是一款面向 Excel 和 CSV 的游戏导表工具。** 它校验表格内容，为客户端和服务端分别生成配置数据和查询代码。

**支持语言**　C# · C++ · GDScript (Godot) · TypeScript · Lua · Python · Go · Java · Kotlin/JVM · Rust<br>
**数据格式**　按语言选用 JSON、二进制或 MessagePack。Lua 模块自带数据。

第一次使用，先[用两个文件导出铁剑](#用-cfs-导出一把铁剑)，或[在手册里练习改表](html/index.html#lab-sword)（在仓库中请先下载 HTML 原文件）。已有工程可直接[按语言接入](runtime-integration.md)。

## 选择下载与安装

Windows x64 选 windows-x64，Apple 芯片选 macos-arm64，Intel Mac 选 macos-x64。常见 x64 Linux 发行版选 linux-x64-gnu，Alpine 等 musl 环境选正式版 linux-x64-musl。正式下载可用 SHA256SUMS 对照文件的 SHA-256。Actions 下载先解开外层归档。

将解压后的可执行文件目录加入 PATH，重新打开终端，运行 `config-forge --version`。核对结果与手册右上方的版本。配套文件按需下载，开发版按同一次构建配对。

| 任务 | 下载内容 | 解压后确认 |
| --- | --- | --- |
| 只读手册 | docs.zip | `index.html` |
| 验证或导出 | CLI | `config-forge --version` |
| 试用铁剑或任务改表 | CLI + examples.zip | `examples.json` · `cases/run.py` |
| 接入自己的游戏 | CLI + runtime.zip | `runtime.json` · `runtime/` |
| 在 Zed 编辑 | CI · `configforge-zed-*.zip` + CLI | `BUILD.txt` · `configforge/` |
| 在 VS Code 编辑 | VSIX / examples.zip | `*.vsix` |
| 交给 Agent 操作 | skill.zip / CLI | `config-forge/SKILL.md` |

CLI 指对应系统的平台包，已含离线手册和 Skill。试用铁剑无需独立 Runtime。[Godot GDScript 示例](runtime-integration.md#godot-gdscript)还需同版 Runtime 包。要在新目录验证 C# 或 C++ 接入，另取示例包，按[独立包接入步骤](runtime-integration.md#使用-runtime-包)执行。Lua 直接加载生成模块。

### 选对示例包

**从源码试用**　在含 `Cargo.toml` 的仓库根目录运行 `cargo build --locked` 和 `python3 tools/distribution/try_sword.py`。脚本在临时目录验证下方的铁剑工程，无需下载示例包。

**没有正式版时**　登录 GitHub，从 [main 的 CI 构建](https://github.com/watsonsong/ConfigForge/actions/workflows/ci.yml?query=branch%3Amain+event%3Apush+status%3Asuccess)选同一次成功运行的 `config-forge-dev-<sha>-<平台>` 和 `config-forge-dev-<sha>-examples`，解开两层归档。查看运行摘要中的 **Ready / 可试用** 清单。清单、平台或 `examples.json` 缺失，版本不符或附件过期时，请使用上方源码步骤。

[获取入门与运行时示例](https://github.com/watsonsong/ConfigForge/actions/workflows/ci.yml?query=branch%3Amain+event%3Apush+status%3Asuccess)即可从铁剑学到读取游戏数据。[完整示例包](https://github.com/watsonsong/ConfigForge/actions/workflows/ci.yml?query=branch%3Amain+event%3Apush+status%3Asuccess) 还提供编辑器、Schema 和多格式对照工程。解压到新目录，在 `examples.json` 所在目录执行命令。核对其中的 `version` 与 `config-forge --version`，开发版从同一次 CI 构建下载。离线时使用已解压的同版示例。

### 升级版本并检查旧数据

先保留旧版 CLI、配置和导出目录。将新版本解压到单独目录，核对 `config-forge --version`、`examples.json` 和 `runtime.json` 中的版本。在工程副本上用原来的目标和标签加 `--dry-run` 预检。通过后去掉该参数，重新生成数据和代码，替换同版读取器并重新编译。完成下方铁剑读回后，再切换游戏加载路径。

## 用 CFS 导出一把铁剑

只需 CLI。在空目录下新建 `sword/`，把下列两个 UTF-8 文件放进去。两种示例包都已包含这个目录。命令都在 **sword 的上一级** 执行。

**sword/items.csv**

```csv
id,name,attack
1001,Iron Sword,15
```

**sword/ConfigForge.cfs**

```cfs
project {
    name = "Sword";
    input = ".";
}

target client {
    export json { output = "out"; }
    export lua_table { output = "out"; module_name = "game"; }
}

defaults { csv(data_start_row = 2); }

collection items {
    source csv("items.csv");
    id: u32;
    name: string;
    @range(1, 99) attack: u32;
    primary unique index by_id(id);
}
```

CSV 只有一行表头，`data_start_row = 2` 让第二行铁剑参与导出。

`collection` 定义多行道具表，`@range` 限制攻击力，`by_id` 保证编号唯一。显式传入 `--project` 选择 CFS 入口。

```sh
config-forge --project sword/ConfigForge.cfs --target client
```

1. 打开 `sword/out/items.json`，找到编号 1001 的记录，确认 `rows` 中有 `"attack": "15"`。这份 JSON 把整数写成字符串。
2. 把 CSV 的 15 改为 150，保存并重跑。应提示 `CF_VALIDATION_RANGE_VIOLATION`，定位到第 2 行的 attack。上次成功的文件仍可能存在，以本次退出状态为准。
3. 改回 15，重新导出。给命令追加 `--dry-run` 可只做预检。游戏需要重新加载数据才会生效。

## 读回刚刚导出的铁剑

本版一次构建同时写出 JSON 和 Lua 模块。旧包先查 `examples.json` 的 `readers`，只运行清单内的脚本。缺少 Lua 示例时可用 Python 检查 JSON。任选一种方式验证，在示例包根目录执行。手动建表时可将包里的 `cases/` 复制到 `sword/` 旁边。

**Lua 5.3+ · 调用生成的查询代码**　`lua_table` 把数据和索引写入 `sword/out/game/`。脚本将 `sword/out/` 加入模块搜索路径，通过 `by_id` 生成的 `get_by_id(1001)` 取出铁剑。运行后应看到 `Iron Sword` 和 `15`。

```sh
lua cases/read_sword.lua 15
```

**Python 3.9+ · 检查 JSON**　Windows 可用 `py -3` 代替 `python3`。

```sh
python3 cases/read_sword.py 15
```

看到 `PASS sword · Iron Sword · id=1001 · attack=15` 后，把 `sword/items.csv` 的攻击力改成 **16**，重新执行上面的导出命令。确认退出成功，再运行下方检查。

```sh
python3 cases/read_sword.py 16
```

**读到旧值？** 参数是预期值。脚本从 JSON 按 ID 查找铁剑，将攻击力转成整数再比较。若仍读到 15，先核对工作目录、上次导出的退出状态和输出路径。练习结束后改回 15 并重新导出。

### 给铁剑新增一列

在铁剑示例的副本上操作，先确认攻击力为 15。

1. 在 `sword/ConfigForge.cfs` 的 `attack` 声明下添加 `price: u32;`。
2. 在 `sword/items.csv` 表头和数据行末尾分别追加 `,price` 和 `,80`。只改表格时，旧的字段定义和已生成的代码都不知道这个字段。
3. 重跑上面的导出命令。在 `sword/out/items.json` 里编号为 1001 的记录中确认 `"price": "80"`。使用静态类型的游戏还要重新编译生成代码。

用同版示例包的 Lua 脚本同时校验攻击力和价格。应看到 `Iron Sword`、`15` 和 `price=80`。若脚本没有打印价格，检查示例包版本。

```sh
lua cases/read_sword.lua 15 80
```

## 下一步

- **已有项目**　沿用团队的入口和目标，查看[改表排错](editing.md)或[配置兼容性](first-project.md#从下载包开始)。
- **在游戏中读取**　按[运行时接入](runtime-integration.md)选择语言，用标准工程里的道具和任务表验证生成代码与跨表查询。
- **继续建模**　[用枚举和结构描述道具](dsl.md#类型与字段)，再[给掉落表添加外键和权重索引](dsl.md#表片段与索引)。
- **边写边查**　[配置 VS Code](first-project.md#在-vs-code-中修复一处数据错误) 或 [安装 Zed 插件](first-project.md#在-zed-中编辑-cfs)，打开 sword 目录，在 by_id 的 id 上跳到字段定义。
- **接入已有工程**　按下方对应格式检查入口。后续操作都以完整 examples 包为基础，只需铁剑示例的读者可在此结束。

## 五分钟跑通三个入口

以下是已有工程的可选对照练习。新建 CFS 工程可跳过。

两种示例包都能在根目录预检标准工程。预检成功时不会写出产物。

```sh
config-forge --project standard/ConfigForge.toml --target client --dry-run
```

以下两条仅适用于**完整发行版 examples**。在同版完整包根目录分别执行，检查 YAML 和编辑器工程。

```sh
config-forge --project yaml/ConfigForge.yaml --all-targets --dry-run
```

```sh
config-forge --project editor/ConfigForge.cfs --all-targets --dry-run
```

1. **TOML** 打开 standard/ConfigForge.toml，跟随 imports 查看 meta/items.toml。找到表的字段和索引，再对照 data 中的 CSV。用 `config-forge schema project` 获取项目 Schema。希望自己建表时照着[最小工程](first-project.md#最小用户工作流)创建。
2. **YAML** 打开 yaml/ConfigForge.yaml。在 tables → items → fields 下查看 id 的范围和 state 的类型。把 yaml/items.csv 的第二个编号改为 101，重跑 YAML 预检命令，应定位到 id 越界。恢复为 2 再预检。YAML 名称用映射键表示，编辑器关联 `config-forge schema yaml-project` 的输出。
3. **CFS** 打开 editor/ConfigForge.cfs。对照 `@range(1, 100) id: u32;` 和 YAML 的范围声明。两个工程分别导入各自的 Types.yaml，同一行 CSV 在两个独立目录中各有一份。改其中一份不会修改另一份。详见[跨格式导入](../Design/03-configuration.md#文件导入与可见性)。

只有 TOML 默认入口可省略。项目片段按文件后缀选择语法。在多个文件中共享枚举时，让使用它的文件直接导入定义。单独的 Meta 可用 `schema meta` 或 `schema yaml-meta`。CFS 用语言服务和 CLI 校验。

## VS Code 从跳转到修复

在扩展面板选择「… → 从 VSIX 安装」。用配套 CLI 打开受信任的本地项目。先完成[枚举跳转与 CSV 修复](first-project.md#在-vs-code-中修复一处数据错误)。需要静态 TOML、YAML 补全时，在示例根目录使用 Even Better TOML 和 Red Hat YAML，保留 .taplo.toml、.vscode 和 schemas 之间的相对路径。

- 在 editor 文件夹打开 CFS，悬停查看字段类型。在 by_id 的括号内触发补全，在 State 上按 F2 预览跨文件重命名。确认所有改动前可取消预览。
- 单独打开 editor-navigation 文件夹，在 uses.csv 的 42 上按 F12 跳到 Excel 行，Shift+F12 查看引用。改为 49 并保存，执行 `ConfigForge: Validate Project Data and Assets`。从「问题」定位该单元格，按 Ctrl+. 选择修复值，保存复检。
- 在校验通过的 editor-navigation 副本中保存输入并关闭 Excel。在 uses.csv 的 42 上运行 `ConfigForge: Rename Data Value`，输入 44。核对 links.xlsx 的目标行、两个 bundles 文件中的列表与条件引用，再确认写盘。该命令会复检并在失败时尝试恢复，不能用编辑器撤销。工作表预览中可按 F2 发起同一操作。枚举成员会联动声明，资源引用只能改指已有的有效资源。
### 资源重命名与移动

- **资源文件改名**使用 `ConfigForge: Rename Asset File and Sidecars`。在 editor-navigation 副本中，右键资源管理器里的 art/Star.svg 或 Star.svg.meta，也可在 CSV 或 Excel 预览的 Star.svg 引用上运行命令。输入 Comet.svg，核对资源、配套文件和数据位置后确认。目录和扩展名保持不变。命令按 `{path}.meta` 等已声明后缀联动改名，更新列表、条件分支和嵌套 JSON 中绑定到同一文件的引用。请先备份、保存输入并关闭 Excel。写盘后会重新解析并逐处核对，失败时尝试回滚，编辑器撤销不适用。
- **移动资源或重命名目录**时，先保存输入、关闭 Excel 并备份工程。在 editor-navigation 示例副本的 art 下新建 Icons 文件夹。右键 Star.svg 或 Star.svg.meta，运行 `ConfigForge: Move Asset File and Sidecars` 并选择 Icons。也可以从 CSV 或工作表预览的引用上发起。确认后，检查 uses.csv 和嵌套 JSON 中的 `Icons/Star.svg`。再右键 Icons，运行 `ConfigForge: Rename Asset Directory`，输入 Sprites。整个目录会改名，包括未引用文件和空子目录。
- **直接在 VS Code 资源管理器操作**也能联动。保存工程、关闭 Excel 后，拖动已引用的资源或目录、剪切粘贴移动，或按 F2 改名。可同时选中多个资源和配套文件。VS Code 完成移动后，核对提示中的配套文件和引用，选择「Update references and sidecars」。用户设置 `configforge.assets.explorerSync` 默认为 `prompt`，可改成 `always` 自动写盘或 `never` 关闭联动。取消或失败时，VS Code 的原始移动会保留，必要时请撤销原始移动并重试。
- **在 VS Code 外移动资源**前，在受信任的本地工作区保存输入、关闭 Excel，运行 `ConfigForge: Check External Asset Moves` 确认已有有效快照。在 Finder、文件管理器或终端移动或改名后，扩展会在收到文件事件、窗口重新获得焦点或重开工作区时检查变化。漏报时可再运行同一命令。核对预览后确认，扩展会补移配套文件，并更新 CSV 和 Excel 的引用，包括列表、条件分支和嵌套 JSON。用户设置 `configforge.assets.externalSync` 默认为 `prompt`，`always` 自动写盘，`never` 关闭检查。跨卷时请保持两卷在线，源和目标须位于参与检查的本地工作区所配置的资源根内。只有原路径消失且另一卷出现唯一的新增同内容文件或完整目录时才会联动。先复制再单独删除原件也可能符合条件，请核对预览。已有副本、多个候选、内容变化或工程输入同时修改时不会据此自动改写。请保留备份，外部移动没有资源管理器撤销记录。
### 跨工作区与撤销

- **跨工作区移动**时，可在同一个受信任的多根窗口打开各工程。使用独立窗口时，请在本机用户设置中填写 `"configforge.assets.linkedWorkspaces": ["/Projects/Game", "/Projects/Art"]`，换成包含当前工作区在内的实际绝对目录。此设置允许读写关联目录中的配套文件和工程表格，即使对方工作区已关闭。仅添加可信目录。各工程须能通过资源搜索路径解析移动前后的资源。先保存所有窗口、关闭 Excel，再运行检查命令建立联合快照。参与的窗口须使用同一 VS Code 用户配置、相同的关联目录和支持协同检查的扩展版本。发现未保存的配置、表格、相关资源或配套文件，检测到工作簿锁，或其他参与窗口未响应时，扩展暂停写入。请在对应窗口保存或撤销修改，关闭 Excel，必要时选择 `Retry`。扩展会重新读取已保存的表格并计算引用位置。其他用户配置、未启用扩展的窗口和外部编辑器的未保存内容无法检测。
- **从任一参与窗口撤销或重做**时，等待同步完成，再运行 `ConfigForge: Undo Workspace Asset Move` 或 `ConfigForge: Redo Workspace Asset Move`。命令按工作区组恢复上一步的资源、配套文件及各工程的 CSV 和 Excel。遇到较新的编辑、目标占用或未响应窗口会停止。各窗口需共用扩展存储和同一把 VS Code SecretStorage 密钥。本地索引及表格改动前后的完整副本均加密保存。在用户设置 `configforge.assets` 下可调整 `workspaceHistoryMaxSteps`（1–128，默认 24）、`workspaceHistoryMaxMiB`（1–256，默认 64）及 `workspaceHistoryRetentionDays`（1–365，默认 30）。每组撤销和重做合并计量，按加密前表格字节数计算容量。保留期从创建时算起，活动组每小时及回放前清理，关闭的组在下次打开时清理。运行 `ConfigForge: Check and Repair Workspace Asset History` 校验副本并移除损坏及不可达步骤。密钥丢失时请先恢复原配置，清除历史无法撤销。运行 `ConfigForge: Clear Workspace Asset History` 清除记录，或将用户设置 `configforge.assets.workspaceHistory` 设为 `false` 关闭。
- 原生移动联动成功后，保持焦点在资源管理器，使用「撤销」或「重做」即可同步恢复配套文件和 CSV、Excel 引用，包括列表、条件分支及嵌套 JSON。请等上一步同步完成再继续。会话内最多保留 24 步，文件快照合计最多 64 MiB。重载窗口会清空历史。数据已被修改或目标被占用时，扩展停止恢复，请先反向操作恢复资源位置并处理冲突。
### Excel 预览与语言服务排错

- 在 Excel 预览中选择补全只会复制建议。核对工作表和单元格后，在原工作簿粘贴并保存。资源变化后执行 `ConfigForge: Refresh Data Index` 并重新校验。
- 只有高亮时，检查用户设置 `configforge.languageServer.path` 是否指向正确版本。嵌套工程用 `configforge.languageServer.projects` 指定相对工作区的入口列表。保存后校验可显式启用 `configforge.validation.onSave`。

## 修改、排错和交付

在示例根目录查询职业 1 的直接引用。删除或改键之前，分别核对每个交付目标。空结果只覆盖该目标可见的已声明直接外键。

```sh
config-forge refs --project standard/ConfigForge.toml --target client --table classes --key 1 --diagnostic-format json
config-forge --project standard/ConfigForge.toml --target client --dry-run --diagnostic-format json
```

先看退出状态，再按错误中的表、字段和来源坐标检查原始数据。修正后用同一目标复验。确认写出路径后去掉 `--dry-run`，将同一次生成的代码和数据配套交付，再做[运行时加载验证](runtime-integration.md)。生成业务表字典可另选 schema_docs 目标，它不校验数据行。下文出现的 Cargo 测试和 tests/ 路径适用于源码仓库。

## 使用 Agent Skill

把 skill.zip 中的 config-forge 整个目录复制到 Agent 的技能搜索目录，保留 SKILL.md、agents 和 references 的相对位置。已有平台包时也可以直接复制其中的目录。按客户端要求重载后，用下面的任务检查安装。

> 使用 config-forge Skill，读取 editor/ConfigForge.cfs 和直接导入的类型，说明 state 允许哪些值。用当前 CLI 预检 client，报告版本、命令、退出状态和诊断。不要修改文件或导出。

预期找到 Ready 和 Busy，预检成功。若 Agent 找不到命令，检查其进程的 PATH。若规则不匹配，核对工程固定的 CLI 与 Skill 是否来自同次构建。

## 升级与回退

保留旧版工具和已验证产物，在工程副本中更换 CLI、VSIX、Skill 和编辑器 Schema。分别预检各目标、比较导出内容并运行加载测试。确认后再切换团队环境。回退时一并恢复配套工具、代码和数据。
