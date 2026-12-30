# 客户端与服务端接入

接入游戏工程时，从同一次 CI 或同一版本 Release 下载 `config-forge-<version>-runtime.zip`。核对 `runtime.json` 的 version 与 CLI 版本，按包内 README 选择语言和格式。运行示例无需另装 Runtime。复制对应的 `runtime/<语言>/` 目录，保留模块间的相对路径。Lua 直接加载生成的表。

[获取入门与运行时示例](https://github.com/watsonsong/ConfigForge/actions/workflows/ci.yml?query=branch%3Amain+event%3Apush+status%3Asuccess)。从 CI 下载时选与 CLI 同一次构建的 `-examples` 附件，解压到含 `examples.json` 的目录。在 `cases/` 和 `standard/` 所在目录执行。准备 Python 3.9+，将同版本 `config-forge` 加入 PATH，或在命令末尾加 `--cli 路径`。每次用新的输出目录，省略 `--output` 可临时运行。任选一种语言即可。

## 使用 Runtime 包

先按[任务选包](README.md#选择下载与安装)。只想试用可直接跳到下方的 C# 或 C++ 示例。要模拟接入已有游戏，从[同一构建](https://github.com/watsonsong/ConfigForge/actions/workflows/ci.yml?query=branch%3Amain+event%3Apush+status%3Asuccess)取得 CLI、示例和 Runtime。把含 `runtime.json` 的目录命名为 `sdk`，与含 `examples.json` 的目录并列。在示例目录任选一条命令。

<!-- consumer-commands -->

脚本先核对版本和读取器，再导出 `client`。只有标准工程和测试入口来自示例，读取器源码来自 `../sdk/runtime/`。成功时显示 `PASS csharp` 或 `PASS cpp`，任务 5001 的第一项消耗必须查到铁矿石 2001。若找不到清单，检查是否多套了一层目录。缺少模块时重新完整解压同版 Runtime，不要把旧读取器混进新工程。

**C#**　打开 `game-csharp/reader/`。把生成的 `ReferenceGameConfig.cs` 和所选格式的读取器一起编译。System.Text.Json 同时需要 `json_reader` 与 `system_text_json_reader`。示例还带上 `messagepack_reader` 和 `binary_reader` 验证三种格式。用游戏实际的数据目录代替测试环境变量，目录与加载器对应关系见下文。

**C++**　打开 `game-cpp/reader/CMakeLists.txt`。把 `runtime/cpp` 作为子目录加入 CMake，链接 `config_forge_runtime::binary_reader`。同时编译生成的 `reference_game_config.cpp`，加入对应头文件目录，启用 `CONFIG_FORGE_USE_BINARY_RUNTIME_READER`。加载 `out/client_data/binary`，翻译示例另需 `I18N_MO`。

**换成自己的表**　用同一 CLI 导出游戏目标，同时更新生成代码和数据。将测试里的任务查询替换成游戏已知的主键，核对返回值后再切换版本。这里验证 .NET 与 C++17 独立工程，Unity 和 Unreal 还需在引擎内[验证类型映射](../Design/13-engine-mappings.md#135-验证六个目标)。

### 从单表到关联查询

可直接从这里开始。先核对 `examples.json` 的版本与 `config-forge --version`。若刚完成[铁剑读回](README.md#读回刚刚导出的铁剑)，保留 `sword/` 即可。下面的命令在独立目录生成标准工程的代码和数据，验证另一件道具 **2001 铁矿石**。C#、C++ 和 TypeScript 从任务 5001 的首项消耗查到它，Lua 检查初始道具，Java 检查品质关联，Rust 背包直接按 ID 加载它。铁剑 1001 的攻击力不会影响这些断言。

## C# 读取三种格式

安装 .NET 8 SDK。运行器导出 `client`，将生成的 `reference_game_config.cs` 与读取器一起编译，执行[标准工程的 Program.cs](../../tests/fixtures/standard_project/harness/csharp/Program.cs)。

```sh
python3 cases/run.py csharp --output demo-csharp
```

看到 `PASS csharp` 后打开 `demo-csharp/reader/Program.cs`。从生成的 `ConfigForgeJsonRuntimeDataLoaderAdapter` 开始，传入 `out/client_data/json` 的绝对路径。切换 MessagePack 或 bin 时同时更换适配器和目录（`msgpack` 或 `binary`）。以下是 `CheckRuntime` 中的断言节选。

<!-- csharp-reader -->

任务 5001 的首项消耗与主键 2001 指向同一个对象，名称为 Iron Ore，品质为 2。`CheckLazyRuntime` 还验证首次查询才打开道具表，第二次命中缓存，`PreloadAll()` 可切换为全量访问。

## C++ 读取二进制数据

准备 CMake 3.20+、CTest 和 C++17 编译器。示例使用包内的二进制读取器和翻译文件，无需安装 RapidJSON 或 gettext。

```sh
python3 cases/run.py cpp --output demo-cpp
```

看到 `PASS cpp` 后打开 `demo-cpp/reader/`。`CMakeLists.txt` 将[运行时测试](../../tests/fixtures/standard_project/harness/cpp/runtime_check.cpp)与 `out/client_code/cpp/reference_game_config.cpp` 一起编译。以下是加载与查询节选。

<!-- cpp-reader -->

先检查 `quest` 和 `item` 是否为空，再确认 `quest->costs` 有元素。第一项的 `LookupItemId(data)` 应返回 `item`，`item->GetRarity(data).NameText()` 应为“普通”。若翻译失败，检查 `I18N_MO` 是否指向 `i18n/zh_CN/reference_game_config.mo`。运行器会自动设置该变量和指向 `out/client_data/binary` 的 `DATA_DIR`。

## TypeScript 在 Node.js 中查询任务消耗

准备 Node.js 22+ 和 TypeScript 5.9+，确认 `node` 和 `tsc` 均在 PATH。运行器把生成的 `reference_game_config.ts` 放到 `reader/generated.ts`，编译后用 Node.js 加载 JSON、MessagePack 和二进制数据。

```sh
python3 cases/run.py typescript --output demo-typescript
```

看到 `PASS typescript` 后打开 `demo-typescript/reader/runtime_check.ts`。以下断言在加载后检查任务 5001 的第一项消耗。同步和异步读取都使用标准工程的目录。示例内置的 `msgpack.cjs` 只覆盖测试数据，正式项目应接入完整的 MessagePack 实现。

<!-- typescript-reader -->

## Lua 从嵌入数据加载初始道具

准备 Lua 5.3 或 5.4。运行器将 `LUA_CONFIG_ROOT` 设为 `out/client_lua`，通过 `require` 加载生成的模块，数据已嵌入 Lua 文件。

```sh
python3 cases/run.py lua --output demo-lua
```

看到 `PASS lua` 后打开 `demo-lua/reader/runtime_check.lua`。以下节选检查道具编号和缺失键。继续查看 `starter_items(config)` 的结果，Lua 的第一项下标是 1。若模块不存在，检查模块根目录和 `package.path`。

<!-- lua-reader -->

## Java 加载数据并查询关联

准备 JDK 11+，确认 `javac` 和 `java` 来自同一套工具链。运行器将生成的 `ReferenceGameConfig.java` 与三个格式的读取器编译到 `classes/`，不需要 Maven 或 Gradle。

```sh
python3 cases/run.py java --output demo-java
```

看到 `PASS java` 后打开 `demo-java/reader/RuntimeCheck.java`。以下是 `checkRuntime` 节选。铁矿石的品质为 2，任务 5002 的第二笔消耗指向道具 2002。另有延迟加载断言检查首次读取和缓存命中。

<!-- java-reader -->

## Rust 背包示例

准备 Rust 1.85+ 和 Cargo，执行 `python3 cases/run.py inventory --output demo-inventory`。示例加载道具 2001 和 3001，验证分堆和容量，成功时输出 `PASS inventory`。

接入索引前先查[跨语言索引能力矩阵](../Design/04a-index.md#跨语言索引能力矩阵)，尤其注意 range 是否包含上界，以及当前目标会跳过哪些索引。

[Index Cookbook](index-cookbook.md)逐项给出标准工程的 Rust 查询、输入数据和预期结果。

## 选择一套可配对的产物

从[标准工程](../../tests/fixtures/standard_project/ConfigForge.toml)选一个包含代码与数据的目标，先验证读取，再定制类型映射。

| 目标 | 数据 | 代码与接入入口 |
| --- | --- | --- |
| `client` | `out/client_data/` 下的 JSON、MessagePack 或 bin | `out/client_code/` 下选择对应语言，参考 [TypeScript](../../tests/fixtures/standard_project/harness/typescript/)、[C++](../../tests/fixtures/standard_project/harness/cpp/) 或 [Rust](../../tests/fixtures/standard_project/harness/rust/) |
| `client` 的 Java、TypeScript | 与所选读取器对应的 JSON、MessagePack 或 bin | Java 使用 `data.getItems().getById(2001)`，TypeScript 使用 `data.items.getById(2001)` |
| `server` | MessagePack 或 bin | 使用同一目标的 Rust 代码和 [Rust reader](../../runtime/rust/) |
| `client_unity`、`server_dotnet` | 只生成代码，需另配数据 | 核对数据目标的 Meta、可见字段、标签和类型，再按 [C# 约定](../Implementation/09k-codegen-csharp-backend.md)接入 |
| `client` 的 Lua 任务 | 已嵌入 Lua 文件 | 从 [Lua 示例](../../tests/fixtures/standard_project/harness/lua/)加载入口和各表 |

## 验证加载

以下命令在仓库根运行。第一条预检工具链，第二条预览两个目标。确认输出目录后，去掉 `--dry-run` 才会写出文件。

```bash
cargo run -- doctor --project tests/fixtures/standard_project/ConfigForge.toml --target client
cargo run -- --project tests/fixtures/standard_project/ConfigForge.toml --target client --target server --dry-run
```

1. 按[后端能力矩阵](../Implementation/09-codegen-module-detail-design.md#941-codegen-backend-capability-matrix)确认生成器支持的接口和加载方式。引擎数学类型见[类型映射](../Design/13-engine-mappings.md)。
2. 对使用 reader 的后端，为生成代码请求的表打开同一版本的数据，按文件格式选择[适配器](../Implementation/09e-codegen-runtime-adapters.md)。文件路径和 reader 契约见[加载接口](../Implementation/09a-codegen-runtime-reader-contract.md)。切换数据格式后检查读取器和目录一起切换。
3. 用一条已知记录验证主索引查询，再检查一个外键和一个被过滤字段。使用延迟加载时，还要验证首次读取和缓存命中。若 bin 报 schema revision 不匹配，先重新配对同次构建的代码与数据，再查[二进制格式](../Implementation/13-runtime-binary-format-detail-design.md)。
4. 完整示例见[标准工程运行脚本](../../tests/fixtures/standard_project/harness/run.sh)。运行前查看[工具链要求](../Tech/development-environment.md)与[各语言测试矩阵](../Tech/test-ci-matrix.md)，确认所需语言实际执行了测试。

标准 C++ 测试跳过或译文断言失败时，见[依赖缓存和 gettext 环境排查](../Tech/ci-troubleshooting.md#c-生成代码测试的-gettext-语言环境)。

## 从结构体列表查询关联记录

[标准工程的任务表](../../tests/fixtures/standard_project/meta/gameplay.toml)用 `QuestCost[]` 保存任务消耗。每个消耗项的 `item_id` 指向 `items` 的主索引。以下两种声明任选其一。

```toml
[[structs.fields]]
name = "item_id"
type = "int"
required = true
foreign_key = { target_table = "items", target_index = "by_id" }
```

也可以去掉最后一行，改用下列校验器。省略 `target_index` 时使用目标表的主索引。

```toml
[[structs.fields.validators]]
kind = "foreign_key"
target_table = "items"
```

以下片段使用默认命名，假设已取得任务记录和数据对象。任务 5001 的第一项应查到道具 2001。查询返回目标表中的记录，不复制记录。可选成员未填或索引未命中时，按语言约定返回空值。若必须命中，请同时在配置中要求成员必填并启用外键校验。

### C#

```csharp
foreach (var cost in quest.Costs ?? System.Array.Empty<QuestCost>())
{
    var item = cost.LookupItemId(data);
    if (item != null) System.Console.WriteLine($"{item.Name} × {cost.Amount}");
}
```

### Java

```java
if (quest.getCosts() != null) {
    for (var cost : quest.getCosts()) {
        var item = cost.lookupItemId(data);
        if (item != null) System.out.println(item.getName() + " × " + cost.getAmount());
    }
}
```

### C++

```cpp
if (quest.costs) {
    for (const auto& cost : *quest.costs) {
        if (const auto* item = cost.LookupItemId(data)) {
            std::cout << item->name << " x " << cost.amount << '\n';
        }
    }
}
```

### Unreal C++

```cpp
if (Quest.Costs.IsSet()) {
    for (const auto& Cost : Quest.Costs.GetValue()) {
        if (const auto* Item = Cost.LookupItemId(Data)) {
            UE_LOG(LogTemp, Log, TEXT("%s x %lld"), *Item->Name, Cost.Amount);
        }
    }
}
```

两个 C++ 后端都返回只读行指针，其有效期受目标仓库约束。Unreal 的查询沿用已有关系方法的约定，目标仓库加载失败也返回 `nullptr`。需要区分加载错误时，先检查 `Data.GetItems()` 的结果。此方法用于原生 C++ 调用。

### TypeScript

```ts
for (const cost of quest.costs ?? []) {
  const item = cost.lookupItemId(data);
  if (item !== undefined) console.log(item.name, cost.amount);
}
```

请用生成的读取器加载数据。直接解析 JSON 得到的普通对象不带查询方法。方法只要求数据对象暴露对应的目标表，可以传入按需加载的数据对象。

### Rust

```rust
for cost in quest.costs.as_deref().unwrap_or_default() {
    if let Some(item) = cost.lookup_item_id(data)? {
        println!("{} × {}", item.name_text(), cost.amount);
    }
}
```

目标表和单列唯一索引需对当前目标可见，成员与索引字段类型需匹配。多列唯一索引见[复合外键查询](#用同一元素的多个成员查询复合索引)。结构体成员的离线反查可用 [refs](../Design/06-export-cli.md#69-反向引用查询)。Rust 表外键的运行时反查可声明 [reverse_field](../Design/04a-index.md#rust-反向关联)。

## 按元素类型查询不同的目标表

[标准任务配置](../../tests/fixtures/standard_project/meta/gameplay.toml)里，每个 `QuestCost` 包含两种外键。`item_id` 始终指向道具表，`scope_id` 指向的表由同一元素的 `scope` 决定。下列字段放在 `QuestCost` 下，`CostScope` 包含 `profession` 和 `rarity` 两个枚举值。

```toml
[[structs.fields]]
name = "scope"
type = "CostScope"
required = true

[[structs.fields]]
name = "scope_id"
type = "int"

[[structs.fields.validators]]
kind = "foreign_key"
discriminator = "scope"
cases = [
    { value = "profession", target_table = "classes", target_index = "by_id" },
    { value = "rarity", target_table = "rarity_levels" },
]
```

任务 5001 的 `costs` 单元格如下。两个编号都是 2，第一项引用职业表的 Ranger，第二项引用稀有度表的 Common。

```json
[
  {"item_id":2001,"scope":"profession","scope_id":2},
  {"item_id":2002,"amount":3,"scope":"rarity","scope_id":2}
]
```

[任务 5002](../../tests/fixtures/standard_project/data/quests.csv) 用展开列表示相同数据。除了道具和数量，填写如下四列。

| costs[0].scope | costs[0].scope_id | costs[1].scope | costs[1].scope_id |
|---|---|---|---|
| profession | 2 | rarity | 2 |

使用当前的 `cost` 和 `data` 调用查询方法即可。成功时只有一个目标表命中，返回的行来自该表的现有索引。键缺失、未知判别值和索引未命中都返回空结果。正常导出阶段仍会校验非法分支与悬空引用。未匹配分支不会访问对应仓库。

### C# 与 Java

C# 的 `QuestCost.ScopeIdTarget` 提供可空的强类型属性。

```csharp
var hit = cost.LookupScopeId(data);
if (hit?.Classes is { } profession)
    Console.WriteLine(profession.Name);
else if (hit?.RarityLevels is { } rarity)
    Console.WriteLine(rarity.Name);
```

Java 的结果通过 getter 读取。

```java
var hit = cost.lookupScopeId(data);
if (hit != null && hit.getClasses() != null) {
    System.out.println(hit.getClasses().getName());
} else if (hit != null && hit.getRarityLevels() != null) {
    System.out.println(hit.getRarityLevels().getName());
}
```

### C++ 与 Unreal C++

普通 C++ 返回 `std::optional<QuestCostScopeIdTarget>`。行指针由目标仓库持有。

```cpp
if (auto hit = cost.LookupScopeId(data)) {
    if (hit->classes) std::cout << hit->classes->name;
    if (hit->rarity_levels) std::cout << hit->rarity_levels->name;
}
```

Unreal C++ 返回 `TOptional<FQuestCostScopeIdTarget>`。访问目标仓库失败时也返回空结果。

```cpp
const auto Hit = Cost.LookupScopeId(Data);
if (Hit.IsSet()) {
    if (const auto* Row = Hit.GetValue().Classes)
        UE_LOG(LogTemp, Log, TEXT("%s"), *Row->Name);
    if (const auto* Row = Hit.GetValue().RarityLevels)
        UE_LOG(LogTemp, Log, TEXT("%s"), *Row->Name);
}
```

### TypeScript 与 Rust

TypeScript 的 `table` 使用配置中的原始表名，检查后编译器会自动收窄 `row` 的类型。

```ts
const hit = cost.lookupScopeId(data);
switch (hit?.table) {
  case "classes": console.log(hit.row.classId); break;
  case "rarity_levels": console.log(hit.row.rarityId); break;
}
```

Rust 返回带生命周期的枚举，加载错误通过 `?` 传播。

```rust
match cost.lookup_scope_id(data)? {
    Some(QuestCostScopeIdTarget::Classes(row)) => println!("{}", row.class_id),
    Some(QuestCostScopeIdTarget::RarityLevels(row)) => println!("{}", row.rarity_id),
    None => {}
}
```

每个分支可指定不同的单列唯一索引，省略时使用目标表主索引。多个判别值可指向同一张表，使用同一个结果分支。若判别成员或任一目标不可见，生成器不提供部分分支的查询方法。配置了 `target_when`、`requires` 或 `excludes` 时，导出阶段检查这些业务条件，运行时只做分派和索引查询。

## 用同一元素的多个成员查询复合索引

[标准任务表](../../tests/fixtures/standard_project/data/quests.csv)的消耗项可以指定职业与等级。目标表 `class_levels` 的唯一索引 `by_class_level` 按 `class_id, level` 排列。把以下声明放在[任务 Meta](../../tests/fixtures/standard_project/meta/gameplay.toml) 的 `QuestCost` 下。

```toml
[[structs.fields]]
name = "required_class_id"
type = "int"

[[structs.fields]]
name = "required_level"
type = "int"

[[structs.foreign_keys]]
name = "class_level"
fields = ["required_class_id", "required_level"]
target_table = "class_levels"
target_index = "by_class_level"
allow_empty = true
```

两个源成员按声明顺序传给目标索引。省略 `target_index` 时使用目标表主索引。关系名 `class_level` 决定查询方法名，设置 `linked_field` 可改用指定的名称生成方法。引用的源字段和目标索引必须对导出目标可见。

任务 5001 的第一项限制职业 2、等级 1，第二项不限。可直接填写下列 JSON。

```json
[
  {"item_id":2001,"scope":"profession","scope_id":2,"required_class_id":2,"required_level":1},
  {"item_id":2002,"amount":3,"scope":"rarity","scope_id":2}
]
```

任务 5002 在已有展开列中增加 `costs[0].required_class_id` 和 `costs[0].required_level`，分别填 2 和 1。若给第二项也设置职业等级，另用 `costs[1]` 下的两列。

| 填写情况 | 校验结果 |
|---|---|
| 两项都填 | 两项必须同时匹配目标表同一条记录 |
| 只填职业 2 | 报告指向缺失的等级成员，并关联同一元素的职业成员 |
| 两项都空 | `allow_empty = true` 时跳过，设为 false 时报错 |
| 不同元素分别填写职业和等级 | 分别报缺项，不跨元素拼键 |

省略 `allow_empty` 时，仅当所有源成员均可选才允许整组为空。默认值在查找前生效。字段自身的 `required` 约束依然有效。键按原始文本匹配，例如整数 2 不要写成 02。

### 反查职业等级

在仓库根目录按主键顺序重复传入 `--key`。

```bash
cargo run -- refs --project tests/fixtures/standard_project/ConfigForge.toml --target client --table class_levels --key 2 --key 1 --diagnostic-format json
```

返回任务 5001 和 5002 的 `costs[0].required_class_id`。前者的物理列是 `costs`，后者是展开列。每个完整匹配的元素单独返回，同一行的重复引用保留各自的下标。

### 六种语言的调用

以下片段假设已取得列表元素和数据对象。方法内部按顺序调用现有职业等级索引，例如 TypeScript 的 `data.classLevels.getByClassLevel(2, 1)`。缺少可选键成员时不会打开目标仓库。返回值与固定单键查询一致。

| 后端 | 查询表达式 | 空结果 |
|---|---|---|
| Rust | `let row = cost.lookup_class_level(data)?;` | `None` |
| C# | `var row = cost.LookupClassLevel(data);` | `null` |
| Java | `var row = cost.lookupClassLevel(data);` | `null` |
| C++ | `const auto* row = cost.LookupClassLevel(data);` | `nullptr` |
| Unreal C++ | `const auto* Row = Cost.LookupClassLevel(Data);` | `nullptr` |
| TypeScript | `const row = cost.lookupClassLevel(data);` | `undefined` |

复合键成员必须是当前结构体的直接标量成员，不支持跨元素或跨列表取值。

## 按条件选择目标复合索引

[标准项目的 QuestCost](../../tests/fixtures/standard_project/meta/gameplay.toml) 用两个数字表示消耗来源。来源 1 记录职业和等级，来源 2 记录掉落池和条目。将以下字段和关系放在同一个结构体中。

```toml
[[structs.fields]]
name = "origin_kind"
type = "int"
required = true
default = 1

[[structs.fields]]
name = "origin_id"
type = "int"

[[structs.fields]]
name = "origin_step"
type = "int"

[[structs.foreign_keys]]
name = "origin"
fields = ["origin_id", "origin_step"]
discriminator = "origin_kind"
allow_empty = true
cases = [
    { value = 1, target_table = "class_levels", target_index = "by_class_level" },
    { value = 2, target_table = "loot_pools", target_index = "by_pool_entry" },
]
```

任务 5001 的两个元素可简写为以下来源数据，第一项使用默认类型 1。

```json
[
  {"origin_id": 1, "origin_step": 2},
  {"origin_kind": 2, "origin_id": 100, "origin_step": 2}
]
```

第一项只查职业等级 (1, 2)，第二项只查掉落池 (100, 2)。即使另一张表有相同键值也不会回退。允许整组留空，单独漏填阶段会定位到对应的 `origin_step`。有键但类型未知时，校验指向 `origin_kind`。运行时遇到未知类型、缺项或查无记录均返回空结果。分支上的目标条件仅在导出校验时检查。

```bash
cargo run -- refs --project tests/fixtures/standard_project/ConfigForge.toml --target client --table loot_pools --key 100 --key 2 --diagnostic-format json
```

返回任务 5001 和 5002 的 `costs[1].origin_id`，分别来自 JSON 单元格和展开列。改用 `--table class_levels --key 1 --key 2` 可反查第一项。

以下示例取出掉落池分支。处理职业等级时使用同一返回值的另一分支。

| 后端 | 取出掉落池记录 |
|---|---|
| Rust | `if let Some(QuestCostOriginTarget::LootPools(row)) = cost.lookup_origin(data)? { /* 使用 row */ }` |
| C# | `var row = cost.LookupOrigin(data)?.LootPools;` |
| Java | `var hit = cost.lookupOrigin(data); var row = hit == null ? null : hit.getLootPools();` |
| C++ | `auto hit = cost.LookupOrigin(data); if (hit && hit->loot_pools) { /* 使用 hit->loot_pools */ }` |
| Unreal C++ | `auto Hit = Cost.LookupOrigin(Data); if (Hit.IsSet() && Hit.GetValue().LootPools) { /* 使用记录 */ }` |
| TypeScript | `const hit = cost.lookupOrigin(data); if (hit?.table === "loot_pools") { /* 使用 hit.row */ }` |
