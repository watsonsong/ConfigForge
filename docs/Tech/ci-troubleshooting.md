# CI 排错与开发注意事项

本文汇总已验证的 CI 失败模式及对应的开发约束。工具安装和测试覆盖范围分别以
[`development-environment.md`](development-environment.md) 与
[`test-ci-matrix.md`](test-ci-matrix.md) 为准；本页集中维护排错方法，避免重复描述环境矩阵。

## 先确认失败阶段

1. 记录 run URL、被测 commit、失败 job / step 和日志中的第一个实际错误。
   `Process completed with exit code 1/101` 只是结果；后续 job 的 `skipped` 通常是前置失败的影响。
2. 区分 workflow 解析、runner 分配、依赖安装、编译、测试启动和测试断言失败。
   不要把 runtime 缺失、测试命令不兼容或并发断言误报一概视为业务代码编译失败。
3. 使用失败 job 的工具版本、工作目录、环境变量和完整命令复现。至少核对
   `rustc --version`、`cargo --version`、`node --version`、`npm --version`、`dotnet --info`；
   同时区分运行某个 GitHub Action 的 Node 版本与 `setup-node` 提供给项目命令的 Node 版本。
4. 修改依赖、package scripts 或构建顺序后，在临时干净检出中执行安装、检查、构建和测试。
   不删除开发者现有工作区来模拟 CI，也不依赖本地 `node_modules`、忽略的 `dist` 或旧产物。
5. 修复后运行对应失败入口，再执行项目要求的 fmt、lint 和完整测试。
   报告哪些语言 harness 实际执行、哪些跳过；本地通过不等于远端矩阵已经通过。

启用 `CONFIG_FORGE_REQUIRE_TOOLS` 后，默认 optional skip 上限也会变为 0。
只要求部分语言工具时，应明确配置本次允许的其他语言 skip 上限并核对 summary；
不能把这类策略失败当成 harness 本身运行失败，更不能放宽必需工具检查来掩盖缺失环境。
Action 自身的 Node 弃用 warning 与项目测试失败分开处理，先修复实际阻断步骤。

## Actions runtime 与 runner 镜像告警

Action 自身的 Node runtime、项目 setup-node 提供的 Node 版本和 Actions Runner 版本分别管理。某次 run 的 warning/notice 数量与环境快照保留在 [文档审查日志](../Archive/phase-0010.md)，本节只维护当前约束。

- 查官方 action.yml 的 runs.using 和 release notes，不用项目 node-version 或强制 runtime 环境变量掩盖 Action 弃用。
- 当前 CI/Release 使用 checkout@v7、setup-node@v7、upload-artifact@v7 和 download-artifact@v8，发布步骤使用 GitHub CLI。升级时核对实际输入与权限约束。
- 平台包与通用产物分别上传。Release 验收用 merge-multiple: true 汇集文件，按[预期清单](../../tools/distribution/release.py)校验后再次上传，发布只下载该汇总包。
- Node 24 Action 至少要求 Actions Runner 2.327.1；checkout 跨 Docker 认证还要求 2.329.0。Self-hosted runner 升级 Action 前先核对 runner 版本。
- Linux CI/Release 固定 ubuntu-24.04；OS label 仍会接收镜像每周更新。升级 OS 需验证完整矩阵并同步两个 workflow。
- macOS ARM64 排队容量是 GitHub 服务问题，不能通过删除架构或关闭检查消除；持续影响交付时再评估服务容量或 runner 方案。

workflow 修改先运行 actionlint，并核对 Action 输入及 artifact 布局的兼容性。
Action runtime、缓存服务、上传下载和 hosted image 的最终接入需由 push 后的 CI / tag workflow
验证；已有 run 的告警是历史记录，不会因本地修改消失。

升级时参考官方 [checkout 迁移说明](https://github.com/actions/checkout/tree/v7)、
[setup-node 迁移说明](https://github.com/actions/setup-node/tree/v7)、
[upload-artifact](https://github.com/actions/upload-artifact/tree/v7)、
[download-artifact](https://github.com/actions/download-artifact/tree/v8) 与
[GitHub CLI](https://cli.github.com/manual/gh_release_create)，
不要仅根据 major 数字推断 runtime 或输入兼容性。

## 已验证的失败模式与预防规则

Linux 扩展宿主若以 133 退出并报告 SUID sandbox helper，检查[宿主启动脚本](../../tools/distribution/editor-smoke.sh)。Ubuntu 托管临时机上的 VS Code 压缩包缺少 root 所有的 setuid 助手，仅该下载分支对测试进程传入 `--no-sandbox`。本机、指定 CODE_BIN、自托管 runner 和交付插件不加此参数。不修改系统权限，仍要求扩展测试返回成功回执。

| 症状 | 原因 | 后续开发注意事项 |
| --- | --- | --- |
| Node 24 下 `MODULE_NOT_FOUND`，路径指向 `runtime/typescript/tests`。 | `node --test tests` 将目录当作模块入口；旧版 Node 本地测试可以通过。 | workspace 使用 `node --test` 的默认发现方式，测试命名为 `*.test.cjs`；从 workspace 根目录运行 `npm test`。修改测试入口时确认实际发现的测试数量，不能只看退出码。用 CI 的 Node major 验证完整 npm script，不以旧版 Node 下直接调用测试文件代替。 |
| C# 已编译成功，执行时报缺少 `Microsoft.NETCore.App`。 | 安装的 SDK 能编译较旧的 target framework，但没有对应 major 的 runtime。 | harness 的 `net8.0` 与 CI 安装的 .NET 8 SDK/runtime 同步；用 `dotnet --list-runtimes` 核实，不能只检查 `dotnet --version`。 |
| TypeScript 报 `TS2339`，例如 `RarityLevelsRow` 没有 `nameText`。 | harness 调用了不存在的 generated API；文本 helper 是模块级函数。 | 以实际生成的 API 契约为准，修改模板、harness 和文档时同步验证。运行真实生成、编译和执行链路，字符串断言不能替代它。 |
| macOS 并发测试超过固定毫秒上限。 | 共享 runner 调度延迟使耗时断言误报。 | 正确性用 channel 等同步信号验证重叠和依赖顺序；宽松超时仅防挂起。吞吐、延迟等性能指标放到受控性能评估中。 |
| macOS job 无法取得 runner，或两个架构配置不一致。 | 托管 runner 容量不足、镜像已退役或 CI 与 Release 矩阵不一致。 | 先检查作业注释。未分配 runner 时可单独重试该任务。CI 和 Release 共用 [构建矩阵](../../tools/distribution/release.py)，使用 macOS 26 ARM64 和 macOS 15 Intel。切换镜像前确认 [GitHub 支持的架构](https://docs.github.com/en/actions/reference/runners/github-hosted-runners)。 |
| Release workflow 表达式无效，或发布阶段权限不足。 | 在 Actions 表达式中混用 Bash 参数展开，或发布 job 没有写权限。 | 版本处理在 Bash 中执行 `${GITHUB_REF_NAME#v}`，再通过 step output 传递；仅发布 job 使用 `contents: write`。workflow 修改运行 actionlint，版本提取覆盖 stable / prerelease tag。 |
| Windows 路径 / TOML fixture / 文本匹配失败，或 Java 中文内容异常。 | 假定 Unix 绝对路径、直接把反斜杠路径嵌入 TOML、忽略 CRLF，或使用默认源码编码。 | 路径断言使用 `Path`；绝对路径用平台实际路径；TOML 路径走统一 helper；多行匹配先归一化换行；Java 显式 `javac -encoding UTF-8`。 |
| Linux 严格 Clippy 报平台专用 import 未使用。 | import 的编译条件与使用它的测试不一致。 | 平台专用 import 和使用处共享 `cfg` 边界；Windows 本地 lint 不能代替 Linux lint，避免用全局 `allow(unused_imports)` 掩盖问题。 |
| 根 `cargo test` 通过，但独立 runtime 包仍有失败。 | `runtime/rust` 的四个 crate 不属于根 workspace；可选工具缺失也会使部分语言 harness 跳过。 | 逐包运行 fmt、严格 Clippy 和测试；检查 shared compliance corpus 新增 case 是否在各 runner 中执行。需要的语言工具显式设为 required，并审阅 executed/skipped/failed summary。 |

## npm 测试入口的复现方法

在临时干净检出中的 `runtime/typescript` 目录，使用与 CI 一致的 Node 24：

```sh
node --version
npm --version
npm ci --include=dev
npm run typecheck
npm test
```

`npm test` 先按依赖顺序构建五个 package，再由 `node --test` 发现测试。
当前应执行 3 个真实 MessagePack backend 测试，覆盖成功解码、错误归一化 / binary 拒绝与大小限制。
新增测试后应同步更新此数量；缺少依赖或构建产物应修复安装 / 构建流程，不能通过跳过测试绕开。
跨平台脚本不要依赖 shell 展开通配符；没有必要为测试目录手写文件枚举器。

已确认的本次远端证据见
[run 41167835837](https://github.com/watsonsong/ConfigForge/actions/runs/41167835837)：
commit `1ec57de` 的 quality job 在 Node `24.22.1` 下完成 typecheck / build 后，
因 `node --test tests` 报 `MODULE_NOT_FOUND` 退出。编译器升级与依赖安装均已成功，
此次修复只调整测试发现入口，不改变 runtime API 或解码逻辑。

其他规则的修复依据可查提交 `0f44eab`（runner / Release）、`e0f4f33`（平台 import）、
`f0e0817`（跨平台 fixture）、`81fa682`（.NET runtime）、`234d210`（TypeScript helper）、
`ddce24d`（并发测试）和 `e1a1234`（独立 Rust runtime 检查）。

## 工具已安装但生成代码测试失败

- Lua 使用 `lua -v` 查看版本。部分解释器会拒绝 `--version`。若运行时提示关系方法不存在，检查当前目标能否看到外键及 Meta 是否声明 `linked_field`。
- 出现 `NETSDK1045` 时，在工程目录运行 `dotnet --version`、`dotnet --list-sdks` 和 `dotnet --list-runtimes`，核对 PATH 与 `global.json`。仓库的 net8.0 验证需能使用 SDK 8 或更高版本，并有 .NET 8 运行时。
- 使用 [项目环境检查](../Design/06-export-cli.md#68-项目环境检查) 查看选中目标实际命中的工具路径。工具版本探测通过后，仍须检查对应运行时依赖和生成代码测试结果。

## C++ 生成代码测试的 gettext 语言环境

如果标准项目的 C++ 测试报 `item rarity relation failed`，先区分外键数据和翻译结果。该断言也检查 `Common` 是否翻译成“普通”。使用 libintl 时，测试通过 `setlocale(LC_ALL, "")` 读取环境，再用 `LANGUAGE=zh_CN` 选择翻译。在 macOS 上已复现 `LC_ALL=C.UTF-8` 下失败，改用已安装的 `LC_ALL=en_US.UTF-8` 后通过。可用 `locale -a` 检查可用语言环境，仅为测试进程设置该变量。

若日志直接跳过标准 C++ 测试，先检查 [CMake 依赖查找](cpp-runtime-dependencies.md)。以下命令适用于 macOS 已有本地依赖缓存、Cargo 离线依赖齐全且已安装上述语言环境的情况。确认两个 include 目录分别含有 `rapidjson/document.h` 和 `msgpack.hpp`，其他构建目录请替换路径。

```bash
LC_ALL=en_US.UTF-8 \
CMAKE_INCLUDE_PATH="$PWD/runtime/cpp/build/_deps/rapidjson-src/include:$PWD/runtime/cpp/build/_deps/msgpack_cxx-src/include" \
CARGO_NET_OFFLINE=true cargo test --test cli_integration standard_project_generated_code_loads_exported_runtime_data -- --nocapture
```

检查输出中是否执行了 `standard generated C++ runtime test`，并核对末尾的 executed、skipped、failed 计数。该测试与 Unreal reader 测试分别计数。
