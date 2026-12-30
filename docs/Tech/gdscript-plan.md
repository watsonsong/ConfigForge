# Godot GDScript 开发计划

**已实现首版子集，P7 Linux 验收待验证。** 基于 ConfigForge `8e68e8d` 规划。目标是让标准版 Godot 项目从现有表格生成类型化 GDScript，在编辑器和实际导出的游戏中读取同一批配置。[产品范围](../Design/README.md#godot-gdscript)和[接口、类型及错误设计](../Implementation/09m-codegen-gdscript-backend.md)分别维护。

首版建议交付独立的 `type = "gdscript"`、可复制的纯脚本 Runtime、JSON 和 bin 两个读取器、同步全量与按表加载、基础查询和正向关联。先用 JSON 看清数据和诊断，再以 bin 验证版本错配与随包交付。保留现有 Godot C# profile、其他生成器、数据格式和 Reader 1.0。仅生成代码或导出数据的机器无需安装 Godot。

## 里程碑与依赖

以下为一名熟悉 Rust 和 GDScript 的开发者全职投入的工程估算，包含对应测试和文档，不含外部评审等待、平台认证和需求变更。原型完成后按实测修订。阶段是可验收的工作包，可把相互依赖的改动放在同一合并请求。

| 阶段 | 前置 | 主责 | 人日 | 交付和完成条件 |
| --- | --- | --- | ---: | --- |
| P0 验证约束 | 无 | 引擎接入 | 2 | 锁定引擎和模板，搭最小无窗口工程及 CI。实测类型、整数、双模块、错误退出和原始数据随包读取，记录选择及限制。 |
| P1 工具链 | P0 | Rust 工具 | 3–4 | 生成器接入、配置与诊断、符号检查、Schema、编辑器、doctor。纯代码任务在无数据、无 Godot 时可规划并生成，非法选项和路径冲突可定位。 |
| P2 脚本和 JSON | P0，与 P1 并行设计 | Runtime | 4–5 | 完成 reader core、JSON、FileAccess、行与单例类型、全量加载。最小工程按主键查到物品 2001 的价格 5，失败数据返回结构化错误。 |
| P3 查询与集成 | P1、P2 | 生成器与 QA | 3–4 | 补齐目标投影、复合与分组查询、源序访问和基础正向外键。标准工程通过双版本 headless 测试，CLI、目录、双语最小示例同步。达到 JSON 内部试用条件。 |
| P4 二进制 | P3 | Runtime | 3–4 | 加入 bin reader，同一份生成脚本跑两种格式。共享样例、坏包和跨版本错配通过，数据导出字节保持不变。 |
| P5 按需加载与性能 | P3，验收需 P4 | Runtime 与 QA | 3–4 | 加入 lazy、预加载、重试和关联加载，检查缓存生命周期、两种格式的耗时与内存，给出选型依据。 |
| P6 分发与手册 | P3 起草，P4、P5 定稿 | 工具与文档 | 2–3 | Runtime ZIP 和 examples ZIP 可在仓库外搭建示例。双语 README、手册、能力矩阵、排错、CI 安装与发布说明齐全。 |
| P7 发布验收 | P0–P6 | QA 与发布 | 2 | 同版本附件、实际 Linux 导出游戏和负例全部通过。发布演练核对校验和、支持声明及回退步骤。 |

**P0–P3 共 12–15 人日，P0–P7 共 22–28 人日**，单人按每周 5 个工作日约 5–6 周。前两周优先跑通真实引擎读表，第 3 周完成 JSON 试用，第 4～5 周完成 bin、缓存与分发，余量用于验收。两人可在 P0 冻结接口后分工工具和 Runtime，P4 与 P5 分支共用 P3 的一致性测试。

**合并顺序**。P0 先提交可复现的工程和测试入口。P1–P3 同一功能分支开发，公开注册生成器时一起提交标准工程、Schema、目录和读回测试，避免主分支出现不可用的导出类型。P4、P5 可各自合并。若中间版本需要发布，先完成该范围的 P6、P7 并只列已验证格式。完成后将一次性排期归档，保留现行契约、测试矩阵和实测记录。

## P0 验证记录

在 macOS arm64 上用官方 4.7 stable 和现有 CLI 运行[测试驱动](../../tools/godot_probe.py)。空缓存导入、两个同名内部类型、[整数策略原型](../../runtime/gdscript/integer.gd)、JSON 读值、bin 头检查、独立 PCK 运行和缺包退出码均通过。复现时先运行 `cargo build --locked --bin config-forge`，再执行 `python3 tools/agent_work.py run -- python3 tools/godot_probe.py /path/to/godot`。CI 固定两个 Linux 引擎并使用官方 SHA-512。4.8 也已在 macOS 验证。两版均通过标准工程 JSON、bin、整数策略、复合索引、关联、重试、错版与缺文件回归。Linux release 模板仅在 CI 中安装。

## P0 要回答的问题

| 建议默认值 | 实验与决策条件 |
| --- | --- |
| 以 Godot 4.7 标准版为最低验证线，4.8 为兼容线 | 按[官方维护状态](https://docs.godotengine.org/en/stable/about/release_policy.html)选稳定补丁。记录各 OS 的完整版本、下载地址、SHA-256 与配套 export templates。若实际项目使用其他小版本，先在该版本跑同一工程再扩大支持范围。 |
| 单文件、内部类、显式 preload | 空缓存导入，两个生成模块同场景读取。验证前向类型、继承成员冲突、静态类型警告和脚本大小。若需拆文件，先明确产物规划、依赖顺序和升级时旧文件处理。 |
| uint 和 uint64 可选 string 或 int | 用[整数工程](../../tests/fixtures/integer_widths/)验证 2⁵³ 附近、最小 int64、最大 uint64、列表、可选 0 和高位 revision。核对调用者对无符号键的接受程度，再固定公共签名。 |
| 脚本读取原始文件 | 在无编辑器缓存的工程中测试 `res://`。对照 [FileAccess 导出规则](https://docs.godotengine.org/en/stable/classes/class_fileaccess.html)，按需配置 Keep File 或非资源过滤器。先试用手写小样例完成一次导出和缺包负例，P7 改用真实发行产物。 |

## 工具、配置与编辑器

- 对照[模块边界](../Implementation/01-module-outline.md)与[注册表](../../src/generator/registry.rs)接入。覆盖默认名、自定义 `file_name`、保留字、未知字段和命名变换后的冲突。检查 CLI 的 JSON 诊断、仅代码、多目标、`--dry-run`、增量生成、并行与串行一致性、失败保留旧产物。Godot 的导入缓存和脚本 UID 旁文件由引擎管理，验证重复生成不会清掉用户文件。
- 从[配置 Schema 源码](../../src/config_schema/)更新注册类型和选项，重新生成受影响的 [Schema](../../schemas/)，核对 TOML、YAML、CFS 等价输入。检查 LSP 补全与诊断、Taplo、VS Code 和 Zed 可识别新类型。无语法变化时复用现有语法。Godot 编辑器内一键导表插件单独估算。
- 在 [doctor](../../src/build/doctor/tools.rs) 区分 GDScript 和 C# 的 Godot 检查。建议统一显式可执行路径和 PATH 查找规则，覆盖 macOS 应用包、Windows 带空格路径、Linux 命令。export 范围无需引擎，runtime 范围探测版本、超时和修复提示。缺失、不兼容、不可执行均应非零退出。项目导入与读表由独立测试承担，doctor 不执行用户项目脚本。
- 标准工程的 [client](../../tests/fixtures/standard_project/ConfigForge.toml) 增加导出任务，保留其他目标。同步 [catalog.mjs](../../tools/docs/catalog.mjs) 的访问代码分组、示例产物和双语读法，检查由生成器数量驱动的断言。另建最小 Godot 工程，用于只需一个后端的接入说明。

## 贯穿各阶段的验收案例

用标准工程的 client 副本验证从改表到游戏读回的过程。以下数据已用现有 CLI 核对，GDScript 端留待开发验证。

1. 从[物品表](../../tests/fixtures/standard_project/data/materials.csv)读取 2001，预期价格 5、堆叠上限 999。按 [职业等级](../../tests/fixtures/standard_project/data/class_levels.csv) 的复合键 (1, 2) 查到经验门槛 100。通过 game_rules 的 starter_items 按顺序得到 2001 和 2002。
2. 只把价格从 5 改成 6，重新导出。确认生成脚本逐字节不变，items.bin 的 16 字节头不变、负载变化。新建 GameData 分别读取 JSON 和 bin，两个查询结果都应为 6。此处重新加载整个实例，不要求热更新已缓存的行。
3. 另用副本改变可见字段布局，并用新脚本加载旧 bin。预期返回 `CF_RT_SCHEMA_MISMATCH`，不能取到半初始化的 items。换用匹配的 bin 后重试成功。最终从发行包运行同一价格查询。

## 测试矩阵

| 层次 | 主要输入与断言 | 应阻断的错误 |
| --- | --- | --- |
| Rust 单测与架构 | 复用 [CodeModel](../../src/code_artifact/ir.rs) 和读字段、加载、索引计划。核对类型、转义、输出路径、固定摘要、目标过滤和全生成器规划一致性 | 依赖反向、私有字段泄漏、脚本名冲突、空表生成无效语法 |
| CLI 集成 | 扩展 [cli_integration](../../tests/cli_integration/)、[doctor 测试](../../tests/doctor.rs)和三种前端。CSV 与 XLSX、覆盖源、row_export、仅代码、同一 Meta 同时导出 C# 和 GDScript | 错误写盘、未选择的目标被改动、同输入不同输出、旧后端退化 |
| Reader 合规 | 新增 gdscript_runtime_compliance 测试，驱动[共享向量](../../tests/fixtures/runtime_reader_compliance/)和整数工程。由宿主读取 TOML 预期，Godot 输出可比较的结果，宽整数按字符串比对。覆盖单例、集合、嵌套、可选值、片段、枚举、颜色、向量和多语言文本 | 漏读字段、静默舍入、错把列表长度当行数、JSON 与 bin 业务结果不同 |
| 错误注入 | 缺文件、越界路径、破损 JSON、非法布尔与 UTF-8、非有限数、超限长度、错误枚举、重复唯一键。对 bin 修改 magic、版本、revision、位图、截断位置和尾部。覆盖 7/8/9 和 255/256/257 个可选槽位 | 错误分类或上下文错误、卡死、异常分配、部分结果可见。检查 CF_RT_* 及退出状态 |
| 标准游戏 | 在 [harness](../../tests/fixtures/standard_project/harness/) 增加 gdscript 工程。核对 items 2001、by_rarity、class_levels 复合键、game_rules 的 starter_items 与坐标。修改表格价格后只重导数据，原脚本读到新值 | 用硬编码假数据通过、索引碰撞、缺失与空组混淆、服务端字段进入客户端 |
| 生命周期 | 用计数 loader 检查 eager 释放、lazy 构造零打开、命中不重开、失败修复后重试、预加载中断、关联触发目标表。用弱引用验证释放，循环加载及销毁 | 缓存失败结果、无限递归、强引用环、保留 reader |
| 导出及安装 | 在源码树外解压同版 CLI、runtime、examples。用新工程执行 JSON、bin、正式包和去掉数据文件的负例。覆盖清单缺项、错版、脚本缺失和模板不匹配 | 依赖仓库相对路径、遗漏数据仍显示成功、开发机能运行而发行包不可用 |

性能测量先在固定机器用标准工程、1 万及 10 万行合成表测 JSON 与 bin。分开记录生成时间、脚本导入时间、包体、首次全量加载、lazy 首表、预热、索引构建、重复查询及峰值内存。记录 CPU、引擎版本、数据摘要、预热次数、样本数和中位数/P90。首版形成基线并核对实际游戏预算，后续按[性能基线流程](build-benchmarks.md)评估回归。共享 CI 用超时防挂起，性能门槛待固定环境实测后确定。

## CI 和发布门禁

沿用[测试分层](test-ci-matrix.md)、[工具探测](../../tests/cli_integration/support/commands.rs)和 [CI 入口](../../.github/workflows/ci.yml)。以下为待实现的任务配置。

1. **本地**。Rust 逻辑始终运行。无 Godot 时引擎测试明确报告跳过，可用 `CONFIG_FORGE_SKIP_LANGUAGES=gdscript` 选择跳过。将 godot 纳入 `CONFIG_FORGE_REQUIRE_TOOLS` 后禁止静默跳过，显式冲突也须失败。禁止测试中隐式下载引擎。
2. **PR**。保留现有 quality 和跨平台检查。增加 Ubuntu 上固定 4.7、4.8 的独立 job，复用安装步骤，缓存键含平台、版本及校验和，核验引擎版本。使用工作流指定 revision 和本次 CLI，显式要求 godot，执行空缓存导入、真实读表、合规及故障测试。P4 前只跑已完成的读取器。缺工具、没执行样例或缺成功结果均失败。
3. **完整矩阵**。新增手动或定时入口选择 full/nightly。Windows 和 macOS 验证路径、换行、导入和读表，Linux 运行压力、循环释放和真实导出。当前计划的游戏发行验收平台仅 Linux，其余桌面系统先验证开发工作流。Web、移动端、主机另立目标。
4. **发布**。让 [release](../../.github/workflows/release.yml) 复用的 CI 包含同样的必跑任务。在 quality 的案例检查和 Linux GNU [打包任务](../../.github/actions/package/action.yml)安装对应工具，或把含 Godot 的实跑移到依赖同一批附件的必需 job，确保 ZIP 真正被使用。模板只在需要导出的任务安装。失败时保留版本、命令、日志、差异和最小复现工程，阻止发布。

参考[引擎命令行](https://docs.godotengine.org/en/4.7/tutorials/editor/command_line_tutorial.html)。以下是未来测试驱动的执行顺序，需先准备隔离工程、主场景、匹配模板及名为 Linux 的预设。环境变量为示例占位符。

```bash
"$GODOT" --headless --path "$PROJECT" --import
"$GODOT" --headless --path "$PROJECT" --script res://test_main.gd
mkdir -p "$DIST"
"$GODOT" --headless --path "$PROJECT" --export-release Linux "$DIST/read_config.x86_64"
(cd "$DIST" && ./read_config.x86_64 --headless)
```

测试脚本与导出主场景共用校验函数，显式调用 `quit(0)` 或 `quit(1)`。宿主设置超时，检查退出码、脚本解析错误和本次运行的结构化结果，包括用例名、执行数量、格式和查询值。发布构建也执行断言逻辑。将游戏和 PCK 移到不含工程、源码或松散数据的目录再启动。负例单独导出缺数据的包，验证确实返回预期 IO 错误。

## 分发、文档和回退

- [Runtime 打包器](../../tools/distribution/runtime_bundle.py)当前按位置把模块与 json、messagepack、bin 配对。改成显式格式映射，保留旧语言清单，GDScript 只声明 json 和 bin。收录 core、loader、reader、许可证和说明，核对 [metadata 测试](../../tests/runtime_helper_release_metadata.rs)。扩展 [consumer](../../tools/distribution/cases/consumer.py)、[案例运行器](../../tools/distribution/cases/run.py)和 scenarios 清单，支持内置示例与外部同版本 Runtime。补 ZIP 文件清单及错版测试，继续复用现有附件。
- 更新 Design 的状态、导出、引擎类型、索引和 QA，Implementation 的生成器索引、后端和 reader 矩阵，Tech 的环境、CI 与排错。手册给出从空项目到查价、错误修复、切换 bin、PCK 过滤、版本升级和重生成步骤。同步英文讲义、双语 README、编辑器提示和 Agent 使用指南。按[文档维护流程](documentation-maintenance.md)生成目录、离线 HTML、Wiki 和 Pages 预览，校验示例与发布包一致。
- 合并前运行 `cargo fmt --check`、`cargo lint`、`cargo test --locked`、专项引擎测试、Schema 校验、`docs:build`、`docs:check`、`docs:cli`、公开手册及打包案例测试。用发布演练校验附件和 SHA256SUMS。以支持版本、正负例结果及性能基线作为发布证据。
- 回退时停用新增任务，保留其他语言和已有数据导出。已接入的游戏按同一已验证版本恢复生成脚本、Runtime 和数据，清理构建临时目录后重新导出。revision 不一致时明确失败，禁止静默转用旧 JSON。若只有 bin 未达标，可独立评审 JSON 试用版，不能标为完整交付。

后续按需求独立评估 MessagePack 子集、Godot 编辑器插件、Resource 资产导入、异步加载、热更新、增强索引及原生加速。优先依据真实项目的加载预算和平台需求排序。

## 本地验收记录

macOS arm64 使用官方 4.7 和 4.8 标准版，以 CLI 生成标准工程和整数工程，在临时目录构造并解压示例和 Runtime，运行源码工程、独立 PCK 与去掉 widths.bin 的负例。CI 的 4.7 任务额外安装对应 Linux 模板并执行独立 release 游戏。此 Linux 步骤尚无本地运行结果。

使用 `CONFIG_FORGE_GODOT_BENCH=1` 运行同一测试驱动可生成宽整数表。4.7 本机单次探索值如下，包含读取、实例化及索引构建。内存为加载后引擎静态内存计数，包含其他已加载对象，未测峰值。单次数据只用于估算，不能据此断言两种格式的性能优劣。

| 行数 | JSON 毫秒 | bin 毫秒 | JSON 加载后 MB | bin 加载后 MB |
| ---: | ---: | ---: | ---: | ---: |
| 10,000 | 242 | 243 | 55.6 | 55.4 |
| 100,000 | 2453 | 2477 | 332.5 | 329.4 |

大表首次同步读取应避开交互帧。仍需按真实项目预算复测分位数、峰值、移动端和多轮释放。当前仅承诺[已实现的子集](../Implementation/09m-codegen-gdscript-backend.md)，读入共享向量的覆盖范围见[测试入口](../../tests/fixtures/godot/main.gd)。
