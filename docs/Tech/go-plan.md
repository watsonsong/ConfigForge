# ConfigForge Go 开发计划

**本地实现与验收记录**。见[当前范围](../Design/README.md#go-后端)、[接口](../Implementation/09n-codegen-go-backend.md)和[用户手册](../Manual/runtime-integration.md#go)。下方排期保留原始计划，实际接口以实现专题为准。

| 阶段 | 本地结果及复现入口 |
| --- | --- |
| P0–P1 | macOS ARM64 使用 Go 1.26.12、1.27.5。独立模块、仅代码任务和非法包名通过 [Rust 集成测试](../../tests/go_runtime_compliance.rs)。 |
| P2–P5 | client 三格式、server 两格式通过[同一消费者](../../tools/distribution/cases/go_check.go)。覆盖复合查询、片段、列表外键、宽整数、混用目标和价格修改后复用原可执行文件。 |
| P6 | [Go 单测](../../runtime/go/reader_test.go)包含位图、坏数据、重试和并发。两版均通过 vet 和 5 轮 race，1.27.5 另通过短时 fuzz。Apple M5 Pro 单整数列 10 万行读取，5 次迭代的每次均值为 JSON 40.78 ms、bin 7.27 ms、MessagePack 23.22 ms。微基准不含业务索引和磁盘 I/O，不用作性能门槛。 |
| P7–P8 | 运行 `python3 tools/distribution/check_go.py target/debug/config-forge --race`。本地从示例目录和校验解压后的独立 Runtime ZIP 编译运行。另用 release 模式编译本地 0.1.0，核对 macOS ARM64、examples、Runtime 三个附件的 SHA256SUMS，在全新解压目录通过改表前后读回。Linux 和 Windows amd64 消费者交叉编译成功。三平台两版本及最终附件检查已加入工作流，远端执行和正式发布尚未验证。 |

**暂未验收**。[共享负例](../../tests/fixtures/go/reader_test.go)覆盖 JSON 和 MessagePack 的 11 项，CFGB v1 无扩展标记，显式跳过 binary_ext_unsupported。持续压力、完整业务性能分位数与峰值内存仍需专项验证。当前以同版源码模块、单个包和有限 MessagePack 为支持边界。

## 里程碑和工作量

按一名熟悉 Rust 与 Go 的开发者全职投入估算。每阶段包含该功能的自动测试、说明及 CI 接入，末期集中做跨平台、分发和升级验证。未计外部评审等待、业务迁移及额外平台适配。

| 阶段 | 前置 | 主责 | 人日 | 可验收的交付物 |
| --- | --- | --- | ---: | --- |
| P0 接入原型 | 无 | 工具与 Runtime | 2 | 固定两条 Go 版本线。从空目录用独立模块、手写最小消费者和一张真实表验证离线编译、宽整数和错误返回。提交可重跑的测试入口和接口决定。 |
| P1 工具链 | P0 | Rust 工具 | 3–4 | 新生成器、参数、符号表、路径、Schema、编辑器和 doctor。无 Go、无表数据也可执行仅代码任务。错误输入能定位且默认发布模式保留旧文件。 |
| P2 类型与 JSON | P0，可与 P1 分工 | Runtime 与生成器 | 4–5 | core、文件 loader、JSON reader、生成类型与全量解析。实际生成的 Go 包通过编译，能读取集合、单例和嵌套字段，失败返回结构化错误。 |
| P3 查询与试用 | P1、P2 | 生成器与 QA | 3–4 | 主键、复合键、分组、顺序访问和正向外键。标准 client 工程及最小示例通过 JSON 读回、改表和负例，双语目录及试用步骤可运行。 |
| P4 bin 与服务端 | P3 | Runtime | 3–4 | 完成 v1 reader，接入标准 server。验证 server 查询、双端字段隔离、旧包错配、坏包和边界位图。形成服务端内部试用版。 |
| P5 MessagePack | P3，可与 P4 并行 | Runtime | 3–4 | 有界子集 reader，覆盖实际导出器使用的类型与长度编码。client 三格式、server 两格式结果一致，未支持的输入明确报错。 |
| P6 并发与性能 | P3 起步，验收需 P4、P5 | Runtime 与 QA | 3–4 | 按表缓存、预加载、失败重试和关联加载。通过竞争检测、故障测试、模糊测试，留存加载及查询基线。 |
| P7 分发与文档 | P3 起草，P4–P6 定稿 | 发布与文档 | 3–4 | 同版 Runtime 和 examples 包、消费者命令、双语手册和能力矩阵。仓库外离线读表，缺件、混版测试通过。 |
| P8 发布演练 | P0–P7 | QA 与发布 | 2–3 | Linux、Windows、macOS 读回，按指定 revision 构建并从最终附件复验，校验摘要、升级及回退。附测试记录后决定是否发布。 |

**单人排期**。P0–P3 合计 12–15 人日，约第 3 周提供 JSON 试用。P0–P4 合计 15–19 人日，约第 4 周验证服务端 bin。首版合计 26–34 人日，按每周 5 个工作日预留 6–7 周。若只做 JSON 和 bin，按相同交付标准粗估 23–30 人日，需同步撤去 MessagePack 的支持声明与验收项。预算紧张时优先保留 bin，标准 server 目标目前没有 JSON。

**合并顺序**。P0 后可由一人维护 Rust 生成与 CLI，一人维护 Go Runtime 和运行测试，先约定 core 签名和共用样例。P1–P3 在同一功能分支集成，注册表、Schema、目录与可编译样例一起进入主分支。P4、P5、P6 分别合并，按已验证范围更新矩阵。中间试用版若需公开分发，须先完成对应范围的 P7、P8。共享注册表、标准工程和文档目录按合并时的最新内容扩展，不固定生成器总数。

## P0 要确定的三件事

| 决策 | 建议与验证方法 | 调整条件 |
| --- | --- | --- |
| 工具链 | 参考 [Go 支持周期](https://go.dev/doc/devel/release#policy)，建议最低 1.26、兼容 1.27，开工时复核并固定具体补丁。两版分别编译生成包和 Runtime，记录 OS、架构与实际版本。 | 若实际消费者要求更低版本，先用相同测试验证，再更改最低版本。 |
| 依赖与安装 | 建议固定模块路径 `github.com/watsonsong/ConfigForge/runtime/go`。提供源码包和 go.mod，示例主模块用 `require … v0.0.0` 加本地 `replace` 指向解压目录。依据 [Go Modules](https://go.dev/ref/mod#go-mod-file-replace) 在消费者主模块验证，覆盖双生成包共用 core。 | 首版无需联网获取 Runtime。公开模块、子目录标签与版本兼容策略另立任务。若路径需调整，在首批生成文件发布前确定。 |
| 数据与并发 | 原型用 JSON 读取 `items` 和宽整数。先冻结 reader、错误、只读行、可选值和并发 Open 语义。MessagePack 优先纯 Go 有界子集，先对全套输出盘点标记。 | 如必须引入第三方库，先核对许可证、解码限制、离线依赖与模块校验，再重新估算 P5 和 P7。 |

## 工具与编辑器

1. 按[模块边界](../Implementation/01-module-outline.md)和[生成器接入步骤](../Implementation/09h-codegen-generator-api-and-tests.md)核对注册、语言选项、默认文件名、关键字、冲突报告与产物计划。复用元数据视图，无需修改数据导出格式。支持仅代码、同目标多语言、多目标、串行与并行、dry-run 和重复导出。
2. 从[配置模型](../../src/config_schema/model.rs)刷新 project 和 yaml-project [Schema](../../schemas/)。验证 TOML、领域 YAML、CFS 等价，检查 [LSP](../../src/cli/lsp/hints.rs) 补全与诊断、Taplo、VS Code 和 Zed。复用现有编辑器入口，无需新的语法或插件。
3. 扩展 [doctor](../../src/build/doctor/tools.rs)。export 范围不探测 Go，runtime 范围仅对选中 Go 任务执行 `go version`。覆盖缺失、版本过低、不可执行、超时、空格路径、跨平台安装提示和 JSON 诊断。避免运行用户模块和隐式下载工具链。
4. 在[标准工程](../../tests/fixtures/standard_project/ConfigForge.toml)的 client 和 server 目标分别生成独立 Go 包。client 供[双语目录](../../tools/docs/catalog-examples.mjs)提取声明和实际产物，server 验证真实的字段投影。同步[整数工程](../../tests/fixtures/integer_widths/)、仅代码工程和[测试入口](../../tests/fixtures/standard_project/harness/run.sh)。

## 用同一组业务结果验收

规划时用本地 `config-forge 0.1.0` 在标准工程副本导出 client 和 server。已核实 client 有 JSON、bin、MessagePack，server 有 bin 和 MessagePack。把[材料表](../../tests/fixtures/standard_project/data/materials.csv)中 2001 的价格从 5 改成 6 后，client JSON 的价格随之变化，两端 items.bin 各自的 16 字节头不变、负载改变，两个目标的 revision 不同。整数工程 JSON 中的最大 uint64 和最小 int64 均为十进制字符串。以上是现有导出器的基线，以下 Go 断言待实现。

1. 首次生成并编译。对两端各自的所有格式查询 2001，价格为 5，堆叠上限为 999，稀有度为 2。按[职业等级](../../tests/fixtures/standard_project/data/class_levels.csv)复合键 (1, 2) 查到经验门槛 100。检查 by_rarity(2) 依次返回 2001、2002、3001、4001，game_rules 的 starter_items 依次为 2001、2002。按[字段声明](../../tests/fixtures/standard_project/meta/items.toml)断言 server 包不含仅 client 可见的物品名称访问器。
2. 只修改价格并再次导出。生成源码逐字节不变，用原来的可执行文件新建实例读回 6。比较启用与关闭 Go 导出时其他语言和数据文件的摘要，确认没有改动原有格式。
3. 给 client 消费者换上 server 的 items.bin，再单独测试更改可见字段布局后读取旧 bin。都应返回 `CF_RT_SCHEMA_MISMATCH`，无部分结果可见。换回匹配文件后重试成功。命名格式另测必填字段缺失，避免假定有二进制版本保护。
4. 在仓库外使用最终 CLI、Runtime 和 examples 重跑同一查询。移走数据文件、删除 core、替换错误版本清单，分别断言非零退出和可定位的诊断。

## 测试分层

| 范围 | 输入和断言 |
| --- | --- |
| Rust 单元与架构 | 符号和路径合法性、命名收敛冲突、注释转义、未使用导入、空表、固定样例摘要、生成计划与实际文件一致。保留 [architecture](../../tests/architecture.rs) 和已有后端回归。 |
| CLI 与前端 | 扩展 [CLI](../../tests/cli_integration/)、[doctor](../../tests/doctor.rs) 和前端测试。CSV、XLSX、覆盖源、行过滤、目标标签、无数据生成、输出冲突、失败回滚和用户文件保护。 |
| Go 单元与合规 | 新增 `tests/go_runtime_compliance.rs`。Rust 驱动[共享向量](../../tests/fixtures/runtime_reader_compliance/)，Go 返回结构化结果，对照 kind、code、path 和实际值。覆盖 null、可选零值、列表与行数、片段、枚举、颜色、向量、文本、2⁵³ 边界及有符号和无符号极值。 |
| 解码负例 | 缺文件、非法路径、坏 UTF-8、非法布尔、非有限数、溢出、超长、深嵌套、截断、尾部、重复唯一键。bin 覆盖头部各字段、变长整数、枚举和 7/8/9、255/256/257 个可选槽位。MessagePack 覆盖容器长度切换和未知标记。三种 reader 分别保留 fuzz 种子。 |
| 加载与并发 | 计数 loader 配合同步屏障。全量结束释放资源，lazy 构造零读取，同表并发只打开一次，跨表可并行，失败通知全体等待者，修复后重试，预加载中断和循环外键不死锁。修改返回切片不污染后续查询。 |
| 端到端与分发 | 标准工程、整数工程、双包共存和上述四步。补 [Runtime 元数据](../../tests/runtime_helper_release_metadata.rs)、[发行测试](../../tools/distribution/test_release.py) 和编译后执行断言，禁止只匹配生成文本。 |

## CI 与性能

沿用[测试矩阵](test-ci-matrix.md)、[工具探测](../../tests/cli_integration/support/commands.rs)和 [CI 工作流](../../.github/workflows/ci.yml)。下列均为拟增加的检查，Go 测试分别在 Runtime 模块与生成后的消费者模块中执行。

- **本地**。保留 `cargo fmt --check`、`cargo lint`、`cargo test --locked`。缺 Go 时仅可跳过依赖 Go 的可选测试并显示原因。支持 `CONFIG_FORGE_SKIP_LANGUAGES=go`。设置 `CONFIG_FORGE_REQUIRE_TOOLS=go` 或 full/nightly 时，禁止缺工具、零用例或跳过后仍显示通过。
- **每个 PR**。quality-check 安装一个固定版本用于全套示例，另在 Ubuntu 双版本任务调用同一测试脚本，使用当前 revision 构建的 CLI。检查手写源码格式、`go vet ./...`、`go test -count=1 -cover ./...`、合规与真实读回。使用模块、平台和版本区分缓存。检查各格式执行计数，失败保留诊断与复现输入。保留其他语言的检查。
- **并发与离线**。Linux amd64 单独运行 `go test -race -count=1 ./...`，按[竞争检测要求](https://go.dev/doc/articles/race_detector#Requirements)启用 cgo 和 C 编译器。另用 `CGO_ENABLED=0` 做纯 Go 构建与读回。安装好工具链后用 [GOTOOLCHAIN=local](https://go.dev/doc/toolchain)、`GOWORK=off`、`GOPROXY=off`、空模块缓存和 `-mod=readonly` 验证示例独立可用。
- **完整矩阵**。手动或定时在 Windows、macOS、Linux 验证路径、换行、编译和读回。Linux 增加限时 fuzz、重复并发测试和大表压力。新增失败输入固化为回归样本，记录 Go 覆盖率与 Rust 覆盖变化，重点审查错误分支。发布前对同一 revision 补齐完整矩阵。
- **性能**。在固定机器上比较标准工程及 1 万、10 万行合成数据的三格式。分开记录 CLI 生成、Go 编译、包体、全量加载、首次按表加载、建索引、并发查询、峰值内存和每次查询分配。保留数据摘要、工具版本、CPU、预热、样本数、中位数和 P90。用 `go test -bench=. -benchmem` 收集微基准，按[性能流程](build-benchmarks.md)单独复测。先建立基线，再按项目预算定阈值。

## 分发、文档与上线

1. 在 [Runtime 打包器](../../tools/distribution/runtime_bundle.py)和[示例打包器](../../tools/distribution/case_bundle.py)扩展现有 ZIP，包含 go.mod、core、适配器、许可证、版本和示例，排除缓存与本机路径。同步 runtime.json、examples.json、[语言清单](../../tools/distribution/cases/readers.json)、[消费者检查](../../tools/distribution/cases/consumer.py)和运行命令。显式处理 Go 模块目录及各格式映射，避免走现有 C++ 分支。验证内置示例和独立 `--runtime` 两条路径。
2. 双语 README、手册及目录用同一份示例讲清安装、导出、模块接入、按 ID 查表、切换格式、改表、并发、常见错误与回退。同步 Design 的 CLI、索引与 QA，Implementation 的生成器、Reader、adapter 矩阵，Tech 的环境、测试、排错和发布说明。明确 limited 的边界和已验证平台。
3. 按[文档流程](documentation-maintenance.md)跑 schemas:check、docs:build、docs:check、docs:cli、docs:public 及 check-cases.py、check-public.py。检查 Pages、Wiki、离线 HTML 的双语检索、命令、链接和示例读回。生成文档本身无需 Go。
4. 将必需 Go 任务接入 CI 的 downloads 依赖。[发布工作流](../../.github/workflows/release.yml)复用指定 revision 的 CI，在 verify 中用下载的最终附件做离线测试，再允许发布。核对版本、SHA256SUMS、格式与平台记录，保留演练结果。缺工具、错包、示例未执行或任一必要测试失败均暂停发布。
5. 升级时在新目录联调 CLI、生成代码、Runtime 和同目标数据，保留上一套可用版本。失败时整套切回，避免混用旧布局和新文件。首版后再按业务反馈评估公开模块、热更新、高级索引和引擎接入。
