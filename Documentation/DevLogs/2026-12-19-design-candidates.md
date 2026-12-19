# 2026-12-19 设计备选

基于 `9c72b34` 整理。以下想法未排期，重新评估前先核对代码与测试。

## 产品候选

以使用 ConfigForge 原生 Meta、数据源和运行时接口的新工程为前提。以下按策划能发现的问题排序，均为候选能力。

### P1 多目标一致性与改动影响

- **按目标对照有效数据**。用客户端与服务端共享道具、不同玩法共用职业等级两个场景验证。按唯一键对齐，声明哪些字段必须一致、哪些数值允许独立调优。区分实际缺行和按设计不可见，显示两端来源。先支持只读对照，再按规则阻断发布。
- **沿引用链定位影响**。在直接 `refs` 上增加限深反查。修改道具时可追到掉落池、任务和商店，显示每一跳的记录键、列表下标及物理来源。复合分派只走命中分支，遇环终止，结果截断时提示。没有配置引用不能直接推断记录可删除。

### P2 发布前检查

- **本地化完整性**。按目标要求的语言集合检查已使用文本键是否缺译，复用现有 `placeholder` 检查译文参数。明确哪些语言允许回退，并从缺译项反查使用它的界面或任务。
- **校验报告基线**。按规则、表、稳定记录键和成员路径识别新增、持续及已修复问题。先验证调整行序不会制造新问题，再考虑用于 CI 准入。

## 运行时适配器

当前尚待推进的是 library-bound C#/Java parser adapters、更多格式负例与 transport 集成、正式 registry 发布及按实际需要设计 adapter emit。它们不要求再建立一套 runtime model 或修改 generated code 对具体 parser 的零强依赖边界。

## Lua

- Lua 5.1 / 5.2 / 5.3 / 5.4 / LuaJIT 兼容矩阵；首版应避免使用 5.4-only 语法。
- 是否为大表生成 chunked files，例如 `items_001.lua` + `items.lua` 聚合，以降低单文件解析峰值。
- 是否支持 prebuilt index literal，换取更快 require 与更大文件。
- 是否生成 `FIELD` 公开常量，供热路径使用 `row[FIELD.name]` 绕开 metatable。
- 是否为 ObjectTable 也启用 array layout。
- Lua i18n helper 与 `global_function` 配置如何复用现有 `I18nOptions`。

## C#

- Unity profile：`unity = true` 时可控制 namespace、nullable、`readonly struct`、`List<T>` 兼容性，以及 AOT-friendly dictionary initialization。
- Async profile：生成 `Task<GameData> LoadAsync(...)` 和 async lazy accessor。
- Result error model：生成 `ConfigForgeResult<T>`，用于不希望 exception 穿透 gameplay hot path 的项目。
- Multi-file output：按 `Runtime.cs`、`Types.cs`、`Tables.cs`、`GameData.cs` 拆分，并在 artifact writer 中输出目录树。
- Source generator / analyzer：可后续独立项目化，不进入 MVP。

## Java

- Android profile：控制 package、nullable annotation、collection 返回类型和资源加载约定，但 generated core 仍不直接绑定 Android API。
- Async profile：生成 `CompletableFuture<GameData> loadAsync(...)` 和 async lazy accessor。
- Multi-file output：按 `Runtime.java`、`Types.java`、`Tables.java`、`GameData.java` 拆分，并在 artifact writer 中输出目录树；需要重新设计 public top-level type 与 package-private helper 边界。
- Runtime adapter：在 `runtime/java/json_reader`、`runtime/java/messagepack_reader`、`runtime/java/binary_reader` 中提供 JDK / Jackson / Gson / MessagePack / Binary 可选 adapter，而不是写死进 generated core。
- Nullability annotation profile：可选生成 JetBrains / AndroidX / JSpecify annotation，但必须显式配置依赖。

## 二进制兼容与测试

- 改进 C++ adapter 与 generated namespace / include 的集成方式，提供更多 external interface 生产示例。
- 将跨语言 binary compliance 的 operation/case schema 从各语言 runner 内联 builder 抽出，覆盖 trailing bytes、invalid UTF-8、oversized varuint、oversized row count / string length、schema revision mismatch、optional fragment presence 等场景。
- 将 binary schema revision / layout signature 抽成更清晰的共享 contract 模块。
- 完善 binary reader 错误上下文，包含 table、field path、row index、byte offset、expected / actual 等信息。
- 增加 canonical varuint 校验策略。
- 补全文档中的 runtime helper 使用示例，覆盖 JSON / MessagePack / bin 三种格式 reader 的组合方式。

### 格式演进

1. `schema_revision` 使用 `u64` 是否足够；若希望更低碰撞概率，可在 bin v2 改为 128-bit revision。
2. `float` 是否需要在 Meta 中区分 `float32` / `float64`。
3. 是否允许 `array<T?>` 或 nullable element；如果允许，需要 array element presence bitmap。
4. 是否在 v1 支持 string table / interning。它能显著压缩重复字符串，但会引入额外段结构，不符合“严格顺序紧密排列”的最小方案，建议先不做。

## 扩展前需要验证的问题

- 资源接入可评估 Unity Asset Database、Unreal Asset Registry 或远端目录。保留逻辑引用与物理路径的区分。
- 若需要新增二进制 map，先确定键序、重复键和解码限额，再讨论条目数与键值对的顺序编码。
- 如需拆分生成文件，先检查跨文件可见性、命名冲突和输出规划。若增加外部读取接口，保持解析器依赖与生成代码分离。
- 优化内部索引存储之前，区分公开顺序和缓存句柄。无索引且未开启顺序访问的表是否提示，应按实际后端决定。
- 有实际调用收益再合并校验入口或调整 provider 调度。远端写入和增量缓存需要单独评估恢复与路径语义。

- Protobuf 如需落地，先规定显式字段号和删除后的号码保留规则，避免散列分配影响兼容性。

- 若主表无法枚举预期组，再评估多个独立集合的组合覆盖和离散子集匹配。
