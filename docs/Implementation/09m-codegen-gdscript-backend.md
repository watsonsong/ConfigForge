# 09m. Godot GDScript 后端

[产品范围](../Design/README.md#godot-gdscript) · [开发顺序与验收](../Tech/gdscript-plan.md) · [新增语言接口](09h-codegen-generator-api-and-tests.md) · [Reader 契约](09a-codegen-runtime-reader-contract.md)

当前状态为 Partial。[生成器](../../src/generator/gdscript.rs)生成行、结构、片段、表和 GameData，使用[脚本 Runtime](../../runtime/gdscript/) 的 layout 驱动读取。该接口是 GDScript 专用子集。可通过[生成器策略](../Design/03-configuration.md#生成器策略)选择可空字段、枚举名称和原始分量字典。默认枚举以整数序号和名称数组表示，缺失字段检查 present，表 rows 保留导出顺序，精确查询和分组基于 Dictionary。缺失的可选索引键不参与建表，显式零值正常索引。可选外键缺失时返回 null，列表关联返回空数组。生成器保留数据字段原名，脚本保留字默认追加下划线，拒绝自定义命名和全局翻译模式。行与索引可变，调用方应只读使用。尚未覆盖完整的跨语言 cursor 接口、结构体内部关联、增强索引和自定义资源加载。

## 接入示例

以下为项目片段。假定配置文件和 `project.godot` 同目录，表和数据源已声明。用同一 target 保证代码和数据可见性一致。实际项目也可以在独立目录生成，构建时只复制选定产物。

```toml
[[targets]]
name = "godot_client"
tags = ["client"]

[[targets.exports]]
type = "gdscript"
output = "generated/config"
file_name = "game_config"

[targets.exports.gdscript]
unsigned_64_policy = "string" # 或 "int"

[[targets.exports]]
type = "json"
output = "data/debug"

[[targets.exports]]
type = "bin"
output = "data/shipping"
```

生成单文件 `game_config.gd`，用 `preload` 引用。内部类用于隔离类型名，避免两个配置模块同时注册相同的全局 `class_name`。标准 Runtime 从发行包复制到 `res://addons/config_forge/`，入口脚本只依赖实际选择的读取器。无需启用编辑器插件或 Autoload。

```gdscript
const Config = preload("res://generated/config/game_config.gd")
const JsonLoader = preload("res://addons/config_forge/loader.gd")

func read_price() -> int:
    var result = Config.GameData.load_all(JsonLoader.new("res://data/debug"))
    if not result.ok:
        push_error(result.error.message)
        return -1
    var data: Config.GameData = result.value
    var item = data.items.get_by_id(2001)
    return item.price if item != null else -1
```

将 loader 换成`JsonLoader.new("res://data/shipping", true)`，同一查询仍应返回 5。两个格式共用一个 loader 脚本。开发者自行决定错误的业务处理方式，示例中的 −1 仅为界面示意。

## 设计目标与差距

下文保留设计目标。实际能力以上方状态和[引擎测试](../../tests/fixtures/godot/check.gd)为准。

### 工具与生成器

1. 在 [generator](../../src/generator/) 下新增 gdscript 模块。实现 `ArtifactGenerator` 和 `CodeGenerator`，在[注册表](../../src/generator/registry.rs)声明 `gdscript` 和 `meta_only()`。复用 [CodeExportTarget 和选项](../../src/code_artifact/mod.rs)，补语言识别、默认值、诊断和语言选项校验。首版只开放已落实的通用文件名、命名与排版等选项，拒绝无效扩展名、越界路径、其他语言选项及未实现的模式。
2. 复用 [CodeModel](../../src/code_artifact/ir.rs) 构造目标视图和 [schema revision](../../src/runtime_contract.rs)。分离符号校验、类型渲染、读表、索引、关联和 facade。复用 [writer](../../src/code_artifact/output.rs) 和 ArtifactSink，规划与写出共用相对路径函数。保持[单向依赖](01-module-outline.md)，build 无需了解 GDScript 语法。
3. 类型默认 PascalCase，字段及方法 snake_case，常量和枚举值 SCREAMING_SNAKE_CASE。先转换再检查关键字、内建类及继承成员、同名字段、查询方法和内部类型冲突。报告原始名和最终名。统一处理引号、反斜杠、控制字符、换行注释和 Unicode。用真实脚本解析覆盖两个模块共存、前向类型和大文件。若单文件触及引擎限制，先验证按表拆分的依赖图再改变输出契约。
4. 代码只依赖约定的 loader/reader 方法，标准脚本提供可替换实现。生成文件记录 reader contract 1.0、要求范围 ^1.0 和每表 revision。按[适配器约定](09e-codegen-runtime-adapters.md)记录实现版本、支持范围、backend、支持级别和分发模式。打开数据前拒绝不兼容的接口版本。

## 映射策略

每个导出任务单独配置 `unsigned_64_policy`，只影响 uint 和 uint64。默认 string 保留全值域，int 生成原生整数，超过 9223372036854775807 时读取失败并定位字段。列表、查询参数、键与关联统一采用所选类型。禁止逐值回退、截断和回绕。未知策略在生成时拒绝。切换策略需要重新生成调用接口，底层文件格式不变。其他类型遇到类似差异时按具体类型定义独立策略，注明默认值、范围和错误行为。

## 值和类型

| Meta | 建议的 GDScript 表示与检查 |
| --- | --- |
| `int`、`int32`、`uint32`、`int64` | 读为 `int`，逐类型校验符号和上下界。bin 的自然 int 遵循已有安全整数限制。十进制字符串先校验完整词法和范围再转换，包括 −2⁶³。拒绝不安全的浮点转整数。 |
| `uint`、`uint64` | 默认使用规范十进制 `String`，覆盖 0 到 2⁶⁴−1。标量、默认值、列表、索引和外键用同一规则，禁止根据数值大小切换类型。比较大小时按位数再按数字串比较。 |
| `float`、`bool`、`string` | 有限浮点、按契约解析的布尔、UTF-8 字符串。禁止用非空字符串的真假性解析 `"0"`。 |
| `text`、`asset` | 保留原文和逻辑路径。示例在展示层按 POT 的上下文翻译，按需加载资源。首版不在读表时隐式翻译或加载资源。 |
| enum、struct、fragment、list | 生成具名枚举、RefCounted 类型、可空片段和可表达的 `Array[T]`。嵌套容器使用包装类型或显式校验元素的普通容器，禁止输出非法的嵌套类型声明。 |
| optional | 对象允许 null。值类型用存在标记和有类型的访问器，未设置时不把 0、false 或空串当缺失。有默认值时以现有解析和导出结果为准。 |
| color、vector | 依现有分量顺序构造 `Color`、`Vector2/3/4` 和 `Vector2i/3i/4i`。整数分量先验整和有符号 32 位边界。标准引擎浮点分量按精度容差验收，标量与键另作精确验证。 |

依据为 Godot 的 [int](https://docs.godotengine.org/en/4.7/classes/class_int.html)、[静态类型](https://docs.godotengine.org/en/4.7/tutorials/scripting/gdscript/static_typing.html)和[整数向量](https://docs.godotengine.org/en/4.7/classes/class_vector3i.html)。[整数样例](../../tests/fixtures/integer_widths/)包括最大 uint64 和最小 int64。首次实现时用样例锁定公共类型，任何缩小值域的改动都需重新评审。

## Runtime 和数据一致性

在 runtime 下增设 gdscript 目录，分 core、文件 loader、JSON 和 bin reader，作为可复制源码分发。解析顺序来自 [ReaderShapePlan](../../src/code_artifact/reader_plan.rs)。同一生成 parser 调用 record 边界、必填和可选字段、列表、下标、枚举与标量操作，最后检查消费完成。表行数与列表长度独立。每次调用都可检查失败，首错终止当前表。

- **文件**。生成代码只传逻辑表名。loader 校验名称，拒绝绝对路径、路径穿越和嵌入协议，用选定根目录和格式映射文件。默认通过 FileAccess 从 `res://` 读原始数据，也可注入内存 loader。对文件大小、长度、深度和元素数按共享契约设限，在分配或遍历前检查，关闭文件并释放每表 reader。
- **JSON**。按[现有输出](../../src/data_artifact/named.rs)读取集合的 `meta.name` 与 `rows`，单例读取根对象字段。处理缺失、null、嵌套字段、枚举名和兼容标量。完整整数优先读原始十进制字符串。用合规样例验证 Godot JSON 对数字和非法输入的行为，无法保证的格式能力标为 limited。JSON 不新增二进制 revision 保证。
- **bin**。对照[编码器](../../src/generator/binary/encoder.rs)和[格式说明](13-runtime-binary-format-detail-design.md)，校验 CFGB、版本、16 字节头和小端 revision。revision 直接比较 8 个字节，覆盖最高位为 1 的情况。按布局消费可选位图、片段、ULEB128、ZigZag、有限 f64、布尔、UTF-8、枚举序号及列表。`uint/int64/uint64` 按现有长度前缀十进制字节读取。拒绝越界、截断、溢出、无效编码和尾随数据。
- **失败**。加载返回带 ok、value、error 的结果。错误携带 [CF_RT_*](09a-codegen-runtime-reader-contract.md)、逻辑表名、路径、行号、字段或元素下标，bin 增加字节位置。区分文件缺失、解码失败、类型错误、版本不符和正常查询未命中。禁止只打印错误、依赖调试断言或发布半张表。

## 加载、查询和生命周期

同步 `GameData.load_all` 按[加载计划](../../src/code_artifact/loading_plan.rs)先在局部完成所有表和单例，成功才返回，随后释放 loader。LazyGameData 保留 loader，首次访问解码并建索引，全表校验成功后缓存。失败可重试，预加载遇错停止并保留已成功的表。关联访问按需加载目标表，批量链接前先预加载。

采用[索引矩阵](../Design/04a-index.md#跨语言索引能力矩阵)中 TypeScript 的基础查询范围。主键及唯一索引未命中返回 null，非唯一索引未命中返回空数组。复合键用分层字典或带类型和长度的编码，避免简单拼接冲突。按 `preserve_source_order` 开放源序访问。集合 API 防止外部直接修改内部索引，文档说明行对象的可变性。

有序声明先提供精确查找，排序和权重声明只提供有键分组。跳过区间、倒排和带条件的索引，在能力矩阵与生成说明中列明，严禁把过滤索引变成无条件查询。验证基础正向单列、复合及标量列表外键，遵循目标可见性、缺省和缺失规则。优先由 facade 持有表并按键查找，避免行间强引用环导致 [RefCounted 泄漏](https://docs.godotengine.org/en/4.7/classes/class_refcounted.html)。反向关系、范围查询和抽样另行评估。
