# ConfigForge examples

Start with the sword in `sword/ConfigForge.cfs`. 在本目录执行，查看 `sword/out/items.json` 中编号 1001 的攻击力。把 items.csv 的 15 改成 150 后重试，再恢复 15。

```sh
config-forge --project sword/ConfigForge.cfs --target client
```

For C# or C++ integration see the [standalone Runtime commands](cases/README.md). 接入自己的游戏时，按[独立读取器说明](cases/README.md)从同一构建获取 Runtime。

发布校验要求 examples.json 与对应包的版本、包名、工作目录、项目及四个读取器列表完全一致，并逐个检查读取器文件。独立 Go、Godot 和通用运行器使用包内 cases/consumer.py 校验清单。外部 Runtime 须提供同版本 runtime.json 及完整的语言到读取器映射，各层均拒绝重复键。

## Standard project

Use the platform package with the same version or development commit. Put its
extracted directory on PATH. From the directory containing this README run

```sh
config-forge --project standard/ConfigForge.toml --target client --dry-run
```

Remove `--dry-run` to generate files under `standard/out/`. The project contains
Meta definitions, data, localization files and sample assets. No Rust checkout
is required.

将同版本平台包解压，把可执行文件所在目录加入 PATH。在本说明所在目录运行上面的命令。
去掉 `--dry-run` 可将产物写入 `standard/out/`。示例无需源码仓库。

## YAML

Compare yaml/ConfigForge.yaml and editor/ConfigForge.cfs. Both import Types.yaml.
对比两个工程的字段、索引和目标。各自在独立目录使用相同的 CSV 和枚举。

```sh
config-forge --project yaml/ConfigForge.yaml --all-targets --dry-run
```

## VS Code / 编辑器

Open this folder as the workspace. Install Even Better TOML and YAML by Red Hat.
The local `.taplo.toml` covers `standard/` and `.vscode/settings.json` maps
YAML files under `editor/` and `yaml/` to the bundled YAML project schema.
Use **Extensions → … → Install from VSIX** to install `configforge-cfs.vsix`.
Open `editor/ConfigForge.cfs` and try Ctrl+Space for snippets. With the matching CLI on PATH, press F12 on `id` in `by_id(id)`, use Shift+F12 to find references, or trigger suggestions inside the parentheses for table fields. Hover over the index field for its type. Try changing it to `idd` and use Quick Fix to restore `id`. Foreign key type checks and asset default checks run while editing. Use the CLI for data and file checks. Validate with

在 VS Code 中打开本目录，安装 Even Better TOML 和 Red Hat YAML。TOML 关联见
`.taplo.toml`，YAML 关联见 `.vscode/settings.json`。从扩展面板的「…」选择
「从 VSIX 安装」，选本目录的 `configforge-cfs.vsix`。打开 `editor/Types.yaml`
检查枚举定义，再打开 `editor/ConfigForge.cfs` 体验染色和代码片段。将配套 CLI 加入 PATH 后，在 `by_id(id)` 的 `id` 上按 F12 跳到字段声明，按 Shift+F12 查找引用，在括号内触发字段补全。悬停查看字段类型，把索引里的 `id` 改成 `idd` 后可用快速修复改回。编辑时检查外键类型和资源默认引用，数据与文件检查请用 CLI。跨文件检查请运行

```sh
config-forge --project editor/ConfigForge.cfs --all-targets --dry-run
```

In a trusted workspace the extension starts the matching CLI on PATH. Set
`configforge.languageServer.path` to override it. Try signature help inside
`@range(1, 100)`. Press F12 on State in the CFS field type to open its YAML definition.
Use F2 to preview changing State to ItemState across both files. Try Format Document in CFS.

在受信任的工作区打开 CFS 文件，扩展会自动启动 PATH 中的配套 CLI。可通过用户设置
`configforge.languageServer.path` 指定绝对路径。在 `@range(1, 100)` 中体验参数提示。
把光标放在 `state: State;` 的 State 上，按 F12 跳到 YAML 枚举定义，悬停查看枚举值。
按 F2 预览将 State 改为 ItemState，核对 YAML 声明和 CFS 引用。可在 CFS 中试用「格式化文档」。

## Validator showcase / 校验器示例

Open the extracted folder containing this README in a Taplo-enabled editor.
The bundled `.taplo.toml` uses the local `schemas/` directory. Run the showcase
to validate event schedules, rank rewards, talent prerequisites and prize pools.

在支持 Taplo 的编辑器中打开本说明所在目录，即可使用随包的离线 Schema。
以下命令校验全部内置规则的示例。去掉 `--dry-run` 后打开
`standard/out/showcase/reports/validation.html` 查看报告。

```sh
config-forge --project standard/Validators.toml --target showcase --dry-run
```

Open the `editor` folder and run `ConfigForge: Validate Project Data and Assets`.
Try changing `Busy` to `Bsy` in the last row of `items.csv`, save, run the command and use Quick Fix.

单独打开 `editor` 目录，把 `items.csv` 最后一行的 `Busy` 改成 `Bsy` 并保存。
运行上述命令，在「问题」中选择对应单元格，应用快速修复后保存并复检。

Open `editor-navigation` separately. Press F12 on `42` in `uses.csv` to open Links in Excel preview, then Shift+F12 on the key to find references. Ctrl+Space copies a selected suggestion from the read-only preview.

In a clean copy, save all inputs and close Excel. Run `ConfigForge: Rename Data Value` on 42 in uses.csv and enter 44. Check the target and references in both CSV and Excel before confirming. This writes directly to disk without editor Undo.

**Rename a file and its sidecars** with `ConfigForge: Rename Asset File and Sidecars`. In a copy of editor-navigation, right-click art/Star.svg or Star.svg.meta in Explorer, or place the cursor on Star.svg in CSV or the Excel preview. Enter Comet.svg and review the paths and references. Save your work and close Excel first. The command renames the indexed file and required suffix sidecars such as `{path}.meta`, keeping the directory and extension. It updates typed CSV and Excel references, including lists and nested JSON, then reopens the data and verifies each binding. It refuses collisions or ambiguous bindings and attempts rollback on failure. Keep a backup. Editor Undo does not apply.

**Move an asset or rename a directory** after saving inputs, closing Excel and making a backup. In a copy of editor-navigation, create art/Icons. Right-click Star.svg or Star.svg.meta and choose `ConfigForge: Move Asset File and Sidecars`, then select Icons. You can also start from a CSV or Excel preview reference. Check `Icons/Star.svg` in uses.csv and nested JSON. Right-click Icons and run `ConfigForge: Rename Asset Directory` to rename it to Sprites. This includes unreferenced files and empty subdirectories.

**Use VS Code Explorer directly** in a trusted local workspace. Save inputs and close Excel, then drag, cut and paste, or press F2 on indexed assets or directories. You can include sidecars in a multi-selection. After VS Code moves the files, review the preview and choose “Update references and sidecars”. Set `configforge.assets.explorerSync` in User Settings to `prompt` (default), `always` for automatic disk writes, or `never` to disable. Skipping or failing leaves the original VS Code move in place. Undo that move if needed and retry.

**Moving assets outside VS Code** · Save project inputs, close Excel and run `ConfigForge: Check External Asset Moves` in a trusted local workspace to verify the initial snapshot. After a move or rename in a terminal or file manager, the extension checks on file events, window focus and workspace reopening. Run the command again if needed. Review and confirm the remaining sidecar moves and CSV/Excel edits, including lists, conditional branches and nested JSON. Set `configforge.assets.externalSync` to `prompt` (default), `always` for automatic writes or `never` to disable checks. For cross-volume moves keep both volumes online and use configured asset roots in the participating local workspace folders. The original path must disappear and exactly one new file or complete directory on another volume must match its content. A copy followed by a separate deletion can look identical, so check the preview. Pre-existing copies, ambiguous matches, content changes and concurrent project edits cannot establish a move. Keep backups. Explorer Undo does not cover external moves.

**Moving across workspaces** · Open the folders together in a trusted multi-root window. For separate windows, add `"configforge.assets.linkedWorkspaces": ["/Projects/Game", "/Projects/Art"]` to your local user settings with the actual absolute paths, including the current folder. This grants access to read and update sidecars and saved tables in linked folders even when closed. Include only trusted projects. Configure asset search paths in every referencing project to resolve both locations. Save all windows, close Excel and run the check command before moving. Use the same VS Code profile, linked folders and a compatible extension in every window. Updates pause on unsaved project inputs, affected assets or sidecars, workbook locks or an unresponsive participating window. Save or revert changes in the affected window, close Excel and choose `Retry` if needed. The extension recomputes reference locations from the saved tables. It cannot inspect unsaved buffers in other profiles, inactive extensions or external editors.

**Undo or redo from any participating window** · Wait for synchronization to finish, then run `ConfigForge: Undo Workspace Asset Move` or `ConfigForge: Redo Workspace Asset Move`. The command restores assets, companions and CSV/Excel tables across the group. New edits, occupied destinations and unresponsive windows block replay. Windows must share extension storage and the same VS Code SecretStorage key. The extension encrypts the local index and full before and after table copies. Under `configforge.assets`, set `workspaceHistoryMaxSteps` (1–128, default 24), `workspaceHistoryMaxMiB` (1–256, default 64) and `workspaceHistoryRetentionDays` (1–365, default 30). Limits cover both directions per group and count table bytes before encryption. Active groups expire steps hourly and before replay. Closed groups are checked when reopened. Run `ConfigForge: Check and Repair Workspace Asset History` to verify copies and remove unreachable steps. If the key is missing, restore the original profile before clearing history. Clearing is irreversible. Run `ConfigForge: Clear Workspace Asset History` to remove them or set `configforge.assets.workspaceHistory` to `false` to disable this history.

After a successful sync, focus Explorer and use Undo or Redo to restore sidecars and CSV and Excel references, including lists, conditional branches and nested JSON. Wait for each sync to finish. The extension retains up to 24 steps and 64 MiB of file snapshots in memory per session. Reloading the window clears history. If a file has changed or a destination is occupied, reverse the Explorer operation and resolve the conflict before retrying.

单独打开 `editor-navigation`，在 `uses.csv` 的 `42` 上按 F12 跳到工作表，在目标键上按 Shift+F12 反查引用。在只读预览中用 Ctrl+Space 选择并复制候选。也可在 `Busy` 和 `Star.svg` 上试用跳转与悬停。把 `uses.csv` 的 42 改为 49，保存并校验，按 Ctrl+. 选择目标键。Excel 只读视图提供复制修复值的操作。

在校验通过的示例副本中保存输入并关闭 Excel。在 uses.csv 的 42 上运行 `ConfigForge: Rename Data Value`，输入 44，核对 CSV 和工作簿中的目标键与引用再确认。该命令直接写盘，无法通过编辑器撤销。

**资源文件改名**使用 `ConfigForge: Rename Asset File and Sidecars`。在 editor-navigation 副本中，右键资源管理器里的 art/Star.svg 或 Star.svg.meta，也可在 CSV 或 Excel 预览的 Star.svg 引用上运行命令。输入 Comet.svg，核对资源、配套文件和数据位置后确认。目录和扩展名保持不变。命令按 `{path}.meta` 等已声明后缀联动改名，更新列表、条件分支和嵌套 JSON 中绑定到同一文件的引用。请先备份、保存输入并关闭 Excel。写盘后会重新解析并逐处核对，失败时尝试回滚，编辑器撤销不适用。

**移动资源或重命名目录**时，先保存输入、关闭 Excel 并备份工程。在 editor-navigation 示例副本的 art 下新建 Icons 文件夹。右键 Star.svg 或 Star.svg.meta，运行 `ConfigForge: Move Asset File and Sidecars` 并选择 Icons。也可以从 CSV 或工作表预览的引用上发起。确认后，检查 uses.csv 和嵌套 JSON 中的 `Icons/Star.svg`。再右键 Icons，运行 `ConfigForge: Rename Asset Directory`，输入 Sprites。整个目录会改名，包括未引用文件和空子目录。

**直接在 VS Code 资源管理器操作**也能联动。保存工程、关闭 Excel 后，拖动已引用的资源或目录、剪切粘贴移动，或按 F2 改名。可同时选中多个资源和配套文件。VS Code 完成移动后，核对提示中的配套文件和引用，选择「Update references and sidecars」。用户设置 `configforge.assets.explorerSync` 默认为 `prompt`，可改成 `always` 自动写盘或 `never` 关闭联动。取消或失败时，VS Code 的原始移动会保留，必要时请撤销原始移动并重试。

**在 VS Code 外移动资源**前，在受信任的本地工作区保存输入、关闭 Excel，运行 `ConfigForge: Check External Asset Moves` 确认已有有效快照。在 Finder、文件管理器或终端移动或改名后，扩展会在收到文件事件、窗口重新获得焦点或重开工作区时检查变化。漏报时可再运行同一命令。核对预览后确认，扩展会补移配套文件，并更新 CSV 和 Excel 的引用，包括列表、条件分支和嵌套 JSON。用户设置 `configforge.assets.externalSync` 默认为 `prompt`，`always` 自动写盘，`never` 关闭检查。跨卷时请保持两卷在线，源和目标须位于参与检查的本地工作区所配置的资源根内。只有原路径消失且另一卷出现唯一的新增同内容文件或完整目录时才会联动。先复制再单独删除原件也可能符合条件，请核对预览。已有副本、多个候选、内容变化或工程输入同时修改时不会据此自动改写。请保留备份，外部移动没有资源管理器撤销记录。

**跨工作区移动**时，可在同一个受信任的多根窗口打开各工程。使用独立窗口时，请在本机用户设置中填写 `"configforge.assets.linkedWorkspaces": ["/Projects/Game", "/Projects/Art"]`，换成包含当前工作区在内的实际绝对目录。此设置允许读写关联目录中的配套文件和工程表格，即使对方工作区已关闭。仅添加可信目录。各工程须能通过资源搜索路径解析移动前后的资源。先保存所有窗口、关闭 Excel，再运行检查命令建立联合快照。参与的窗口须使用同一 VS Code 用户配置、相同的关联目录和支持协同检查的扩展版本。发现未保存的配置、表格、相关资源或配套文件，检测到工作簿锁，或其他参与窗口未响应时，扩展暂停写入。请在对应窗口保存或撤销修改，关闭 Excel，必要时选择 `Retry`。扩展会重新读取已保存的表格并计算引用位置。其他用户配置、未启用扩展的窗口和外部编辑器的未保存内容无法检测。

**从任一参与窗口撤销或重做**时，等待同步完成，再运行 `ConfigForge: Undo Workspace Asset Move` 或 `ConfigForge: Redo Workspace Asset Move`。命令按工作区组恢复上一步的资源、配套文件及各工程的 CSV 和 Excel。遇到较新的编辑、目标占用或未响应窗口会停止。各窗口需共用扩展存储和同一把 VS Code SecretStorage 密钥。本地索引及表格改动前后的完整副本均加密保存。在用户设置 `configforge.assets` 下可调整 `workspaceHistoryMaxSteps`（1–128，默认 24）、`workspaceHistoryMaxMiB`（1–256，默认 64）及 `workspaceHistoryRetentionDays`（1–365，默认 30）。每组撤销和重做合并计量，按加密前表格字节数计算容量。保留期从创建时算起，活动组每小时及回放前清理，关闭的组在下次打开时清理。运行 `ConfigForge: Check and Repair Workspace Asset History` 校验副本并移除损坏及不可达步骤。密钥丢失时请先恢复原配置，清除历史无法撤销。运行 `ConfigForge: Clear Workspace Asset History` 清除记录，或将用户设置 `configforge.assets.workspaceHistory` 设为 `false` 关闭。

原生移动联动成功后，保持焦点在资源管理器，使用「撤销」或「重做」即可同步恢复配套文件和 CSV、Excel 引用，包括列表、条件分支及嵌套 JSON。请等上一步同步完成再继续。会话内最多保留 24 步，文件快照合计最多 64 MiB。重载窗口会清空历史。数据已被修改或目标被占用时，扩展停止恢复，请先反向操作恢复资源位置并处理冲突。

Try `bundles.csv` and the Bundles preview of `bundles.xlsx`. Follow a single ID in the links array. In recipients, try F12 on the key name and then on its value.

在 `bundles.csv` 和 `bundles.xlsx` 的 Bundles 预览里对单个列表编号按 F12。比较 recipients 中 key 属性名和属性值的跳转结果，修改同一元素的 kind 后再试用补全。

Change `[42,43]` to `[49,49]` in `bundles.csv`, save and validate. Use Quick Fix on one occurrence. Hover over kind to inspect the active branch.

在 `bundles.csv` 中把 `[42,43]` 改为 `[49,49]`，保存并校验。在其中一个编号上应用快速修复，确认另一个保持原值。悬停在 kind 的值上可查看当前分支。

## Index walkthrough / 索引示例

```sh
config-forge --project standard/ConfigForge.toml --target schema_docs --dry-run
```

Remove `--dry-run` to write Markdown and HTML table pages. Compare
`standard/out/schema_docs/loot_pools.md` and
`standard/out/schema_docs_html/loot_pools.html`. Both show the weighted
pool, reward group exclusion and level interval. The matching platform
package contains `index.html` with offline labs 7–14.

去掉 `--dry-run` 后对照上述两份掉落表文档。查看 by_family 的互斥组和
by_eligible 的区间端点，再打开同版本平台包中的离线教程第 7～14 课。
示例包只需安装同版本 CLI。Cookbook 中的 Cargo 测试命令在源码仓库运行。

## Game systems / 游戏系统

See [cases/README.md](cases/README.md) for standalone C#, C++, TypeScript, Lua and Java readers and five Rust game examples. 可单独运行五种语言的读取器，也可通过五个 Rust 案例体验错误演示、代码生成与运行时验证。
