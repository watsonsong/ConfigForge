[English](README.md) | [简体中文](README.zh-CN.md)

[![CI Status](https://github.com/watsonsong/ConfigForge/actions/workflows/ci.yml/badge.svg)](https://github.com/watsonsong/ConfigForge/actions/workflows/ci.yml)
[![License](https://img.shields.io/badge/license-Apache--2.0-blue.svg)](LICENSE)

# <img src="docs/brand/configforge-icon.svg" width="48" alt=""> ConfigForge

用 **ConfigForge DSL**（`.cfs`）定义游戏表，校验 CSV 和 Excel，为客户端与服务端生成数据和访问代码。

[从源码试用](#从源码试用铁剑) · [快速开始](docs/Manual/README.md) · [游戏案例](tools/distribution/cases/README.md) · [离线手册](docs/Manual/html/index.html)（下载原文件后打开）

<!-- generated:sword · npm run docs:build --prefix tools/docs -->

**[14 种导出类型](#核心能力)** · **[34 个内置校验器](#查询内置校验器)** · **[100,000 行校验与 JSON 导出实测 · 0.60 s (4 线程)](#构建性能)**

## 一把铁剑，从表格到游戏

| 步骤 | 道具 1001 · Iron Sword |
| --- | --- |
| 定义 DSL | `attack: uint32 @range(1, 99);` · `primary unique index by_id(id);` |
| 校验 CSV | 第 2 行将攻击力填为 150，触发 `field.range_violation`，改回 **15** 后通过 |
| 生成数据与代码 | `items.json` + `game/items.lua` · 含主键查询 |
| 游戏读取 | `local sword = require("game").items().get_by_id(1001)` → `sword.attack` → **15** |

**下载试用**　登录 GitHub，打开 [main 的 CI 构建](https://github.com/watsonsong/ConfigForge/actions/workflows/ci.yml?query=branch%3Amain+event%3Apush)。选一次成功运行，同时下载 `config-forge-dev-<sha>-<平台>` 和 `config-forge-dev-<sha>-examples`。附件过期或没有账号时可[直接从源码试用](#从源码试用铁剑)。

解开两份附件及其中的归档，将 CLI 所在目录加入 PATH。进入含 `examples.json` 的目录，核对 `config-forge --version` 与清单版本。正式版可从[同一版本](https://github.com/watsonsong/ConfigForge/releases)取平台包和示例包。

先导出。退出成功后，若清单 `readers` 含 `cases/read_sword.lua` 且已安装 Lua 5.3+，再执行第二行。

```sh
config-forge --project sword/ConfigForge.cfs --target client
lua cases/read_sword.lua 15
```

没有 Lua 或旧包不含 Lua 脚本时，若清单含 `cases/read_sword.py`，用 `python3 cases/read_sword.py 15` 验证 JSON。更早版本请按随包手册操作。

### 从源码试用铁剑

在源码仓库根目录用 Rust 和 Python 3.9+ 运行。脚本从手册提取 DSL 与 CSV，在临时目录验证导出、越界和恢复。有 Lua 时还会运行[生成代码的查询示例](tools/distribution/cases/read_sword.lua)。

```sh
cargo build --locked
python3 tools/distribution/try_sword.py
```

## 构建性能

4 线程将 10,000,000 行 CSV 导出为 JSON，耗时中位数为 7.81 s（五轮范围 6.79–22.63 s），峰值 RSS 中位数为 5.61 GiB。长文本组每行含两个整数和十个 259 字节字符串，其余各组均为三列整数。

| 构建内容 | 表数 × 每表行数 | 串行 | 4 线程 | 峰值 RSS | 行/秒 | 产物大小 |
| --- | --- | --- | --- | --- | --- | --- |
| 主键、外键、分组求和与 JSON | 100 × 1,000 | 0.95 s | 0.60 s | 71.6 MiB | 165,707 | 7.0 MiB |
| JSON + bin + MessagePack + Rust + TypeScript | 100 × 1,000 | 3.22 s | 1.58 s | 71.0 MiB | 63,270 | 10.5 MiB |
| 长文本与 JSON | 10 × 1,000 | 1.34 s | 0.49 s | 85.7 MiB | 20,212 | 27.1 MiB |
| 单表 → JSON | 1 × 1,000,000 | 0.83 s | 0.85 s | 594.3 MiB | 1,176,794 | 72.4 MiB |
| 多表 → JSON | 200 × 10,000 | 3.44 s | 2.34 s | 1.13 GiB | 854,317 | 140.9 MiB |
| 多表 → JSON | 100 × 100,000 | 31.27 s | 7.81 s | 5.61 GiB | 1,280,852 | 714.2 MiB |

<sub>Apple M5 Pro · macOS 26.6.2 · cae6b39 · 本机 Release 构建，预热一次后取五次中位数，含 CLI 启动与首次写盘。峰值 RSS 和吞吐量取 4 线程结果。各轮仅核对 JSON 摘要，结果一致。 [采样记录](tools/docs/benchmark.json) · [复测方法](docs/Tech/build-benchmarks.md) · [阶段分析](docs/Archive/2026-12-30-export.md)</sub>

<!-- /generated:sword -->

## 更多下载与示例

运行 `config-forge --version`，与 `examples.json` 核对版本。下文的 Cargo 命令适用于源码仓库。

<details>
<summary>其他下载与安装说明</summary>

从 [Releases](https://github.com/watsonsong/ConfigForge/releases) 或 [CI](https://github.com/watsonsong/ConfigForge/actions/workflows/ci.yml) 的 main 成功推送记录下载对应平台包（CI 保留 14 天）。CI 下载后还需解压其中的归档。将可执行文件所在目录加入 PATH，保留其中的 `skills/config-forge/SKILL.md` 供 Agent 读取。Skill 不会自动安装。

平台包根目录的 `index.html` 是[离线用户手册](docs/Manual/html/index.html)。手册、Skill、示例和插件也可独立下载，分别为 `config-forge-<version>-docs.zip`、`config-forge-<version>-skill.zip`、`config-forge-<version>-examples.zip` 和 `configforge-cfs-<version>.vsix`。将完整的 config-forge 技能目录复制到 Agent 的技能目录。各组件使用同一版本或同一次 CI 构建，正式附件可用 SHA256SUMS 核对。

</details>

| 游戏任务 | 操作示例 |
| --- | --- |
| 删除道具 | [查出哪些表仍在引用它](docs/Manual/editing.md) |
| 发现没有明细的掉落池 | [补上求和校验漏掉的空组](tools/distribution/cases/README.md#empty-groups--空分组) |
| 构建失败 | [按错误码定位原因和修复方法](docs/Manual/errors.md) |
| 在游戏中读取数据 | [按语言运行接入示例](docs/Manual/runtime-integration.md) |

## 核心能力

- 表、枚举、结构体、标量列表、多态 fragment、索引、外键、默认值和 target tags。
- 本地 CSV/XLSX 输入，可按既有多源和 override 规则混用；远端 Sheet provider 为未来扩展。
- target-aware 校验、资源引用检查和补齐，以及范围、正则、字符串长度、条件必填、比较、求和、单调性等规则。
- JSON、MessagePack、ConfigForge binary 运行时数据；Lua 内嵌数据/代码；gettext POT 和资源清单。CSV 输出用于资源清单与验证报告。
- Rust、C++、Unreal C++、C#、Java、TypeScript 访问代码；Lua 内嵌数据附带访问 helper。各 backend 边界见 [能力矩阵](docs/Implementation/09-codegen-module-detail-design.md#941-codegen-backend-capability-matrix)。
- HTML/Markdown/JSON/CSV 验证报告与 Markdown/HTML schema 文档，包含表关系和 source map。

## 从源码构建标准工程

在仓库根目录运行标准参考工程。Cargo 使用 `rust-toolchain.toml` 固定的 Rust 工具链，安装方式见 [开发环境](docs/Tech/development-environment.md)。

```bash
git clone https://github.com/watsonsong/ConfigForge.git
cd ConfigForge
cargo run -- --project tests/fixtures/standard_project/ConfigForge.toml --target client --dry-run
cargo run -- --project tests/fixtures/standard_project/ConfigForge.toml --target client
```

`client` target 将其配置的数据、代码、报告、文档、资源清单和 POT 写入 `tests/fixtures/standard_project/out/`。产物目录由 `[[targets.exports]].output` 声明，相对工程配置解析；`--report-output` 仅指定附加验证报告的文件。`--dry-run` 执行校验和生成，但不写产物。

默认使用 `temp-commit`，请保留工程本地的 `.configforge/` 清单和恢复日志。每个 target 只替换或撤下摘要仍符合上次记录的文件。未登记的同名文件内容不同时会阻止提交。校验报告单独写出。仅在确认计划中的全部文件都可以覆盖时使用 `--write-mode direct`，该模式不清理旧产物，失败时可能留下部分输出。

仅生成 schema 文档，无需读取数据源：

```bash
cargo run -- --project tests/fixtures/standard_project/ConfigForge.toml --target schema_docs
```

运行 [XLSX 示例](tests/fixtures/xlsx/README.md)：

```bash
cargo run -- --project tests/fixtures/xlsx/ConfigForge.toml --target client
```

需要独立可执行文件时，使用 `cargo build --release` 或查看 [GitHub Releases](https://github.com/watsonsong/ConfigForge/releases)。`config-forge --help` 提供当前 CLI 帮助；构建通过 `--project` 和 `--target` 执行，无子命令。

## 项目环境检查

使用 `--scope export` 检查导入、Meta、选中的数据源和输出目录。省略该参数时还会探测所选目标的语言工具。发行版使用 `config-forge doctor`。详见[检查范围和限制](docs/Design/06-export-cli.md#68-项目环境检查)。

```bash
cargo doctor --project tests/fixtures/standard_project/ConfigForge.toml --target client --scope export
cargo doctor --project tests/fixtures/standard_project/ConfigForge.toml --target server_dotnet
```

## 反向引用查询

使用 [refs](docs/Design/06-export-cli.md#69-反向引用查询) 只读查询当前目标中的直接引用。标准工程的职业 1 被三条职业等级记录、一条任务记录和一条全局规则引用。

```bash
cargo run -- refs --project tests/fixtures/standard_project/ConfigForge.toml --target client --table classes --key 1
```

## 查询内置校验器

无需工程文件即可查看[规则参数和示例](docs/Design/06-export-cli.md#662-查询内置校验器)。

```bash
cargo run -- validators list
cargo run -- validators describe placeholder
cargo run -- validators list --format markdown > validators.md
```

## TOML 配置补全与校验器示例

在支持 Taplo 的编辑器中打开仓库根目录即可加载[本地 Schema](docs/Design/03-configuration.md#39-toml-编辑器配置)。导入的工程片段也使用 project Schema。[独立示例](tests/fixtures/standard_project/Validators.toml) 覆盖全部内置规则，现有运行时目标的表集合保持不变。

```bash
cargo run -- schema project
cargo run -- --project tests/fixtures/standard_project/Validators.toml --target showcase --dry-run
```

## 为已有工程配置编辑器

<details>
<summary>展开 VS Code 配置、工程设置与排错说明</summary>

将已安装的 CLI 加入 PATH，在工程根目录使用 Bash 等 POSIX shell 执行以下命令。升级 CLI 后重新生成 Schema。独立 Examples ZIP 已包含 Schema 和 Taplo 配置，可直接打开解压后的示例根目录。

```sh
mkdir -p schemas
config-forge schema project > schemas/configforge-project.schema.json
config-forge schema yaml-project > schemas/configforge-yaml-project.schema.json
config-forge validators list
config-forge validators describe range
```

在工程根目录的 `.taplo.toml` 中加入以下规则，按实际导入路径调整匹配范围，然后用支持 Taplo 的编辑器打开该目录。

```toml
[[rule]]
include = ["ConfigForge.toml", "meta/*.toml"]
[rule.schema]
path = "schemas/configforge-project.schema.json"
```

在 VS Code 中安装 Even Better TOML 和 Red Hat YAML。按实际路径和大小写调整匹配规则，把下面的关联并入工程根目录的 `.vscode/settings.json`。独立 Meta 可改用 `schema yaml-meta` 生成的 Schema，避免同一文件同时匹配两套规则。

```json
{
  "yaml.schemas": {
    "./schemas/configforge-yaml-project.schema.json": [
      "/ConfigForge.yaml", "/ConfigForge.yml",
      "/meta/**/*.yaml", "/meta/**/*.yml"
    ]
  }
}
```

直接下载配套 VSIX 或从示例 ZIP 解压出 `configforge-cfs.vsix`，在 VS Code 扩展面板选择「… → 从 VSIX 安装」。打开 `editor/ConfigForge.cfs`，通过「触发建议」选择 `collection` 模板，用 Tab 切换占位符。扩展提供染色、行注释、括号配对、缩进、折叠和代码片段。

在受信任的工作区中，扩展会自动启动 PATH 中的 `config-forge lsp --stdio`。也可将用户设置 `configforge.languageServer.path` 指向配套可执行文件的绝对路径。输入 `字段名: ` 后触发建议，可选择内置类型以及本文件和直接导入文件中的 enum、struct。输入 `@range(1, ` 可查看第二个参数。编辑未保存的内容也能看到语法诊断和顶层声明大纲。关闭 `configforge.languageServer.enabled`、工作区未受信任或 CLI 不可用时仍有静态支持。

在示例包中打开 `editor/ConfigForge.cfs`，将光标放在 `state: State;` 的类型名上。悬停可以查看枚举值，F12 跳到 `Types.yaml`，在声明处用「查找所有引用」返回使用位置。CFS、TOML、YAML 可以相互引用。修改已打开文件时，语言服务优先使用未保存的内容。

工作区根目录下的 `ConfigForge.toml`、`ConfigForge.yaml`、`ConfigForge.yml`、`ConfigForge.cfs` 可作为默认入口。若入口在子目录，可在文件夹设置中添加 `"configforge.languageServer.projects": ["editor/ConfigForge.cfs"]`。已打开的 CFS 文件和名为 ConfigForge 的配置也会作为入口。编辑器只跟随同一工作区根内的相对导入，类型可见性限于当前文件和直接导入。数据和完整工程检查仍用 CLI。

在 `by_id(id)` 的 `id` 上按 F12 跳到字段声明，按 Shift+F12 查找已加载工程中的引用。把光标放进索引括号，执行「触发建议」可查看当前表的字段。CFS、YAML、TOML 中的字段、表、索引、外键关系、资源类型和搜索路径名都支持这三个操作。

- 在 `@ref(` 或 `target_table` 处选择当前文件或直接导入的表。在 `target_index` 处选择该目标表的索引，在校验规则的 `relation` 处选择当前表的外键关系。
- 在 `@asset_kind(`、`asset_kind` 或 `extends` 处选择可见的资源类型。在资源类型的 `search_paths` 列表中选择项目定义的搜索路径名。实际文件路径不参与符号查询。
- 输入嵌套字段路径时，点号后按所属结构体或片段筛选。若名称有歧义或语句不完整导致没有提示，请先核对导入、引号和括号。

将光标放在类型名 `State` 上，按 F2 输入 `ItemState`，选择预览即可核对 YAML 声明与 CFS 引用。也可以在示例的 `id` 上按 F2，预览字段声明和 `by_id(id)` 中的引用。其他表的同名字段保持不变。

重命名覆盖已加载的 CFS、YAML 和 TOML 中的 enum、struct、字段、表、索引、外键关系名、资源类型和资源搜索路径名。例如，修改表名会更新 `@ref` 和 `target_table`，修改资源类型会更新 `asset_kind` 和 `extends`。请先配置完整的工程入口。改名后自行同步 CSV/XLSX 列名、外部代码等，再执行工程预检。F2 不会移动文件或修改资源路径。若名称有歧义、文件解析失败或内容已变化，请先修复或重新发起重命名。

在 `by_id(id)` 的 `id` 上悬停可查看字段类型和说明。试着把它写成 `idd`，用「快速修复」改回 `id`。CFS、YAML 和 TOML 的已加载配置都支持以下操作。

- 悬停查看表字段、索引列、外键指向、资源类型的继承和搜索路径。语义染色区分声明和已解析的引用，具体颜色取决于主题。
- 在「问题」面板查看未知名称、重复声明、引用歧义和缺少直接导入的提示。快速修复按作用域建议拼写。若已加载的声明只有一个无冲突来源，且能安全插入导入项，还会提供导入建议。
- 省略 `target_index` 时检查目标表主索引。普通外键按声明顺序检查唯一性、列数和各列类型，列表源字段按元素类型比较。枚举须指向同一声明。普通外键区分整数类型，`@ref`、YAML `ref` 和 `foreign_key` 校验器允许整数类型互相引用。索引补全和修复会过滤不兼容的索引。只有一个源字段类型不匹配时，可能提供修改源字段类型的建议。接受前请核对数据范围、其他引用和生成代码。
- `asset` 字段必须指定 `asset_kind`。例如可在 `icon: asset;` 上选择工程已声明的资源类型。编辑器还会提示非资源字段误用该属性、资源类型继承环、默认引用的非法路径、挂载点和扩展名问题。能确定唯一相对路径时，检查名称前后缀、路径前缀及允许和拒绝模式。禁止扩展名时可预览移除扩展名的建议。

保存工程后，在受信任的本地工作区运行命令 `ConfigForge: Validate Project Data and Assets`。扩展使用配套 CLI 按目标读取 CSV 和 Excel 数据，检查字段类型、取值范围、外键及资源引用。资源默认值和数据行按 `require_existing`、`case_sensitive` 和 `require_sidecars` 检查文件、目录大小写和配套文件。这个过程不会生成导出产物。可设置 `"configforge.validation.onSave": true` 在保存配置或 CSV 后复检，默认关闭。单独修改资源文件后请重新运行命令。

在「问题」面板查看 `ConfigForge Data`。例如磁盘上只有 `UI/Icon.png`，输入为 `ui/icon.png`，修正后通过资源规则时，可按 Ctrl+. 替换引用。CSV 可以选择枚举成员、目标键或可用资源进行替换。Excel 问题优先定位到只读工作表中的单元格，缺少位置或索引时显示在工程入口。快速修复不会改写工作簿、创建配套文件或重命名磁盘文件。

**数据值重命名**需要在受信任的本地工作区使用配套 CLI。保存输入并关闭 Excel，在 CSV 或工作表预览的值上运行 `ConfigForge: Rename Data Value`。工作表中可直接按 F2。CSV 的 F2 提供纯文本改动预览，涉及工作簿时请使用上述命令。可在 editor-navigation 示例副本中把 uses.csv 的 42 改为 44，核对预览中的文件和位置再确认。

- 枚举成员连同声明、已索引的默认值和条件标签一起更新。外键连同目标键和匹配引用一起更新，涵盖列表、条件分支和嵌套 JSON。同值的其他表键保持原样。
- 资源引用可批量改指另一个符合所有相关规则的已有资源。磁盘上的资源和配套文件保持原样。
- 命令直接写盘并复检，失败时尝试恢复原文件。编辑器撤销不适用，请先备份。工程已有错误、绑定有歧义或命中公式、富文本等不支持的单元格时停止。

**资源文件改名**使用 `ConfigForge: Rename Asset File and Sidecars`。在 editor-navigation 副本中，右键资源管理器里的 art/Star.svg 或 Star.svg.meta，也可在 CSV 或 Excel 预览的 Star.svg 引用上运行命令。输入 Comet.svg，核对资源、配套文件和数据位置后确认。目录和扩展名保持不变。命令按 `{path}.meta` 等已声明后缀联动改名，更新列表、条件分支和嵌套 JSON 中绑定到同一文件的引用。请先备份、保存输入并关闭 Excel。写盘后会重新解析并逐处核对，失败时尝试回滚，编辑器撤销不适用。

**移动资源或重命名目录**时，先保存输入、关闭 Excel 并备份工程。在 editor-navigation 示例副本的 art 下新建 Icons 文件夹。右键 Star.svg 或 Star.svg.meta，运行 `ConfigForge: Move Asset File and Sidecars` 并选择 Icons。也可以从 CSV 或工作表预览的引用上发起。确认后，检查 uses.csv 和嵌套 JSON 中的 `Icons/Star.svg`。再右键 Icons，运行 `ConfigForge: Rename Asset Directory`，输入 Sprites。整个目录会改名，包括未引用文件和空子目录。

**直接在 VS Code 资源管理器操作**也能联动。保存工程、关闭 Excel 后，拖动已引用的资源或目录、剪切粘贴移动，或按 F2 改名。可同时选中多个资源和配套文件。VS Code 完成移动后，核对提示中的配套文件和引用，选择「Update references and sidecars」。用户设置 `configforge.assets.explorerSync` 默认为 `prompt`，可改成 `always` 自动写盘或 `never` 关闭联动。取消或失败时，VS Code 的原始移动会保留，必要时请撤销原始移动并重试。

**在 VS Code 外移动资源**前，在受信任的本地工作区保存输入、关闭 Excel，运行 `ConfigForge: Check External Asset Moves` 确认已有有效快照。在 Finder、文件管理器或终端移动或改名后，扩展会在收到文件事件、窗口重新获得焦点或重开工作区时检查变化。漏报时可再运行同一命令。核对预览后确认，扩展会补移配套文件，并更新 CSV 和 Excel 的引用，包括列表、条件分支和嵌套 JSON。用户设置 `configforge.assets.externalSync` 默认为 `prompt`，`always` 自动写盘，`never` 关闭检查。跨卷时请保持两卷在线，源和目标须位于参与检查的本地工作区所配置的资源根内。只有原路径消失且另一卷出现唯一的新增同内容文件或完整目录时才会联动。先复制再单独删除原件也可能符合条件，请核对预览。已有副本、多个候选、内容变化或工程输入同时修改时不会据此自动改写。请保留备份，外部移动没有资源管理器撤销记录。

**跨工作区移动**时，可在同一个受信任的多根窗口打开各工程。使用独立窗口时，请在本机用户设置中填写 `"configforge.assets.linkedWorkspaces": ["/Projects/Game", "/Projects/Art"]`，换成包含当前工作区在内的实际绝对目录。此设置允许读写关联目录中的配套文件和工程表格，即使对方工作区已关闭。仅添加可信目录。各工程须能通过资源搜索路径解析移动前后的资源。先保存所有窗口、关闭 Excel，再运行检查命令建立联合快照。参与的窗口须使用同一 VS Code 用户配置、相同的关联目录和支持协同检查的扩展版本。发现未保存的配置、表格、相关资源或配套文件，检测到工作簿锁，或其他参与窗口未响应时，扩展暂停写入。请在对应窗口保存或撤销修改，关闭 Excel，必要时选择 `Retry`。扩展会重新读取已保存的表格并计算引用位置。其他用户配置、未启用扩展的窗口和外部编辑器的未保存内容无法检测。

**从任一参与窗口撤销或重做**时，等待同步完成，再运行 `ConfigForge: Undo Workspace Asset Move` 或 `ConfigForge: Redo Workspace Asset Move`。命令按工作区组恢复上一步的资源、配套文件及各工程的 CSV 和 Excel。遇到较新的编辑、目标占用或未响应窗口会停止。各窗口需共用扩展存储和同一把 VS Code SecretStorage 密钥。本地索引及表格改动前后的完整副本均加密保存。在用户设置 `configforge.assets` 下可调整 `workspaceHistoryMaxSteps`（1–128，默认 24）、`workspaceHistoryMaxMiB`（1–256，默认 64）及 `workspaceHistoryRetentionDays`（1–365，默认 30）。每组撤销和重做合并计量，按加密前表格字节数计算容量。保留期从创建时算起，活动组每小时及回放前清理，关闭的组在下次打开时清理。运行 `ConfigForge: Check and Repair Workspace Asset History` 校验副本并移除损坏及不可达步骤。密钥丢失时请先恢复原配置，清除历史无法撤销。运行 `ConfigForge: Clear Workspace Asset History` 清除记录，或将用户设置 `configforge.assets.workspaceHistory` 设为 `false` 关闭。

原生移动联动成功后，保持焦点在资源管理器，使用「撤销」或「重做」即可同步恢复配套文件和 CSV、Excel 引用，包括列表、条件分支及嵌套 JSON。请等上一步同步完成再继续。会话内最多保留 24 步，文件快照合计最多 64 MiB。重载窗口会清空历史。数据已被修改或目标被占用时，扩展停止恢复，请先反向操作恢复资源位置并处理冲突。

**数据行导航与补全**　在受信任的本地工作区打开示例包中的 `editor-navigation` 文件夹，使用同版本 CLI 和扩展。索引首次使用时按需加载，独立于保存校验。

- 在 CSV 或 Excel 只读视图中悬停，可查看表、字段、目标、源行列、枚举说明、外键目标行或资源路径与配套文件要求。枚举、外键、资源使用不同的语义令牌，实际颜色由 VS Code 主题决定。
- 保存后运行工程校验，在有错误的值上按 Ctrl+.。CSV 会保留单元格引号。Excel 选择带工作表和行列的复制操作，再到原工作簿粘贴、保存并复检。候选只表示可选值，需自行确认业务含义。
- 在 `uses.csv` 的 `42` 上按 F12，跳到 `links.xlsx` 的 Links 工作表。对目标键按 Shift+F12 可反查引用。在 CSV 单元格中按 Ctrl+Space，补全会保留原有引号。复合外键会用其他已填键列筛选候选。
- 运行 `ConfigForge: Open Excel Data Sheet` 打开只读工作表。行首为源行号，各单元格显示列号、字段名和值。在 `item_id=2` 的值上按 F12 可跳回 CSV。在值上按 Ctrl+Space 或运行 `ConfigForge: Copy Cell Completion`，选择候选并复制，再粘贴到 Excel。
- 在 `Busy` 上按 F12 定位 YAML 枚举成员，从成员可反查 CSV 和 Excel 数据。资源值跳到实际文件，也可在资源管理器右键选择 `ConfigForge: Find Asset References`。示例中 `Sun.svg` 缺少配套文件，不进入补全列表。
- 索引采用已保存的工程结构，支持现有 CSV 单元格的未保存值。修改表头、增删行列或更改 Schema 后请先保存。单独改动资源文件后运行 `ConfigForge: Refresh Data Index`。
- 在 `bundles.csv` 或 `bundles.xlsx` 的 Bundles 预览中，对 `links` 数组里的单个编号按 F12，或在目标键上按 Shift+F12 反查每个出现位置。对 `payload.recipients` 内的 `key` 属性名按 F12 可跳到结构体字段，对它的值按 F12 则按同一元素的 `kind` 跳到 items 或 links。试着在 CSV 把 Item 改成 Link，再在对应编号按 Ctrl+Space，候选表随未保存内容切换。
- JSON 对象属性名、枚举成员、资源路径和外键值均支持按位置补全。在空对象 `{}` 中选择属性会插入带 `null` 占位值的成员。Excel 只读视图复制所选片段，粘贴时只替换对应部分。
- 悬停在 JSON 属性名上查看结构体、类型和声明位置。在判别字段上查看当前分支及其他可用目标。列表元素显示带下标的完整路径，属性名和各类值分别按语义染色。
- 在 `bundles.csv` 中把 `[42,43]` 改为 `[49,49]`，保存并校验。在第二个 49 上按 Ctrl+. 选择 43，只有第二个元素会改变。嵌套外键只提供当前分支的候选。未知属性的改名建议排除同一对象已有的名称。
- Excel 修复会复制标明行列和字段路径的 JSON 片段。若操作明确写着复制修正后的 JSON，则替换整个单元格。只有移除单个尾逗号后可完整解析时，才提供该语法修复。
- 外键按无过滤条件的索引键列文本匹配。未知分支不猜测目标。JSON 必须能按 Schema 辨认结构，重复属性或缺失括号时请先修正单元格。

在 CFS 文件使用「格式化文档」统一缩进和空格。在 `[configforge-cfs]` 中设置 `"editor.semanticHighlighting.enabled": false` 可保留基础染色。

纯 Meta 声明可用 `schema meta`，单条校验规则对象可用 `schema validator`。包含工程设置或 assets 的导入片段使用 `schema project`。编辑后仍需运行 `--dry-run` 完成校验。

</details>

## 文档与开发

- [策划改表与排错](docs/Manual/editing.md)、[运行时接入](docs/Manual/runtime-integration.md)、[QA 验收](docs/Design/12-qa.md)。
- [最小工程](docs/Manual/first-project.md)、[配置说明](docs/Design/03-configuration.md)、[CLI 参考](docs/Design/06-export-cli.md#66-cli-总体形式)。
- [完整文档地图](docs/README.md)、[当前实现状态](docs/Design/README.md)、[Design HTML 阅读版](docs/Design/html/index.html)。
- [模块架构](docs/Implementation/01-module-outline.md)、[代码与 commit 规范](docs/code-style.md)、[测试/CI 矩阵](docs/Tech/test-ci-matrix.md)。
- [AGENTS.md](AGENTS.md) 是简短的 agent 入口索引；人工与 AI 辅助开发使用同一套设计与实现文档。

可通过 [GitHub Issues](https://github.com/watsonsong/ConfigForge/issues)反馈问题。代码变更提交前运行 `cargo fmt`、`cargo lint`、`cargo test` 和相关 runtime harness；纯文档变更遵循 [文档维护流程](docs/Tech/documentation-maintenance.md)。

## 开源协议

[Apache License 2.0](LICENSE)。
