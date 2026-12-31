# 文档维护与离线 HTML

## 职责与阅读入口

| 文档 | 面向读者与职责 |
| --- | --- |
| [根 README](../../README.md)、[中文 README](../../README.zh-CN.md) | 用户入口：产品能力、可运行的示例和文档链接；两种语言保持相同功能范围。 |
| [AGENTS.md](../../AGENTS.md) | Agent 的简短入口、选文档规则和工作约束，不复制完整文档目录。 |
| [docs/README.md](../README.md) | 唯一完整文档地图与维护规则。 |
| [Design/README.md](../Design/README.md) | 当前产品决策、状态矩阵与专题索引；专题描述当前契约和明确的未来边界。 |
| [Implementation 大纲](../Implementation/01-module-outline.md) | 当前模块、单向依赖、接口职责与实现专题。 |
| [Manual](../Manual/README.md) | 按使用任务组织步骤与示例，规则链接到 Design。 |
| Tech | 工具链、三方依赖、测试/CI 和工程实践。 |
| [Archive](../Archive/README.md) | 讨论证据、历史方案、评审/coverage 快照和临时实施清单，不作为当前契约。 |

一个主题选择一个权威位置，其他文档用链接引用。新增术语同步 [glossary](../glossary.md)；已支持和部分支持的能力采用 Design 状态词。不要把已完成 Phase/Step 计划、无日期测试数字、失效 Todo 链接保留在当前设计正文；保留必要历史时写入 Archive，当前文档只留下现状和真实限制。

## 中英文 README

[首页信息顺序](../Design/README.md#首页信息顺序)适用于 README、Wiki、Pages 和离线手册。[首页文案与语言入口](../../tools/docs/journey.mjs)复用[语言名称和导出分组](../../tools/docs/catalog.mjs)。新增语言时一起更新双语接入小节、中文快速开始和文档地图。首页仅展示名称，接入章提供逐语言链接。README 与 Wiki 共用性能表，Pages 按同一组中位数绘图，所有条形共用零点和最大值。

[首屏生成器](../../tools/docs/readme.mjs)更新两个 README 的 `generated:sword` 区域及基准文档的 `generated:measurements` 区域。`docs:build` 刷新，`docs:check` 检查差异。入口命令与 DSL 来自快速开始，主键查询来自[示例包的 Lua 脚本](../../tools/distribution/cases/read_sword.lua)。[首页数据](../../tools/docs/reference.mjs)统一计算导出类型、校验器数量和[实测统计](../../tools/docs/measurements.mjs)。[任务分组](../../tools/docs/catalog.mjs)按 Schema 和注册表核对完整性，规则名链接从配置示例标题提取。性能数字属于该版本和测试环境。

`check-cases.py` 在解压的示例包中用 Python 检查 JSON，用 Lua 5.3+ 调用生成的模块。覆盖正常读取、预期值与旧数据不一致、越界输入、修复及还原。新增字段练习使用同一个 `read_sword.lua` 的可选价格参数，旧的一参数调用继续检查攻击力。英文版直接提取中文快速开始的命令块。

首次发布前，两份 README 优先使用仓库内相对链接和 main CI 的成功推送。下载对应平台和 examples 两个附件，解开外层归档后核对版本。CI 附件不可用时，在仓库根目录运行 `cargo build --locked` 和 `python3 tools/distribution/try_sword.py`。[源码试用](../../tools/distribution/try_sword.py)在临时目录复用打包器的读回检查。非默认构建位置用 `--cli` 指定可执行文件。

快速开始中的本地清单检查仅读取用户选择的 `examples.json`，从已收录的手册命令中选出包内存在的脚本。清单内容不上传、不执行。开发版源码手册没有固定版本时展示所需版本，已固定的发行或 CI 手册遇到不匹配版本则提示换包。仍需核对本机 CLI 版本。

## Wiki、Pages 与离线手册

[产品分工](../Design/README.md#用户文档的统一发布)对应一份[章节目录](../../tools/docs/manual.mjs)。每项指定 Markdown、HTML 锚点、Wiki slug。保留已有地址。用户版章节裁剪、示例路径替换先执行一次，再由 HTML 和 [Wiki 生成器](../../tools/docs/render-public.mjs)共享。课程从同一份讲义提取，Wiki 用在线实验链接替换课程标记。未选入的内部资料只保留文字。

安装下节依赖后，在仓库根目录执行以下命令。发布测试使用 Python 3.11+ 和临时目录。

```bash
npm run docs:build --prefix tools/docs
npm run docs:check --prefix tools/docs
npm run docs:public --prefix tools/docs
python3 tools/agent_work.py run -- python3 tools/docs/check-public.py
```

直接打开 `target/public-docs/pages/index.html`，在同级 wiki 目录检查 Home、侧栏、页脚和各章。预览链接指向正式站。CI 的 documentation-preview 保留 14 天，独立于十个发行附件。正式构建的 DOCS_VERSION 为不含 v 的三段版本号。

### 产品首页与直达链接

线上根地址和 `#home` 打开产品首页，本地双击进入快速开始。预览时点击左上角标志。分享手册使用 `#design-0`，分享实验使用对应的 `#lab-…`。已打开页面内切换保留表单，复制链接不携带输入。

[首页模板](../../tools/docs/home.html)从生成器复用章节导航和讲义标题。每个 data-topic 指定一组的首课，后续课自动归入这组。[首页交互](../../tools/docs/home.js)与第三课共用字段投影逻辑和目标选择，样式见[首页样式](../../tools/docs/home.css)。修改后重新生成 HTML，执行下文浏览器回归。测试通过固定宽度 iframe 验证真实视口、首页与手册入口、字段切换、错误恢复和分组导航。

铁剑预览由 [game-cases.mjs](../../tools/docs/game-cases.mjs)读取快速开始和 Lua 脚本，由 [queries.js](../../tools/docs/queries.js)处理浏览器模拟。根页与分章首页先试填 150 再恢复 15。五个案例在 file 协议使用 `data-page` 查找本地正文，在线打开规范分章。浏览器测试覆盖新旧清单、错误恢复、两种语言的案例内容和返回路径。

### 双语章节和工程案例

- [共享目录](../../tools/docs/manual.mjs)的 Wiki slug 同时决定 Pages 的小写路径。保留已有 slug，新增主题同步在[英文讲义](../Manual/english.md)添加二级标题，格式为 `## Quick-Start | English title`。讲义中的双花括号引用[公共片段](../../tools/docs/guides.mjs)，不复制 CSV、CLI 命令或生成代码。缺页、重复主题和缺失片段都会中止生成。
- [分章生成器](../../tools/docs/chapters.mjs)在 pages 下生成两种语言的目录、章节、案例、共享 CSS 和 sitemap.xml。根目录 index.html 仍与正式版单文件手册逐字节相同。只替换根文件会遗漏分章内容，部署使用整个 pages 目录。站点地图提交地址为 https://watsonsong.github.io/ConfigForge/sitemap.xml 。
- 本地预览可打开 `target/public-docs/pages/en/index.html` 或 `target/public-docs/pages/zh-CN/index.html`。线上独立链接使用目录地址。Wiki 的 Home-en 与 EN- 前缀页由英文讲义生成。单文件优先打开内嵌章节和英文讲义，下载和仓库链接需联网。
- 案例共享[标准工程](../../tests/fixtures/standard_project/)、[查询示例](../Manual/index-cookbook.md)和[查询逻辑](../../tools/docs/queries.js)。运行 `npm run docs:cli --prefix tools/docs` 对照实际导出的 JSON，修改副本中的门槛和区间后重验。浏览器测试覆盖中英文案例与目录。发布测试检查静态正文链接、语言互链、canonical 和站点地图。

### 手册覆盖与首页证据

[参考生成规则](../../tools/docs/reference.mjs)按章节选取已发布用法。新增专题时核对筛选边界与现有锚点，保持正文中的已知限制。参数表使用项目 Schema，校验器取字段和表规则的并集。导出类型按生成器计数，别名单列。同名字段位于不同块时按不同路径统计。动态选项、业务语义和语言差异仍需人工核对。

运行 `npm run docs:cli --prefix tools/docs` 核对 CLI 与声明，输出 `target/documentation-coverage.json`。标准工程的首页反查记录由 [references.mjs](../../tools/docs/references.mjs) 调用配套 CLI 生成。修改示例后在仓库根目录执行 `node tools/docs/references.mjs`，检查变化，重建手册。反查只展示 client 的直接引用，查询其他目标时需重新执行。

[基准样本](../../tools/docs/benchmark.json)供中英文 README、离线首页和分章首页共用。[更新步骤与统计口径](build-benchmarks.md#更新公开样本)使用同一工作簿生成器，核对三种导出文件的摘要。历史 CSV 样本保留在归档中。发布构建不重新计时。

### 校验器与导出示例

[分类生成器](../../tools/docs/catalog.mjs)从 09b 配方和 09a 扩展提取各规则第一个 TOML 声明。保留单个规则的小节与标题锚点。新增规则时补充[英文失败与修复说明](../../tools/docs/catalog-examples.mjs)，若示例报错与规则名不同，在分类生成器中指定诊断后缀。导出声明使用标准工程 client 下该类型的首个任务，补充产物相对路径及双语读取方法。README 使用生成的 [English examples](../Manual/catalog.en.md) 与[中文导出示例](../Manual/catalog.zh-CN.md)，中文规则直接链接原文。勿手动编辑生成页。

`npm run docs:build --prefix tools/docs` 更新生成物。`schemas:check` 核对声明，`docs:check` 检查目标小节，`docs:cli` 在临时目录运行标准工程并验证示例产物。浏览器检查双语分类表的逐项跳转、配置标识与错误码入口。

### 首次启用与重试

从 main 手动运行 **Publish documentation**，将标签留空可执行只读演练。工作流构建预览、验证发行包一致性、检查试用附件与站点设置，并在 Wiki 检出副本上预览差异。该路径没有写权限，不推送、不部署，也无法证明正式写权限已开通。

- `python3 tools/distribution/ci_downloads.py --check` 用已登录的 gh 检查最近成功的 main 推送，按构建矩阵核对同一 SHA 的附件是否存在、非空、未过期。Zed 为额外附件，单独列出。摘要记录构建当时的可用性，附件过期后请使用源码路径。
- 运行 `npm run docs:public --prefix tools/docs` 后，可用 `python3 tools/docs/sync-wiki.py target/public-docs/wiki <Wiki检出目录> --dry-run` 查看新增、更新、清理与冲突。目标须是独立目录，预览不会写入。正式同步前也会再次检查。开发版与稳定版的版本标记不同，预览的更新数量可能不同。
- 仓库 HTML 使用成功构建入口和 `data-download` 区分示例与发行页。打包时[版本替换脚本](../../tools/distribution/edition.py)去掉标记，替换为同次 CI 或固定版本链接。Pages 分章可直接使用同目录的游戏示例包。

先运行 `python3 tools/docs/verify_publication.py --preflight`。它通过已登录的 gh 读取 Pages 来源，再匿名检查 Wiki 跳转，不修改设置。Pages API 返回 404 时同时核对账号权限与站点配置。发布后按实际标签运行 `python3 tools/docs/verify_publication.py vX.Y.Z`，加 `--channel pages`、`--channel wiki` 或 `--channel downloads` 可单独复查。Zed 的 CI 附件为直接下载的 ZIP，`README.md` 来自[安装说明](../../editors/zed/INSTALL.md)。安装时核对 `BUILD.txt`，与双层压缩的 CLI 包使用同一提交。CI 的[构建摘要](../../tools/distribution/ci_downloads.py)只列同次构建的附件，不能替代匿名正式版验收。

1. 在仓库 Settings 开启 Wiki，限制写入者。初始化 Wiki 仓库时可用 Home 占位，首行单独填写 `<!-- Generated by ConfigForge -->` 并换行。已有内容先迁移到独立页面。[同步脚本](../../tools/docs/sync-wiki.py)遇到未标记的同名文件会停止，只删除带标记的过期页面。生成页面由主仓库管理。
2. Settings → Pages 的 Source 选择 GitHub Actions。允许 main 部署到 github-pages 环境，确认 Actions 可以写入 Wiki。站点根地址为 https://watsonsong.github.io/ConfigForge/ 。
3. 从 main 运行 Release 的 publish 模式。推送标签、verify 和 draft 不部署。发布成功后，[文档工作流](../../.github/workflows/documentation.yml)核对最新发布标签、主线提交和发行说明中的提交标记，从该标签验证 Wiki 和 HTML。公开站点使用正式 docs.zip 内的 index.html，逐字节对照失败时两个渠道均停止。
4. Pages 和 Wiki 分别部署。失败后可重跑失败的 job，或从 main 单独运行 Publish documentation，填写当前最新正式标签。不会重发二进制。第一阶段只同步正式标签，正文勘误随下一版交付。上线后检查首页版本、Wiki 导航、实验直达与下载包。

部署成功后 `verify-public` 使用[匿名检查脚本](../../tools/docs/verify_publication.py)核对最终地址、标题、版本、关键锚点和两种 ZIP 的清单。等待缓存更新后也可运行 `python3 tools/docs/verify_publication.py vX.Y.Z` 单独复查。脚本只读，不触发部署。首次发布前运行 `check-public.py` 使用本地生成物和错误跳转样本测试同一检查逻辑。

## Design HTML 生成

同一条构建命令更新两份离线文件。面向下载用户的[用户版](../Manual/html/index.html)默认打开[快速开始](../Manual/README.md)，目录由[共享目录](../../tools/docs/manual.mjs)显式选择。按任务维护安装、三种入口、VS Code、Agent 和升级步骤。共享语法、CLI、校验器、数据字典、运行时与索引章节直接引用现有 Markdown。发布包只复制用户版并填入 CLI 版本。内部开发链接在用户版保留文字，选入章节的跳转使用本地锚点。新增章节时核对两版目录、离线命令和实际打包内容。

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

[渲染脚本](../../tools/docs/render-design.mjs)依次读取[入门讲义](../Manual/tutorial/README.md)和[索引进阶讲义](../Manual/tutorial/indexes.md)。每课保持二级标题、稳定的 `<!-- lesson id -->` 注释、一段引入、三至四项有序步骤、引用块小结和一行资料链接。第 13～14 课只估算操作和空间。第 7～12 课使用[标准工程](../../tests/fixtures/standard_project/)数据，脚本也会内联 [Cookbook](../Manual/index-cookbook.md) 和[选型与排错](../Manual/index-operations.md)。修改样例后同时核对 Rust 运行时测试和离线模拟。

[实验界面](../../tools/docs/tutorial.html)、[入门交互](../../tools/docs/design.js)、[索引实验](../../tools/docs/index-labs.js)和[样式](../../tools/docs/design.css)随构建内联。新增实验时在模板登记 `#lab-课号` 导航，补充预览状态与重置行为。检查真实规则时对照[目标过滤测试](../../tests/cli_integration/target_filtering.rs)和[外键测试](../../tests/cli_integration/relations.rs)。不从其他仓库读取数据或加载脚本。

第 0 课用铁剑演示单个整数的修改、报错与恢复。点击首页课程卡、课程目录或“用标准数据独立体验”会重建实验起点。点击上一步、下一步或使用左右键会继续当前数据。翻页及往返设计手册时保留改动，刷新或“全部重来”恢复示例。“重置本节”只还原本节负责的输入，后续结果随之更新。新标签页打开单节时，跳过的前置步骤按有效样例处理。第 1～6 课中，前面已试过的错误会暂停相关演练，支持返回修改或在当前页直接修复。暂停是为让初学者沿用同一份数据，不能据此推断单独生成类型也需要通过整份数据校验。

第 7～14 课独立于药剂示例。生成器读取标准工程中双表头、每行一条记录的 CSV。修改数据、讲义、交互或布局后，先重新生成 HTML 和分章页面，再从仓库根运行[浏览器回归测试](../../tools/docs/check-index-labs.mjs)。测试用独立配置启动无头 Chrome，检查两个窗口宽度下的导航、查询、错误与重置。非默认安装可通过环境变量 `CHROME` 指定可执行文件。

```bash
npm run docs:public --prefix tools/docs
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

1. 核对涉及的 CLI、config、源码符号、fixture 与状态矩阵。当前源码和可执行示例用于确认实现事实，未采纳的方案放入 Archive。
2. 运行 `docs:check` 检查本地链接、标题锚点和行内代码中的具体 `src/` 路径。带占位符的路径和围栏代码块不参与路径检查。当前文档从[总索引](../README.md)直接链接。归档由[历史索引](../Archive/README.md)覆盖，检查链接和锚点，保留历史行内代码中的旧路径。
3. README 命令使用真实 fixture 验证；配置片段要注明是否完整可执行。不要把不存在的目录或尚未编写的文档当作入口。
4. Design 或 Manual 变化运行上述 build/check，并检查 HTML 的桌面/窄屏阅读、目录锚点和表格溢出。
5. 纯文档不需要重复运行无关的完整 Rust/runtime 测试；涉及代码、配置或 fixture 行为时仍遵守 [代码规范](../code-style.md)和 [测试矩阵](test-ci-matrix.md)。

## CLI 与手册回归

在仓库根目录构建当前版本，安装上文列出的 Node 依赖后执行：

```bash
cargo build --locked --bin config-forge
npm run docs:cli --prefix tools/docs
```

[CLI 检查](../../tools/docs/check-cli.mjs)默认读取仓库下的 `target/debug/config-forge`（Windows 加 `.exe`）。自定义构建目录可在命令后追加 `-- <可执行文件路径>`，相对路径从仓库根目录解析。CI 在 Rust 集成测试构建 CLI 后运行。

- 比对 [Design 06](../Design/06-export-cli.md) 构建参数表和实际 `--help` 的长选项名称。检查示例中的子命令集合与脚本的预期清单完全一致，并逐个运行 `config-forge <子命令> --help`。增删或重命名子命令时，同步更新示例和预期清单。参数取值及退出码仍由集成测试覆盖。
- 对照 [生成器索引](../Implementation/10-build-module-detail-design.md#内置生成器索引)与当前 CLI 输出的 project Schema，检查配置标识和别名集合。用[引擎映射示例](../Design/13-engine-mappings.md)的 TOML 和 CSV 在临时目录预览所有目标。
- 读取[用户手册](../Manual/first-project.md)中三个文件名下方的 CSV 和 TOML 代码块，在独立临时目录准备占位资源并运行 doctor 和 dry-run，再对标准校验器示例执行 dry-run。命令采用固定参数，不执行 Markdown 中的任意脚本。修改示例文件名、目标或命令时同步更新检查。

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

### 游戏案例与下载包

在 [案例清单](../../tools/distribution/cases/scenarios.json) 维护中英文问题、预期结果、错误码及 CSV 物理行号（含表头和说明行）。标准工程维护表、类型和校验器，同名 Rust 文件维护运行时断言。首页铁剑 CFS 示例取自快速开始。生成器使用 Python 3 打包，Pages 的 game-systems.zip 和发布版 examples 共用 [打包函数](../../tools/distribution/case_bundle.py)。不要手改生成的 Wiki 或复制标准工程到文档目录。

在仓库根目录构建调试版 CLI 并运行 `npm run docs:public --prefix tools/docs` 后，执行 `python3 tools/agent_work.py run -- python3 tools/docs/check-cases.py`。检查器解压实际下载包，逐项执行独立入口。浏览器检查负责中英文滑块和窄屏布局，不能代替真实导出。新增系统时同步更新章节预览、链接检查和运行清单。

### CFS 高亮与品牌图

CFS 代码围栏使用 `cfs`。构建时读取 VS Code 扩展的 [TextMate 语法](../../editors/vscode/syntaxes/cfs.tmLanguage.json)，在 HTML 内输出带样式的文本。调整语法规则时同时检查 [渲染器](../../tools/docs/cfs.mjs) 对规则结构的支持，运行 docs:check 和 Chrome 颜色检查。Wiki 保留源代码，配色由平台决定。

[图标](../brand/configforge-icon.svg) 嵌入单文件手册，分章页面共用一份静态资源。中英文 README 使用图标和文字标题，英文 Wiki 首页采用[横幅](../brand/configforge-banner.svg)。Wiki 按发布标签引用仓库资源。

### DSL 入门与任务导航

[快速开始](../Manual/README.md) 的 sword/items.csv、sword/ConfigForge.cfs 和第一条导出命令是入门样例来源。首页提取表声明，英文指南复用完整代码，[打包器](../../tools/distribution/sword.py) 提取原文到 examples 的 sword 目录。保持文件标记和围栏相邻。修改后运行 docs:cli，验证有效值、越界诊断、恢复后的 JSON，以及[语法参考](../Manual/dsl.md)中默认行号、目标、类型和掉落索引的组合。打包时再检查解压后的输出，避免空表通过。

[任务目录](../../tools/docs/manual.mjs) 同时控制单文件导航、首页、双语分章和 Wiki。移动章节保留标识和 slug。教程从 lab-sword 开始，lab-bare 仍对应共享额度。源码示例和实现资料使用仓库链接，正式包与线上发布均固定到该版本。离线阅读章节无需网络，访问仓库链接需联网。

### 首页试用路径

[运行时示例](../../tools/docs/journey.mjs)从标准工程 C#、C++ 测试提取任务 5001 的关联断言，链接由手册对应语言的标题生成。命令来自[随包说明](../../tools/distribution/cases/README.md)。首页、Wiki 和 README 使用相同的任务顺序，维护时区分 `review` 修复副本和两个独立读取器的原始数据。

修改后运行 `docs:public`，再用 `python3 tools/agent_work.py run -- python3 tools/docs/check-cases.py` 验证可下载示例。浏览器检查覆盖铁剑越界与恢复、任务回放、语言按钮、代码片段与窄屏换行。

### 规则、错误码与阅读位置

[规则路径](../../tools/docs/catalog.mjs)从原配方取得章节和锚点。[错误码字典](../../tools/docs/diagnostics.mjs)核对诊断注册表并复用配方里的修复说明。新增规则时在原配方维护示例和修复方法，检查其代表性失败是否匹配实际错误码。同一规则可能报出其他诊断，字典仍保留完整条目。

[跨渠道检查](../../tools/docs/check-public.py)调用 [Markdown 路径检查](../../tools/docs/check-routes.mjs)，逐节核对 README 分类、索引、Wiki 与双语深链，再用同一组路径检查 Pages 和发行包内的手册。发布后的匿名检查另查版本、锚点和 `range` 往返，网络失败会显示目标地址。

[浏览器回归](../../tools/docs/check-index-labs.mjs)用同一份手册替换发行版本并在本地打开。历史记录保存小节和相对偏移，跨文件往返借用当前标签页的会话存储，目标地址必须一致且在 30 秒内接收。离线继续阅读只在本机保存小节、片段、宽度和偏移，宽度变化时回到小节。带片段的新链接优先打开指定位置。

### Wiki 导航与分享预览

[Wiki 导航生成器](../../tools/docs/wiki.mjs)复用任务目录、分章标题、教程标识和游戏案例清单。调整常用入口时同时检查两种语言的首页和共享侧栏。页内目录优先提取二级标题，二级标题较少时补充三级标题。CLI 选项沿用自己的索引。公共页脚显示版本，章节末尾返回同语言目录和互动示例。构建时核对 Wiki 页面和小节，发布后由[匿名访问检查](../../tools/docs/verify_publication.py)验证真实页面、参数锚点及分享图片。

[分享信息](../../tools/docs/sharing.mjs)复用规范地址和章节摘要。修改[品牌横幅](../brand/configforge-banner.svg)后运行 `npm run docs:public --prefix tools/docs`，构建工具用固定版本的 resvg WebAssembly 在发布目录生成一张 1280×640 PNG。无需维护另一份图稿，渲染器不随手册或网页交付。发布后用中英文链接抽查分享平台实际显示的标题、摘要和图片。

[浏览器检查](../../tools/docs/check-index-labs.mjs)每种屏宽启动一次 Chrome，每页使用新 iframe。页面断言和进程退出状态都必须通过。测试覆盖键盘检索、历史恢复、复制受限时的手动选择、长命令和参数表。打印检查在测试页面应用打印样式，确认控件隐藏且正文不超宽，不验证实体打印机分页。可附加 `--cli-only` 复查单文件和双语命令页。

### 阅读位置与双语映射

[分章生成器](../../tools/docs/chapters.mjs)使用中文讲义的 `<!-- lesson ID -->` 确定实验归属，英文小节用 `{{lab_ID}}` 引用同一实验。不要用标题顺序推断对应关系。[配对逻辑](../../tools/docs/reading.mjs)按任务、相同锚点和实验 ID 建立映射，Pages 与离线手册共用。校验配对时同时检查两个方向，保留旧锚点。案例列表沿用示例清单。

[阅读器](../../tools/docs/reader.js)用历史记录保存视口宽度、锚点和偏移。离线文件按路径记住最近小节，本地存储不可用时仍可通过文件内链接导航。复制在线链接沿用规范地址，下载与外部链接标记需联网。搜索索引只在首次打开或语言改变后按需构建。

用 `check-index-labs.mjs --manual-only` 复测断网刷新、重开和语言切换，完整检查还覆盖分章和窄屏。8.4 本地样本约 1.44 MiB。禁用外部域名解析，使用独立 Chrome 配置在 1280 × 900 窗口分别打开两种语言的快速开始。从打开搜索框到输入 `CF_VALIDATION_FOREIGN_KEY` 并读取首条结果布局，三次中位数中文约 106 ms、英文约 26 ms。只计浏览器内首次索引、查询和布局，不含浏览器启动时间。暂时保留单文件交付。这组本机观察值不作为跨平台性能门槛。

### 任务改表案例

[review.json](../../tools/distribution/cases/review.json) 保存 CLI 参数，[review.lua](../../tools/distribution/cases/review.lua) 保存客户端读回代码。[双语步骤](../../tools/docs/review.mjs)和[运行脚本](../../tools/distribution/cases/review.py)共用两者。执行 [check-cases.py](../../tools/docs/check-cases.py) 会从实际示例包运行 `review`，检查目标差异、引用来源、二跳依赖、外键失败、单字段变更和 Lua 读回。更改名字表或快照主键要求时复核 `snapshot_project`。Wiki 码表从同页错误标题提取，首页和错误字典共用 `quest-5001` 锚点。

[首页回放记录](../../tools/docs/review-result.json)只保存运行时观测结果，客户端引用明细直接读取已有的 `references.json`。变更标准工程后，在仓库根目录执行以下命令，检查差异后再更新记录。不要把每次运行的耗时、绝对路径或修改时间写入回放文件。

```sh
python3 tools/agent_work.py run -- sh -ec '
  python3 tools/distribution/source_case.py review --cli target/debug/config-forge --output "$AGENT_WORK/ore"
  diff -u tools/docs/review-result.json "$AGENT_WORK/ore/review-result.json"
'
```

若差异符合预期，在同一临时任务中用 `cp "$AGENT_WORK/ore/review-result.json" tools/docs/review-result.json` 替换 `diff` 命令。重建手册与 Pages，再执行 `check-cases.py`，确保解压后的真实脚本、网页回放和 Lua 输出一致。Chrome 回归覆盖两端引用切换、错误码链接、修复、文件更新、读回和重新开始。

### 试用入口与子命令

- [下载路径](../../tools/docs/downloads.mjs)把仓库中的示例下载入口转换为构建期链接。仓库原文保留同次 main CI 的路径，独立 Pages 使用同目录示例，正式手册和 Wiki 使用固定标签的完整示例。修改下载文案时同步更新映射，并用 `check-public.py` 检查两种语言的实际目标。
- [子命令参考](../../tools/docs/cli-commands.mjs)共用 clap 参数、[改表指南](../Manual/editing.md)中的标准工程命令、铁剑和 DSL 掉落表。新增命令时在设计 06 保留来源示例，在生成器登记双语任务及命令参数数组。`docs:cli` 对照实际帮助并执行参数数组，输出重定向仅写临时目录。`lsp --stdio` 的持续会话由[协议测试](../../tests/lsp.rs)检查，手册命令使用单次检查模式。
- 以 `config-forge 子命令` 作为相同的小节标题，自动生成双语跳转、Wiki 目录和检索结果。保留完整诊断优先级。短参数名存在于多个命令时列出全部适用命令，顶层构建参数仍先匹配其定义。

### 搜索、错误码与复制

- [构建参数参考](../../tools/docs/cli-reference.mjs)从[设计 06](../Design/06-export-cli.md)的选项表提取用法和中文说明，从[CLI](../../src/cli.rs)的字段注释读取英文帮助。修改参数时同步这两处，保留参数全名作小节标题。并发上限取自构建选项。生成文档无需编译，`docs:cli` 用实际 `--help` 对照并在临时铁剑工程执行示例。
- 复制含错误码的诊断时优先打开错误字典。输入完整参数或带值参数时优先打开参数定义。新增自然语言问题时，在[检索测试](../../tools/docs/check-search.mjs)中同时验证两种语言的目标小节。不同标题的等价步骤维护在[小节映射](../../tools/docs/reading.mjs)中，找不到对应小节时回到章节开头。
- [阅读工具](../../tools/docs/reader.js) 由单文件手册内嵌，分章页面共享 reader.js。顶栏搜索也可用 Ctrl+K 或 ⌘K 打开。目录输入框只筛选标题。可粘贴 CLI 报错或输入“空池漏检”。[排序逻辑](../../tools/docs/search.mjs)优先匹配已知错误码，再匹配小节、任务、全文及[术语表](../glossary.md)中的同义词，支持空格分隔的多个关键词。Enter 打开第一条，Esc 关闭。
- 单文件离线检索当前文件中的章节和互动讲义。Pages 分章从[生成的章节](../../tools/docs/chapters.mjs)按语言提取正文，首次搜索加载同目录的 search-语言.js。根页和离线文件内嵌中英文正文和案例，按当前阅读语言搜索。发布时保留这些相对路径，分章预览请保留整个 pages 目录。Wiki 使用 GitHub 自身的搜索、复制及代码渲染。
- [字典生成器](../../tools/docs/diagnostics.mjs) 读取 [Rust 注册表](../../src/diagnostic/code.rs)，复用案例清单关联报错。添加代码时检查[英文修复建议](../../tools/docs/diagnostic-hints.mjs)的匹配范围。若构造器或字符串格式变化，更新提取规则。未解析项、重复标识、丢失的案例错误码和缺少译文会使构建失败。
- [代码渲染](../../tools/docs/reader.mjs) 复用 CFS 扩展语法和构建期 highlight.js。保留语言围栏，未知语言按纯文本处理。复制按钮在代码块外，剪贴板不可用时尝试浏览器复制并保留手动选择。
- docs:check 验证高亮文本与诊断覆盖，check-public.py 检查每条索引的语言、目标和锚点。Chrome 测试验证窄屏检索、错误定位和复制按钮传给剪贴板的原文，使用替身避免改写系统剪贴板。
- [双语映射](../../tools/docs/reading.mjs)复用分章正文、同名锚点和教程标记。标题不同且确实等价时才添加小节配对。其余跳转至对应章节。复制链接使用 Pages 规范地址，浏览器禁止写剪贴板时可以手动复制。浏览器后退可恢复当前历史条目的查询和滚动位置。
- [固定查询集](../../tools/docs/check-search.mjs)随 docs:check 检查任务前三项和注册表所有错误码首项，check-public.py 同时核对离线标题对应的 Pages 锚点。6.4 本地参考值为单文件约 1.36 MiB，英文、中文索引约 128、570 KiB。Node 24 对每种语言执行 229 次检索约 4–12 ms，未计加载、建索引和 DOM 渲染。该数据仅用于观察变化。

### 建模实验与案例预览

[建模篇](../Manual/tutorial/modeling.md) 的课号为 15～17，课程入口可独立使用。任务枚举、消耗最小值和片段规则由标准工程的 Meta 提供，任务 5002 读取两组展开列。课堂只验证展示的字段和片段组合。新增或更换标准数据时，运行 CLI 检查和浏览器验收。

[案例配置](../../tools/docs/game-cases.mjs) 选择数据与默认输入，[互动组件](../../tools/docs/case.js) 和样式由离线首页及双语分章共用。经验门槛、区间、票号和互斥组查询复用[查询函数](../../tools/docs/queries.js)。浏览器抽取使用随机票号，验收检查重算权重和互斥关系。Rust 案例使用固定票号复现。基准表下方的测试环境和方法采用 14px 次级说明样式，始终显示测量边界。

各语言的读取器共用标准工程 harness，文件和依赖维护在[读取器清单](../../tools/distribution/cases/readers.json)。更新断言时检查 `tools/docs/reference.mjs` 的代码摘录，运行命令只在中文运行时手册维护，英文由 `guides.mjs` 提取。`check-cases.py` 还需要 .NET 8 SDK、CMake 3.20+、CTest、C++17 编译器、Node.js 与 tsc、Lua 和 JDK。Kotlin/JVM 复用 Java 目录的源码。缺少 kotlinc 时本地批量检查跳过 Kotlin，专用 CI 执行[解压及改价检查](../../tools/distribution/check_kotlin.py)。新增读取器文件时核对 `copy_reader`，避免把本地构建目录打入下载包。

### 示例包与版本验收

C# 和 C++ 的格式、模块与示例文件共用 [readers.json](../../tools/distribution/cases/readers.json)。在[示例说明](../../tools/distribution/cases/README.md)维护 `--runtime` 命令，双语接入章复用同一组命令。网页只在本地检查清单，实际源文件由 [consumer.py](../../tools/distribution/cases/consumer.py) 检查，打包测试用解压后的独立 Runtime 编译示例。更新模块时同时验证缺文件和错版本提示。

[共用打包与解压检查](../../tools/distribution/case_bundle.py)用 `SHARED` 和 `FULL_ONLY` 区分两种包。新增入口时提供固定参数，在快速开始按可用包分开写代码块。英文直接提取这些代码块。铁剑文件来自快速开始，读取脚本随 `cases/` 分发。`check-cases.py` 运行网页包的预检、铁剑读回、版本错配检查和十个独立入口。完整发行包在 `package.py --examples` 中执行同一组基础检查和发行版专属预检。

正式版从 `DOCS_VERSION` 获取标签版本，CI 的 `CONFIG_FORGE_VERSION` 应同时用于编译 CLI 和生成示例包。本地未指定时读取 Cargo 包版本。[离线手册版本处理](../../tools/distribution/edition.py)同时用于平台包和 Pages 首页。`check-public.py` 验证同版本手册逐字节一致、稳定版下载链接、开发版构建入口及中英文命令。更新后先生成 `docs:build` 和 `docs:public`，再运行各项检查。

英文校验器目录与参数手册共用 Schema，`reference.mjs` 只为仍使用中文的说明提供翻译。英文游戏规则摘录由 `guides.mjs` 从标准工程提取。调整规则后检查 `check-cases.py` 的错误码和示例断言。`cases/coverage` 复用[分组覆盖测试](../../tests/cli_integration/validators.rs)的输入，发布时保留相对导入路径。英语互动章节复用 `queries.js`、`case.js` 和标准工程投影，新增交互时在 `check-index-labs.mjs` 验证操作、重置和窄屏布局。
