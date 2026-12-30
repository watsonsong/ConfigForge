# 13. 内置值类型与引擎映射

[导出任务](03-configuration.md#35-target-config) · [生成器能力矩阵](../Implementation/09-codegen-module-detail-design.md#941-codegen-backend-capability-matrix) · [运行时接入](../Manual/runtime-integration.md)

`color`、`vector2`、`vector3`、`vector4` 及其 int 变体是 Meta 层的语言无关 builtin value type。Project Config 不改变它们的 schema 身份，而是在 codegen export task 上声明目标语言 / 引擎 profile 和类型映射。这样同一份 Meta 与 Data 可以同时生成通用 .NET、Unity、C++、Unreal 或自研引擎代码，而无需在业务 Meta 中写入 `UnityEngine.Vector3`、`System.Numerics.Vector3` 等平台类型名。

## 13.1 工程配置片段

用 [C# 和 C++ 读取器](../Manual/runtime-integration.md)先验证数据。`client_unity` 只生成代码，还要配套导出字段可见性一致的数据，在 Unity 项目中编译、加载并核对坐标。Unreal 也需在引擎内验证头文件和类型映射。

以下片段展示不同目标如何共用 Meta，需另行提供表声明与数据。可运行的 Unity 和 .NET 示例见[标准工程](../../tests/fixtures/standard_project/ConfigForge.toml)的 `client_unity` 与 `server_dotnet`。

```toml
[project]
name = "ReferenceGame"
input = "Data"

[[targets]]
name = "client_unity"
tags = ["client", "shipping", "unity"]

[[targets.exports]]
name = "msgpack"
type = "messagepack"
output = "Generated/Data/Client"

[[targets.exports]]
name = "unity_csharp"
type = "csharp"
output = "Generated/Code/Unity"
namespace = "ReferenceGame.Config"

[targets.exports.csharp]
profile = "unity"
nullable = true

[targets.exports.csharp.type_mappings]
color = "UnityEngine.Color"
vector2 = "UnityEngine.Vector2"
vector3 = "UnityEngine.Vector3"
vector4 = "UnityEngine.Vector4"
vector2_int = "UnityEngine.Vector2Int"
vector3_int = "UnityEngine.Vector3Int"

[[targets]]
name = "client_unreal"
tags = ["client", "shipping", "unreal"]

[[targets.exports]]
name = "bin"
type = "bin"
output = "Generated/Data/Unreal"

[[targets.exports]]
name = "unreal_cpp"
type = "cpp_unreal"
output = "Generated/Code/Unreal"

[targets.exports.cpp_unreal]
support = "blueprint"
api_macro = "REFERENCEGAME_API"
type_name_prefix = "ReferenceGame"

[[targets]]
name = "client_cocos"
tags = ["client", "shipping", "cocos"]

[[targets.exports]]
name = "json"
type = "json"
output = "Generated/Data/Cocos"

[[targets.exports]]
name = "cocos_ts"
type = "typescript"
output = "Generated/Code/Cocos"
module_name = "referenceGameConfig"

[targets.exports.typescript]
profile = "cocos_creator"

[[targets]]
name = "client_godot"
tags = ["client", "shipping", "godot"]

[[targets.exports]]
name = "json"
type = "json"
output = "Generated/Data/Godot"

[[targets.exports]]
name = "godot_csharp"
type = "csharp"
output = "Generated/Code/Godot"
namespace = "ReferenceGame.Config"

[targets.exports.csharp]
profile = "godot"

[targets.exports.csharp.type_mappings]
color = "Godot.Color"
vector2 = "Godot.Vector2"
vector3 = "Godot.Vector3"
vector4 = "Godot.Vector4"
vector2_int = "Godot.Vector2I"
vector3_int = "Godot.Vector3I"

[[targets]]
name = "server_dotnet"
tags = ["server", "shipping", "dotnet"]

[[targets.exports]]
name = "json"
type = "json"
output = "Generated/Data/Server"

[[targets.exports]]
name = "dotnet_csharp"
type = "csharp"
output = "Generated/Code/DotNet"
namespace = "ReferenceGame.Config"

[targets.exports.csharp]
profile = "dotnet"

[targets.exports.csharp.type_mappings]
color = "ReferenceGame.Math.RgbaColor"
vector2 = "System.Numerics.Vector2"
vector3 = "System.Numerics.Vector3"
vector4 = "System.Numerics.Vector4"

[[targets]]
name = "schema_docs"
tags = ["client", "server", "docs"]

[[targets.exports]]
name = "schema"
type = "schema_doc"
output = "Generated/Docs/Schema"
```

## 13.2 映射选项

`profile` 仅用于支持该字段的生成器。Unreal 直接使用 `type = "cpp_unreal"`，在子表内配置 `support`。

| 字段 | 默认值 | 说明 |
| --- | --- | --- |
| `[targets.exports.csharp].profile` | `dotnet` | C# runtime profile。`dotnet` 只假设 BCL / `System.Numerics` 可用；`unity` 允许映射到 `UnityEngine.*` 类型并生成 Unity/AOT 友好的构造代码。 |
| `[targets.exports.csharp.type_mappings]` | profile 默认 | builtin value type 到目标 C# 类型名的覆盖表。值必须是目标语言原样类型名，可含 namespace，例如 `UnityEngine.Vector3`。 |
| `[targets.exports.csharp.using]` | `[]` | 可选 using 列表。若类型映射使用 fully qualified name，可不配置；若配置短类型名则应补充 using。 |
| `[targets.exports.cpp.type_mappings]` | generated fallback | builtin value type 到目标 C++ 类型名的覆盖表，例如 `Engine::Vec3`。映射类型需支持 generated reader 使用的 positional constructor / aggregate 初始化。 |
| `[targets.exports.java.type_mappings]` | generated fallback | builtin value type 到目标 Java 类型名的覆盖表，例如 `com.badlogic.gdx.math.Vector3` 或 Android math 类型。映射类型需支持 generated reader 使用的 positional constructor。 |
| `[targets.exports.typescript].cocos_import` | `"cc"` | `profile = "cocos_creator"` 时 Cocos `Color` / `Vec*` 的 import path，可覆盖为项目内 re-export 模块。 |

## 13.3 各语言的默认映射

| Generator | Profile | 目标生态 | Builtin mapping 默认策略 |
| --- | --- | --- | --- |
| `csharp` | `dotnet` | .NET runtime / 服务端 / 工具链 | `System.Numerics.Vector2/3/4`，Color 与 int vector fallback generated value type。 |
| `csharp` | `unity` | Unity C# | `UnityEngine.Color`、`Vector2/3/4`、`Vector2Int/Vector3Int`，`Vector4Int` fallback。 |
| `csharp` | `godot` | Godot C# | `Godot.Color`、`Vector2/3/4`、`Vector2I/Vector3I`，`Vector4Int` fallback。 |
| `cpp_unreal` | 无 | Unreal C++ / Blueprint | `FLinearColor`、`FVector2D`、`FVector`、`FVector4`、`FIntPoint`、`FIntVector`，Blueprint support 下生成可反射字段。 |
| `cpp` | 无 | 通用 C++ runtime / 自研引擎 | fallback generated POD struct；用户可通过 `type_mappings` 指向引擎数学库。 |
| `typescript` | `standard` | Web / Node / 通用 TS | fallback readonly object type，例如 `{ x: number; y: number; z: number }`。 |
| `typescript` | `cocos_creator` | Cocos Creator TypeScript | `Color`、`Vec2`、`Vec3`、`Vec4`，默认从 `cc` import，可通过 `cocos_import` 指向项目 re-export 模块。 |
| `java` | 无 | JVM / Android 工具链 | fallback generated value class；Android / LibGDX 等可通过 `type_mappings` 接入。 |

profile 只能提供默认 mapping、构造表达式和 import/include 约定；不能改变 Meta builtin type 的语义和 runtime data canonical shape。没有明确 runtime adapter 的生态（例如 Cocos Creator / Godot）第一阶段可以先生成 typed API 与 source assertion，runtime loader adapter 作为后续扩展独立落地。

默认映射建议：

| Builtin type | `csharp/dotnet` | `csharp/unity` | `csharp/godot` | `cpp_unreal` | `typescript/cocos_creator` |
| --- | --- | --- | --- | --- | --- |
| `color` | generated `ConfigForgeColor` 或用户显式映射 | `UnityEngine.Color` | `Godot.Color` | `FLinearColor` | `Color` |
| `vector2` | `System.Numerics.Vector2` | `UnityEngine.Vector2` | `Godot.Vector2` | `FVector2D` | `Vec2` |
| `vector3` | `System.Numerics.Vector3` | `UnityEngine.Vector3` | `Godot.Vector3` | `FVector` | `Vec3` |
| `vector4` | `System.Numerics.Vector4` | `UnityEngine.Vector4` | `Godot.Vector4` | `FVector4` | `Vec4` |
| `vector2_int` | generated `ConfigForgeVector2Int` 或用户显式映射 | `UnityEngine.Vector2Int` | `Godot.Vector2I` | `FIntPoint` | generated fallback |
| `vector3_int` | generated `ConfigForgeVector3Int` 或用户显式映射 | `UnityEngine.Vector3Int` | `Godot.Vector3I` | `FIntVector` | generated fallback |
| `vector4_int` | generated `ConfigForgeVector4Int` 或用户显式映射 | generated fallback | generated fallback | generated fallback | generated fallback |

type mapping 只影响生成代码的 public API 与 decode 构造表达式；runtime data canonical shape 仍由 Meta 字段类型和数据 exporter 决定。若用户映射到外部类型，backend 必须知道如何构造该类型；内置 profile 只内置常见构造规则（例如 `new Vector3(x, y, z)`、`new Color(r, g, b, a)`）。外部类型必须兼容生成的构造表达式。若不能满足，使用默认生成类型。

## 13.4 Meta 字段片段

```toml
[[tables]]
name = "ui_themes"
kind = "object"
sources = [{ path = "ui_themes.csv" }]
desc = "客户端 UI 主题色与动效参数。"

[[tables.fields]]
name = "primary_color"
type = "color"
color_format = "hex_rgba"
color_channel = "byte"
color_space = "srgb"
default = "#FFFFFFFF"
desc = "主按钮颜色。"

[[tables.fields]]
name = "danger_color"
type = "color"
color_format = "rgba_tuple"
color_channel = "normalized"
default = "1.0,0.2,0.1,1.0"
desc = "危险操作颜色。"

[[tables.fields]]
name = "toast_offset"
type = "vector2"
vector_format = "expanded"
unit = "pixel"
desc = "Toast 相对锚点偏移。"

[[tables]]
name = "spawn_points"
kind = "collection"
sources = [{ path = "spawn_points.csv" }]
primary_index = "by_id"
desc = "关卡出生点。"

[[tables.fields]]
name = "id"
type = "int"
required = true
unique = true

[[tables.fields]]
name = "scene"
type = "string"
required = true

[[tables.fields]]
name = "position"
type = "vector3"
required = true
vector_format = "tuple"
unit = "meter"

[[tables.fields]]
name = "rotation_euler"
type = "vector3"
required = true
vector_format = "tuple"
unit = "degree"

[[tables.fields]]
name = "gizmo_color"
type = "color"
color_format = "hex_rgb"
color_channel = "byte"
alpha = "default_opaque"
export_when = { any = ["debug"] }

[[tables.indexes]]
name = "by_id"
fields = ["id"]
unique = true
primary = true
```

## 13.5 验证六个目标

将 13.1 和 13.4 的两个 TOML 片段依次放入同一份 `ConfigForge.toml`。在工程根目录下准备以下两个文件。出生点表的第二行是说明行，向量中的逗号用 CSV 双引号保护。

`Data/ui_themes.csv`

```csv
key,value
toast_offset.x,1
toast_offset.y,2
```

`Data/spawn_points.csv`

```csv
id,scene,position,rotation_euler
编号,场景,位置,旋转
1,home,"1,2,3","0,0,0"
```

```bash
config-forge --project ConfigForge.toml --all-targets --dry-run
```

预览应覆盖五套代码与数据以及一套表文档。此步骤验证配置、数据与生成过程。实际引擎编译还需对应 SDK 和示例中引用的自定义类型。


## 整数类型映射

| Meta | Rust | C++ / Unreal | C# | Java | TypeScript | Lua | GDScript | Go |
|---|---|---|---|---|---|---|---|---|
| int | i64 | int64_t / int64 | long | long | number | number | int | int64 |
| uint | u64 | uint64_t / uint64 | ulong | BigInteger | number | string | String | uint64 |
| int32 | i32 | int32_t / int32 | int | int | number | number | int | int32 |
| uint32 | u32 | uint32_t / uint32 | uint | long | number | number | int | uint32 |
| int64 | i64 | int64_t / int64 | long | long | Long | string | int | int64 |
| uint64 | u64 | uint64_t / uint64 | ulong | BigInteger | Long | string | String | uint64 |

没有对应位宽时采用能完整表示值域的更宽类型。TypeScript 的 `Long` 是原生 `bigint` 的类型别名，要求 ES2020 或更新环境。不会先经过 `number`。默认情况下 TypeScript 自然整数只接受安全整数，超出 ±(2⁵³−1) 会报错，不能用来传递完整 64 位值。复合索引将 bigint 分量按十进制序列化。

以上为默认映射。TypeScript 的 uint、GDScript 的 uint 和 uint64、Lua 的宽整数可通过[生成器策略](03-configuration.md#生成器策略)调整。

Lua 表沿用自然有符号整数的数字输出，32 位整数输出数字，`uint`、`int64`、`uint64` 输出十进制字符串以避免浮点截断。读取无损 64 位值时应使用支持相应范围的整数库。
