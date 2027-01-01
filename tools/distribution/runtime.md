# ConfigForge Runtime · 运行时源码

Match `config-forge --version` with `version` in runtime.json. Generate code and data with the same CLI. Copy the language folder under runtime/ into your project. Use the generated loader for your data format and pass it the exported data directory. Third-party packages are installed separately.

核对 runtime.json 与 CLI 版本，使用同次构建生成代码和数据。复制 runtime/ 下对应语言目录，将读取器与生成代码一起编译。按格式选择生成的加载适配器，传入对应数据目录。第三方依赖需另行安装。

| Language | Minimal integration / 最小接入 |
| --- | --- |
| GDScript | Godot 4.7/4.8. Copy both scripts from runtime/gdscript. 将两个脚本放在同一目录，JSON 使用 Loader.new(root)，bin 使用 Loader.new(root, true)。 |
| C++17 | CMake 3.16+, `add_subdirectory(runtime/cpp)` then `target_link_libraries(game PRIVATE config_forge_runtime::binary_reader)`. For JSON or MessagePack enable `CONFIG_FORGE_RUNTIME_WITH_RAPIDJSON_READER` or `CONFIG_FORGE_RUNTIME_WITH_MSGPACKC_READER` and provide RapidJSON or msgpack-cxx. |
| C# | .NET 8, include the .cs files from the matching reader. For System.Text.Json include both json_reader and system_text_json_reader. |
| Java / Kotlin JVM | JDK 11+. With emit_runtime_adapters = true, set runtime_adapter_formats = ["bin"] in targets.exports.java to compile only runtime/java/binary_reader/src. Other choices are json and messagepack. Omit the list for all three. For whole-root reloads also compile runtime/java/snapshots/src. 热更新另加该目录，使用 SnapshotStore 和可信批次清单。 |
| Rust | Rust 1.85+, keep reader_core beside the adapters. Add `config-forge-runtime-serde-json-reader = { path = "runtime/rust/serde_json_reader" }` and `config-forge-runtime-reader-core = { path = "runtime/rust/reader_core" }` under [dependencies]. Cargo resolves parser dependencies. |
| TypeScript | Node.js 22+, run `npm ci --include=dev --ignore-scripts` then `npm run build` in runtime/typescript. Use the built workspace packages (reader_core, selected reader and optionally loaders/node-fs). MessagePack uses @msgpack/msgpack. |

For a working client, download the matching examples ZIP and run `python3 cases/run.py cpp` from its root with the CLI on PATH. Replace cpp with csharp, java, typescript, inventory (Rust) or lua. Lua 5.3+ loads generated tables directly without another reader.

可从同版本 examples 包运行上述命令，查看各语言调用示例。Lua 直接加载生成的表，详见平台包 index.html 中的运行时接入章节。

### Go 1.26+

Copy runtime/go as a local module. Use the matching examples package and run
`python3 cases/go_example.py /path/to/config-forge --runtime /path/to/extracted-runtime`.
The Go module uses only the standard library. JSON, bin v1 and the exported
MessagePack subset share one package. See cases/go_check.go for the consumer.

Runtime 清单按语言和格式名查找模块。JSON 对象成员的顺序不影响打包或消费，C++ 仅为 json 和 messagepack 模块收集独立 CMake 配置。

### Python 3.9+

Copy runtime/python/config_forge_runtime.py beside the generated module. JSON, bin v1 and the ConfigForge MessagePack subset support GameData.load and LazyGameData. Use FileLoader(directory, format="messagepack") for .msgpack files. No third-party packages are needed.
从解压后的示例目录运行 `python3 cases/python_example.py /path/to/config-forge --runtime /path/to/extracted-runtime`，检查双端加载、关联查询、改价和还原。
