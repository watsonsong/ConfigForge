# 文档维护与离线 HTML

## 职责与阅读入口

| 文档 | 面向读者与职责 |
| --- | --- |
| [根 README](../../README.md)、[中文 README](../../README.zh-CN.md) | 用户入口：产品能力、可运行的示例和文档链接；两种语言保持相同功能范围。 |
| [AGENTS.md](../../AGENTS.md) | Agent 的简短入口、选文档规则和工作约束，不复制完整文档目录。 |
| [Documentation/README.md](../README.md) | 唯一完整文档地图与维护规则。 |
| [Design/README.md](../Design/README.md) | 当前产品决策、状态矩阵与专题索引；专题描述当前契约和明确的未来边界。 |
| [Implementation 大纲](../Implementation/01-module-outline.md) | 当前模块、单向依赖、接口职责与实现专题。 |
| [Guides](../Guides/README.md) | 按使用任务组织步骤与示例，规则链接到 Design。 |
| Tech | 工具链、三方依赖、测试/CI 和工程实践。 |
| [DevLogs](../DevLogs/README.md) | 讨论证据、历史方案、评审/coverage 快照和临时实施清单，不作为当前契约。 |

一个主题选择一个权威位置，其他文档用链接引用。新增术语同步 [glossary](../glossary.md)；当前支持、部分支持和未来能力采用 Design 状态词。不要把已完成 Phase/Step 计划、无日期测试数字、失效 Todo 链接保留在当前设计正文；保留必要历史时写入 DevLogs，当前文档只留下现状和真实限制。

## Design HTML 生成

同一条构建命令更新两份离线文件。面向下载用户的[用户版](../Guides/html/index.html)默认打开[快速开始](../Guides/user-manual.md)，目录由[生成器](../../tools/docs/render-design.mjs)中的 editions 显式选择。按任务维护安装、三种入口、VS Code、Agent 和升级步骤。共享语法、CLI、校验器、数据字典、运行时与索引章节直接引用现有 Markdown。发布包只复制用户版并填入 CLI 版本。内部开发链接在用户版保留文字，选入章节的跳转使用本地锚点。新增章节时核对两版目录、离线命令和实际打包内容。

[`Design/html/index.html`](../Design/html/index.html) 内含[互动教程](../Design/html/index.html#lab-bare)和[设计手册](../Design/html/index.html#design-0)。手册完整收录 Design README、各专题、Index Cookbook 和索引选型排错指南，沿用原有章节锚点。教程从两个奖励入口共用每日额度，讲到药剂数据的双端过滤与配套发布，再用标准工程演示六个查询场景和两个存储实验。模拟只展示案例中的字段和文件，不能替代 CLI 验证。工程实际生成的表文档另见 [schema_doc](../Design/11-schema-doc-generator.md)。

在仓库根目录执行：

```bash
npm ci --prefix tools/docs --include=dev
npm run docs:build --prefix tools/docs
npm run docs:check --prefix tools/docs
```

维护工具要求 Node.js 20+，使用 lockfile 固定的 Marked；不会修改 Rust/runtime 依赖。首次安装需要 npm 网络访问，安装后生成与检查均可离线执行。生成器先渲染 README，再按文件名排序收录 Design 根目录全部 Markdown。专题名使用两位编号和可选小写字母（如 `09c-expected-groups.md`），章节锚点沿用编号，插入子专题不会改变后续章节编号。输出统一使用 LF，不写时间戳；内部 Design 链接转换为页面锚点，其余相对链接调整到 HTML 所在目录。重复或缺失内部锚点导致失败。

[示例校验](../../tools/docs/check-index-examples.mjs)随 docs:check 对比 Cookbook 的 TOML 与标准工程，并检查课程编号和入口。两版保留互动教程。设计版继续链接仓库 Markdown 与源码，用户版独立运行，示例命令从 examples 解压目录执行。

HTML 页面离线可读，教程可用左右方向键翻页，手册检索框按章、二级与三级标题筛选。禁用脚本或打印时直接显示对应手册。Design 的 fenced text 流程图按原文保留。不要直接修改 HTML，刷新结果和源文件一起提交。

### 维护互动教程

[渲染脚本](../../tools/docs/render-design.mjs)依次读取[入门讲义](../Guides/tutorial/README.md)和[索引进阶讲义](../Guides/tutorial/indexes.md)。每课保持二级标题、稳定的 `<!-- lesson id -->` 注释、一段引入、三至四项有序步骤、引用块小结和一行资料链接。第 13～14 课只估算操作和空间。第 7～12 课使用[标准工程](../../tests/fixtures/standard_project/)数据，脚本也会内联 [Cookbook](../Guides/index-cookbook.md) 和[选型与排错](../Guides/index-operations.md)。修改样例后同时核对 Rust 运行时测试和离线模拟。

[实验界面](../../tools/docs/tutorial.html)、[入门交互](../../tools/docs/design.js)、[索引实验](../../tools/docs/index-labs.js)和[样式](../../tools/docs/design.css)随构建内联。新增实验时在模板登记 `#lab-课号` 导航，补充预览状态与重置行为。检查真实规则时对照[目标过滤测试](../../tests/cli_integration/target_filtering.rs)和[外键测试](../../tests/cli_integration/relations.rs)。不从其他仓库读取数据或加载脚本。

实验共用本页表单。翻页及往返设计手册时保留改动，刷新或“全部重来”恢复示例。“重置本节”只还原本节负责的输入，后续结果随之更新。新标签页打开单节时，跳过的前置步骤按有效样例处理。第 1～6 课中，前面已试过的错误会暂停相关演练，支持返回修改或在当前页直接修复。暂停是为让初学者沿用同一份数据，不能据此推断单独生成类型也需要通过整份数据校验。

第 7～14 课独立于药剂示例。生成器读取标准工程中双表头、每行一条记录的 CSV。修改数据、讲义、交互或布局后，先重新生成 HTML，再从仓库根运行[浏览器回归测试](../../tools/docs/check-index-labs.mjs)。测试用独立配置启动无头 Chrome，检查两个窗口宽度下的导航、查询、错误与重置。非默认安装可通过环境变量 `CHROME` 指定可执行文件。

```bash
python3 tools/agent_work.py run -- node tools/docs/check-index-labs.mjs
```

**写给独自阅读的新人。** 先描述谁想改哪一格、旧做法如何让玩家看到错误结果，再解释为何需要增加一条规则。每个新术语先说它在本例解决的困难。每节小结既要回答开头的问题，也要说明仍有哪些风险，下一节应能接上。上限和编号都属于示例，改值时核对原文、默认画面、故障状态和返回后的结果。操作顺序用编号，独立的目标视图可以任意切换。

**先选图，再配操作。** 两个奖励入口对一条规则，用汇合图。两个先后到达的请求，用按顺序更新的数量表。上限属于配置，已领数属于服务器状态。视图过滤用两张表的引用关系，发布用新旧版本对照。保留药剂和外观的本地图形，数量为零时显示文字，避免空白被当作故障。

**区分模拟和命令回放。** 第二节单列工作簿真实回放，不能用虚拟药剂值驱动它。报告来自[工作簿用例](../../tests/cli_integration/xlsx.rs)的 xlsx_cli_type_errors_include_sheet_and_physical_cell_in_all_reports 配置与[测试工作簿](../../tests/fixtures/xlsx/sources.xlsx)。更新时在独立目录复制输入，按读者页命令分别验证原始副本和把 invalid 的 B5 改为数字 101 的副本。核对错误码、工作表、行、列、目标、报告错误数、实际输出。保留原始测试样本。第四节两端外键对照属于本地推演，一端通过时仍要展示另一端的结果。

若其他课程复用本讲义，修改后提醒汇编方刷新相应 HTML，检查实验入口是否仍指向同一课。固定的工具提交只标明执行导表的程序版本，配套数据需要另行核对。

复验时按章节核对结果。

1. 签到、副本各申请 2 瓶，上限 3，按入口分开记录会超发 1 瓶。改用共用记录，交换顺序，后到的一方只能领 1 瓶。上限调到 5。第 2 节应带入 5。分别用文字、整数、零和空值检查字段约束。保留一个错误进入下一节，试着修复并恢复 5。
2. 切换客户端和服务端视图，确认私有字段只进入服务端。取消私有设置，带着客户端视图进入第 4 节，仍应看到上限 5。默认过滤客户端的外观行，改成两端可见后应通过。把引用改为 99，两端都应失败。
3. 进入第 5 节就地修复关联。改名后，手写读取器仍查旧名，生成字段采用新名。末节查看拟写入的字段和数值，再拖动发布进度，服务端校验失败时默认模式保留两份旧数据。关闭故障后两份文件都变成新版。该场景以[多目标失败回归](../../tests/cli_integration/multi_target.rs)的发布边界为依据。
4. 依次核对重置本节、全部重来、单节直达、原文章节跳转、标题检索和打印内容。

## 文档变更验证

1. 核对涉及的 CLI、config、源码符号、fixture 与状态矩阵。当前源码和可执行示例用于确认实现事实，目标设计必须明确标记。
2. 运行 `docs:check` 检查本地链接、标题锚点和行内代码中的具体 `src/` 路径。带占位符的路径和围栏代码块不参与路径检查。除 DevLogs 外，Documentation 下的每份 Markdown 都应从[总索引](../README.md)直接链接。
3. README 命令使用真实 fixture 验证；配置片段要注明是否完整可执行。不要把不存在的目录或尚未编写的文档当作入口。
4. Design 变化运行上述 build/check，并检查 HTML 的桌面/窄屏阅读、目录锚点和表格溢出。
5. 纯文档不需要重复运行无关的完整 Rust/runtime 测试；涉及代码、配置或 fixture 行为时仍遵守 [代码规范](../code-style.md)和 [测试矩阵](test-ci-matrix.md)。

仓库内历史文件名 `08-exporter-*` / `09-codegen-*` 为链接稳定保留，正文分别使用 Data Artifact Toolkit / Code Artifact Toolkit；具体生成器见 [generator 目录](../../src/generator/)，例如 `bin` 对应 [binary](../../src/generator/binary/)。不因术语收敛反复重命名专题文件。

## CLI 与手册回归

在仓库根目录构建当前版本，安装上文列出的 Node 依赖后执行：

```bash
cargo build --locked --bin config-forge
npm run docs:cli --prefix tools/docs
```

[CLI 检查](../../tools/docs/check-cli.mjs)默认读取仓库下的 `target/debug/config-forge`（Windows 加 `.exe`）。自定义构建目录可在命令后追加 `-- <可执行文件路径>`，相对路径从仓库根目录解析。CI 在 Rust 集成测试构建 CLI 后运行。

- 比对 [Design 06](../Design/06-export-cli.md) 构建参数表和实际 `--help` 的长选项名称。检查示例中的子命令集合与脚本的预期清单完全一致，并逐个运行 `config-forge <子命令> --help`。增删或重命名子命令时，同步更新示例和预期清单。参数取值及退出码仍由集成测试覆盖。
- 对照 [生成器索引](../Implementation/10-build-module-detail-design.md#内置生成器索引)与当前 CLI 输出的 project Schema，检查配置标识和别名集合。用[引擎映射示例](../Design/13-engine-mappings.md)的 TOML 和 CSV 在临时目录预览所有目标。
- 读取[用户手册](../Design/07-user-manual-and-qa.md)中三个文件名下方的 CSV 和 TOML 代码块，在独立临时目录准备占位资源并运行 doctor 和 dry-run，再对标准校验器示例执行 dry-run。命令采用固定参数，不执行 Markdown 中的任意脚本。修改示例文件名、目标或命令时同步更新检查。

## TOML 与 YAML Schema 更新与校验

`schemas/` 中五份文件是有意纳入版本管理的编辑器输入，可随示例 ZIP 一起分发。修改字段结构、导出类型或校验器时，从仓库根目录重新生成并检查。

```bash
cargo run --quiet -- schema project > schemas/configforge-project.schema.json
cargo run --quiet -- schema meta > schemas/configforge-meta.schema.json
cargo run --quiet -- schema validator > schemas/configforge-validator.schema.json
cargo run --quiet -- schema yaml-project > schemas/configforge-yaml-project.schema.json
cargo run --quiet -- schema yaml-meta > schemas/configforge-yaml-meta.schema.json
npm ci --prefix tools/docs --include=dev --ignore-scripts
npm run schemas:check --prefix tools/docs
cargo test --test cli_integration validators::
```

使用 Node.js 20 以上版本。smol-toml 将工程片段解析为普通对象，Ajv 按 Draft 7 检查 Schema、全部内置示例及非法组合。版本由 tools/docs/package-lock.json 固定。两者只用于开发和 CI，已分发的 CLI 离线生成 Schema 无需 Node.js。新增规则需同时补充 [校验器示例](../../tests/fixtures/standard_project/Validators.toml)。
