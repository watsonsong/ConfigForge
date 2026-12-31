# 06. 导出与 CLI 设计

## 文档导航

- [6.1 Export Target](#61-export-target)
- [6.2 Data Export Format](#62-data-export-format)
- [6.3 非运行时数据导出格式](#63-非运行时数据导出格式)
- [6.4 Code Generation Comments](#64-code-generation-comments)
- [6.5 Artifact Model](#65-artifact-model)
- [6.6 CLI 总体形式](#66-cli-总体形式)
- [6.7 退出码](#67-退出码)
- [6.8 项目环境检查](#68-项目环境检查)
- [6.9 反向引用查询](#69-反向引用查询)
- [6.10 CLI 分发与 Agent 使用指南](#610-cli-分发与-agent-使用指南)

## 6.1 Export Target

一个 target 描述一次逻辑导出。

字段：

| 字段 | 说明 |
| --- | --- |
| `name` | 稳定 target 名称。 |
| `exports` | 当前 target 下的导出任务列表。每个任务通过 `type` 选择 artifact generator；generator registry 根据该 generator 声明的 input requirements 决定只依赖 Meta，还是同时依赖 Meta + Data。 |

Project-level `name` / `desc` / `copyright` 可被 target 的 code-like、schema doc、manifest 等 generator 用于生成文件头。Code-like export task 可以通过 `file_header` 模板覆盖默认文件头。

路径解析语义：

- CLI `config-forge --project path/to/ConfigForge.toml` 指定的 Project Config 文件所在目录是 project root。
- `project.input` 与 `targets.exports.output` 的相对路径均相对声明它们的 Project Config 文件所在目录解析；入口文件中的相对路径因此等价于相对 project root。
- `imports` 引入的配置片段先按片段文件目录解析自身相对路径，再合并到总配置，避免片段移动到子目录后路径语义丢失。
- Meta 中 table `source`、`sources[].path`、`override_sources[].path` 不直接相对 `ConfigForge.toml`，而是相对 project-level `project.input` 目录查找。

### 6.1.1 Export Task

`[[targets.exports]]` 描述当前 target 要生成的产物、写到哪里，以及使用哪种 artifact generator。一个 target 可以声明多套 export task，例如同时导出 JSON 供工具链调试、MessagePack 或 `bin` 供客户端运行时加载，也可以导出 gettext POT、Lua table、schema docs、Rust/C++/TypeScript 访问代码等产物：

```toml
[[targets]]
name = "client"

[[targets.exports]]
name = "json"
output = "Generated/Data/Json"
type = "json"

[[targets.exports]]
name = "messagepack"
output = "Generated/Data/MessagePack"
type = "messagepack"

[[targets.exports]]
name = "i18n_pot"
output = "Generated/I18n"
type = "gettext_pot"
domain = "game_config"
file_name = "game_config.pot"
source_reference = "source_location"
include_translator_comments = true
deduplicate = true
```

字段：

| 字段 | 说明 |
| --- | --- |
| `name` | 当前 target 内唯一的 export task 名称。单 export task 可省略并由实现填入默认名；多 export task 省略时默认使用 `type`。 |
| `output` | 产物输出目录。运行时表数据会在该目录下按表名生成文件；POT / manifest 这类聚合格式会在该目录下按格式选项规划一个或多个文件；code-like generator 会在该目录生成语言文件。 |
| `type` | generator 类型 ID。运行时格式支持 `json`、`messagepack` 和 `bin`；聚合/内嵌数据格式支持 `gettext_pot`、`lua_table`；文档生成支持 `schema_doc`；代码生成支持的内置 backend、type id 和输出形态见 [`09-codegen-module-detail-design.md#941-codegen-backend-capability-matrix`](../Implementation/09-codegen-module-detail-design.md#941-codegen-backend-capability-matrix)。 |
| generator 专属字段 | 可选。格式专属选项直接摊平在对应 `[[targets.exports]]` 下，例如 `type = "gettext_pot"` 的 `domain`、`file_name`、`source_reference`、`include_translator_comments`、`deduplicate`。 |

导出规则：

- 每张 table 输出一个 runtime data 文件。
- `json` 使用 `.json` 后缀，`messagepack` 使用 `.msgpack` 后缀，`bin` 使用 `.bin` 后缀。
- JSON / MessagePack 承载同一套 named payload：table meta 摘要和 normalized rows；字段名使用 Meta canonical name。`bin` 使用同一 target-aware export view，但 wire layout 不保存 name/tag，按 generated code 共享的 schema 顺序紧密排列。
- 同一 target 下多个 requirements 包含 Data 的 export task 共享同一个 `project.input` 与 effective tags，因此执行层只加载、归一化、解析和校验一次，再将同一份 Validated ExportView 分发给不同 generator。
- 同一个 target 的 code generation 不绑定 runtime data export task。生成代码使用逻辑表名作为默认加载路径，具体文件后缀和格式由运行时传入的 loader / reader 实现决定。
- 标准 runtime helper 目前以 preview package / CMake target / copyable template 形式提供接入起点：Rust 和 TypeScript 可用 path/git/workspace package，C++ 可用 `add_subdirectory` 或 install 后 `find_package(ConfigForgeRuntime CONFIG)`，C# / Java 继续复制 template 并通过薄 adapter 接入 generated nominal interface。它们声明 reader contract version / supported range，但尚未作为正式 crates.io/npm/NuGet/Maven 稳定发布包承诺。
- MetaOnly-only target 可以不设置 `project.input`；生成代码仍可通过同一套逻辑表名加载 API 在运行时读取任意受支持格式的数据。
- Project Config 使用 `[[targets.exports]]` 数组表表达所有导出任务；`type` 与 generator requirements / capability facets 决定它是运行时表数据、国际化模板、资源清单、Lua 内嵌数据、schema docs 还是代码产物。`MetaOnly` / `MetaAndData` 是调度属性，不是 generator 的继承分类。

### 6.1.2 Code Generation Export Task

一个 export target 可以生成多个代码产物，例如同一次导出同时生成 Rust、C++ 和 TypeScript 访问代码：

```toml
[[targets.exports]]
type = "cpp"
output = "Generated/Cpp"
module_name = "GameConfig"
namespace = "game::config"
file_header = "// {{project.name}}\n// {{project.copyright}}\n// Generated at {{datetime}}"
keyword_conflict = "suffix_underscore"

[targets.exports.naming]
type = "pascal_case"
enum_value = "pascal_case"
field = "snake_case"
function = "pascal_case"
constant = "pascal_case"

[targets.exports.cpp]
namespace = "game::config"
```

通用要求：

- `type` 决定使用哪个代码生成器。
- `output` 是该代码生成 export task 的根目录，不与 runtime data output 混淆。
- `file_name` 可覆盖生成代码文件名；各 backend 的默认输出形态和扩展名见 [`Codegen backend capability matrix`](../Implementation/09-codegen-module-detail-design.md#941-codegen-backend-capability-matrix)。
- `data` 不支持设置。生成代码格式无关，只依赖 Meta 和 target tags；格式选择由接入方在运行时传入的 loader / reader 决定。
- `file_header` 是文本模板，支持 `{{project.name}}`、`{{project.desc}}`、`{{project.copyright}}`、`{{datetime}}`。
- `keyword_conflict` 控制 Meta 名称转换成目标语言标识符后碰到关键字时如何处理。

CLI 可以通过 `--tag <tag>` 为本次构建追加 extra tags。实际参与 table/field/index `export_when`、`row_export`、`override_sources[].export_when`、runtime export 和 codegen 的是 effective target tags：`target.tags ∪ CLI extra tags`。例如 `config-forge --project ConfigForge.toml --target client_shipping --tag s1` 会在 `client_shipping` 原有 tags 上追加 `s1`，从而启用只在 S1 赛季生效的 `materials_s1.csv` override source。
- `naming` 控制 type、field、function、constant 等符号的大小写组织。
- 语言生成器可以声明额外配置，但必须放在该 export task 内对应语言子表中，不能污染其他语言任务；实现层应按语言使用 tagged enum / 多态配置承载这些差异。
- 生成代码必须暴露 runtime data 加载抽象接口，不直接绑定本地文件系统、引擎资源系统、网络或包内资源。

当前内置语言特定配置：

| 子表 | 字段 | 说明 |
| --- | --- | --- |
| `[targets.exports.rust]` | `embedded_json_dir` | 可选。指定相对生成 Rust 文件的逐表 JSON 目录，例如 `"data"`。在 `GameData::EMBEDDED_JSON` 生成按逻辑名排序的嵌入清单，供应用的 loader 查找。默认不嵌入。 |
| `[targets.exports.rust]` | `derive_serde` | 为生成类型派生 serde 序列化/反序列化 trait。 |
| `[targets.exports.cpp]` | `namespace` | C++ namespace 覆盖；未设置时可使用通用 `namespace`。 |
| `[targets.exports.cpp_unreal]` | `api_macro` / `support` / `blueprint_category` / `namespace` / `type_name_prefix` | Unreal C++ 生成器配置。`api_macro` 指定模块导出宏，且 `support = "blueprint"` 时必填；`support = "containers"` 生成 Unreal 容器和基础类型的 C++ API；`support = "blueprint"` 额外生成可反射的 `USTRUCT` / `UFUNCTION` facade；`blueprint_category` 控制 `UPROPERTY` / `UFUNCTION` 分类；containers 模式下 `namespace` 可覆盖通用 namespace；Blueprint 模式禁止 `namespace`，应使用 `type_name_prefix` 为全局反射类型加项目前缀。 |
| `[targets.exports.csharp]` | `namespace` / `nullable` / `access_modifier` / `class_name` / `lazy_class_name` / `emit_partial` | C# 单文件生成器配置。`namespace` 可覆盖通用 namespace；`nullable = true` 输出 `#nullable enable`；`access_modifier` 允许 `public` / `internal`；`class_name` 与 `lazy_class_name` 覆盖 eager / lazy facade 名称；`emit_partial` 控制 generated 类型是否声明为 `partial`。 |
| `[targets.exports.java]` | `package` / `root_class_name` / `game_data_class_name` / `lazy_class_name` / `access_modifier` / `emit_final` / `emit_runtime_adapters` / `runtime_adapter_formats` | Java 单文件生成器配置。`package` 可覆盖通用 `namespace`；`root_class_name` 必须与 `.java` 文件名 stem 一致；`game_data_class_name` 与 `lazy_class_name` 覆盖 nested eager / lazy facade 名称；`access_modifier` 允许 `public` / `package`；`emit_final` 控制 generated nested 类型是否声明为 `final`。 |
| `[targets.exports.typescript]` | `readonly_fields` | interface 字段是否生成 `readonly`。 |

Java codegen 使用 `type = "java"` 和 `[targets.exports.java]`，生成 public root class + nested public static types 的单个 `.java` 文件；设计见 [`../Implementation/09l-codegen-java-backend.md`](../Implementation/09l-codegen-java-backend.md)。

Unreal C++ 不作为 `[targets.exports.cpp]` 的一个开关，而是独立 `type = "cpp_unreal"`：

- 标准 `cpp` 面向引擎无关 C++17 环境，继续使用 `std::vector`、`std::unordered_map`、`std::string`、异常和纯 C++ runtime loader contract。
- `cpp_unreal` 面向 Unreal Engine module，生成代码默认符合 Unreal 命名、容器、字符串、断言和 Blueprint 反射约束，避免同一个生成器在 public API 中混用 `std::*` 与 Unreal API。
- `support = "containers"` 时只替换运行时 API 形态：`TArray` / `TMap` / `FString` / `int32` 或 `int64` 等 Unreal 友好类型，repository、`GameData`、索引和 relation helper 仍是普通 C++ 类型，不要求 UnrealHeaderTool 参与。
- `support = "blueprint"` 时在 containers 模式基础上生成 Blueprint 可见层：row/value struct 使用 `USTRUCT(BlueprintType)`、required 且 UHT 可反射的字段使用 `UPROPERTY(BlueprintReadOnly)`，访问入口通过 `UBlueprintFunctionLibrary` 或 `UObject` facade 暴露 `UFUNCTION(BlueprintCallable)` / `BlueprintPure`。Blueprint 模式禁止 namespace（真实 UHT 对 namespace 内反射类型支持有限），需要命名隔离时使用 `type_name_prefix` 生成如 `FReferenceItemsRow` / `UReferenceConfigForgeBlueprintLibrary` 的全局类型。optional 字段仍按 C++ API 生成为 `TOptional<T>`，但不会生成 `UPROPERTY`，避免把 UHT 不支持的 optional 模板类型直接暴露给 Blueprint。Blueprint 层应避免暴露 raw pointer、`std::*`、模板化 helper 或不被反射系统支持的类型；必要时提供按值返回、`bool + Out` 参数或 `TArray<Struct>` 包装。
- Unreal 按 Meta 顺序向 `ReadEnumIndex` 传入原始枚举名，越界返回读取失败。两种模式均用 `TOptional` 表示 Fragment，调用 `IsSet()` 区分未激活和已激活的空对象。可选成员只提供 C++ 访问，不标注 Blueprint 属性。
- `cpp_unreal` 仍复用同一套 Meta / target tags / CodeModel IR。runtime data 的取得方式继续抽象化：生成代码不直接绑定本地文件、Pak、Asset Manager、Data Asset 或网络加载，Unreal 项目通过 Unreal 版 `RuntimeDataLoader` adapter 接入。

`[targets.exports.i18n]` 控制 `text` 翻译 helper 的调用形态：默认 `mode = "generic"`，保留显式 translator 参数；`mode = "global_function"` 时必须配置 `function`，生成代码直接调用该全局函数，例如 gettext/libintl 或项目自己的全局 i18n facade。`returns = "string"` 表示函数总是返回最终文案，`returns = "optional"` 表示函数可能 missing，helper 会 fallback 到 raw text。C++ 可用 `cpp_include` 注入 include，C# 可用 `csharp_using` 注入 using，TypeScript 可用 `typescript_import` 注入 import，Java 可用 `java_import` 注入 import。

`keyword_conflict` 策略：

| 策略 | 说明 |
| --- | --- |
| `suffix_underscore` | 自动追加 `_`，作为默认策略。 |
| `raw_identifier` | 使用目标语言原生关键字转义方式；语言不支持时应报错。 |
| `error` | 直接报错，要求用户修改 Meta 或命名配置。 |

`naming` 策略：

| 策略 | 说明 |
| --- | --- |
| `preserve` | 尽量保留原始名称，仅做非法字符处理。 |
| `pascal_case` | 类型名常用。 |
| `camel_case` | TypeScript 字段和函数常用。 |
| `snake_case` | Rust 字段和函数常用。 |
| `screaming_snake_case` | 常量或部分 enum value 常用。 |

代码生成器必须在写文件前完成：

1. 标识符合法性检查；
2. 关键字冲突处理；
3. 同作用域生成名冲突检查；
4. 输出路径冲突检查。

#### Java 读取器选择

Java 和 Kotlin/JVM 共用 `[targets.exports.java]`。默认关闭 `emit_runtime_adapters`，用户自行实现 loader。设为 `true` 且省略 `runtime_adapter_formats` 时保留三套适配器。指定列表时只生成所选格式的 loader 和 reader 适配器，顺序固定为 json、messagepack、bin。列表必须非空、无重复且只含这三个小写名称，未开启适配器时不接受列表。

该选项仅控制 Java 代码中的静态依赖，数据仍由独立导出任务生成。只导出代码也可选择格式。标准示例继续使用三种格式。见[Java 与 Kotlin 接入](../Manual/runtime-integration.md#java-加载数据并查询关联)。

## 6.2 Data Export Format

当前支持以下 runtime data export type：

| Type | 说明 |
| --- | --- |
| `json` | 默认格式，便于调试和通用接入。 |
| `messagepack` | 紧凑二进制格式，用于包体和加载性能更敏感的 runtime。 |
| `bin` | ConfigForge 私有紧密二进制格式；使用 positional typed layout、`.bin` 后缀、最小 magic/version header 和 generated code 的 expected schema revision，不改变 JSON / MessagePack named payload contract。 |

格式实现采用注册工厂模式：核心导出流程只根据 `[[targets.exports]].type` 从 build-facing `GeneratorRegistry` 中查找 artifact generator，不在流程中通过枚举 `match` 分发。新增导出格式应通过注册新的 generator 实现扩展，避免修改核心导出编排逻辑。当前内置 runtime table / aggregate / mixed generators 已直接注册到 `GeneratorRegistry`：包括 `json`、`messagepack`、`bin`、`gettext_pot`、`lua_table`、`asset_manifest`；旧 `DataFormatRegistry` 和迁移期 adapter 已移除。runtime payload / serialization 逻辑沉淀为 data artifact toolkit；per-table runtime 格式复用 `RuntimeTableFormat`；聚合 generator 在各自模块内维护路径、提取与渲染 helper，直接实现统一的 `ArtifactGenerator` 接口。`asset_manifest` 可通过专属选项 `format = "json"` 或 `format = "csv"` 输出 deterministic JSON 或 CSV，CSV 默认是 Unreal DataTable 兼容列，也可通过 `csv_mode = "simple"` 只输出去重后的资源引用。`bin` 的具体 wire format 见 `../Implementation/13-runtime-binary-format-detail-design.md`。

导出配置、CLI、CFS 语言服务的 `target` 块内 `export` 补全以及 TOML 和 YAML 的项目 Schema 共用[生成器注册表](../Implementation/10-build-module-detail-design.md#内置生成器索引)。只接受表中列出的 14 个类型 ID。未注册的类型在写出文件前报错。

格式标识规则：

- 配置中使用规范名 `messagepack`。
- CLI 诊断使用 export type ID；生成代码不再包含格式枚举。
- 表数据导出类型只接受 `json`、`messagepack` 和 `bin`。`.msgpack` 是文件扩展名，运行时读取器中的 `binary` 是格式标识。

当前内置聚合 / 内嵌数据 generator type：

| Type | 说明 |
| --- | --- |
| `gettext_pot` | Gettext POT 聚合 data-backed generator；从当前 target 可见 `text` 字段抽取待翻译模板。 |
| `lua_table` | Lua 内嵌数据 generator；代码和数据合一，作为 MetaAndData export task 读取 source data，并生成 root facade + 每表一个 `.lua` 文件。 |

不使用 `custom` 作为模糊格式。自定义格式必须声明明确 ID，例如 `studio_binary_v1`。

### Lua Table

`lua_table` 是 requirements 包含 Meta + Data 的 mixed artifact generator，而不是普通 format-agnostic codegen backend。它会同时消费 Meta 与当前 target 的已归一化、已校验数据，并组合 code artifact facet 与 aggregate artifact facet，输出可被 Lua VM 直接 `require` 的数据+访问代码：

- 每张可见 table 生成一个 `.lua` 文件；
- 生成一个 root facade 文件，按访问情况 lazy `require` 对应 table 文件，也可提供 `preload_all()`；
- CollectionTable 每行默认以数组存储字段值，并用共享 metatable 支持 `row.field` 访问，以降低每行重复字符串 key 的内存成本；
- 为 CollectionTable 生成 primary / unique / non-unique index lookup，索引引用 row 对象，不复制 row 数据；
- ObjectTable 默认输出 keyed Lua table；
- 该格式声明需要 Data，因此依赖 `project.input`，不能用于未设置 source data root 的 MetaOnly-only target。

示例配置：

```toml
[[targets.exports]]
name = "lua"
output = "Generated/LuaConfig"
type = "lua_table"
module_name = "game.config"
root_file = "init.lua"
row_layout = "array_with_metatable"
lazy_require = true
```

详细实现设计见 [`../Implementation/09i-lua-embedded-data-generator.md`](../Implementation/09i-lua-embedded-data-generator.md)。

### 6.2.1 生成代码的 Runtime Data 加载抽象

当前 [`Codegen backend capability matrix`](../Implementation/09-codegen-module-detail-design.md#941-codegen-backend-capability-matrix) 中的 format-agnostic backend 使用 **Meta-agnostic reader loader 契约**，即接入方只实现通用 `open(path)` / `Open(path)` 并返回对应语言的 runtime reader；生成代码内部负责按 Meta 读取表、字段、fragment 和 object payload，并构造 typed rows / objects。生成代码 API 不包含按表生成的 `load_<table>_rows` / `Load<Table>Rows` / `load<Table>Rows` / `Load<Table>Rows` loader 方法。

生成代码必须把“如何取得配置文件”和“如何把通用序列化数据组装成当前 Meta 对应的 typed rows / typed objects”分层：

- **接入方实现的 RuntimeDataLoader 必须是 Meta-agnostic 的通用加载/读取协议**，不应包含按表、按字段生成的方法，也不应返回 `ItemRow`、`GameRulesRow` 等 Meta-specific 类型。
- **生成代码负责所有 Meta-specific 逻辑**：打开哪一个 table data file、读取 collection/object payload、按字段名或约定顺序读取字段、执行 runtime value 到目标语言类型的转换、构造 row/object、构建索引和 facade。

推荐抽象仍命名为 **RuntimeDataLoader**，但它表达的是“通用序列化 reader / cursor provider”，而不是“每张表的 typed row factory”。语言 API 形态可以按语言习惯调整，但语义应一致：

| 语言 | Runtime 加载接口语义 |
| --- | --- |
| Rust | `RuntimeDataLoader::open(path) -> Result<RuntimeDataReader, Error>`；reader 提供 field / row / list / record boundary / enum index / scalar / schema revision / exhausted check 等 generated parser 直接调用的 schema-driven API。 |
| C++ | `IRuntimeDataLoader::Open(path) -> std::unique_ptr<IRuntimeDataReader>`；reader 只暴露格式无关的 field / row / list / record boundary / enum index / scalar 读取能力，可 inline 生成或 external 绑定 `config_forge/runtime/reader.hpp`。 |
| TypeScript | `RuntimeDataLoader.open(path): Promise<RuntimeDataReader> | RuntimeDataReader`；reader 提供通用 JSON-like / MessagePack-like / binary schema-driven cursor。 |
| C# | `IConfigForgeRuntimeDataLoader.Open(path) -> IConfigForgeRuntimeDataReader`；reader 提供 field / row / list / record boundary / enum index / scalar / schema revision / exhausted check 能力，生成代码抛 `ConfigForgeRuntimeException` 表达 data-code mismatch。 |
| Java | `ConfigForgeRuntimeDataLoader.open(path) -> ConfigForgeRuntimeDataReader`；reader 提供 field / row / list / record boundary / enum index / scalar / schema revision / exhausted check 能力，生成代码抛 unchecked `ConfigForgeRuntimeException` 表达 data-code mismatch。 |

通用 reader 至少需要覆盖两类 layout：

1. **Named-field layout**：例如 JSON object、MessagePack map。生成代码传入字段名，reader 定位并返回字段值；字段顺序不作为语义要求。
2. **Positional / packed layout**：例如当前 `bin` 使用的紧密二进制 record。生成代码按 Meta 中稳定的字段顺序调用 reader；exporter 与 codegen 必须使用同一字段顺序定义，reader 不需要知道字段名。

reader 的基础语义必须覆盖当前 Meta 类型：int、float、bool、string/text/asset、enum、object/array/list。enum 通过 `read_enum_index(variants)` / `ReadEnumIndex(variants)` / `readEnumIndex(variants)` 统一读取：named reader 将 string enum value 映射为 variants 下标，binary reader 读取 ordinal 并校验范围；generated enum parser 只根据 index 构造目标语言 enum。字段缺失和字段存在但为 null 必须区分：required 字段缺失或 null 都由生成代码报错；optional field / optional fragment 缺失时视为 absent；null 是否等价 optional absent 由生成器策略统一定义，第一阶段建议只对 optional 视为 empty。当前 exporter 仍可能输出字符串 cell 时，string-to-int / string-to-bool / string-to-float 的兼容规则应由 generated parser helper 统一处理，避免每个业务 loader 重复实现。

因此业务 runtime 只需要长期维护一次通用 loader / reader 实现，可以选择：

- 用 JSON parser 实现通用 reader；
- 用 MessagePack decoder 实现通用 reader；
- 提供一个同时支持多种格式的 reader；
- 在引擎侧复用已有资源加载和反序列化 cursor。

格式选择由运行时传入的 loader / reader 实现决定。runtime data export task 只负责导出具体格式文件及后缀；生成代码保留逻辑 table name，并通过同一套通用读取路径工作。若 target 同时导出 JSON、MessagePack 与 bin，同一份生成代码可以分别配合 JSON loader、MessagePack loader 或 binary loader 加载对应格式。无论 Meta 新增多少表和字段，接入方的 RuntimeDataLoader 接口都不应变化；变化只体现在重新生成的解析代码中。

#### 6.2.1.1 Table-level Lazy Loading

当前 `GameData.load(loader)` 语义是 **eager load**：一次打开并解析当前 target 可见的所有 table/object，构造完整 repository / object facade 后返回；返回后 generated `GameData` 不再持有 loader，业务可以立即释放文件句柄、资源包 reader 或网络 client。这仍是默认模式，适合服务器启动阶段、编辑器校验、热更包预载等希望确定性发现所有数据/版本错误的场景。

当前已实现 **table-level lazy load** 模式：生成代码提供一个懒加载 facade，只在业务首次访问某张 table/object 时才调用 `RuntimeDataLoader.open(logical_table_name)` 并执行该 table 的 generated parser / index 构建。为了支持这种模式，懒加载 facade 必须持有 loader 或 reader provider；也就是说接入方传入的 loader 需要在懒加载 facade 生命周期内保持可用。单次 `open()` 返回的 `RuntimeDataReader` / cursor 不建议跨 table 长期持有：它应在该 table 完成解析后释放；如果某 runtime 需要常驻解码上下文或资源包句柄，应把它放在 loader 内部，而不是让 generated table 持有半打开的 cursor。

两种模式必须共存，且 API 语义明确区分：

| 模式 | 入口 | Loader 生命周期 | Table 加载时机 | 适用场景 |
| --- | --- | --- | --- | --- |
| Eager | `GameData.load(...)` / `GameData::load(...)` / `GameData::Load(...)` | 只在 load 调用期间借用；返回后可释放 | 所有可见 table/object 立即加载 | 启动预载、测试、校验、希望 fail-fast |
| Lazy | `GameData.loadLazy(...)` / `LazyGameData::new(...)` / `GameData::LoadLazy(...)` | facade 持有或借用；必须活到 lazy facade 结束或显式 preload 完成 | 首次访问某 table/object 时加载并缓存 | 大型配置、低内存客户端、按玩法模块访问 |

Lazy facade 的核心规则：

1. **按 table 原子加载**：一个 table/object 只会从 unloaded -> loaded 迁移一次。加载成功后缓存 typed table/object；后续访问不再调用 loader。加载失败时默认不缓存半成品，允许调用方修复外部条件后重试；若语言 runtime 更适合缓存失败，也必须记录为 failed state 并在文档中说明。
2. **索引随 table 构建**：CollectionTable 第一次加载完成时立即构建全部 declared indexes；后续 lookup 与 eager 模式相同，不做 per-query 解析。
3. **ObjectTable 同样懒加载**：ObjectTable source artifact 虽然只产生 singleton object，但仍是一张逻辑 table；第一次访问该 object 字段时打开对应 data file。
4. **并发访问策略语言化**：当前生成器不承诺统一强线程安全；除 TypeScript Promise coalescing 外，Rust/C++ lazy cache 的并发语义应按生成代码和业务封装确认，后续可通过语言 option 增加更强同步策略。即使两个线程同时触发同一 table 加载，也不能暴露两个不同 table 实例给同一个 facade。
5. **生命周期可释放**：eager 模式不保留 loader；lazy 模式保留 loader。若业务希望“先 lazy facade 构造、随后一次性加载全部表并释放 loader”，可提供 `loadAll()` / `preloadAll()` + `releaseLoader()` 或直接调用 eager load。当前保留 eager load 作为释放 loader 的主路径；lazy facade 支持 preload all 以便 fail-fast，但仍按语言实现决定是否显式释放 loader。
6. **错误发现时机改变**：lazy 模式把 table decode/schema revision/index duplicate 等错误推迟到首次访问该 table；文档和 API 命名必须让业务理解这一点。需要 fail-fast 的场景应调用 eager load 或 lazy facade 的 `preloadAll()`。

Foreign key relation helper 与 lazy load 的交互：

- 若 source row 所在 table 已加载，但 relation target table 尚未加载，relation helper 首次解析时必须先触发 target table 加载，再执行 target index lookup。
- `link_all` / `LinkAll` / `linkAll` 在 lazy facade 上应等价于 `preloadAll()` 后对所有可见 relation 执行预链接；它会加载所有可见 table，因此不再是按需行为。
- TypeScript 的 lazy table access 通常是 async，因此 lazy relation helper 也需要 async 形态，例如 `await row.defaultClassLazy(data)` 或由 `LazyGameData.resolveDefaultClass(row)` 承载；现有 eager relation helper 保持同步。
- Rust / C++ 可以在 accessor 中同步打开并解析 table，因此 lazy relation helper 可以保持同步 `Result` / exception-return 形态；但最好通过 generated data-access trait / facade interface 让 eager 与 lazy 共享 relation resolution 代码。

推荐语言 API 草案：

| 语言 | Lazy facade | Table accessor | Eager 兼容 |
| --- | --- | --- | --- |
| Rust | `LazyGameData<L: RuntimeDataLoader>` 持有 `L` 或 `&L`；每个 table 用 `OnceCell<Table>` 缓存 | `fn items(&self) -> RuntimeDataResult<&ItemsTable>`；`fn preload_all(&self) -> RuntimeDataResult<()>` | `GameData::load(&loader)` 保持一次性加载；也可让 `GameData` 与 `LazyGameData` 共同实现 generated `GameDataAccess` trait |
| C++ | `LazyGameData` 持有 `std::shared_ptr<IRuntimeDataLoader>` 或明确生命周期的引用 wrapper；table cache 用 `std::optional<Table>` | `const ItemsTable& Items() const`，失败时 throw 或返回 `RuntimeDataResult<std::reference_wrapper<const ItemsTable>>`；`PreloadAll()` | `GameData::Load(loader)` 保持 eager；`LazyGameData::PreloadAll()` 后可选 `ReleaseLoader()` |
| TypeScript | `LazyGameData` 持有 `RuntimeDataLoader`，每个 table cache 保存 `Promise<Table>` 或 loaded table | `items(): Promise<ItemsTable>` / `gameRules(): Promise<GameRulesRow>`；并发访问复用同一个 Promise | `await GameData.load(loader)` 保持 eager；`await LazyGameData.loadAll(loader)` 可返回 eager `GameData` 或加载完的 lazy facade |
| Java | `LazyGameData` 持有 `ConfigForgeRuntimeDataLoader`；每个 table/object 用 nullable field 缓存 | `getItems(): ItemsTable` / `getGameRules(): GameRulesRow`；`preloadAll(): GameData` | `GameData.load(loader)` 保持 eager；`GameData.loadLazy(loader)` 构造 lazy facade，relation helper 通过 `GameDataAccess` 同时支持 eager / lazy |

命名上应避免让 lazy facade 的 async / fallible accessor 伪装成 eager field。现有 eager `data.items.getById(...)` 可继续保留；lazy TypeScript 不应生成 `data.items` 这种看似同步的属性，而应生成 `await data.items()` 或 `await data.getItems()`。

#### 6.2.1.2 CollectionTable source-order API

Rust、C++ 和 TypeScript 根据 `preserve_source_order` 生成顺序访问接口。其他后端不保证同样的开关行为。启用后可按目标过滤后的行序取长度、按下标访问或遍历，详见 [CollectionTable](04-meta-model.md#source-order-collection-access)。

#### 6.2.1.3 生成的 Foreign Key Relation Helper

当 foreign key 声明了 `linked_field` 时，代码生成器应在不改变 runtime data shape 的前提下生成关联访问 helper。原始 source field 仍作为普通字段暴露，例如 `default_class_id` 仍是整数；`linked_field = "default_class"` 只额外生成一个只读 relation getter，用于从当前 row/object 的 FK key 自动跳转到目标 CollectionTable 的唯一索引行。

生成 API 的核心语义：

1. **懒解析**：首次访问 helper 时，根据 source fields 当前值组装 key，并调用目标 table 的 unique / primary index lookup。
2. **缓存 row index**：lookup 成功后，只把目标行在 target table rows 中的下标缓存到 source row/object 自身；不缓存目标对象引用、指针或闭包，避免 Rust 生命周期、自引用、C++ 指针失效和 TypeScript 循环引用问题。
3. **再次访问不查索引**：后续访问 helper 时，直接使用缓存 row index 从 target table rows 中取只读 row/object，不再执行 hash/map lookup。
4. **空关系可缓存**：`allow_empty = true` 且 source key 全空时，helper 返回空值并缓存“已解析为空”，避免每次访问都重新判断和查找。
5. **运行时防御**：若非空 key 查不到目标行，说明 data/code 版本不匹配、数据被绕过 validation 或手工篡改；helper 应返回错误 / throw，而不是静默当作 optional empty。

缓存状态必须至少区分三种：

| 状态 | 语义 |
| --- | --- |
| unresolved | 尚未访问，也未被 `link` 预解析。 |
| resolved empty | 合法空关系，例如 optional FK 全空。 |
| resolved index | 已解析到目标 table row index。 |

推荐语言 API 形态：

| 语言 | 单值 FK relation | 可空 FK relation | list FK relation |
| --- | --- | --- | --- |
| Rust | `row.default_class(&data) -> Result<&ClassRow, RuntimeDataError>` | `Result<Option<&ClassRow>, RuntimeDataError>` | `Result<Vec<&ClassRow>, RuntimeDataError>` 或 iterator facade |
| C++ | `row.GetDefaultClass(data) -> const ClassRow&` 或 error-return 版本 | `const ClassRow*` / `std::optional<std::reference_wrapper<const ClassRow>>` | `std::vector<const ClassRow*>` |
| TypeScript | `row.defaultClass(data): ClassRow` 或 `throws` | `ClassRow | undefined` | `readonly ClassRow[]` |

Rust 需要内部可变性才能让 `&self` getter 填充 cache；单值 cache 应使用 `Cell<LinkCache>` 这类 inline copy 状态，避免每次访问产生 borrow tracking；list cache 因需要保存 `Vec<usize>`，可使用 `RefCell<LinkListCache>` 延迟分配 row-index vector。为了业务访问便利，推荐生成只读 getter + 内部 cache，例如：

```rust
pub struct GameRulesRow {
    pub default_class_id: i64,
    default_class_link: std::cell::Cell<LinkCache>,
}

impl GameRulesRow {
    pub fn default_class<'a>(&self, data: &'a GameData) -> Result<&'a ClassRow, RuntimeDataError>;
}
```

C++ row 可以把 cache 字段声明为 `mutable`，保证 relation getter 是 `const` 方法：

```cpp
struct GameRulesRow {
    std::int64_t default_class_id;
    mutable LinkCache default_class_link;

    const ClassRow& GetDefaultClass(const GameData& data) const;
};
```

TypeScript 可以在 row class 或 row wrapper 中保存私有 cache 字段；若当前 TS 生成的是 plain interface，应为启用 `linked_field` 的 row 生成 class / wrapper，或把 helper 放在 table facade 中并用 side-table cache。为了让 cache “缓存到自己身上”，推荐 row class：

```ts
export class GameRulesRow {
  readonly defaultClassId: number;
  private defaultClassLink: LinkCache = LINK_UNRESOLVED;

  defaultClass(data: GameData): ClassRow {
    // first access resolves by ClassTable index; later access reads cached row index
  }
}
```

TypeScript 若继续使用 plain object row，应避免为每个 row 分配 relation closure 或 cache object：relation method 可以复用模块级函数引用，单值 cache 用 number sentinel（例如 unresolved = -1、empty = -2、row index >= 0），list cache 仅在首次解析时分配 `number[]`。

每个包含 `linked_field` 的 table repository 应生成 `link(data)`，整个 DataSet facade 应生成 `linkAll()` / `link_all()` / `LinkAll()`：

| 层级 | API 语义 |
| --- | --- |
| Row/Object | 可选生成 `link(data)`，只预解析当前 row/object 的所有 `linked_field`。 |
| Table repository | `link(data)` 遍历本 table 所有 rows 或 singleton object，预解析本 table 可见的所有 `linked_field`。 |
| DataSet facade | `link_all()` / `LinkAll()` / `linkAll()` 按确定性 table 顺序调用每个 table 的 `link`。 |

`link_all` 面向游戏服务器、长生命周期客户端等“启动时加载全部配置，运行中高频访问”的场景；调用后 relation getter 不应再执行索引查询，只做 cache 状态检查和 row index 取值。`link` / `link_all` 必须幂等，多次调用不能改变结果。若 source table 与 target table 之间存在环状 FK，缓存 row index 而不是引用可以避免对象图循环；`link_all` 只填充 index cache，不需要按拓扑排序构造对象。

可见性规则与 CodeModel 一致：只有当前 target 可见的 FK 才能生成 helper 和 cache 字段。若 FK 不可见、source fields 不可见、target table 不可见或 target index 不可见，当前 target 的生成代码中不得出现该 `linked_field` API。`linked_field` 不进入 JSON / MessagePack / bin payload，也不影响 binary schema revision；它只影响 generated code 的类型、helper、cache 与 link API。

#### 6.2.1.4 TypeScript Sync Loading

TypeScript generated code 同时支持 async 与 sync loader 场景：

- `RuntimeDataLoader.open(path)` 可以返回 `RuntimeDataReader` 或 `Promise<RuntimeDataReader>`。
- `GameData.load(loader)` 总是 async，适合文件系统、fetch、资源包异步初始化等场景。
- `GameData.loadSync(loader)` 要求 loader 同步返回 reader；如果返回 Promise，generated helper 必须抛错，避免业务在数据尚未加载完成时继续执行。
- `LazyGameData` 同时提供 async table accessor 与 `xxxSync()` accessor。
- `preloadAllSync()` / `linkAllSync()` 是同步 loader 场景的便捷 API；如果业务 loader 可能异步，应使用 async 版本。

#### 6.2.1.5 生成符号冲突范围

用户可见 generated names 都参与冲突检查，包括字段、fragment、index lookup、relation helper、text helper、`GameData`、`LazyGameData`、`GameDataAccess` 等。`linked_field` 不仅不能和原始字段重名，也不能和目标语言生成后的 helper 名称冲突。`keyword_conflict` 只处理保留字或关键字冲突，不保证所有业务语义命名冲突都能自动修复。

#### 6.2.1.6 Binary schema revision

`bin` schema revision 由 exporter 与 codegen 共享 table shape 计算。影响 revision 的是 target-visible table kind、fields、fragments 与 wire layout；`linked_field` relation helper、text helper、注释和输出路径不进入 runtime payload，也不改变 binary schema revision。Reader 提供 revision 时 generated code 必须校验；若某格式不提供 revision，则按对应 reader contract 跳过或由格式 reader 处理。

### 6.2.2 标准 RuntimeDataReader 实现包

ConfigForge 提供标准 RuntimeDataReader / RuntimeDataLoader adapter 作为可选 runtime support。目标不是让生成代码强依赖这些 adapter，而是给项目提供可直接复用、可拷贝修改、可作为测试 harness 基础实现的参考接入层。

设计原则：

1. **生成代码核心仍保持无第三方 runtime 依赖**：format-agnostic backend 只声明 reader / loader 契约和 generated parser，不直接 import 或 link 具体 JSON、MessagePack、Unreal、.NET、Java 等解码库。
2. **adapter 是可选 runtime support**：项目可以使用 ConfigForge 标准 adapter，也可以把 adapter 拷贝后改造，或完全自行实现同一 loader / reader contract；生成代码 API 不因具体 adapter 选择而变化。
3. **loader / reader contract 格式无关**：同一份生成代码应能配合 JSON、MessagePack、`bin` 或项目自定义格式 reader 工作。格式选择由运行时传入的 loader / reader 决定，而不是写入 generated code。
4. **资源加载与格式解码分层**：文件系统、HTTP、bundle、Pak、Asset Manager、引擎资源系统等 transport 逻辑应与格式 reader 解码逻辑分开；标准 adapter 可以提供常用组合，但底层 reader 应可被自定义 loader 复用。
5. **依赖显式可选且局部化**：不同语言/格式 adapter 可以依赖不同三方库，但依赖只能出现在对应 adapter 包、模块或 CMake target 内，不能泄漏到 generated code 的 public API。
6. **测试与项目复用同源**：集成测试 harness 应优先复用标准 adapter 或其 fixture 包装，避免测试中长期维护一套与真实接入方不同的 reader 语义。

标准 adapter 必须声明 reader contract 版本、required/supported contract range、package/template version 与 distribution mode，并对 ConfigForge Runtime Value、missing/null、scalar conversion 和结构化错误语义保持一致。Generated code 声明自身 reader contract version 与 required range；Rust / C++ 可通过 `runtime_interface = "external"` + `runtime_interface_emit = "reference"` 输出 dependency manifest，C# / Java 当前保持 copyable template，`reference` 模式给出明确诊断并提示使用 `copy`。具体 adapter 矩阵、目录布局、语言包形态、C++ CMake target、三方依赖策略、生产接入示例、release checklist 和 compliance runner 由 Implementation / Tech 文档维护，避免 Design 文档承载易变工程细节。

工程细节入口：

- [`../Implementation/09e-codegen-runtime-adapters.md`](../Implementation/09e-codegen-runtime-adapters.md)：runtime adapter 分层、当前 adapter 矩阵、目录结构、reader contract compliance、语言包形态和测试矩阵。
- [`../Tech/cpp-runtime-dependencies.md`](../Tech/cpp-runtime-dependencies.md)：C++ runtime adapter 三方依赖、CMake option / target、FetchContent 和 Unreal shim 边界。
- [`../Tech/test-ci-matrix.md`](../Tech/test-ci-matrix.md)：跨语言 harness、可选工具链、skip / fail-fast 策略和 CI profile。

## 6.3 非运行时数据导出格式

POT、Asset Manifest、Schema Doc 等辅助产物不再引入独立的 `targets.special_exporters` 配置层，而是明确作为 `[[targets.exports]]` 的一种 `type`。这样 TOML 结构保持简单：`target.exports` 统一表示“当前 target 要生成的产物”，由 generator requirements 区分 MetaOnly 与 MetaAndData 调度路径。

辅助产物 generator 与 runtime data generator 的定位不同：runtime data 面向游戏运行时加载；POT、资源清单、审计索引等 data-backed auxiliary generator 面向本地化、资源打包、工具链流程，Schema Doc 这类 MetaOnly doc generator 面向文档协作流程。Data-backed auxiliary generator 共享同一个 Meta / Data / ExportView 语义，并可以读取被 runtime payload 隐藏、同时又被 generator policy 显式允许的辅助字段，例如 text translator comment 或 asset bundle tag；MetaOnly doc generator 只读取 linked Meta、Project context 与 effective tags，不读取 Data。无论是否读取 Data，都必须遵守 target tags、table/field visibility 和 artifact path conflict 规则。

配置使用 target 内的 `[[targets.exports]]` 数组表。示例：

```toml
[[targets]]
name = "client_i18n"
tags = ["client"]

[[targets.exports]]
name = "pot"
output = "Generated/I18n"
type = "gettext_pot"
domain = "game_config"
file_name = "game_config.pot"
source_reference = "source_location"
include_translator_comments = true
deduplicate = true
```

通用字段沿用 `targets.exports`：

| 字段 | 说明 |
| --- | --- |
| `name` | 当前 target 内唯一的 export task 名称，用于诊断和 artifact key。 |
| `output` | 数据产物输出目录。聚合格式如果只产生一个文件，应通过格式选项或默认规则确定文件名。 |
| `type` | generator 类型 ID，例如 `gettext_pot`、`asset_manifest`、`schema_doc`。禁止使用模糊 `custom`。 |
| generator 专属字段 | 直接摊平在当前 `[[targets.exports]]` 下，例如 `domain`、`file_name`、`source_reference`。 |

所有 export task 产物，无论是 runtime table data、POT / manifest 还是 codegen，都必须一起进入 artifact plan，最终由 Artifact Writer 统一检查路径冲突并写入。当前实现的冲突检查是 lexical path level：会折叠 `.` / `..`，但不会解析 symlink，也不会按大小写不敏感文件系统折叠 path key；平台增强策略见 Implementation / Tech 文档。

### gettext POT

`gettext_pot` 从当前目标的可见数据中[抽取顶层 `text` 原文](../../src/generator/gettext_pot/extract.rs)，生成供翻译平台和 PO 编辑器使用的 `.pot` 模板。空字符串不导出，必填约束由校验阶段处理。

| 内容 | [任务选项](../../src/generator/gettext_pot/options.rs)与输出 |
| --- | --- |
| 原文 `msgid` | 使用解析后的原文，换行等字符按 gettext 格式转义。 |
| 上下文 `msgctxt` | `context = "table_field"` 默认生成 `表名.字段名`，`field` 只用字段名，`none` 省略上下文。 |
| 来源 `#:` | `source_reference` 默认为 `source_location`。该模式和 `both` 在有行来源时写出文件路径和行号，如 `data/items.csv:3`。`record_key` 和 `none` 均省略此行。 |
| 注释 `#.` | 默认包含字段 `desc`。`include_translator_comments = false` 仅关闭字段描述，表名、字段名和可用的记录键仍作为注释写出。 |
| 去重 | `deduplicate = true` 默认按 `(msgctxt, msgid)` 合并并收集来源和注释。设为 `false` 时保留抽取顺序和重复条目。 |

[模板头](../../src/generator/gettext_pot/render.rs)使用 `domain` 作为项目标识，默认值为 `messages`，不写入创建时间。以下示例使用 `domain = "demo"`。

```po
msgid ""
msgstr ""
"Project-Id-Version: demo\n"
"Content-Type: text/plain; charset=UTF-8\n"
"Content-Transfer-Encoding: 8bit\n"

#. 物品在背包和详情界面展示的名称。
#. table=items field=name record=id=2001
#: data/items.csv:3
msgctxt "items.name"
msgid "Iron Ore"
msgstr ""
```

生成代码影响：

- 第一阶段 `text` 在 runtime payload 中仍按 `string` 输出，生成代码字段类型保持 `String` / `std::string` / `string`，不破坏现有用户。
- 对 `text` 字段，生成器额外生成翻译 helper。默认 `generic` 模式下，例如 Rust row/struct 方法 `display_name_text(&translator)`、C++ row/struct 方法 `DisplayNameText(translator)`、TypeScript 顶层 helper `itemsDisplayNameText(row, translator)` / `structDisplayNameText(value, translator)`。`global_function` 模式下，helper 不再接受 translator 参数，而是直接调用配置的全局函数。helper 默认传入原始字符串和 `table.field` / `struct.field` context，由业务侧 translator 或全局函数返回当前语言文本。
- helper 不应把翻译结果缓存到 row 中，除非 translator 明确提供语言版本号；否则切换语言后会读到旧文本。推荐 translator 自己缓存。
- helper 的 lookup contract 应保持语言无关并与当前生成代码一致：输入为 `(msgctxt, msgid)`，返回 translated string 或可选 translated string。`msgctxt` 默认来自 `table.field` / `struct.field`，`msgid` 为 raw text；generic translator 或 `global_function` 返回 missing 时，应回退 raw text。table、field path、record key 等 source metadata 可作为未来扩展，不属于当前 helper contract。

### Asset Manifest

Asset manifest 同样作为 `[[targets.exports]] type = "asset_manifest"` 的聚合数据导出格式，而不是独立配置层。首选输出是 deterministic JSON；CSV 可通过 `format = "csv"` 作为工具链兼容格式。完整规则见 [`08-asset-validation-and-manifest.md`](08-asset-validation-and-manifest.md)。

输入：ExportView 中未被过滤的 asset 字段。

输出：deterministic JSON，或通过 `format = "csv"` 输出 CSV。CSV 默认 `csv_mode = "unreal_datatable"`，也可使用 `csv_mode = "simple"` 输出只有资源引用的一列清单。

当前默认 Unreal DataTable CSV 列：

```csv
Name,AssetRef,AssetKind,ReferencedBy,Tables,Fields,RecordKeys,Sources
```

Simple CSV 列：

```csv
AssetRef
```

默认行为：

- 不包含被 target / row / field / fragment filter 排除的数据。
- 默认按 `(kind, path)` 去重并稳定排序。
- JSON 顶层包含 `version`、`target_tags` 和 `assets`；CSV 首列 `Name` 是稳定生成的 ASCII-safe Unreal DataTable row name。
- `csv_mode = "simple"` 时忽略来源、表名、字段、record key 和 Unreal row name，仅按 canonical asset string 去重后输出 `AssetRef`。

## 6.4 Code Generation Comments

Meta 中的 `desc` 是代码生成注释的主要来源。Code generator 应按目标语言注释风格把 `desc` 输出到生成代码中。

推荐映射：

| Meta 层级 | 生成代码位置 |
| --- | --- |
| table desc | 生成的表类型、repository、访问类或模块注释。 |
| field desc | 生成的属性、字段、getter 或 schema 字段注释。 |
| enum desc | 生成的 enum 类型注释。 |
| enum value desc | 生成的 enum member 注释。 |
| named struct desc | 生成的 struct/interface/class 注释。 |
| struct field desc | 生成的成员字段注释。 |
| fragment desc | 生成的 fragment 类型或访问 API 注释。 |

要求：

- 代码生成器必须对 `desc` 做目标语言安全转义，避免破坏注释块或生成非法代码。
- 多行 `desc` 应保留语义，可按目标语言格式拆成多行注释。
- 如果目标语言不支持某种注释形式，也应尽量生成普通注释。
- `desc` 不应改变 runtime data 内容，只影响生成代码注释和辅助文档。

## 6.5 Artifact Model

Artifact 内容类型：

| Content | 说明 |
| --- | --- |
| Text | UTF-8 文本文件，例如 generated code、POT、CSV manifest。 |
| Binary | 二进制文件，例如 MessagePack runtime data、bin 表数据。 |

要求：

- 导出前发现路径冲突。
- Artifact Writer 在写入前检查各 export task 规划的产物路径，包括附加验证报告。检查覆盖词法归一化和部分文件系统别名，具体范围见[平台文件系统语义](../Tech/platform-filesystem-semantics.md)。
- 写入前保护工程文件、递归 imports、已声明的本地源表与 override，包括未选中的表和未启用的 override。报告和其他产物不得覆盖这些输入。显式 trace 路径相对进程工作目录解析，参与同一冲突检查，dry-run 同样检查。规划冲突时不写 trace。路径校验通过后，构建成功或失败均可更新 trace。工程加载或 target 选择失败时，trace 只允许新建文件。
- 产物写入通过 Artifact Writer。
- CLI 默认使用 `temp-commit`。可显式指定 `--write-mode direct`，或使用优先级更高的 `--dry-run`。
- 并行生成不影响 artifact write result 顺序。
- 默认模式成功时 CLI 输出新增、替换、未变、撤下和独立报告的文件数量，对应 `added`、`updated`、`unchanged`、`removed` 和 `reports`。

写入策略：

| 策略 | 说明 |
| --- | --- |
| `temp-commit` | 默认。正式产物全部暂存成功后才按清单提交，失败时回滚。 |
| `direct` | 直接截断并覆盖本次计划中的文件，可能留下部分结果。成功后登记本次写入，保留以前的记录，不撤下旧文件。仍检查输入、路径冲突和其他 target 的归属。 |

无论使用哪种策略，都必须在写入前完成 export plan 和路径冲突检查。

### 6.5.1 按 target 暂存与差异提交

一次提交覆盖同一 target 的全部正式产物，包括数据、代码、文档和附属文件。每份校验报告独立替换，trace 单独写入，校验失败时仍可获取本次诊断。`--dry-run` 执行规划与生成，不创建状态目录、不恢复事务、不写报告或正式文件。显式 trace 沿用路径检查规则。内容差异与人工修改检查在实际提交时执行。

1. 实际构建在工程配置所在目录的 `.configforge/publish.lock` 上持有独占锁，直到写完 trace。同一根目录的不同 target 也会串行发布。默认模式独占创建 `.configforge/staging/build-<随机标识>/`，只使用本次预留且已完成的内容。小文件可在构建内存中暂存，超过预算后转入暂存目录。两种路径均在提交前复核替换文件的内容，详见[暂存与事务](../Implementation/07-artifact-module-detail-design.md)。锁内先恢复中断提交，再回收有工具标记的遗留构建目录。其他临时内容原样保留。
2. `.configforge/manifests/` 按工程配置文件名和 target 保存上次成功的相对路径、SHA-256 和导出任务名。多个任务可以共享目录。按完整 target 比较，覆盖表改名、tag 变化和任务移除。需要同时保留的版本应使用不同的 target 和输出路径。
3. 锁内读取清单，全部校验和生成成功后重新核对清单摘要、正式文件、输入保护、路径别名、其他 target 归属和文件与目录冲突。先算出完整差异再修改正式文件。

| 正式目录与本次计划的关系 | 提交行为 |
| --- | --- |
| 计划中有，正式文件缺失 | 新建或补回文件。 |
| 内容一致 | 保留现有文件和修改时间。 |
| 内容变化且旧文件仍与成功清单一致 | 备份旧文件后替换。 |
| 旧清单有，本次未生成 | 仅撤下仍属于本 target 且内容未被修改的旧产物。不得递归清空输出目录。 |
| 计划外且无归属记录 | 原样保留。首次构建或清单缺失时不推断历史文件归属。 |
| 待覆盖或删除的文件被人工修改、与其他 target 冲突或归属不明 | 提交前报告冲突，保留原文件。首次接管已有目录时，只自动接管与本次内容一致且无其他归属的同路径文件。 |

提交前持久化 `.configforge/pending.json`。各正式文件旁准备替换副本，原文件就地改名备份，最后更新成功清单。提交失败按相反顺序恢复，进程中断后下次实际构建先恢复。发现备份损坏或人工修改时保留日志和备份并报错。日志改名为 `committed.json` 后发布已完成，后续只清理备份和日志。

迁移旧工程时请保留 `.configforge/`，不要把它用作输入或导出目录。已有文件若与新产物不符，先确认归属并移走或备份。只有确认整份计划可覆盖时才显式使用 `--write-mode direct` 登记现有输出。未登记过的历史文件需要自行核对。

上述方案保证正常回滚完成后的文件集一致。逐文件提交期间，并发读取者仍可能看到新旧版本混合。要求读取者始终看到同一版本时，应通过版本目录和一次切换的版本入口发布，由读取者固定一次加载使用的版本。

## 6.6 CLI 总体形式

构建时指定一个 Project Config，选择一个或多个 target；另提供本次运行的 tags、资源控制、写入模式、诊断、trace 和验证报告选项。Meta、Data 输入、各 export task 的产物目录和生成语言由 Project / Target 配置决定。CLI 的 `--report-output` 专指额外验证报告的文件路径，不覆盖工程产物目录。

```bash
config-forge --project ConfigForge.toml --target client
config-forge --project ConfigForge.toml --target client --target server
config-forge --project ConfigForge.toml --all-targets
```

重复指定 `--target` 时按命令行顺序执行，`--all-targets` 按工程合并后的声明顺序执行。两种选择方式互斥。空集合、重名选择和未知目标均报错。`--tag` 追加到每个目标自己的 tags。任一目标失败时停止构建。

默认 `temp-commit` 将本次所有目标的受管产物、过期文件清理和各自的成功清单放入同一笔发布事务。生成前统一检查路径冲突，即使内容相同也不能共用输出路径或接管其他目标的文件。生成或校验失败不发布，提交过程中失败按日志回滚，中断后由下次实际构建恢复。未选择目标的清单保持不变。逐文件替换期间外部读者仍可能看见中间状态。`direct` 可能留下部分输出。

验证报告和 trace 独立写入，不参与回滚。选中多个目标时，请在各自的 `[[targets.exports]]` 中声明路径不同的 `validation_report`，单文件 `--report` 仅适用于一个目标。整次调用生成一份 trace，`target` 按选择顺序用逗号和空格连接。

参数：

| 参数 | 说明 |
| --- | --- |
| `--project <FILE>` | Project Config 路径。 |
| `--restrict-imports` | 限制为入口目录内的相对导入。 |
| `--isolate-inputs` | 包含导入限制，并要求数据和资源根目录是工程内已存在的相对目录。 |
| `--target <NAME>` | 要构建的 target 名称，可重复指定。 |
| `--all-targets` | 构建全部目标，与 `--target` 互斥。 |
| `--tag <TAG>` | 可重复，追加到 target tags，影响可见性及 override source selection。 |
| `--jobs <N>` | 本次运行的局部 Rayon worker 数；范围 1..=128。 |
| `--serial` | 使用一个局部 worker；覆盖显式 jobs 数值。 |
| `--dry-run` | 执行完整构建计划和路径冲突检查，返回 artifact plan，但不写 artifact。显式指定的 trace 文件仍会写出。 |
| `--write-mode <direct\|temp-commit>` | 非 dry-run 构建使用的写入模式，默认 `temp-commit`。同时传入 dry-run 时，以 dry-run 为准。 |
| `--trace-tasks <FILE>` | 将阶段级 BuildTrace 以 JSON 写入文件；成功或进入阶段式 build 后失败时均尽量写出。 |
| `--report <html\|markdown\|json\|csv>` | 启用额外的 Designer Validation Report，并显式选择格式。 |
| `--report-output <FILE>` | 仅指定上述额外验证报告的文件路径，必须与 report 配套；不是工程产物目录覆盖。当前 CSV 也生成单个文件。 |
| `--report-title <TITLE>` | 覆盖本次额外报告的标题，须配合 report。 |
| `--diagnostic-format <human\|json>` | 顶层 CLI 诊断的 stderr 格式，默认 human。JSON 在成功（含 warning）、业务失败和参数解析失败时均输出 `schema_version = 1`、`status`、`message`、`diagnostics`；stdout 仍是运行信息，不等于报告文件格式。 |

执行行为：

1. 解析 Project Config，并递归加载其顶层 `imports` 指向的工程配置片段。
2. 根据重复的 `--target` 或 `--all-targets` 选择目标，分别计算生效标签。
3. 按生成器的输入需求划分 MetaOnly 和 MetaAndData 任务，链接合并后的 Meta。
4. 统一检查并预留全部任务及附属文件的输出路径。规划失败时，即使使用 Direct 模式也不会开始生成。分支顺序见[单目标与多目标流程](02-execution-pipeline.md#21-总体流程)。
5. 同一目标内的数据任务复用归一化与校验结果。跨目标共享相同来源的解析结果。相邻目标的完整读取计划相同时，共享合并和归一化结果。标签或校验模式不同时重新构建视图并校验，详见[执行流程](02-execution-pipeline.md#21-总体流程)。
6. 生成器只能向计划内的路径写出，每个路径只允许打开一次；成功完成构建时，预留路径必须全部生成。
7. 按选定的写入模式处理产物。dry-run 返回写入计划，显式 trace 仍受路径检查约束。
8. 如果传入 `--trace-tasks`，在构建成功或阶段式 build 失败后写出 trace JSON，用于分析 Project load、input preparation、exporter、artifact write 等阶段耗时；失败阶段会标记为 `failed`，未开始的后续阶段不会出现在 trace 中。单目标构建的 `run_exporters` 包含分支准备（`prepare_export_branches`）以及按需执行的归一化（`normalize_data`）、校验（`validate_data`）和数据产物生成（`generate_data_artifacts`）。分析总耗时时不要重复累加父子阶段。
   - 总耗时 `total_duration_us`、阶段起点 `started_at_us` 和耗时 `duration_us` 使用同一单调时钟，以整数微秒记录。仅输出 `_us` 时间字段。小于 1 ms 的阶段按实际微秒数计入统计。
   - 多目标的 `load_shared_sources` 包含按需读取的 `read_shared_rows`。当表由多个工作簿组成时，`reused_fragments` 统计从当前工作簿通过位置索引恢复的片段数，仍须合并和校验。对这种表直接引用的表和直接引用它的表，`reused_dependencies` 统计同样通过位置索引恢复的基础来源数。两项均与整表跳过数 `skipped_tables` 分开统计。
   - `open_publication` 记录发布状态打开过程。`publication_diff` 包含输入保护与收尾准备（`publication_inputs`）、逐文件检查（`publication_inspect`）和整理变更与清单（`publication_records`）。`finish_artifacts` 内的 `publication_hints` 记录提交后的本地提示处理，`publication_release` 记录释放暂存资源的时间。
9. 未声明的任务不产生对应输出。例如 MetaOnly-only target 不读取 Data。

### 6.6.1 报告参数与资源控制

报告参数统一使用用途明确的名称：

```bash
config-forge --project ConfigForge.toml --target client \
  --report html --report-output out/report/client-validation.html
```

- `--report` 负责启用附加验证报告并显式选择格式；`--report-output` 指定文件路径，不根据扩展名推断格式，不覆盖工程 export task 的 `output`。
- `--report-output` 和 `--report-title` 依赖 `--report`；`--report` 必须同时指定 `--report-output`。无效组合支持现有 human / JSON 失败诊断。
- 本地 CSV/XLSX 读取和 CPU 任务使用 `--jobs` 控制的同一局部 worker pool。
- `--serial` 保留为单 worker 入口并覆盖 `--jobs`；`--report-title`、`--trace-tasks`、`--diagnostic-format`、`--dry-run` 和 `--write-mode` 保留现有职责。
- `ExecutionOptions` 和 `BuildTrace` 使用 `jobs` 和 `serial` 记录实际生效的资源控制。见[任务系统](../Tech/task-system-design.md#2-cli-资源控制)。

### 6.6.2 查询内置校验器

`validators` 直接查询当前二进制注册的显式内置规则，无需工程文件、目标或数据源。查询只写标准输出，重定向可生成对应版本的参考手册。

```bash
config-forge validators list
config-forge validators list --scope record
config-forge validators describe no_overlap
config-forge validators describe placeholder --format json
config-forge validators list --format markdown > validators.md
```

- `list` 按 kind 排序，可用 `--scope field|record|table` 筛选。默认人类可读格式显示名称、作用域和摘要。记录级和表级都写在 `[[tables.validators]]` 中。基础类型、必填、索引和 FK 等隐式检查不在目录中。
- `describe <kind>` 使用区分大小写的名称，展示声明位置、摘要、公共和专属参数、默认值、枚举选项及可复制的 TOML 片段。片段需要所在表提供相应字段、索引或 FK。参数组合约束见[内置规则](09-builtin-validators.md#94-当前规则分层)。
- 两个命令都支持 `--format human|json|markdown`。Markdown 输出完整说明和 TOML 示例。JSON 成功结果含 `schema_version = 1`、`common_parameters`，以及 `validators` 数组或 `validator` 对象。规则含 `kind`、`scope`、`declaration`、`summary`、`parameters`、`example`。
- 参数含 `name`、`type`、`required`、`default`、`choices`。类型和固定默认值为展示字符串，无固定默认值时为 null。required 表示该参数是否无条件必填。组合条件仍由各校验器编译检查，目录不替代 Meta 校验。
- 成功返回 0，未知规则返回 1，参数解析失败返回 2。失败信息写 stderr。可用 `--diagnostic-format json` 请求结构化错误，`--format json` 也会启用 JSON 错误输出。

### 6.6.3 生成配置 Schema

无需工程或数据源。命令将一份独立的 JSON Schema 输出到 stdout，适用于 [TOML](03-configuration.md#39-toml-编辑器配置) 和 [YAML](03-configuration.md#310-yaml-与-cfs-编辑器配置)。以下命令可分别执行。

```bash
config-forge schema project > configforge-project.schema.json
config-forge schema meta > configforge-meta.schema.json
config-forge schema validator > configforge-validator.schema.json
config-forge schema yaml-project > configforge-yaml-project.schema.json
config-forge schema yaml-meta > configforge-yaml-meta.schema.json
```

`validators list --format json` 提供可阅读的规则目录。这里的 `schema validator` 生成机器可验证的单条规则约束。两者都独立于生成游戏数据表文档的 `schema_doc` 任务。

### CFS 格式化

`fmt` 与编辑器共用格式化器，命令行采用四空格缩进和末尾换行。只处理单个 CFS 文件，保留声明顺序和注释。解析失败或改写前后模型不一致时拒绝写入。加 `--check` 只检查，格式不符时返回非零。

```sh
config-forge fmt ConfigForge.cfs
config-forge fmt --check ConfigForge.cfs
```

### 6.6.4 CFS 语言服务

```sh
config-forge lsp --stdio
```

供编辑器启动，无需传入工程路径。进程等待标准输入的 LSP 消息，标准输出只写协议帧。客户端先发送 initialize，使用 UTF-16 位置同步打开的文档，以 shutdown 请求和 exit 通知结束。服务分析 CFS、TOML 和 YAML 配置及相对导入。通过 workspaceFolders 或 rootUri 限定工程范围，可在 initializationOptions.projects 传入入口文件 URI 数组。未打开的依赖从磁盘读取，客户端通过 workspace/didChangeWatchedFiles 通知变更。不读取数据源，不生成产物。[VS Code 配置和使用](03-configuration.md#310-yaml-与-cfs-编辑器配置)。

对已保存的工程做一次数据与资源检查可使用以下命令。

```sh
config-forge lsp --check-project ConfigForge.toml
```

该命令读取导入文件和实际数据，按目标执行校验，检查资源默认值和数据行，不运行导出器。标准输出为单个 JSON 对象，`schema_version` 为 1，`diagnostics` 为诊断数组。检查完成且无错误时退出码为 0，有校验错误时为 1。此模式与 `--stdio` 互斥。

`config-forge lsp --index-data ConfigForge.cfs` 为数据导航生成一次性 JSON 索引，与另外两种模式互斥。输出包含 `schema_version`（1）、枚举成员声明 `declarations`、结构体字段位置 `properties`、表与结构体字段类型 `shapes` 及按目标分组的 `views`。每组包含行与单元格 `rows`、外键列映射 `relations` 和资源候选 `assets`。该命令直接读取已保存的数据和资源目录，输出含单元格内容和本机路径，请仅在可信工程中运行，避免公开索引。

## 6.7 退出码

| Exit Code | 含义 |
| --- | --- |
| `0` | 构建成功；warning 不导致失败。 |
| `1` | 构建、配置加载、Meta、source、validation、artifact 或报告选项组合校验失败。 |
| `2` | clap 参数解析失败，例如缺少必需参数、未知参数或枚举值非法。 |

`--help` 正常显示帮助并退出 `0`。报告参数的组合约束在解析后检查，因此组合无效返回 `1`。具体错误类型通过诊断 code 和 `--diagnostic-format json` 区分，不分配额外的配置/source 专用退出码。

## 6.8 项目环境检查

**Implemented MVP**。在执行导出或验证生成代码前，列出本次任务依赖的环境、检测结果和修复方法。推荐先检查导出条件，再根据需要检查工具链。

```bash
cargo doctor --project "项目.toml" --target client
cargo doctor --project tests/fixtures/standard_project/ConfigForge.toml --target server_dotnet
config-forge doctor --project ConfigForge.toml --target schema_docs --scope export
config-forge doctor --project ConfigForge.toml --all-targets --diagnostic-format json
```

仓库内的 Cargo alias 将参数转交给同一 CLI 子命令。已安装发行版的用户直接运行 `config-forge doctor`，无需 Cargo。原有无子命令的构建入口保持兼容。Cargo 自身无法启动或编译时，仓库入口无法自检。

### 选择项目与检查范围

- `--project` 接受任意工程文件名，省略时只查当前目录的 `ConfigForge.toml`。缺失时提示传入路径，不扫描无关 TOML。
- `--target` 选择一个目标，`--tag` 可重复，沿用构建的标签合并规则。只有一个目标时可自动选择。存在多个目标且未选择时列出候选，要求明确选择或使用互斥的 `--all-targets`。后者逐目标独立规划，再合并检查结果。
- 默认 `--scope runtime` 包含导出前检查和所选任务生成代码的本地编译、运行条件检查。`--scope export` 只检查导出前提。生成源码本身不要求安装对应语言的编译器。仓库全语言 CI 仍使用[测试矩阵](../Tech/test-ci-matrix.md)，不扩大项目检查范围。

### 如何确定依赖

1. 复用[工程加载规则](03-configuration.md)，从根文件按声明位置递归解析全部 `imports`，包括嵌套片段内的 Meta 和 target。复用构建的直接可见性检查，允许文件互引，按规范路径去重。列出读取的配置文件、目标声明来源，并在导入文件缺失时报告引用链。完整合并并链接 Meta，检查类型、索引、外键、Fragment 和资源类型引用。配置不完整时报告阻塞点，禁止推测语言或返回环境正常。
2. 按所选 target 归一化 exports，使用注册生成器的输入要求、实际选项和生效标签规划。只对需要数据的任务检查 input 和可见 source 的存在性、可读性及 provider 前提。CSV/XLSX 使用内置读取器，无需 Excel。仅检查输出路径最近已有父目录的可访问性，不能据此保证写入成功。
3. 根据任务声明的验证方式选择工具。Meta 中出现语言名、存在其他 target 或同时导出某种数据格式，均不能单独触发对应语言或适配器检查。相同工具按工作目录、版本约束和用途复用探测，保留所有依赖它的 target、任务和声明来源。无关工具不探测、不显示、不计入跳过数。
4. 不运行构建任务、不主动下载依赖、不创建输出目录或发布产物。版本检查只调用绝对 PATH 目录中的固定工具，工作目录为工程根。应使用可信的 PATH 和工具链，外部工具自身可能更新缓存。探测固定工具的版本和本地依赖状态，限制执行时间，区分未找到、无法启动、版本不兼容和无法确认。检查通过不代表实际编译、数据校验或运行测试通过。

| 触发条件（runtime 范围） | 检查与边界 |
| --- | --- |
| 仅数据、报告、文档、POT 或清单 | 无附加语言工具。 |
| `lua_table` | 按测试顺序尝试 lua5.4、lua5.3、lua、lua5.5、luajit，使用 `-v` 探测版本，有一个可用即可。不能用通用的 `--version` 判断 Lua 缺失。 |
| TypeScript | 检查 PATH 中的 Node 和 tsc。 |
| C# .NET | 在实际工作目录核对 dotnet 选中的 SDK、目标框架和运行时。仓库 net8.0 验证需支持该框架的 SDK 和可用运行时，单装 Runtime 不足。Unity 和 Godot 项目不直接套用此约束。 |
| Java、Rust | Java 检查 javac 和 java。Rust 检查 rustc 和 cargo。 |
| C++ | 标准 C++ 检查编译器版本命令及 CMake。cpp_unreal 检查编译器并单独报告引擎状态。 |

当前边界：检查 source 文件可读性和输出目录基本属性，不读取表格内容或验证每条资源引用。Go 任务使用 `go version` 验证 Go 1.26+，仅导出不需要安装。暂未验证 C++17 编译能力、单独安装的 reader 依赖和工程内 npm 包。GDScript 任务检查 PATH 上的 godot 4.7 或 4.8。Unity、Godot C#、Unreal 在 runtime 范围会报告引擎未验证并返回 1。只生成文件时使用 `--scope export`。

### 三平台提示与退出行为

按运行主机的平台和架构给出提示。探测成功时展示版本和实际路径，失败时附带对应平台的检查建议。下表补充各平台的人工排查步骤。

| 主机 | 修复提示示例 |
| --- | --- |
| Windows | 在 PowerShell 用 `Get-Command lua` 检查解析路径。安装匹配架构的 Lua 后将 lua.exe 所在目录加入 PATH，重开终端运行 `lua -v`。识别 Windows 可执行文件扩展名和 npm 的 tsc.cmd。 |
| macOS | 用 `command -v lua` 检查路径。已检测到 Homebrew 时可提示 `brew install lua`，并检查当前架构对应的 Homebrew bin 目录。 |
| Linux | 通过 Debian 标记文件和 apt 判断是否提供安装示例。Debian/Ubuntu 可提示 `sudo apt install lua5.4` 并用 `lua5.4 -v` 复查。未知发行版提示安装提供相应可执行文件的软件包。 |

文本按目标和任务分组。JSON 沿用版本 1 诊断格式，成功输出到 stdout，失败输出到 stderr。已完成的检查在 `checks` 中列出 target、task、name、status、detail 和 hint，顶层携带 scope、platform、arch。规划失败沿用原有诊断，环境失败使用 `CF_DOCTOR_CHECK_FAILED`。按目标、任务、工具稳定排序。必要项缺失、不兼容或无法验证，以及工程解析失败均返回 1。仅有建议或全部通过返回 0。命令行解析错误返回 2。

### 验收场景

以标准工程为基准，分别在 Windows、macOS、Linux 覆盖含空格和中文的路径、缺失工具、错误版本、命令超时和 JSON 结果。

- `schema_docs` 无 input 仍可检查，不访问语言工具。`server_dotnet` 只检查 .NET，即使 client 配置了 Lua。
- `client` 缺 Lua 时只在 runtime 范围提示。移除 Lua 导出后，断言探测调用和输出中均无 Lua。
- 二级导入新增任务会改变检查集合。深层 Meta 缺失或循环时定位引用链。标签排除的数据源不触发缺失告警。
- 多目标共用工具时保留全部原因。SDK 7 与 8 并存但实际选中 7 时指出版本选择问题。所有场景均验证无导出写入和自动安装。

## 6.9 反向引用查询

在仓库根目录执行以下示例，查询职业 1 的直接引用。标准工程返回三条 class_levels、一条 quests 和一条 game_rules 记录。

```bash
cargo run -- refs --project tests/fixtures/standard_project/ConfigForge.toml --target client --table classes --key 1
cargo run -- refs --project tests/fixtures/standard_project/ConfigForge.toml --target client --table classes --key 1 --diagnostic-format json
```

反查包含字段上的 `foreign_key` 声明、`[[tables.foreign_keys]]` 和字段校验器 `kind = "foreign_key"`。校验器覆盖顶层字段、结构体成员、当前行已激活的 Fragment 和结构体列表成员，遵循目标可见性与条件分派。未命名的校验器用字段路径作为关系名。只在项目脚本或业务代码里查询的依赖不会出现在结果中。

结构体列表支持成员 `foreign_key` 简写、同名校验器和 `[[structs.foreign_keys]]` 复合外键。查询复合主键时按目标索引字段顺序重复传入 `--key`。只有同一元素的全部键均匹配才计一次引用，定位到首个成员。示例见[职业等级反查](../Manual/runtime-integration.md#用同一元素的多个成员查询复合索引)。[条件复合外键](../Manual/runtime-integration.md#按条件选择目标复合索引)也按目标主键传参，即使分支使用另一个唯一索引。按元素的判别值选择 `cases` 分支，按外键校验的文本键匹配，整数键 `003` 与 `3` 写法不同。隐藏成员和未导出的引用跳过。条件约束 `target_when` 等不改变引用身份。未给关系命名时使用 `costs[].item_id` 这样的声明路径。普通表级外键之后依次输出顶层字段校验器、嵌套校验器和嵌套简写引用。

- 默认工程为当前目录的 `ConfigForge.toml`。必须指定目标、表和主键。复合主键按索引顺序重复传参，例如 `--key 7 --key 2`。键按源数据中的写法传入。支持 `--tag`、`--jobs` 和 `--serial`。
- 按目标过滤表、行和 FK。通过主键定位记录，再检查引用其主索引或其他唯一索引的可见 FK。只列出直接引用，同一列表中的重复引用保留每个下标。结果按表声明、可见行、FK 声明、元素顺序返回。
- JSON 成功结果写入 stdout，包含 `schema_version`、`status`、`target`、`table`、`key` 和 `references`。每条结果含引用方的 `record_key`、`relation` 和 `location`。无引用返回空数组，退出码 0。找不到记录、键有歧义或无法读取所需数据时退出码 1，错误写入 stderr。参数解析错误退出码 2。
- 查询只读取源数据，不写报告、生成文件或发布清单。无需配置图规则。该命令不运行完整业务校验，空结果仅表示所选目标中没有已声明的直接 FK 引用。

### 6.9.1 比较目标快照与多跳反查

先对同一个目标运行正常构建或 `--dry-run`。在两次保存之间分别运行前两行，文件名自行区分。命令输出为 UTF-8 JSON，可用 shell 重定向保存。Windows PowerShell 5.1 请改用支持 UTF-8 重定向的终端。

```bash
config-forge snapshot --project ConfigForge.toml --target client > before.json
config-forge snapshot --project ConfigForge.toml --target client > after.json
config-forge diff --baseline before.json --current after.json --depth 4
config-forge impact --current after.json --table items --key 17 --depth 4
```

- `snapshot` 读取有效目标视图，支持 `--tag`、`--jobs` 和 `--serial`。只对有可见主键的集合表和单例表生成快照。版本 1 包含目标、标签、表、主键字段、行值、来源与引用。每个键分量按导出文本保留，单例键为 `[]`。快照含整份目标数据，按对应目标的权限保存，不要打进客户端。
- `diff` 按表名和完整主键匹配，报告新增、移除、字段改值和仅引用改变的记录。共同记录的顺序变化单列，工作簿行号移动不会产生改值。字段差异以 `kind` 标明 `added`、`removed` 或 `modified`。新增时 before 不存在，移除时 after 不存在，对应位置用 null 占位。其余位置的 null 均为实际值。字段路径包含列表下标，整行保留前后值及来源。两边各自从变更记录出发反查，删除仍能看到旧引用。不同目标、标签、主键定义、无效版本、重复记录或悬空边会报错。代码、二进制和未反映在记录中的 Meta 变化另做产物比较。
- `impact` 查询某份快照，复合键按主键顺序传多个 `--key`，单例省略该参数。反查按最短层级展开，每个记录最多展开一次，重复字段、回边和多个引用方均保留。深度默认 8，可选 1 到 64，到达上限仍有边时标记 `truncated`。
- 默认发现差异仍返回 0。加 `diff --fail-on-change` 在有差异时输出完整报告并返回 1。参数错误返回 2，读取与校验失败返回 1，错误输出支持 `--diagnostic-format json`。检查范围仅限快照中登记的关系。命令不会写入工程或替代完整业务校验。

## 6.10 CLI 分发与 Agent 使用指南

main 推送的试用包按平台和提交标识区分，保留 14 天，正式版本继续从 GitHub Releases 获取。两者使用相同的目录结构，包含可执行文件、许可证、中英文 README 和可选用的 `skills/config-forge/SKILL.md`。解压时不自动安装 Skill。

Skill 面向在游戏工程中使用工具的 Agent，说明如何用 `schema` 和 `validators` 查询当前版本的配置结构及校验规则、确认项目与目标、用 `doctor` 检查环境、用 `--dry-run` 和 JSON 诊断定位错误、用 `refs` 评估引用影响，以及何时执行写入。仓库根目录的 AGENTS.md 继续服务于 ConfigForge 自身开发。

根帮助注明 Skill 路径相对于可执行文件所在目录，提供 `config-forge --version` 方便核对版本。Skill 随平台包交付，也可独立下载完整目录 ZIP。平台包中的 index.html 与独立 docs ZIP 的离线用户手册保持一致。开发设计手册仅在源码仓库维护。打包测试检查指南及其引用文件，并验证示例命令。

示例工程单独提供跨平台 ZIP，每次构建只打包一次，按需下载。main 使用与平台包相同的提交标识，Release 使用相同版本号并将示例包纳入 SHA256SUMS。平台包 README 和发布说明注明下载位置及运行方式，Skill 不假设示例已安装。

独立 VSIX 与示例内的扩展来自同一次打包。示例包包含独立 YAML 工程、editor-navigation 数据导航工程以及标准工程 ConfigForge.toml、Validators.toml、Content、data、i18n、meta 及使用说明、本地 Schema、Taplo 与 YAML 关联、CFS 扩展及 editor 混合格式工程，排除依赖源码树的 harness 和生成目录 out。CI 在源码树外解压，检查 VSIX 和 YAML 关联，预检 editor 工程，逐字节比对五份 Schema 与同次构建的 CLI 输出，检查 Taplo 规则是否指向包内的 project Schema 并覆盖工程入口与 Meta 片段，再对 client 和 showcase 目标执行 `--dry-run`。

### Runtime 源码分发

每次构建在 GNU Linux 上生成一份跨平台 `config-forge-<version>-runtime.zip`，沿用 CLI 的提交标识或发布版本，正式发布纳入 SHA256SUMS。项目接入使用完整源码包，示例包只携带演示需要的文件并可独立运行。

包内保留 `runtime/` 下 cpp、csharp、java、rust、typescript 的相对路径和构建清单，方便按语言复制。入口 README 列出各格式所需模块、第三方依赖和最小接入步骤，随包提供许可证及记录读取器契约版本的 runtime.json。Lua 直接加载生成的表。

[打包器](../../tools/distribution/runtime_bundle.py)在仓库外解压，用同次 CLI 生成代码和数据，各语言仅从解压包取得 ConfigForge 运行时依赖并完成读回。覆盖范围见[测试矩阵](../Tech/test-ci-matrix.md)。
