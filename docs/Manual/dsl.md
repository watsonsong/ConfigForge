# ConfigForge DSL 语法参考

CFS 是 ConfigForge DSL 的文件格式。第一次使用请打开[完整铁剑工程](README.md#用-cfs-导出一把铁剑)。下面的片段按所在位置查阅，不能逐段当成完整工程执行。

## 文件、值与作用域

- 入口用 `--project ConfigForge.cfs` 指定。用 `import "types.cfs";` 引入相对当前文件的声明。使用类型的文件需要直接导入定义，不能只在上层入口导入。
- 名称以字母或下划线开头，后续可含数字。属性为 `key = value;`，声明块结束后不加分号。普通注释用 `//`，声明上方连续的 `///` 会成为描述。
- 路径、工作表名和字符串使用双引号与 JSON 转义。值还可用裸名称、布尔值、整数、有限浮点数、列表和键值对象。例如 `tags = [client];` 和 `search_paths = [{ name = game, root = "art" }];`。嵌套分隔符最多 48 层。
- `project` 设置工程名称和输入目录。`defaults` 只影响本文件，显式设置优先。项目属性、资源与生成器选项查[参数表](parameters.md)。

## 读取 CSV 与工作簿

```cfs
defaults {
    csv(data_start_row = 2);
}
```

CSV 第一行是列名、第二行立即有数据时使用上面的设置。若第二行是说明，数据起点改成 3。若工作簿第 6 行是列名，改用 `defaults { xlsx(header_row = 6, data_start_row = 7); }`。同一个 defaults 块只能设置一种数据源。导出成功后核对行数，避免跳过首条记录。

| 表内写法 | 用途 |
| --- | --- |
| `source csv("items.csv");` | 从输入目录读取道具 |
| `source xlsx("Items.xlsx", "Weapons");` | 第二个位置参数是工作表名，不能在这里写行号选项 |
| `override_source csv("local.csv");` | 添加覆盖源，按[覆盖规则](../Design/04-meta-model.md)处理 |
| `source csv("swords.csv") with [weapon];` | 选择该来源启用的片段 |

## 类型与字段

```cfs
enum Rarity { Common, Rare }
struct Stats {
    @range(1, 99) attack: u32;
    @required(false) defense: u32 = 0;
}
```

字段先写文档注释和注解，再写名称、冒号、类型和可选默认值，末尾加分号。用 `rarity: Rarity;` 引用枚举，`stats: Stats;` 复用结构，`ids: list<u32>;` 表示列表。空值、空列表和数字 0 的语义不同，默认值不会纠正越界值。

| 需求 | 写法 | 注意 |
| --- | --- | --- |
| 自然整数 | `int`、`uint` | 需要固定宽度时使用显式位数 |
| 编号、计数 | `u32`、`u64` | 负数要改用有符号类型 |
| 有符号值、比例、开关 | `i32`、`i64`、`float`、`bool` | 先核对目标语言表示范围 |
| 普通字符串、翻译、资源 | `string`、`text`、`asset` | 资源字段可加 `@asset_kind(Icon)`，配套声明 `assets` 和 `asset_kind Icon` |
| 引擎值 | `color`、`vector2`、`vector3`、`vector4` | 整数向量使用 `vector2_int`、`vector3_int`、`vector4_int`。见[引擎类型映射](../Design/13-engine-mappings.md) |

**升级旧 CFS 文件。** 将 `int32`、`uint32`、`int64`、`uint64` 改为 `i32`、`u32`、`i64`、`u64`，将 `T[]` 改为 `list<T>`。例如 `ids: uint32[] @required(true);` 改为 `@required(true) ids: list<u32>;`。保留注解顺序和默认值，列表元素可以是枚举或结构，不能直接嵌套列表。以上写法仅适用于 CFS 的类型位置。TOML、YAML、字段路径、表格数据和字符串原样保留。先用配套 CLI 加 `--dry-run` 检查工程。

## 表、片段与索引

多行数据用 `collection`，全局单条配置用 `object`，通用 `table` 可显式指定种类。下例放在工程中，需先声明 items 表并准备对应的 CSV。

```cfs
collection drops {
    source csv("drops.csv");
    pool_id: u32;
    entry_id: u32;
    @ref(items) item_id: u32;
    @required(true) weight: u32;
    primary unique index by_entry(pool_id, entry_id);
    index by_pool(pool_id) { kind = weighted; weight = "weight"; }
}
```

同一池内不能重复使用条目号，不同池可以。抽取时用池号分组，权重必须来自必填整数字段。`primary` 写在 `unique` 前。索引按[查询需求](index-cookbook.md)选择，再核对[各语言支持范围](../Design/04a-index.md)。

材料与武器共用编号但字段不同，可用 `polymorphic collection`。内联片段写作 `fragment weapon { attack: u32; }`，复用已定义结构写作 `fragment weapon: Stats;`。只选一种声明。见[多来源与片段示例](../Design/03-configuration.md#configforge-dsl)。

## 注解与业务规则

注解只放在字段名前，多个注解按书写顺序执行。以下各行独立使用，避免给同一字段重复声明同类规则。

| 写法 | 检查或投影 |
| --- | --- |
| `@range(1, 99)` | 含上下界 |
| `@length(min = 1, when_any = [client])` | 对命中标签的目标检查长度 |
| `@required(false)` | 允许缺值 |
| `@export_any(client)` | 只在匹配标签时导出 |
| `@ref(items)` | 检查当前目标可见的道具引用 |
| `@validate(range(min = 1, max = 99))` | 按参数名写字段校验器 |

表级规则可用 `validate`，也可放进 `rules`。下面假设存在同名片段与整数字段。

```cfs
rules {
    weapon requires stats;
    weapon excludes stack;
    stats.attack + stats.defense <= 999;
}
```

片段依赖与互斥可接逗号分隔的片段。字段之间可比较大小。整数运算仅支持和、积、积再加一个字段，用 `<=` 或 `>=` 比较整数常量。不能执行任意函数或脚本。更多示例见[规则边界](../Design/03-configuration.md#规则边界)和[校验配方](../Design/09b-validator-recipes.md)。

## 选择目标并导出

```cfs
target client {
    tags = [client];
    export json { output = "out/client"; }
}
```

将铁剑示例中的目标块替换为上面的定义。命令参数 `--target client` 选择目标，`tags` 控制可见数据，二者分工不同。输出变为 `sword/out/client/items.json`。若引用只在一端失败，先查[目标过滤](../Design/05-data-validation.md)，再查[导出参数](../Design/06-export-cli.md)。配置编辑与预检见[VS Code 排错](first-project.md#在-vs-code-中修复一处数据错误)。
