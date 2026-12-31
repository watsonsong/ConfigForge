# ConfigForge · Game systems / 游戏系统

Match `config-forge --version` to `version` in `examples.json`. Run from the directory containing that file. 核对 CLI 与 `examples.json` 的版本，在该文件所在目录运行。

## Quest 5001 / 任务改表

Use Python 3.9+ and Lua 5.3+. Keep a new copy for inspection. 用新目录保留每一步的结果，原工程不变。

```sh
python3 cases/run.py review --output ore-review
```

Compare `client.json` and `server.json` for direct references, then `impact.json` for indirect dependencies. Inspect `failure.json` for the invalid item 404. Compare `before.json` and `after.json` via `diff.json`. The generated Lua module must return `5001  2003  Health Herb`.

`review-result.json` records the verified field change, runtime files and Lua readback. Compare the baseline and repaired exports in the same directory.

先看两端引用和间接依赖，再看缺失道具 404 的报错和修复前后的快照差异。`Review.toml` 仅供快照使用。进入 `ore-review` 执行 `lua review.lua` 可以再次验证客户端读回。源码仓库从根目录运行 `python3 tools/distribution/source_case.py review --cli target/debug/config-forge --output ore-review`。

## Sword / 铁剑

Export the sword, then read item 1001 with Python 3.9+. 用 CLI 导出，再读回攻击力。运行其他语言示例无需先导出铁剑。

```sh
config-forge --project sword/ConfigForge.cfs --target client
python3 cases/read_sword.py 15
```

With Lua 5.3+, run `lua cases/read_sword.lua 15` to query the generated module.
用 Lua 5.3+ 运行同一条命令，验证生成的索引能查到攻击力 15。

## Rust

Run from the directory containing cases/ and standard/. Install Python 3.9+, Rust 1.85+ with Cargo and the matching config-forge executable on PATH. Cargo may need network access on first use to fetch serde_json and its dependencies.

在 cases 与 standard 的上一级目录执行。安装 Python 3.9+、带 Cargo 的 Rust 1.85+ 和同版本 ConfigForge CLI。第一次运行可能需要联网下载 Rust 依赖。Windows 可把 python3 换成 py -3。

```sh
python3 cases/run.py inventory --output bag-demo
python3 cases/run.py targets --output targets-demo
python3 cases/run.py leveling --output levels-demo
python3 cases/run.py loot --output loot-demo
python3 cases/run.py quests --output quests-demo
```

Pick one command, or run all five with `python3 cases/run.py all`. Use a new output directory each time. Omit --output for a temporary run. Supply --cli PATH to select a specific binary.

任选一条即可。使用新输出目录，省略 --output 则自动清理。用 --cli PATH 指定 CLI 路径。运行器先在副本中改错一格并校验错误码，恢复原文件后导出数据和代码，最后用真实读取器加载、断言并打印 PASS。

Inside each saved project, inspect Play.toml, ConfigForge.toml, meta/, data/, failure.json, out/client/game.rs, out/client/json/ and example.rs. The targets case also exports out/server/. Run `cargo run` inside the saved project to repeat the runtime checks (add `--features dual` for targets). To regenerate after editing, run `config-forge --project Play.toml --target play_client` first (append `--target play_server` for targets).

打开保留的项目，查看 failure.json 和生成的 out/client/game.rs。修改表后先重新导出再运行断言。双端项目需同时导出两个目标，运行时加 --features dual。背包、抽取和任务进度逻辑在 example.rs 中，生成代码负责读取和查询。

## C# and C++ / 独立读取器

Run either command from the same directory with Python 3.9+ and a matching CLI. The C# example requires the .NET 8 SDK. The C++ example requires CMake 3.20+ with CTest and a C++17 compiler. Neither requires Rust. The `all` option runs only the five Rust scenarios.

同一目录下任选一条命令。使用 Python 3.9+ 和同版 CLI，另装 .NET 8 SDK 或 CMake 3.20+、CTest 和 C++17 编译器。两个入口均无需 Rust。`all` 仍只执行五个 Rust 案例。

```sh
python3 cases/run.py csharp --output demo-csharp
python3 cases/run.py cpp --output demo-cpp
```

Expect `PASS csharp` or `PASS cpp`. Inspect `demo-csharp/reader/Program.cs` or `demo-cpp/reader/runtime_check.cpp`. Both readers load item 2001 through quest 5001. 两个示例都从任务 5001 的第一笔消耗查到道具 2001。

### Use the standalone Runtime / 验证独立运行时包

Extract the same build's Runtime ZIP and rename the folder containing `runtime.json` to `sdk` beside the examples folder. Run from the directory containing `examples.json`. Choose one command. The project uses only the SDK's reader sources. 同版独立包解压后，将含 `runtime.json` 的目录命名为 `sdk`，与示例目录并列。从示例目录任选一条，读取器源码只取自独立包。

```sh
python3 cases/run.py csharp --runtime ../sdk --output game-csharp
python3 cases/run.py cpp --runtime ../sdk --output game-cpp
```

Expect `PASS csharp` or `PASS cpp`. Use the generated `reader/` project as a build reference. 请在新目录运行，按 `reader/` 中的工程配置接入游戏。若版本不符，重新取得同一构建的 CLI、示例和 Runtime。

## TypeScript, Lua and Java / 更多独立读取器

Choose one command. Run beside `examples.json` with the matching CLI and Python 3.9+. Use a new directory or omit `--output`. No Rust installation is required. 在示例包根目录任选一条，成功时显示 `PASS` 和语言名，源码在对应的 `reader/` 目录。

```sh
python3 cases/run.py typescript --output demo-typescript
python3 cases/run.py lua --output demo-lua
python3 cases/run.py java --output demo-java
python3 cases/run.py kotlin --output demo-kotlin
```

| Reader | Tools / 环境 | Checks / 断言 |
| --- | --- | --- |
| TypeScript | Node.js 22+, TypeScript 5.9+ (`tsc`) | Quest 5001 → item 2001. The MessagePack decoder is for fixtures only. 测试解码器仅供示例使用。 |
| Lua | Lua 5.3 / 5.4 | Embedded modules and starter items. 按需加载与初始道具。 |
| Kotlin/JVM | JDK 11+ and `kotlinc` | Reuses Java classes for all three formats. 共用 Java 产物，成功显示 `PASS kotlin`。 |
| Java | JDK 11+ (`javac`, `java`) | Item rarity and the second cost of quest 5002. 品质关联与任务消耗。 |

## Empty groups / 空分组

Run `config-forge --project cases/coverage/ConfigForge.toml --target client --dry-run` from the examples root. Keep `cases/pool_counts.toml` beside the coverage folder. In a disposable copy, remove the last line of `entries.csv` to see the missing parent group, then restore it. 在副本中删除明细数据行，检查主表第 4 行的缺组诊断，恢复后重新预检。

### Python 3.9+

Run `python3 cases/python_example.py /path/to/config-forge` from the examples directory. Add `--runtime /path/to/extracted-runtime` to use the standalone package.
在示例目录执行上述命令，使用同版 CLI 验证 JSON、bin 和 MessagePack 全量与延迟读取。脚本在临时副本完成改价和回退。
