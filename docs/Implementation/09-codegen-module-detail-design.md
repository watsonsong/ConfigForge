# 09. Code Artifact Toolkit 详细设计（历史文件名：Codegen）

本文档描述 ConfigForge 的代码导出任务设计。目标是基于 linked Meta 与 effective target tags，生成 Rust、C++、TypeScript、Unreal C++、C# 和 Java 等语言的运行时代码，覆盖枚举、结构体、数据表、索引辅助查找函数，并提供抽象的数据文件加载器接口，让接入方可以从本地文件、包内资源、网络或引擎资源系统中加载实际数据。加载器接口必须与具体 Meta、表和字段解耦；所有按表/字段解析和 typed row/object 构造职责属于生成代码。

产品层语义仍以 `docs/Design/` 为准；本文档聚焦程序实现模块、生成代码形态、跨语言约束、运行时加载抽象和测试策略。

## 9.1 从配置到生成代码

[Build](10-build-module-detail-design.md) 按生成器需求调度。语言后端只需链接后的 Meta 和目标配置，不读取表数据。数据文件由运行时加载，生成阶段不依赖其他任务先写文件。

- [共享模型](09f-codegen-core-model-and-options.md) 负责目标过滤、类型和索引计划。后端在 [generator](../../src/generator/) 下处理语言命名、冲突和语法。
- [读取契约](09a-codegen-runtime-reader-contract.md)规定 loader 与生成解析器的分工。[索引与关系](09g-codegen-index-and-relation-helpers.md)规定缓存、可见性与查询语义。
- 规划与写出必须使用一致的选项和路径。生产路径通过 `generate_to_sink()` 流式写入，测试入口与验收查[生成器接口](09h-codegen-generator-api-and-tests.md)。

## 9.3 ObjectTable 接口

- `CodeTable.kind` 区分 `Object` / `Collection`。
- ObjectTable 生成目标语言中的 singleton object 类型和访问入口。
- ObjectTable 不生成 collection repository，不生成 index lookup helpers。
- ObjectTable 可以携带 `CodeForeignKey` 关系元数据，用于生成从 singleton object 字段跳转到 CollectionTable repository 的 helper；当前各 backend 的 `linked_field` helper/cache/link 覆盖范围见 [Codegen backend capability matrix](#941-codegen-backend-capability-matrix)。
- capability matrix 中的 format-agnostic backend 都应避免把 ObjectTable 误表达为 rows collection。
- Runtime data load key 使用逻辑 table name，不由 runtime data generator 真实写出的 `RuntimeDataFile.path` 决定；code artifact generator 不关心 ObjectTable 的 CSV `key,value` 物理布局。

## 9.4 Codegen 专题索引

| 专题 | 文档 | 内容 |
| --- | --- | --- |
| Runtime reader contract | [`09a-codegen-runtime-reader-contract.md`](09a-codegen-runtime-reader-contract.md) | `RuntimeDataLoader` / `RuntimeDataReader`、eager/lazy loading、TypeScript sync API、逻辑 table name 与 artifact path、schema revision 协作。 |
| Rust backend | [`09b-codegen-rust-backend.md`](09b-codegen-rust-backend.md) | Rust 类型、repository、`GameData` / `LazyGameData`、relation helper 与 text helper。 |
| C++ backend | [`09c-codegen-cpp-backend.md`](09c-codegen-cpp-backend.md) | C++ header/source、namespace、ownership、`GameData` / `LazyGameData`、relation helper 与 text helper。 |
| Unreal C++ backend | [`09j-codegen-cpp-unreal-backend.md`](09j-codegen-cpp-unreal-backend.md) | 已实现的 `cpp_unreal` 独立生成器、Unreal 容器模式、Blueprint 反射模式、公共 access interface，以及与标准 C++ backend 的复用边界。 |
| TypeScript backend | [`09d-codegen-typescript-backend.md`](09d-codegen-typescript-backend.md) | TypeScript interface/class、async/sync loading、`LazyGameData`、relation helper 与 text helper。 |
| Runtime adapters | [`09e-codegen-runtime-adapters.md`](09e-codegen-runtime-adapters.md) | `runtime/` 标准 adapters、C++ CMake、TS packages、Rust templates、compliance fixtures。 |
| Core model / IR / options | [`09f-codegen-core-model-and-options.md`](09f-codegen-core-model-and-options.md) | crate-internal `CodeExportTarget` / `CodeExportInput`、测试专用 `GeneratedFile`、CodeModel IR、命名策略、类型映射和 string-backed / streaming 通用 writer。 |
| Index and relation helpers | [`09g-codegen-index-and-relation-helpers.md`](09g-codegen-index-and-relation-helpers.md) | CollectionTable index lookup、`linked_field` relation helper、row-index cache、`link` / `link_all`。 |
| Generator API and tests | [`09h-codegen-generator-api-and-tests.md`](09h-codegen-generator-api-and-tests.md) | `CodeGenerator` renderer facet、build-facing `ArtifactGenerator` 接入步骤、文件组织、诊断和测试计划。 |
| Lua embedded data generator | [`09i-lua-embedded-data-generator.md`](09i-lua-embedded-data-generator.md) | 已实现的 Lua data+code 合一导出、每表 `.lua`、lazy require、row array + metatable、索引和实现说明。 |
| C# backend | [`09k-codegen-csharp-backend.md`](09k-codegen-csharp-backend.md) | 已实现的 C# backend、generated API、runtime reader contract、index/relation/text/lazy 设计和测试策略。 |
| Java backend | [`09l-codegen-java-backend.md`](09l-codegen-java-backend.md) | 已实现的 Java backend、单文件嵌套 public API、runtime reader contract、index/relation/text/lazy 设计和测试策略。 |

### 9.4.1 Codegen backend capability matrix

本表是当前内置 code-like artifact generator / code artifact backend 的权威能力矩阵。新增、删除或重命名 backend 时，优先更新本表；其他 Design / Implementation / Tech 文档应链接到本节，而不是复制完整 backend 清单。Source module 列记录当前物理路径。

| Backend | Export type | Current source module | Topic doc | Output shape | Dependency | Core capabilities | Runtime test / adapter status |
| --- | --- | --- | --- | --- | --- | --- | --- |
| Rust | `rust` | `src/generator/rust/` | [`09b-codegen-rust-backend.md`](09b-codegen-rust-backend.md) | single `.rs` | `MetaOnly` | enum、struct、row/object、repository、eager `GameData`、`LazyGameData`、hash/ordered/compound index、relation/text helper、source-order opt-in | standard_project `cargo test`；`runtime/rust/` 已有 JSON / MessagePack / binary reader 模板 |
| C++ | `cpp` | `src/generator/cpp/` | [`09c-codegen-cpp-backend.md`](09c-codegen-cpp-backend.md) | `.hpp` + `.cpp` | `MetaOnly` | enum、struct、row/object、repository、eager `GameData`、`LazyGameData`、hash/ordered/compound index、relation/text helper、source-order opt-in | standard_project C++17 harness；`runtime/cpp/` 已有 RapidJSON / msgpack-cxx / binary reader adapter |
| TypeScript | `typescript` | `src/generator/typescript/` | [`09d-codegen-typescript-backend.md`](09d-codegen-typescript-backend.md) | single `.ts` | `MetaOnly` | interface/class、repository、eager `GameData`、`LazyGameData`、async + sync loading、Map index、relation/text helper、source-order opt-in | standard_project `tsc` + node harness；`runtime/typescript/` 已有 core / JSON / MessagePack / binary / node-fs packages |
| AngelScript | `angelscript_unreal` | `src/generator/angelscript.rs` | [P1](../Tech/angelscript-plan.md#p1-类型和查询预览) | single `.as` | `MetaOnly` | 行、单例、枚举、结构、片段与[SDK 索引及关联](../Tech/angelscript-plan.md#p3-标准-sdk-索引与关联) | [P2 标准 SDK 自动加载 JSON](../Tech/angelscript-plan.md#p2-标准-sdk-自动加载)已验证，UE-AS 待验证 |
| Unreal C++ | `cpp_unreal` | `src/generator/cpp_unreal/` | [`09j-codegen-cpp-unreal-backend.md`](09j-codegen-cpp-unreal-backend.md) | `.h` + `.cpp` | `MetaOnly` | Unreal containers mode、Blueprint mode、eager `FGameData`、`FLazyGameData`、hash/ordered/compound index、relation/text helper、`type_name_prefix` | standard_project lightweight Unreal shim syntax smoke；真实 UHT / Editor 验证由引擎侧 CI 覆盖；生产 adapter 由 Unreal module 提供 |
| C# | `csharp` | `src/generator/csharp/` | [`09k-codegen-csharp-backend.md`](09k-codegen-csharp-backend.md) | single `.cs` | `MetaOnly` | enum、class/row/object、repository、eager `GameData`、同步 `LazyGameData`、hash/ordered/compound index、`IGameDataAccess` relation helper、text helper、positional `bin` reader contract | standard_project `dotnet run` + `runtime/csharp/json_reader` / `runtime/csharp/messagepack_reader` / `runtime/csharp/binary_reader` |
| Python | `python` | [源码](../../src/generator/python.rs) | [接入](../Manual/runtime-integration.md#python) | 单文件 .py | MetaOnly | 精确、分组、正向关联 | [JSON、bin、MessagePack 全量及按表](../../tests/python_runtime.rs) |
| Go | `go` | [源码](../../src/generator/go.rs) | [接入](09n-codegen-go-backend.md) | 单文件 .go | MetaOnly | 精确索引、分组、基础正向关联 | [验证](../../tests/go_runtime_compliance.rs) |
| GDScript | `gdscript` | [源码](../../src/generator/gdscript.rs) | [接入](09m-codegen-gdscript-backend.md) | 单文件 .gd | MetaOnly | 精确索引、分组、基础正向关联 | [Godot 验证](../../tools/godot_probe.py) |
| Java | `java` | `src/generator/java/` | [`09l-codegen-java-backend.md`](09l-codegen-java-backend.md) | single `.java` root class + nested public static types | `MetaOnly` | enum、class/row/object、repository、eager `GameData`、同步 `LazyGameData`、hash/ordered/compound index、`GameDataAccess` relation helper、text helper、positional `bin` reader contract | standard_project `javac` + `java` + `runtime/java/json_reader` / `runtime/java/messagepack_reader` / `runtime/java/binary_reader` |
| Schema Doc | `schema_doc` | `src/generator/schema_doc/` | [`Design/11-schema-doc-generator.md`](../Design/11-schema-doc-generator.md) | Markdown：`index.md` + per-table `.md`；HTML：`index.html` + per-table `.html` | `MetaOnly` | SchemaDoc normalized model、target-aware table/field/index/FK visibility、asset/text/validator 摘要、Markdown / HTML renderer | schema_doc unit tests；CLI docs-only target integration；standard_project `schema_docs` target |

横向约束：

- 上表中的 format-agnostic backend 均使用 Meta-agnostic reader loader contract：接入方只提供通用 `open(path)` / `Open(path)` 和 reader cursor，生成代码负责 table / field / fragment / object parsing。
- 六种语言后端通过 `ArtifactGenerator` 接入构建，在内部使用代码渲染接口。Schema Doc 独立渲染文档。两者都通过 `ArtifactSink` 写出。
- Lua embedded data generator 是 `type = "lua_table"` 的 MetaAndData mixed generator，不属于本矩阵中的 format-agnostic `CodeGenerator` backend，但应复用 code artifact toolkit 的 option / writer helper。
- Rust、C++ 和 TypeScript 根据 `preserve_source_order` 生成顺序访问接口。其他后端不保证同样的开关行为。见[顺序访问](../Design/04-meta-model.md#source-order-collection-access)。
