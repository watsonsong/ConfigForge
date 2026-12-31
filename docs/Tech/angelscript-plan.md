# Unreal AngelScript 双目标开发计划

[产品范围](../Design/README.md#unreal-angelscript-规划) · [新语言接入](../Implementation/09h-codegen-generator-api-and-tests.md) · [读取契约](../Implementation/09a-codegen-runtime-reader-contract.md) · [Unreal C++ 后端](../Implementation/09j-codegen-cpp-unreal-backend.md)

**已确认的方向**　面向 Unreal / Hazelight AngelScript，优先让生成的 `.as` 独立读表，同时保留由 C++ 读表、AngelScript 查询的选择。两个目标可以分别构建、验收和启用。A 的代码导出已可试用。B 的 `angelscript = true` 仍是提案，当前 CLI 不接受该选项。

## P3 标准 SDK 索引与关联

`profile = "sdk"` 的 [生成器](../../src/generator/angelscript/index.rs)在加载时为每个普通索引建立哈希表。唯一键保存行号，分组键指向按导出顺序追加的行号数组。复合键按字段类型计算哈希并逐字段核对，缺少可选键的行不入该索引。加载失败保留上一批行和索引。

```angelscript
// 标准工程成功调用 Data.LoadJson 后
array<FItemsRow> Common = Data.Items.GetByRarity(2);
FRarityLevelsRow Rarity;
if (Common.length() > 0 && Data.TryResolveItemsRarity(Common[0], Rarity))
    print("Rarity = " + Rarity.RarityId);
```

- `TryGetById` 等唯一查询签名保持不变。普通分组返回副本，未命中返回空数组。SDK 的 Rows 改为私有，原来手动写 Rows 的调用方改用 Insert，成功返回空字符串，重复键返回错误且不改变任何索引。可用 GetRows 取全表副本。
- GameData 上的 TryResolve 方法按来源表和 linked_field 命名，未声明 linked_field 时使用外键名。支持表行和单例上的正向外键。查询时查目标唯一键，缺少可选键或查不到目标时返回 false 并重置输出。列表按输入顺序返回，空列表成功，任一元素缺失时不返回部分结果。加载时不额外检查悬空外键。
- [标准工程](../../tests/fixtures/angelscript/Standard.as)验证复合键、分组顺序、重载换组、关联和回滚。[整数工程](../../tests/fixtures/angelscript/Widths.as)验证 64 位复合键、零值与缺失、重复次级键。运行命令见 P0。当前不提供反向、嵌套结构体关联及过滤、排序、倒排、区间或加权抽取接口。Unreal 配置仍使用 P1 查询，PIE 和打包待验证。

### 十万行纯 AS 基准

从仓库根目录运行[驱动](../../tools/angelscript_benchmark.py)。使用 macOS 或 Linux 的标准 SDK asrun，需要 print 和 getInput。默认三次启动独立进程，`--runs 1` 可快速复查。

```sh
cargo build --locked --bin config-forge
python3 tools/agent_work.py run -- python3 tools/angelscript_benchmark.py --asrun /path/to/asrun
```

测量环境为 Apple M5 Pro、macOS 26.6.2 arm64、AngelScript 2.38.0 asrun、ConfigForge `4a4ee3d`。从小表工程生成 100000 行 CSV 后用 CLI 导出 8266845 字节 JSON 和 SDK 脚本。每行有 uint32 id、字符串 name 和 int64 price，price 取 id 除以 1000 的余数。构建 id、(price, id) 两个唯一索引及 price 分组索引。

[脚本](../../tests/fixtures/angelscript/Benchmark.as)在编译完成后发出信号，驱动用单调时钟测量首次 LoadJson，包含文件读取、解析、校验、索引构建和发布。未清除系统文件缓存。RSS 由 ps 在脚本等待时采样，权限不足时输出 null。峰值来自 wait4，覆盖整个 asrun 进程，包括查询和退出。RSS 包含虚拟机和分配器保留空间，不能据此推算索引净大小。

| 进程 | 首次加载（秒） | 加载前 RSS（MiB） | 加载后 RSS（MiB） | 峰值 RSS（MiB） |
| --- | ---: | ---: | ---: | ---: |
| 1 | 12.885 | 4.47 | 279.92 | 290.17 |
| 2 | 12.622 | 4.55 | 279.41 | 279.45 |
| 3 | 12.133 | 4.50 | 278.64 | 290.30 |

每进程预热一轮，再测十轮。单键与复合键每批各遍历十万个键，未命中每批十万次，分组每批查询一千组，每组返回一百行副本。每批耗时除以查询次数，再对三十个批均值取中位数和最近秩 P90，包含脚本循环、返回值复制、断言及每批一次进程通信。数据不代表单次请求尾延迟。

| 查询 | 中位数（微秒/次） | P90（微秒/次） |
| --- | ---: | ---: |
| 主键命中 | 3.337 | 4.313 |
| 复合键命中 | 4.840 | 5.816 |
| 主键未命中 | 3.105 | 3.817 |
| 分组返回 100 行 | 262.911 | 360.062 |

本次验证检查查询结果和脚本退出状态，未设置耗时或内存门槛。数据仅适用于该三字段样本和标准 SDK。下节记录流式解码后的同机复测。

### 流式加载对比

使用上一节同一份基准、同一台机器和同一个 asrun，先复跑 `8798a30` 的整表读取器，再运行流式版本。两版各启动三个进程，输入均为 8266845 字节。这里使用本轮复测作为基线，保留上节历史记录。

| 版本 | 三次首次加载（秒） | 加载前 RSS（MiB） | 加载后 RSS（MiB） | 进程峰值 RSS（MiB） |
| --- | --- | --- | --- | --- |
| 整表 | 12.894 / 12.504 / 12.932 | 4.44 / 4.48 / 4.48 | 278.63 / 279.53 / 278.42 | 290.30 / 290.73 / 290.09 |
| 流式 | 4.217 / 4.263 / 4.554 | 4.70 / 4.66 / 4.64 | 22.33 / 22.48 / 24.05 | 22.39 / 22.59 / 24.11 |

首次加载中位数下降 66.9%，加载后 RSS 中位数下降 91.9%，三次进程峰值中的最大值下降 91.7%。该对比包含读取、索引和发布三处改动，无法单独归因于解析器。数据只覆盖首次加载。重载要同时保留旧表和待发布的新表，内存峰值可能更高。

| 查询（微秒/次） | 整表版中位数 | 流式版中位数 | 整表版 P90 | 流式版 P90 |
| --- | ---: | ---: | ---: | ---: |
| 主键命中 | 2.623 | 1.413 | 2.836 | 1.579 |
| 复合键命中 | 3.928 | 1.833 | 4.239 | 2.322 |
| 主键未命中 | 2.454 | 1.287 | 2.634 | 1.468 |
| 分组返回 100 行 | 202.279 | 172.369 | 234.863 | 208.105 |

- [读取器](../../src/generator/angelscript/sdk_json.as)每次最多读取 64 KiB。在行间丢弃已消费的字节，保留跨块的字符串、转义、数值和 UTF-8 序列。仅根对象的 rows 数组逐行解码，临时节点保留当前行及可复用的字段槽。单例、元数据和单行内部的嵌套值仍按对象解析，超大行可能跨越多个块。
- [生成代码](../../src/generator/angelscript/json.rs)把每行写入暂存表并建索引。文件尾、表名和所有表均通过校验后才替换集合表句柄。调用方持有旧表句柄时，重载后该句柄仍指向旧表，需要从 GameData 重新取表。显式复制 GameData 保持独立副本。
- 标准虚拟机试跑时，分组复制触发循环垃圾回收，反复枚举大字典。[索引](../../src/generator/angelscript/index.rs)改用只含整数的数组保存桶、冲突链、哈希值和位置，数组按倍数预留容量。唯一索引核对候选行，分组索引核对组内首行。回归测试覆盖跨块数据、尾部错误回滚、复制隔离、扩容和不同键具有相同哈希值的情况。

## P2 标准 SDK 自动加载

在同一可见范围导出 JSON 和 `profile = "sdk"` 的脚本。生成的单个文件已内嵌[纯 AS 读取器](../../src/generator/angelscript/sdk_json.as)。宿主需注册标准字符串及数值转换、数组和文件扩展。无需 Unreal、项目 C++ 产物或额外 JSON 库。以下使用[小表工程](../../tests/fixtures/angelscript/ConfigForge.toml)的目录，运行时工作目录为工程根目录。

```angelscript
#include "Sdk/Tables.as"
int main() {
    FGameData Data;
    string Error;
    if (!Data.LoadJson("Content/Probe", Error)) { print(Error); return 1; }
    FItemsRow Item;
    if (!Data.Items.TryGetById(2001, Item)) return 2;
    print("Price = " + Item.Price);
    return 0;
}
```

- 一次调用读取全部可见表。集合检查表名、行数组和唯一键，单例直接解码对象。按 ConfigForge JSON 的标量字符串解析整数、浮点、布尔和枚举，向量和颜色分量使用 JSON 数字。缺少可选字段时对应的 Has 标志为 false。
- 任一读取或校验失败返回 false，保留上次成功的数据。Error 给出文件或表内路径，重试成功后清空。集合表流式读入，每文件最多 64 MiB、100 万个节点，根深度为 0，最大深度 64，每对象最多 4096 个键。
- 下方 asrun 命令依次运行手写原型、[生成脚本](../../tests/fixtures/angelscript/Generated.as)、[标准工程](../../tests/fixtures/angelscript/Standard.as)和[整数边界](../../tests/fixtures/angelscript/Widths.as)。覆盖重新导出、损坏输入、后续表失败时保留旧数据和重试。默认 unreal 配置仍由调用方填充行，文件绑定和打包待实机验证。

## P1 类型和查询预览

[代码生成器](../../src/generator/angelscript.rs)只需要目标可见的 Meta。用[小表工程](../../tests/fixtures/angelscript/ConfigForge.toml)的 `script` 和 `sdk` 目标分别生成 Unreal 结构体与标准 SDK 类。两者都以值语义使用记录。生成时不要求 CSV 或引擎，SDK 扩展要求见上节。

```sh
config-forge --project tests/fixtures/angelscript/ConfigForge.toml --target script --target sdk --dry-run
```

- `[targets.exports.angelscript_unreal]` 下的 `profile` 默认为 `unreal`，可选 `sdk`。多份配置同时使用时给 `type_name_prefix` 设置不同前缀。默认文件为 `GameConfig.as`。命名用 PascalCase，检测大小写、可选标志与类型冲突。doctor 的 export 范围无需引擎，SDK 工具检查仅定位 asrun。
- Unreal 配置由调用方填充 `FItemsTable.Rows`，用 `TryGetById(Id, OutRow)` 查询。复合唯一键按声明顺序传入。未命中返回 false 并重置输出，缺少可选键时跳过该行。当前线性扫描，调用方应保证唯一性。单例生成 Object，片段和可选字段配 Has 标志，向量与颜色用分量数组。自然整数按 64 位映射。
- [集成测试](../../tests/angelscript.rs)检查仅代码构建、预演、目标过滤、复合键和诊断。下方 asrun 命令还会执行[生成代码测试](../../tests/fixtures/angelscript/Generated.as)，由生成的加载器读取 JSON，验证改价、宽整数、返回副本和未命中。标准工程 client 的 SDK 类型已在本地虚拟机编译。UE 分支仍待实机验证。
- SDK 索引、分组及关联见 P3。P0 的两个暂存目录继续使用手写原型，避免混淆测试范围。

## P0 原型验证

**公共脚本已在标准虚拟机跑通，UE-AS 待验证。** [最小表](../../tests/fixtures/angelscript/ConfigForge.toml)用现有 CLI 导出 JSON。本节记录最初的手写实验。标准 AngelScript 可作为独立测试宿主，是否正式支持通用宿主仍待决定。

| 可复用部分 | 已验证的边界 |
| --- | --- |
| [公共脚本](../../tests/fixtures/angelscript/Probe.as) | 标准 SDK 直接编译原文件。行解析、十进制范围检查、重复 ID 拒绝、查询和失败后重试均通过。当前按固定字段顺序读取，只接受未转义名称和非负价格，线性查询用于小样。 |
| [查询断言](../../tests/fixtures/angelscript/Queries.as) | 标准 SDK、UE 纯脚本和 UE 原生绑定使用同一文件。验证中文名称、最大 uint32、价格 9007199254740993 和未命中清空。 |
| [标准 SDK](../../tests/fixtures/angelscript/Sdk.as) | [独立入口](../../tests/fixtures/angelscript/Standalone.as)用 SDK 文件、字符串和数组扩展直接读文件。两次导出价格 5 → 6、缺文件、修改副本、两类溢出、重复键、非法数字、错误类型和缺必填字段均已通过。 |
| [UE 纯脚本](../../tests/fixtures/angelscript/Unreal.as) | [测试入口](../../tests/fixtures/angelscript/Probe_Test.as)的路径、文件签名及 UE 对公共脚本引用语法的支持待验证。纯脚本目录无项目 C++ 文件。 |
| [原生接口](../../tests/fixtures/angelscript/ProbeBridge.h) | 在临时扩展的 C++17 shim 上用手工填充的原生行验证未绑定、宽整数、复制和宿主释放。尚未执行 UHT、[脚本调用](../../tests/fixtures/angelscript/Native.as)或实际原生 JSON 加载。 |

### 复跑

本地使用 macOS arm64、ConfigForge 0.1.0 和 [AngelScript 2.38.0 源码镜像](https://github.com/codecat/angelscript-mirror/tree/c81df254037524b18cd41a57805cfec76acd05bf/sdk/samples/asrun)的 asrun。使用带 scriptfile 和 scriptarray 的 SDK 示例程序。先准备本地 CLI，再从仓库根目录执行[测试驱动](../../tools/angelscript_probe.py)。可用 `--cli` 指定其他构建。标准测试只需前两条命令。

```sh
cargo build --locked --bin config-forge
python3 tools/agent_work.py run -- python3 tools/angelscript_probe.py --asrun /path/to/asrun
python3 tools/angelscript_probe.py --stage-ue target/probe-as
python3 tools/angelscript_probe.py --stage-native target/probe-native
```

后两条只导出到新目录，已有目录会拒绝写入。两份 Content 和 Queries.as 已逐字节核对。未来分别在两份工程中部署 Script 与 Content，将 Probe 数据目录加入打包。A 运行 Test_ConfigForgeItems。B 把 Source 文件放到已有模块中，由宿主加载数据、持有实例、绑定 UProbeBridge 并调用 CheckNativeProbe。两个工程还需单独验证打包程序读回。

## 项目如何选

| 目标 | 适用场景 | 部署内容 | 谁负责读取和索引 |
| --- | --- | --- | --- |
| A · 独立脚本 | 玩法主要写在脚本中，希望增删字段时无需重编游戏 C++ | 生成的 `.as`、同版纯脚本运行时、JSON | 脚本调用引擎已有接口读文件，在脚本内解码、校验并建索引 |
| B · C++ 绑定 | 原生模块已加载配置，脚本需要查询同一份数据 | 原有 Unreal C++ 代码和项目加载器、额外生成的反射接口、JSON | 宿主持有一份 `FGameData`，脚本调用只读接口，无需 A 的运行时 |

建议先在[标准工程](../../tests/fixtures/standard_project/ConfigForge.toml)用两个具名目标联调。分别选择 `--target client_as` 或 `--target client_cpp_as`，也能在一次构建中重复指定 `--target`。两份 JSON 分目录输出便于对照，实际部署只需所选目标的一份数据。

```toml
[[targets]]
name = "client_as"
tags = ["client"]

[[targets.exports]]
type = "angelscript_unreal"
file_name = "GameConfig"
output = "out/as/Script"

[[targets.exports]]
type = "json"
output = "out/as/Content"

[[targets]]
name = "client_cpp_as"
tags = ["client"]

[[targets.exports]]
type = "cpp_unreal"
file_name = "GameConfig"
namespace = "GameConfig"
output = "out/cpp_as/Source"

[targets.exports.cpp_unreal]
support = "containers"
api_macro = "GAMECONFIG_API"
angelscript = true

[[targets.exports]]
type = "json"
output = "out/cpp_as/Content"
```

A 已独立注册生成器。B 建议在现有任务上显式开启绑定，沿用其命名和类型信息，避免另一个任务依赖 C++ 文件先落盘。关闭绑定时保留原有文件名、字节与依赖。首版仅为 B 验证 `containers` 组合，其他组合给出配置诊断。已有 `client` 目标的项目可直接选择对应的代码任务，保留原有 JSON 任务和标签。构建两套产物用于比较时，分别在干净工程中运行，避免同名类型冲突或重复加载。

### 已核对的导出基线

在 `b8ab34f` 工作区用本地 CLI 0.1.0 和临时工程副本演练。去掉上例中尚未实现的 `angelscript_unreal` 任务和 `angelscript = true`，保留两份 JSON 任务与 B 的原生代码任务。同时选择两个目标，预演和实际导出均成功。标准工程两份输出的 10 个 JSON 文件逐字节一致，另一个实际项目的 20 个 JSON 文件也逐字节一致。单独复测标准工程现有 `client`，铁矿石价格从 5 改为 6 后，JSON 值随之更新，原生 `.h` 和 `.cpp` 内容未变。尚未执行 UE-AS 编译或打包测试。

## 开发顺序与工期

按一名熟悉 Rust、UE 和 AngelScript 的开发者估算，假定已有能构建和打包的 UE-AS 分支及可接入的 C++ 加载器。包含每阶段测试和说明，另计引擎环境准备、补建生产加载器、业务迁移和发布等待。P0 完成后按实测修订。

| 阶段 | 前置 | 人日 | 可验收的交付 |
| --- | --- | ---: | --- |
| P0 验证两条路径 | 无 | 2–3 | 固定引擎、插件提交和平台。用手写小样从打包内容读一张表，再用同一条脚本断言访问 C++ 行。分别记录通过和阻塞项。 |
| P1 定义查询与导出 | P0 的类型实验 | 2–3 | 敲定查询签名、数值范围和错误语义。接通 A 的生成器、选项、命名、产物规划、Schema、编辑器提示和 doctor。无 UE、无数据文件时可执行仅代码任务。 |
| P2 独立脚本读表 | P1 | 4–6 | 交付脚本 JSON 读取器、生成的行和单例类型、枚举、列表、结构体、可选字段及片段。全量加载后按 ID 查到价格，坏数据可定位和重试。移除生成的 C++ 后仍能运行。 |
| P3 独立脚本试用 | P2 | 3–4 | 补齐复合唯一键、普通分组和基础正向关联。用实际生成物完成下文查询、改价、负例、PIE 和打包读回。A 可单独交付试用。 |
| P4 生成 C++ 绑定 | P0 的 B 原型、P1 的查询约定 | 4–6 | 在现有 C++ 生成器上增加开关和反射文件，完成 UHT、编译、脚本自动绑定与实例接入。宿主只加载一次，禁用 A 仍能查表。 |
| P5 对照两条路径 | P3、P4 | 2–3 | 用同一批 JSON、同一组脚本断言核对结果。覆盖宿主销毁、实例替换、旧工程回归及 B 的打包读回。 |
| P6 分发与回归 | P5 | 3–5 | 提供两份最小示例、运行时包、双语接入和升级说明。在干净工程复验导出、部署、打包、回退，记录加载和查询开销。 |

**A 试用累计 11–16 人日，B 接入和对照再加 6–9 人日，含分发共 20–30 人日。** 开发顺序优先 A。P1 确定接口后，B 可独立推进。某条路径验证受阻时，另一条单独记录结果和交付范围。

## P0 先排除的风险

1. **脚本能否独立从包内读表。** [安装说明](https://angelscript.hazelight.se/getting-started/installation/)要求配套引擎源码。按[公开 API 索引](https://angelscript.hazelight.se/api/menu/classes.js)先核对目标分支的 `FFileHelper`、`FJsonObject`、`FJsonValue` 绑定。在 PIE 和打包程序中分别读取含中文、数组、缺失字段的 JSON，测试缺文件与错误类型。记录实际可调用的签名和资源打包规则。若缺 JSON 解析接口，评估纯脚本解析器。若只能由宿主传入文本，单列为“内存解析已验证”，继续解决包内读取，不能把调用项目 C++ 加载器算作 A 通过。
2. **脚本拿到什么值。** 用[脚本结构体与引用](https://angelscript.hazelight.se/scripting/structs-refs/)验证候选调用 `Data.TryGetItemsById(Id, OutItem)`。两条路径允许不同的加载入口。查询返回命中标志和行副本，未命中清空输出，修改副本不影响下次读取。缺失通过存在标志表达，分别验证缺失、零、false 和空列表。先测 `uint32` 键、64 位整数、数组和结构体的完整往返，再定两边共同可表示的类型。
3. **C++ 如何暴露给脚本。** 按[自动绑定规则](https://angelscript.hazelight.se/cpp-bindings/automatic-bindings/)试验独立的全局反射类型、脚本可调函数和只读字段。现有 [Blueprint 选项](../../src/generator/cpp_unreal/mod.rs)禁止 namespace，[字段生成](../../src/generator/cpp_unreal/types.rs)只为必填字段生成反射属性。B 应保留原生命名空间，单独给反射类型加前缀，验证脚本可见名称、无符号数和可选片段。宿主显式提供实例，接口只在调用期间访问有效数据，禁止跨重载持有行指针。

## 共用的验收用例

- **真实查询。** 以[任务 5001](../../tests/fixtures/standard_project/data/quests.csv)的第一笔消耗查到[铁矿石 2001](../../tests/fixtures/standard_project/data/materials.csv)，断言价格 5、堆叠上限 999、品质 ID 2。再验证复合键、分组、单例、未命中、可选关联和无片段的行。A 与 B 复用相同的查询断言，只替换准备数据的代码。
- **只改数值。** 在临时副本把价格改为 6，重新导出。核对两边各自的生成代码保持不变，重新加载后返回 6。增加字段另测重新生成和编译。首版不承诺进程内热更新。
- **读错数据。** 集合读 `rows`，单例读根对象。按[现有载荷](../../src/data_artifact/payload.rs)处理字符串形式的整数和布尔值。用[整数夹具](../../tests/fixtures/integer_widths/)覆盖 2³²−1、2⁵³±1、64 位边界和越界。检查 [C++ 读取代码](../../src/generator/cpp_unreal/reader.rs)的窄化与字符串转换。无法无损表达时明确拒绝，禁止静默截断。坏枚举、缺必填字段和重复唯一键须报告表与字段或键，加载失败不发布半套数据。
- **目标隔离。** 同样的标签与输入应生成相同 JSON。验证仅服务端可见的表和字段不会出现在客户端数据、脚本类型或绑定中。通用 CI 使用仓库夹具。实际项目再用同批客户端配置验证道具、片段和复合键，无需在 ConfigForge 引入游戏仓依赖。

## 分层验证与上线

- **通用 CI**　按[生成器接入流程](../Implementation/09h-codegen-generator-api-and-tests.md)复用目标过滤后的 CodeModel 和 ArtifactSink，检查 `--dry-run`、双目标并行、命名与路径冲突、失败保留旧产物和关闭绑定后的回归。运行 `cargo fmt --check`、`cargo test`、`cargo lint` 和文档检查。各目标通过后再同步对应的能力矩阵、标准工程、示例目录和运行时说明。
- **引擎 CI**　用 [AngelScript 自动化测试](https://angelscript.hazelight.se/scripting/script-tests/)跑同一组查询，检查测试发现数量、断言和退出状态。另做真实打包读回。若启用[预编译缓存](https://angelscript.hazelight.se/cpp-bindings/precompiled-data/)，用匹配的程序生成并验证。普通 C++ shim 只验证生成形态，无法覆盖 UHT、绑定或包内读取。
- **接入与取舍**　先在小表和十万行样本上记录冷加载、峰值内存、单键与分组查询的 P50/P90，B 单列跨语言复制成本。项目发布脚本需按选择同步脚本目录或原生模块、内容目录及清单，保留手写文件，成组回滚。bin、MessagePack、按表加载、高级索引和标准 AngelScript 宿主另行评估。
