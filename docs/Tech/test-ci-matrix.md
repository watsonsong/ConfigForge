# Test and CI Matrix

本文定义 ConfigForge 本地测试、quick CI、full CI / nightly 的工具链要求、skip / fail-fast 策略，以及 generated-code runtime harness 与 runtime adapter compliance runner 的覆盖矩阵。详细环境安装见 [`development-environment.md`](development-environment.md)。

`cargo test --locked --test policies` 覆盖多语言后端默认输出兼容、任务隔离、TOML / YAML / CFS、doctor 和构建诊断、Lua 模块、TypeScript JSON 和 bin 读取。`npm run schemas:check --prefix tools/docs` 核对语言选项索引和两份项目 Schema。Unreal 策略只验证生成阶段，未启动编辑器。Godot 探针在源码与 PCK 下检查默认策略、替代表示和关键字转义。

排错顺序与历次失败提炼出的开发注意事项见 [`ci-troubleshooting.md`](ci-troubleshooting.md)。

## Current GitHub Actions workflows

Zed 作业独立验证 CFS 示例、片段和查询，测试扩展并编译 wasm32-wasip2 组件。使用固定校验值的 WASI SDK 34 和 Zed 相同的链接选项生成语法模块。Node 24 检查语法导出，Python 3.11+ 回读 ZIP。Actions 保留 `configforge-zed-<版本>.zip` 14 天，开发版本取 `dev-<提交前 12 位>`。按[安装说明](../../editors/zed/INSTALL.md)配合同次构建的 CLI 使用。该附件独立于正式 Release 的十项清单。

CI quality job 还通过 CMake 拉取固定版本的 RapidJSON / msgpack-cxx，编译 C++17 runtime adapters 并运行 CTest 的 smoke、compliance 和 install/find_package 检查。

CI quality job 安装 Node.js 24，使用 npm ci --include=dev 安装 TypeScript workspace 锁定依赖，运行五个 package 的 typecheck/build 与真实 MessagePack backend 测试，并将本地 tsc 提供给生成代码和 compliance harness。

CI quality job 额外逐包执行 runtime/rust 下四个独立 crate 的 fmt、严格 Clippy 和单元测试；这些 crate 不属于根 workspace，根 cargo test 不会执行它们自己的单元测试。

当前仓库配置的 workflow：

- [性能对照](../../.github/workflows/performance.yml)在涉及 Rust、性能脚本或基准的 main 分支 PR 上运行，也可手动指定基线。PR 在 Ubuntu 上运行，手动和定时任务覆盖 Ubuntu、macOS 和 Windows。定时任务使用父提交作为基线，按系统与架构保留历史。详见[长期趋势](build-benchmarks.md#跨平台与长期趋势)。独立构建两版 CLI，使用相同的 Criterion 夹具。正确性或测量失败会报错。性能告警或 CLI 极端波动按用例或工程自动复测一次，保留两次结果并写入任务摘要。合成双目标文档每次跨秒重建，检查索引原始内容和修改时间。本地可用 `--game-config ../GameConfig --strict-game` 启用 [GameConfig 端到端门禁](build-benchmarks.md#第十五阶段真实工程门禁)，分别判断首次、重建和单字段更新。参见[复测与判定](build-benchmarks.md#第十二阶段与回归检查)。
- [CI](../../.github/workflows/ci.yml)：在 `main` 的 push / pull request 上运行 Ubuntu 格式检查、Clippy 和 `cargo test --locked`，通过后构建 Linux x64 GNU、Windows x64 和 macOS 26 ARM64、macOS 15 Intel 的 release binary，并运行各平台的核心测试。
- [Release](../../.github/workflows/release.yml) 在指定提交复用以上 CI，额外构建 Linux x64 musl 并解压验证。musl 不重复运行跨平台集成套件。质量检查使用相同 quick profile，独立运行时测试范围见上文。

### 下载与发布操作

[平台矩阵与清单](../../tools/distribution/release.py)定义五个目标。main 推送上传四个平台和 examples、runtime、docs、skill、VSIX 共九个产物，保留 14 天。PR 执行构建和验证，不上传。开发版使用 `dev-<12 位 SHA>`，VSIX 内部保留扩展清单版本，同一开发版本应按构建来源配对。正式版要求标签去掉 v 后与 Cargo、扩展源码和 VSIX 清单版本一致。构建环境变量 `CONFIG_FORGE_VERSION` 决定 CLI 版本，解压后检查实际输出。

GNU Linux 在上传前[打包并解压 Runtime](../../tools/distribution/runtime_bundle.py)。从标准工程取输入和测试程序，所有 ConfigForge 读取器从解压目录取。使用解压后的 CLI，C++ 读取 bin，Rust 背包读取 JSON，C#、Java 和 TypeScript 运行标准客户端读回。TypeScript 另用包内锁文件安装依赖并构建 workspace。缺少工具或读回失败均终止打包。Release 按标签源码逐项核对 ZIP 文件名、内容和 runtime.json，再生成或复核校验和。

1. 更新 Cargo.toml、Cargo.lock、扩展 package.json 和 package-lock.json，确保目标提交已进入 main。稳定标签只接受 vX.Y.Z，相同标签串行执行。**推送标签会触发草稿流程**。只做本地检查时运行 `python3 -B -m unittest discover -s tools/distribution`，不会访问 GitHub。
2. 在 Actions → Release → Run workflow 选择 main 和已有标签。`verify` 为默认，只重建、验收并保留 Actions 归档。可下载 release-vX.Y.Z 检查 10 个文件和 SHA256SUMS。在解压目录执行 `sha256sum -c SHA256SUMS` 或 `shasum -a 256 -c SHA256SUMS`。 平台包只允许一个同名可执行文件，直接放在 `config-forge-<版本>-<平台>/` 下。Windows 为 `config-forge.exe`，其余平台为 `config-forge`。发布校验拒绝平铺、重复、链接和目录错位。
3. 标签推送或选择 `draft`，通过验收后创建 GitHub Release 草稿并回读附件。仅 release 任务拥有 contents: write。检查安装说明、变更记录与附件，可从 GitHub 手动发布。若希望使用工作流自动公开，选择 `publish`。它会在缺少草稿时新建并校验草稿，然后公开。仅该模式使用 production 环境。需要人工审批时，在仓库 Environments 中另设 required reviewers，工作流本身不配置审批人。
4. 已有草稿时核对原标签提交、文件集合、每个附件和正文首行记录的清单摘要，保留已验证的原始字节。编辑说明时保留首行。遇到标签移动、缺件、摘要不符或已发布版本时停止。先人工核实原草稿，确需重建时撤销未公开的草稿后再运行。不可覆盖已公开版本。该流程不发布 Marketplace 或 crates.io。

### 解压验收

[打包 action](../../.github/actions/package/action.yml) 使用 Python 3.12 调用[脚本](../../tools/distribution/package.py)。平台包包含 CLI、许可证、双语安装说明、离线用户手册和完整 [Skill](../../skills/config-forge/SKILL.md)。独立 docs ZIP 根目录为 index.html 和 LICENSE，skill ZIP 根目录为 config-forge/。各平台检查本地锚点、Skill 引用及无工程 schema、validators 查询。

各原生打包任务使用 Node 24 执行扩展单测和[双表基准](../../editors/vscode/benchmark.cjs)，每表 500 行，检查实际索引调用次数和重命名结果。仅 GNU 任务打包扩展，复制同一 VSIX 到示例和独立下载。通过 [VS Code 宿主测试](../../tools/distribution/editor-smoke.sh) 用两份独立配置加载同一 VSIX，先检查清单、命令、设置、CFS 语言服务、YAML 跳转和 CSV 修复，再在独立工程中检查数据重命名。Linux CI 需要 xvfb-run 和 VS Code stable 下载，已有可执行文件时设置 CODE_BIN。解压 examples 后检查五份 Schema、Taplo 和 YAML 关联，执行 TOML、YAML、CFS 示例和 Skill 命令，复核 refs、预检无写出和两种 Schema Doc。

从仓库根目录复现扩展发布检查，先准备配套的 release CLI。macOS 使用实际的 VS Code 可执行文件，Linux x64 无桌面环境时，将第三条命令中 `python3` 之前的 macOS 变量赋值替换为 `xvfb-run -a`，脚本会下载 VS Code stable。默认宿主用例各自生成通过凭据，任一宿主退出失败或没有对应凭据都会使检查失败。

```sh
npm ci --ignore-scripts --prefix editors/vscode
npm run package --prefix editors/vscode
CODE_BIN="/Applications/Visual Studio Code.app/Contents/MacOS/Code" python3 tools/agent_work.py run -- bash tools/distribution/editor-smoke.sh "$PWD/target/release/config-forge" editors/vscode/configforge-cfs.vsix
```

`npm run package` 的 prepackage 先调用 `npm test`，依次执行严格类型检查、[命令和设置兼容性](../../editors/vscode/compatibility.cjs)、单测及回归，再构建扩展。开发依赖、测试脚本及类型配置不进入 VSIX。GNU 发布任务对发行目录中复制出的 VSIX 执行宿主测试。额外的真实密钥、跨重启和跨卷测试见[编辑器验证记录](../Implementation/16-editor-language-service.md)。

CI 另用 Chrome 覆盖两版 HTML 的第 7～14 课。Ubuntu 质量检查确保 Lua 5.4 可用，执行生成的 Lua 模块，覆盖空键、位置参数和局部名称遮蔽。[矩阵测试](../../src/generator/index_tests.rs)按列名核对全部 11 行，结合[Lua 测试](../../src/generator/lua/tests.rs)和六个代码后端的接口断言。新增能力时同步扩展测试和[能力矩阵](../Design/04a-index.md#跨语言索引能力矩阵)。标准工程 Rust 读取器测试编译运行 Cookbook 的六段 Rust 示例，文档检查将 TOML 片段与对应 Meta 对照。

CI / Release 的 Linux job 固定 `ubuntu-24.04`，避免 `ubuntu-latest` 自动迁移改变
系统库和工具；quality 与 publish job 也使用该镜像。两个 workflow 的构建 runner /
Rust target 必须保持一致；Release 另提供 Linux musl target：

| Runner | 架构 | Rust target | Artifact suffix |
| --- | --- | --- | --- |
| `ubuntu-24.04` | x64 | `x86_64-unknown-linux-gnu` | `linux-x64-gnu` |
| `ubuntu-24.04` | x64 | `x86_64-unknown-linux-musl` | `linux-x64-musl`（仅 Release） |
| `windows-latest` | x64 | `x86_64-pc-windows-msvc` | `windows-x64` |
| `macos-26` | ARM64 | `aarch64-apple-darwin` | `macos-arm64` |
| `macos-15-intel` | Intel x64 | `x86_64-apple-darwin` | `macos-x64` |

CI / Release 的 JavaScript Actions 使用原生 Node 24 的版本，独立于项目的 Node 安装。
具体版本、runner 最低要求及迁移检查见
[`ci-troubleshooting.md`](ci-troubleshooting.md#actions-runtime-与-runner-镜像告警)。

C# generated-code 与 runtime compliance harness 统一使用 `net8.0`；CI quality 与跨平台 job 显式安装 .NET 8 SDK，确保对应 targeting pack 和 runtime 存在，而不是仅依赖 runner 上任意版本的 dotnet。更高 major 的 runtime 不保证能直接启动较低 major 的程序。

CI 使用 `quick` profile。Ubuntu quality job 执行完整 crate 测试入口；跨平台 job 执行 library unit tests、architecture guard、CLI integration、Rust runtime compliance 与 runtime metadata tests。可选语言工具仍遵循下文的明确 skip 策略；当前 workflow 不等同于要求安装所有语言工具的 full / nightly 矩阵。

并发正确性测试通过 channel 等同步信号验证分支重叠与先后依赖，不通过固定 sleep 或严格的总耗时上限推断并行。同步等待应设置宽松超时以便调度回归及时失败；该超时仅用于防止测试挂起，不作为性能指标。耗时与吞吐回归应在单独的受控性能评估中判断，避免共享 CI runner 的调度延迟导致正确性测试误报。

## Test profiles

测试 fixture 的路径断言使用 `Path` 语义；嵌入 TOML 的临时路径通过统一 helper 使用正斜杠，不能直接插入 Windows `display()`。从工作区读取后需要按多行块匹配的文本应统一 CRLF / LF。Java harness 显式使用 `javac -encoding UTF-8`，避免系统默认编码影响中文测试数据。绝对路径拒绝测试使用平台实际的绝对路径，不用 Unix-only `/tmp` 假定。

| Profile | 目标 | 必需工具 | 可选工具缺失策略 | 默认联网 |
| --- | --- | --- | --- | --- |
| `local` | 普通 Rust 开发的默认路径，快速发现核心回归。 | Rust 1.101.0+、Cargo、rustfmt。 | 目标语言工具缺失时明确 skip。 | 关闭。 |
| `quick` | PR 基础门禁，覆盖 Rust core、关键 integration 与不需要额外三方安装的 runner。 | Rust toolchain；CI 镜像可额外安装 Node / C++ / .NET / JDK。 | 未声明必需的工具仍明确 skip。 | 关闭。 |
| `full` | 跨语言 generated-code harness 与 runtime adapter 主要回归。 | Rust、C++17/CMake、Node/TypeScript、.NET SDK、JDK、Lua；按启用项安装 RapidJSON / msgpack-cxx。 | 声明必需的工具缺失时 fail-fast。 | 关闭，除非显式允许。 |
| `nightly` | 最完整矩阵、慢速和依赖丰富的 adapter 验证。 | full profile 的工具集合，加上可选三方 adapter 依赖。 | 声明必需的工具缺失时 fail-fast。 | 关闭，除非显式允许。 |

Profile 控制变量：

- `CONFIG_FORGE_TEST_PROFILE=local|quick|full|nightly`：选择测试 profile；未设置时等价 `local`。
- `CONFIG_FORGE_REQUIRE_TOOLS=cmake,node,tsc,dotnet,javac,java`：在当前运行中把指定工具提升为必需。
- `CONFIG_FORGE_SKIP_LANGUAGES=java,csharp,typescript`：显式禁用某些可选语言 harness。
- `CONFIG_FORGE_ALLOW_NETWORK=0|1`：是否允许 `npx`、包安装、FetchContent 等潜在联网 fallback；默认 `0`。
- `CONFIG_FORGE_MAX_OPTIONAL_SKIPS=<count>`：覆盖本次运行允许的 optional skip 上限；未设置时，`full` / `nightly` 或设置了 `CONFIG_FORGE_REQUIRE_TOOLS` 的运行默认上限为 `0`，`local` / `quick` 默认不设上限。

当前 ToolProbe 会按 profile、显式 require 和 language skip policy 统一输出 skip / fail-fast 诊断；未设置 profile 时按 `local` 处理。Generated-code runtime harness 与 standalone runtime compliance runner 必须输出 `executed/skipped/failed` summary，并在 summary 后检查 optional skip 上限，避免 CI 中由于可选工具缺失而静默降低覆盖率。

## Generated-code runtime harness matrix

`standard_project` integration harness 验证真实 export + generated code + runtime reader glue 能否端到端工作。它不替代 runtime compliance suite 的边界 case 覆盖。

| 语言 | Harness 输入 | 工具 | 当前状态 | local 缺工具策略 | full / nightly 目标 |
| --- | --- | --- | --- | --- | --- |
| Rust | `out/server_code/rust/generated.rs` + server runtime data | Cargo | 必跑；覆盖 inline runtime interface、JSON / MessagePack / Binary reader glue，以及 external smoke。 | 不可 skip。 | fail-fast。 |
| C++ | `out/client_code/cpp/generated.hpp/.cpp` + client runtime data | CMake、C++17 compiler、RapidJSON / msgpack-cxx / binary reader target | 已有 standard_project smoke，覆盖 RapidJSON / binary 代表路径与 external interface smoke。 | 缺 CMake / compiler 时明确 skip。 | fail-fast；三方依赖必须显式安装或显式允许 FetchContent。 |
| Unreal C++ | `out/client_code/cpp_unreal/generated.h/.cpp` | C++17 compiler + lightweight Unreal shim | 编译并运行枚举与 Fragment 读取测试，真实 UHT / Editor 由引擎侧验证。 | 缺 compiler 时明确 skip。 | fail-fast 或由引擎侧 CI 补真实验证。 |
| TypeScript | `out/client_code/typescript/generated.ts` + JSON runtime data | Node、`tsc` 或受控 `npx` fallback | 已有 typecheck + Node runtime smoke；MessagePack package 主要由 adapter compliance 覆盖。 | 缺 Node / TypeScript 时明确 skip。 | fail-fast；`npx` 仅在 `CONFIG_FORGE_ALLOW_NETWORK=1` 时允许。 |
| C# | `out/client_code/csharp/reference_game_config.cs` + JSON / MessagePack / Binary runtime data | .NET 8 SDK / runtime | 已复制 `runtime/csharp/json_reader`、`messagepack_reader`、`binary_reader`，覆盖手写 adapter 与 generated adapter smoke。 | 缺 `dotnet` 时明确 skip。 | fail-fast。 |
| JVM server | Java 与 Kotlin 共享 bin 和 MessagePack 快照 | JDK、kotlinc | [跨批热更新、回滚、并发与性能](../../tools/jvm_acceptance/server.py) | 百万行和 30 分钟稳定性测试按需执行。 | kotlin-jvm 每格式追加 10,000 行并持续读 5 秒，校验结果，不限制耗时。 |
| Kotlin/JVM | 与 Java 共用 client 三格式和 class 文件 | JDK、kotlinc | [解压示例并验证改价](../../tools/distribution/check_kotlin.py) | 示例全量检查缺 kotlinc 时报告跳过，显式运行时失败。 | kotlin-jvm 专项 CI 使用 JDK 17 和 Kotlin 2.1.21，缺工具失败。 |
| Java | `out/client_code/java/ReferenceGameConfig.java` + JSON / MessagePack / Binary runtime data | JDK (`javac` + `java`) | 已复制 JDK-only JSON / MessagePack / Binary reader，覆盖手写 adapter 与 generated adapter smoke。 | 缺 JDK 时明确 skip。 | fail-fast。 |
| Lua | generated Lua output | `lua5.4` / `lua5.3` / `lua` / `lua5.5` / `luajit` 任一 | 已有 interpreter smoke。 | 缺 interpreter 时明确 skip。 | fail-fast 或按发布目标显式声明 optional。 |

## Runtime adapter compliance matrix

Runtime compliance runner 验证具体 reader adapter 对通用 contract 的解释，包括 missing/null、scalar conversion、path/index、decode limits 和格式特有错误。它不验证 generated API、索引、关系 helper 或完整 export pipeline。

| 语言 / adapter | 格式 | 工具 | 当前状态 |
| --- | --- | --- | --- |
| Rust `serde_json_reader` | JSON | Cargo | 已由 `tests/runtime_compliance.rs` 覆盖。 |
| Rust `serde_msgpack_reader` | MessagePack | Cargo | 已由 `tests/runtime_compliance.rs` 通过 JSON → MessagePack materialization 覆盖。 |
| Rust `binary_reader` | Binary | Cargo | 已由 `runtime/rust/binary_reader` crate tests、`tests/runtime_compliance.rs` schema-derived materializer 与 standard_project binary harness 覆盖；包含 malformed corpus、decode limits、optional bitmap padding bits 非 0 拒绝。 |
| TypeScript `json_reader` | JSON | Node + TypeScript | 已由 `tests/typescript_runtime_compliance.rs` 覆盖，并接入 profile-aware ToolProbe；默认不联网；workspace package typecheck/build 已验证。 |
| TypeScript `messagepack_reader` | MessagePack | Node + TypeScript + `@msgpack/msgpack` backend（测试中用本地 shim 离线替代真实包） | 已由 `tests/typescript_runtime_compliance.rs` 覆盖 JSON → MessagePack materialization、默认 backend decode 路径与 MessagePack-only negative cases；workspace package typecheck/build 已验证。 |
| TypeScript `binary_reader` | Binary | Node + TypeScript | 已由 `tests/typescript_runtime_compliance.rs` 覆盖 shared logical success cases 与 binary malformed case；包含 optional bitmap padding bits 非 0 拒绝；workspace package typecheck/build 已验证。 |
| C++ `rapidjson_reader` | JSON | CMake + C++17 + RapidJSON | 已由 `runtime/cpp/compliance_test.cpp` 的 CTest target 覆盖，并保留 runtime smoke。 |
| C++ `msgpackc_reader` | MessagePack | CMake + C++17 + msgpack-cxx + RapidJSON fixture materializer | 已由 `runtime/cpp/compliance_test.cpp` 的 CTest target 覆盖 JSON → MessagePack materialization，并保留 runtime smoke。 |
| C++ `binary_reader` | Binary | CMake + C++17 | 已由 `runtime/cpp/compliance_test.cpp` 的 CTest target 覆盖 shared logical success cases、CFGB header、schema revision、record boundary、sequential rows、scalar/list reads 和 optional bitmap padding bits 非 0 拒绝；CMake install + `find_package` smoke 已覆盖。 |
| C# JSON / MessagePack / Binary | 多格式 | .NET SDK | 已由 `tests/csharp_java_runtime_compliance.rs` 覆盖标准 reader；Binary 覆盖 shared logical success cases、bad magic、unsupported version、truncated header/body、wrong schema revision、invalid optional bitmap、invalid enum ordinal、huge length prefix、not exhausted 与 record/row boundary；template metadata/version/contract range 由 compliance 断言。standard_project 继续覆盖三格式 smoke。 |
| Java JSON / MessagePack / Binary | 多格式 | JDK | 已由 `tests/csharp_java_runtime_compliance.rs` 覆盖标准 reader；Binary 覆盖 shared logical success cases、bad magic、unsupported version、truncated header/body、wrong schema revision、invalid optional bitmap、invalid enum ordinal、huge length prefix、not exhausted 与 record/row boundary；template metadata/version/contract range 由 compliance 断言。standard_project 继续覆盖三格式 smoke。 |

## Runtime helper release gate

实际 CI 覆盖范围见[工作流](#current-github-actions-workflows)。下表列出独立检查安装和模板元数据的命令。

| Gate | 命令 / 入口 | 说明 |
| --- | --- | --- |
| Metadata drift | `cargo test --test runtime_helper_release_metadata` | 断言 generated code contract constants、Rust/TypeScript/C++ package metadata、C# / Java template version、supported contract range 与 distribution mode 一致。 |
| Rust reader core package | `cargo package --manifest-path runtime/rust/reader_core/Cargo.toml --allow-dirty` | 验证可独立打包并从 package tarball 编译。 |
| Rust adapter package file-list | `cargo package --manifest-path runtime/rust/{serde_json_reader,serde_msgpack_reader,binary_reader}/Cargo.toml --list` | 验证 adapter crate 打包文件集合。正式 registry verification 需先发布 `config-forge-runtime-reader-core = 0.1.0`，再按 core → adapters 顺序执行。 |
| TypeScript packages | `npm pack runtime/typescript/<package> --dry-run` | 覆盖 `reader_core`、JSON、MessagePack、binary、node-fs 包的 `exports` / `types` / 文件列表。若 source 改动影响 dist，先运行对应 `tsc --project tsconfig.build.json`。 |
| C++ install / find_package | `cmake -S runtime/cpp -B <build> -DCONFIG_FORGE_RUNTIME_BUILD_TESTS=ON && cmake --build <build> && ctest --test-dir <build> --output-on-failure` | 覆盖 binary reader smoke、compliance 与 downstream `find_package(ConfigForgeRuntime 0.1 REQUIRED CONFIG)` consumer build。 |
| C# / Java templates | `cargo test --test csharp_java_runtime_compliance` | 编译 copyable templates，并断言 template version、supported contract range、distribution mode 和 JSON / MessagePack / binary reader 语义。 |

## Platform filesystem edge matrix

Artifact Writer 的 path containment 与 conflict key 需要在真实平台文件系统上验证；相关语义见 [`platform-filesystem-semantics.md`](platform-filesystem-semantics.md)。这些测试属于 Rust core test suite，不依赖跨语言工具。

| 场景 | 平台 / 文件系统要求 | 覆盖入口 | quick 策略 | full / nightly 目标 | skip / 诊断策略 |
| --- | --- | --- | --- | --- | --- |
| macOS default case-insensitive volume | macOS 默认 APFS / HFS+ 大小写不敏感卷 | `src/artifact/mod.rs` 的 `output_root_detects_case_insensitive_collision_on_default_macos_volume` | 在 macOS runner 上执行；非 macOS 不适用。 | macOS runner 必跑。 | 如果 CI 临时目录所在卷被配置为大小写敏感，测试输出明确 skip 诊断并返回；CI 配置应优先使用默认大小写不敏感卷。 |
| Linux symlink / hardlink alias | Linux ext4 / XFS 等常见大小写敏感文件系统，支持 symlink 与 hardlink | `src/artifact/mod.rs` 的 Unix artifact alias tests（symlink output root alias、existing hardlink alias） | Linux runner 必跑。 | Linux runner 必跑。 | 这些能力在 Linux CI 中视为基础能力；失败应作为真实回归处理，不静默 skip。 |
| Windows symlink / junction alias | Windows NTFS / ReFS；symlink 可能需要 Developer Mode 或权限，junction 通常不需要管理员权限但仍可能受策略限制 | `src/artifact/mod.rs` 的 `output_root_detects_windows_symlink_alias_conflict`、`output_root_detects_windows_junction_alias_conflict` | Windows runner 上执行；创建 symlink / junction 失败时 graceful skip。 | Windows runner 上执行；建议启用 Developer Mode 使 symlink test 真实覆盖，junction 失败需在日志中说明。 | 测试必须打印被 skip 的对象、目标和系统错误；不能把权限不足伪装成 pass。 |
| Windows path prefix / drive letter / UNC lexical normalization | Windows path parser，可覆盖 drive、verbatim drive (`\\?\C:`) 与 UNC (`\\server\share`) | `src/artifact/mod.rs` 的 `windows_lexical_normalization_preserves_drive_verbatim_and_unc_prefixes` | Windows runner 必跑。 | Windows runner 必跑。 | 不访问网络 UNC；只验证 lexical component 处理，因此不应因网络或权限 skip。 |

## Skip, fail-fast and network policy

- 本地 `local` profile 中，非 Rust target 工具缺失时必须输出明确 skip 原因，包括测试名称和缺失工具。
- `full` / `nightly` 中，被矩阵声明为必需或由 `CONFIG_FORGE_REQUIRE_TOOLS` 指定的工具缺失时必须 fail-fast；summary 级别的 optional skip 上限默认为 `0`，因此即使某个 runner 先记录 skip，也会在同一测试入口失败。
- CI 可通过 `CONFIG_FORGE_MAX_OPTIONAL_SKIPS=0` 显式加固 quick / custom profile；如确需临时放宽，必须设置为具体数字并在 CI 配置中说明原因。
- Generated-code runtime harness、TypeScript compliance、C# compliance、Java compliance 都必须打印 `executed/skipped/failed`，方便从 CI 日志中确认真实覆盖数量。
- 不允许静默降级到另一个 reader 代跑；adapter 不支持的 case 必须显式标注 unsupported / skipped，并说明原因。
- 默认不允许联网：`npx --yes -p typescript tsc`、npm install、C++ `FetchContent` 等必须由 `CONFIG_FORGE_ALLOW_NETWORK=1` 或 adapter 专用显式开关启用。
- 标准工程 integration harness 与 runtime compliance suite 的覆盖目标不同，新增边界语义 case 应优先放入 compliance；新增完整 pipeline / generated API case 才放入 standard_project。

## Python

执行 `cargo test --locked --test python_runtime`，用当前 CLI 生成代码、JSON、bin 和 MessagePack，并在隔离的 Python 进程里查表。用 `python3 tools/distribution/check_python.py target/release/config-forge` 验证内置运行时与独立 ZIP。加 `--archives 目录` 可直接检查同版 examples 和 Runtime 两个发行附件。见[验证范围与测量](python-plan.md#p4p6-本地验收)。

[CI](../../.github/workflows/ci.yml) 在 Windows x64、Ubuntu 24.04 x64 和 macOS Intel 上分别运行 Python 3.9、3.12。

- `python-runtime` 用当前构建运行集成测试，现场生成示例包和 Runtime ZIP。拉取请求也运行。
- `python-distribution` 在主分支推送和发行构建中下载同一次运行的本机 CLI、完整 examples ZIP 和 Linux 构建的 Runtime ZIP。Windows 解压 ZIP，Linux 与 macOS 解压 tar.gz。检出时关闭自动换行转换，以便逐字节核对 Runtime。分别使用内置及独立运行时导出、查询并还原改价，再验证错版、缺少 MessagePack 映射和缺失模块都会报错。
- 发布工作流另行解压 Linux CLI 及两个 ZIP 后执行同一个示例。

## Go

[Go 验收记录](go-plan.md)列出实测范围。执行 `cargo test --locked --test go_runtime_compliance`、`go -C runtime/go test -race ./...`、`go -C runtime/go test -bench=. -benchmem` 和 `python3 tools/distribution/check_go.py target/debug/config-forge --race`。首条命令使用 CONFIG_FORGE_REQUIRE_TOOLS=go 强制执行。仅导出配置无需 Go。CI 在 Linux 另跑限时 fuzz，发布工作流使用下载的同版附件。

### Go 业务负载与长稳验证

[测试驱动](../../tools/go_acceptance/run.py)使用 Python 3.11+、Go 1.26+、已有 CLI 和新建工作目录。标准工程的原始输入会复制到工作目录，保留 client 和 server 的目标标签与全表数据，只选择 Go 与数据导出。额外物品沿用材料片段、价格、稀有度外键及堆叠上限。每次运行使用不同的工作目录。

```bash
cargo build --release --locked --bin config-forge
python3 tools/agent_work.py run --keep -- sh -c 'python3 tools/go_acceptance/run.py "$AGENT_WORK/perf" --extra 100000 --samples 21'
python3 tools/agent_work.py run --keep -- sh -c 'python3 tools/go_acceptance/run.py "$AGENT_WORK/stress" --extra 10000 --soak 30m'
```

- [测量程序](../../tools/go_acceptance/measure.go)在 macOS 或 Linux 上每个组合启动独立进程，GOMAXPROCS=4。每次重新打开文件，含解码、生成行与索引。不清空系统文件缓存。先预热一次，结果写入 results.jsonl，二元数组分别为中位数与 P90，按最近秩取值。eager 为全量读取，lazy 的 first_ns 为构造与首次取物品表，load_ns 含后续全部预热。两者均测试全部可见表。
- allocated_bytes 为每次加载新增分配量，live_bytes 为实例仍在使用时 GC 后相对启动基线的堆增量，peak_rss_bytes 是整个进程生命周期的最高常驻内存。mixed_ns_per_op 是 16 个并发读者总墙钟时间除以 16,384 次混合查询，每次包含物品主键、任务消耗与单例列表关联。它衡量吞吐，不能解读为单请求尾延迟。
- [压力程序](../../tools/go_acceptance/soak.go)用竞争检测运行，复用[固定的 16 个读者](../../tools/go_acceptance/readers.go)竞争同表首次加载，验证查询值、分组或复合键、跨表关联，随后预加载剩余表。每五轮包含 client 三种格式与 server 两种格式，每轮各创建一个 eager 和 lazy 实例。soak.csv 依次记录 elapsed_seconds、cycles、heap_alloc_bytes、heap_objects、goroutines、gc_count、current_rss_bytes。约每 30 秒释放实例并强制 GC 后采样，最后一次采样前关闭并等待全部读者退出。macOS 使用 Mach task_info，Linux 读取 /proc/self/statm，其他平台或读数不可用时记为 -1。检查退出状态、时长、完成轮数、预热后堆及当前 RSS 趋势。运行期间通常有 17 个 goroutine，退出前通常剩 1 个。
- 排查 RSS 增长时保持业务操作数一致，分别比较普通版、竞争检测版和去掉业务逻辑的空任务。每轮新建 goroutine 会增加竞争检测器的历史记录，即使当前 goroutine 数稳定也会抬高 RSS。Linux CI 用[并发回归](../../tools/go_acceptance/readers_test.go)检查读者是否能同时到达屏障，并用累计创建数检查复用。
- PR 中 Linux 的一个版本固定额外生成 10 万条物品，要求全部十种组合读回成功。共享 runner 不以毫秒或 RSS 的绝对值阻断合并。Windows 和 macOS 同时验证编译、合规和离线示例。
