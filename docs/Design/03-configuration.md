# 03. 配置文件设计

## 文件导入与可见性

配置按文件显式导入。每个文件可以引用自己的声明和直接导入文件的声明。根文件同时加载两个片段，两个片段也必须自行声明依赖。没有全局可见开关。允许相互导入和自导入，同一规范路径只读取一次。文件环不会放宽内联类型递归或数据校验规则。

类型、表和资源类型按声明文件检查直接可见性。资源搜索路径属于项目设置，合并后按项目校验。配置对象必须用具名属性表示，禁止用字段位置数组替代。CFS 的参数键可以写成标识符或双引号字符串，含点号的字符串作为一个完整的键处理。

项目构建、doctor、snapshot 和 refs 均可添加 `--restrict-imports`。启用后只接受相对导入，解析符号链接后的文件必须位于入口文件目录内。模块可以使用 `../` 回到该目录。该选项只限制模块导入，数据源和导出目录仍遵守各自的路径规则。普通项目默认允许跨目录导入。可用 `config-forge frontends --json` 查询已注册的格式标识和扩展名。

同一组命令还支持两项独立策略。

- `--isolate-inputs` 包含 `--restrict-imports`。每个模块声明的 `project.input`、`assets.root` 和 `assets.search_paths[].root` 必须为相对路径，并指向入口目录内已存在的目录。路径相对于声明文件，合并前逐项检查，包括被覆盖的设置。拒绝符号链接重定向。调用者应提供无链接、独立的输入副本。
- 入口和所有导入只接受已注册的后缀。无后缀、未注册后缀和语法错误都会中止加载。

`config-forge inputs --project ConfigForge.toml --isolate-inputs --json` 返回模块路径 modules 和各模块声明的数据与资源目录 roots，包含被覆盖的声明，不读取工作簿。GameConfig 据此复制和监听输入，构建和评审快照均使用默认严格格式和输入隔离。历史基线和当前项目分别复制，缺失的历史数据必须报错。

举例，入口按以下顺序声明模块。

```toml
imports = ["Meta/Items.toml", "Meta/Avatar.toml", "Meta/Inventory.toml"]
```

Items 引用 Inventory 的表，在 Items.toml 的第一个表头前写 `imports = ["Inventory.toml"]`。Avatar 只导入 Items 时可以使用 Items 的类型，但若自己写出 Inventory 的表名，仍需直接导入 Inventory。相对路径从声明所在文件的目录解析。缺少直接导入时，诊断列出引用、定义和建议路径。

**声明顺序**由入口清单决定。上例依次发布 Items、Avatar、Inventory 的声明。只靠嵌套导入发现的文件按广度优先首次出现顺序追加，根文件自身声明最后加入。各文件内保留声明顺序。项目设置、资源搜索路径和目标继续按深度优先完成顺序合并。迁移时建议保留完整入口清单，逐一补齐各片段依赖，再比较代码、数据和文档。

## 领域 YAML

默认入口仍为 ConfigForge.toml。用 `config-forge --project ConfigForge.yaml --all-targets` 指定 YAML 根。每个文件按自身后缀选择 TOML、YAML（.yaml 或 .yml）或 DSL（.cfs），允许跨格式互引。以下为引用 TOML 类型的 YAML 片段。

```yaml
imports: [Attributes.toml]
defaults: {required: true}
structs:
  Reward:
    fields:
      amount: {type: uint32, range: [1, 4294967295]}
      attributes: CombatAttributes
      note: {type: string, required: false}
```

- 用有序名称映射声明 enums、枚举 values、structs、tables、asset_kinds、targets、fields、fragments 和 indexes。名称写在键上，不能再填 name。无附加信息的枚举可直接写作 `State: [Ready, Busy]`，带说明时使用 values 名称映射。字段和类型化片段可直接写类型字符串。其余列表如 sources、foreign_keys 和 exports 沿用原结构，保留列表内的显式名称。
- defaults.required 仅作用于本文件字段，默认 false，显式字段值优先。defaults.source 可为 source、sources、override_sources 指定 provider、header_row 和 data_start_row，单个数据源可覆盖。导入不会传播默认值。项目设置、生成器和扩展参数沿用原配置结构。
- 字段 `range: [1, 100]` 展开为 range 校验的 min 和 max，`ref: items` 展开为 foreign_key 校验的 target_table。带参数可写 `ref: {table: items, excludes: [equipment]}`。length 对应 string_length。字段 export_any 对应 export_when.any，length 和 ref 内的 when_any 对应校验的 export_when.any。简写与其他校验按书写顺序生效，同类简写和完整约束冲突时报错。表级 rules 支持完整校验及下列简写，与表级 validators 互斥。

```yaml
rules:
  - {fragment: weapon, requires: [equipment]}
  - compare: [affix.min_value, "<=", affix.max_value]
  - product: [upgrade.max_level, upgrade.durability_per_level]
    add: equipment.max_durability
    max: 4294967295
  - {sum: [equipment.max_durability, affix.max_value], max: 4294967295}
```

fragment 对应 fragment_presence，compare 按左字段、运算符、右字段展开。product 和 sum 对应 arithmetic，add 指定额外的加数字段。

- 只接受一个文档，嵌套最多 64 层。拒绝重复键、合并键、锚点、别名、标签、空值、隐式日期及非有限浮点数。省略可选属性，空字符串写作 `""`。布尔值使用 true 和 false，十进制整数受有符号 64 位范围限制。日期、数字形文本和含方括号的列表类型建议加引号。
- 用 `config-forge schema yaml-project` 获取项目及片段的编辑器 Schema，用 `config-forge schema yaml-meta` 获取独立 Meta 的 Schema。仓库包含[项目 Schema](../../schemas/configforge-yaml-project.schema.json)与[独立 Meta Schema](../../schemas/configforge-yaml-meta.schema.json)。源码顺序、符号可见性和跨文件约束由加载器验证。

## ConfigForge DSL

以 `.cfs` 为后缀。默认入口仍是 ConfigForge.toml。使用 `config-forge --project ConfigForge.cfs --all-targets` 显式指定入口。TOML、YAML 和 CFS 可互相导入。导入顺序、可见性和输出路径遵守上文的公共规则。

```cfs
import "Meta/Attributes.yaml";
import "Meta/Inventory.toml";
import "Meta/Items.cfs";

project {
    name = "GameConfig";
    input = "Data";
}
target server {
    tags = [server];
    export json { output = "Out/server/data"; }
    export rust {
        output = "Out/server";
        file_name = "tables";
        rust = { runtime_interface = "external", embedded_json_dir = "data" };
    }
}
```

独立 Meta 片段可以使用 import、defaults 和业务声明。下面是 Items.cfs 的节选。即使入口也导入了 Attributes.yaml，当前文件仍需显式导入才能引用 CombatAttributes。

```cfs
import "Attributes.yaml";
import "Inventory.toml";

defaults {
    required = true;
    xlsx(header_row = 6, data_start_row = 7);
}
enum UsableEffect { Recovery, FrostTrap, WeakFrostTrap, FireBottle }

polymorphic collection items {
    source xlsx("Items/Weapons.xlsm", "Weapons") with [weapon, attributes];

    /// 道具唯一编号
    @range(1, 4294967295) item_id: u32;
    primary unique index by_id(item_id);

    fragment attributes: CombatAttributes;
    fragment weapon {
        @ref(weapon_types)
        weapon_type_id: u32;
    }
    rules { weapon requires attributes; }
}
```

### 声明与参数

| 语法 | 语义 |
| --- | --- |
| `import "path";` | 相对当前文件，必须带扩展名才能选择 YAML 或 DSL 前端 |
| `project { … }`、`assets { … }`、`asset_kind Texture { … }` | 属性名沿用配置模型。设置写作 `key = value;` |
| `enum Mode { Ready, Busy }`、`struct Stats { hp: int; }` | 保留声明顺序。普通注释用 //，声明上方的连续 /// 合成多行 desc |
| `collection items`、`object settings`、`table items` | 前两者指定 kind，table 可显式赋值。polymorphic 可修饰 collection |
| `source csv("items.csv");`、`override_source xlsx("local.xlsx", "Rows");` | 追加到 sources 或 override_sources。完整参数可通过 sources 或 override_sources 列表赋值 |
| `@required(false) score: int = 0;` | 列表用 `list<T>`。文件 defaults 只影响本文件，显式值优先 |
| `@export_any(client)`、`@length(min = 1, when_any = [client])`、`@ref(items, excludes = [equipment])` | 注解只放在字段名前。字段其它参数可用同名注解传单个值 |
| `@validate(range(min = 0, max = 9))` | 完整字段校验，按书写顺序展开。与同类简写冲突时报告两处位置 |
| `primary unique index by_id(item_id);` | 设置 primary_index、primary 和 unique。高级索引可写 `index by_pool(pool) { kind = weighted; weight = "weight"; }` |
| `validate custom(threshold = 7);` | 表级通用校验，支持扩展参数。也可放入 rules 块，与简写混排 |

语句以分号结束，声明块结束后无需分号。字符串使用双引号及 JSON 转义。标识符以字母或下划线开头，后续可包含数字。值可为布尔、十进制有符号 64 位整数、有限浮点数、字符串、裸名称、列表或键值对象。嵌套分隔符最多 48 层。键值对象支持 `=` 或 `:`。生成器选项和自定义校验参数保留嵌套结构。

### 规则边界

```cfs
rules {
    equipment excludes stack;
    upgrade requires equipment;
    affix.min_value <= affix.max_value;
    upgrade.max_level * upgrade.durability_per_level
        + equipment.max_durability <= 4294967295;
    equipment.max_durability + affix.max_value <= 4294967295;
}
```

requires 和 excludes 可接逗号分隔的片段列表。比较两侧均为字段路径。算术只接受多个整数字段之和、多个整数字段之积或乘积再加一个字段，使用 <= 或 >= 与整数常量比较。通过已有 arithmetic 校验器执行。括号、任意混合运算、脚本和函数求值不可用。更复杂的已有规则使用通用 validate 或完整 validators 属性。语法和位置回归见 [CFS 测试](../../tests/cfs.rs)。

## 文档导航

- [3.1 配置层次](#31-配置层次)
- [3.2 Project Config](#32-project-config)
- [3.3 Meta 文件](#33-meta-文件)
- [3.4 Source Declaration](#34-source-declaration)
- [3.5 Target Config](#35-target-config)
- [3.6 Target Tags 与导出条件配置](#36-target-tags-与导出条件配置)
- [3.7 Row Export Policy 配置](#37-row-export-policy-配置)
- [3.8 Field 基础配置](#38-field-基础配置)
- [3.9 TOML 编辑器配置](#39-toml-编辑器配置)

## 3.1 配置层次

ConfigForge 推荐使用以下配置层次：

```text
Project Config
  -> Imports
  -> Meta Files
      -> Tables / Fields / Indexes / Validators
  -> Target Config
      -> Data Export
      -> Code Generation
  -> CLI Overrides
```

可以把所有内容写在一个文件中，也可以按工程规模拆分为多个文件。大项目推荐拆分：

```text
ConfigForge.toml
meta/
  characters.toml
  items.toml
  misc.toml
data/
  classes.csv
  class_levels.csv
  materials.csv
  weapons.csv
  armors.csv
  game_rules.csv
```

拆分时使用 Project Config 顶层 `imports` 统一导入其他工程配置片段。被导入的文件与根配置使用同一套格式：可以直接声明 `[[enums]]`、`[[structs]]`、`[[tables]]`、`[[asset_kinds]]`、`[[targets]]`，也可以继续声明 `imports`。不再需要单独的 `meta = [...]` 列表；所有导入片段中的 Meta 定义和 target 定义最终合并为一次构建使用的工程配置。标准参考游戏 fixture 采用 `ConfigForge.toml` 作为总控入口，按 `meta/common.toml`、`meta/characters.toml`、`meta/items.toml`、`meta/misc.toml` 拆分公共规则、角色、道具、杂项定义，并在总控文件中声明 client/server 构建 target。

## 3.2 Project Config

Project Config 定义工程元信息、Meta 定义和可构建的 targets。CLI 只接收 Project Config 路径和 target 名称；Data 输入、runtime data 输出、代码生成语言和代码输出目录都由 target 配置决定。

Project / Meta 的封闭配置结构严格拒绝未知字段，包括导入片段、source、field、index、foreign key、asset policy 与 target 条件。`requird = true` 等拼写错误会产生带文件 / 行列的解析诊断。export task 的动态选项由当前 generator 解释：codegen 只接受共用选项及当前语言的 canonical 配置表（例如 `type = "typescript"` 配 `typescript = {...}`），未知外层键和语言子键均报错；JSON / MessagePack / bin 当前没有专属 option，额外键会报错。POT / Lua / Asset Manifest 支持原有 flat 或 nested options，但不能混用两种形式而静默忽略其中一部分。validator 的 `params` 保留动态扩展，由注册 factory 检查；不把扩展参数当作 Project 未知字段。导出类型只接受注册表中的正式 ID。

示例：

```toml
imports = [
  "meta/common.toml",
  "meta/items.toml",
  "meta/quests.toml",
  "targets/client.toml",
]

[project]
name = "game_config"
input = "Data"
desc = "Game config export project."
copyright = "Copyright 2026 Example Studio. All rights reserved."

[[targets]]
name = "client"

[[targets.exports]]
output = "Generated/Data"
type = "json"

[[targets.exports]]
type = "cpp"
output = "Generated/Cpp"
namespace = "game::config"

[[targets.exports]]
type = "typescript"
output = "Generated/TypeScript"
```

要求：

- `project.name` 必须稳定。
- `project.copyright` 可选；用于生成代码、schema、manifest 或其他文本产物的文件头。
- `imports` 属于 Project Config 顶层，用于导入其他 Project Config 片段，可递归导入；重复导入同一文件只加载一次。
- Meta 定义直接使用 `[[enums]]`、`[[structs]]`、`[[tables]]` 写在任意 Project Config 片段中；构建前会合并所有导入片段中的 Meta 定义。
- `targets` 可以直接内联在根 Project Config 中，也可以放在被 `imports` 引入的配置片段中；每个 target 描述一次完整构建。
- 每个配置片段中的相对路径都相对该片段自身所在目录解析。
- 推荐由根 `ConfigForge.toml` 充当总控文件：集中声明工程元信息、meta fragment 引用和常用构建 target；领域 meta 文件只描述领域 schema，避免一个超大的 `meta.toml` 同时承担所有职责。

要求：

- CLI 不提供 `--meta`、`--data`、`--out`、`validate/export` 子命令等重复入口。
- 构建时根据 export task 对应 generator 的 requirements 自动判断是否需要 Data：只包含 MetaOnly generator 的 target 只加载 Meta；包含 MetaAndData generator 的 target 使用 `project.input` 加载 Data。

## 3.3 Meta 文件

Meta 片段可声明顶层 `imports` 和数据逻辑结构，可以被 Project Config 顶层 `imports` 直接导入。多个 Meta 片段中的 `enums`、`structs`、`tables` 会与 target 片段一起按统一 Project Config 格式合并。

TOML 示例：

```toml
[[tables]]
name = "items"
kind = "collection"
desc = "所有可获得物品的基础配置。"
sources = [{ provider = "csv", path = "items.csv" }]
primary_index = "by_id"

[[tables.fields]]
name = "id"
type = "int"
required = true
desc = "物品唯一 ID。"

[[tables.fields]]
name = "name"
type = "text"
required = true
desc = "物品展示名称。"

[[tables.indexes]]
name = "by_id"
fields = ["id"]
unique = true
primary = true
```

上例使用 TOML，另支持 YAML 和 CFS。XML 示例和命名映射草案不属于当前配置契约。

命名约定：

- MetaModel canonical 字段名使用 snake_case。
- TOML 使用 snake_case。
- 诊断中应尽量同时保留 source spelling 和 canonical spelling。

描述约定：

- Meta 中各层级定义可声明 `desc`，用于说明业务含义。
- `desc` 会进入 canonical MetaModel，可被代码生成器和辅助文档生成器使用。
- 普通 TOML 注释不会进入 MetaModel；需要生成代码注释时应使用 `desc`。

## 3.4 Source Declaration

Source declaration 描述 provider 和定位信息。

支持的 provider：

| Provider | 用途 | 必填字段 |
| --- | --- | --- |
| `csv` | 本地 CSV 文件 | `path` |
| `xlsx` | 已实现，本地 Excel 文件 | `path`，多 sheet 时需要 `sheet` |

当前实现状态以 [状态矩阵](README.md#当前实现状态矩阵)为准：CSV/XLSX provider 已支持；同一逻辑表的多 source 支持 CollectionTable variant source append 与 ObjectTable field-path split merge；`override_sources` 已支持 CollectionTable 整行覆盖和 ObjectTable exact field path patch，并允许通过 source-level `export_when` 绑定到 effective target tags，用于赛季、热修或灰度包的临时覆盖。尚未实现的远程 provider、通用 CollectionTable split merge 和 base source `export_when` 仍会显式拒绝或不提供入口。

provider 声明属于每个 source，而不是 Project 的全局模式，因此配置模型允许不同表、同一表的不同 source 分别描述 provider；当前实现支持 CSV 与 XLSX 混用。多 source 的组合语义独立于 provider：CollectionTable 多 base source 目前仅允许带 fragments 的 polymorphic variant source mode，按记录追加；ObjectTable 多 base source 按互斥 field path 合并；override_sources 按已有记录或字段覆盖。不支持把不同 source 的部分列按 ID join 成同一条 CollectionTable 记录，也不支持 override insert/upsert。

CollectionTable CSV source 使用 source-level 行布局参数决定哪一行是机器可读 header、哪一行开始进入数据。`header_row` 和 `data_start_row` 都是 **1-based** 行号，默认值为 `header_row = 1`、`data_start_row = 3`；因此第 2 行默认保留给策划标题、字段说明或其它可读提示，不进入导出数据。`data_start_row` 必须大于 `header_row`。ObjectTable 是按行组织的 `key,value` 常量表，因此标题说明默认使用额外列而不是额外行：可写成 `key,title,value`，其中 `title` 列仅供策划阅读，实际值仍来自 `value` 列。Source sheet 允许出现空行和空列。未映射到 field path 的行/列不会进入导出结果，可用于策划注释、公式中间结果或视觉分隔。

单 source：

```toml
sources = [{ provider = "csv", path = "items.csv" }]
```

带自定义起始行的单 source：

```toml
sources = [{ provider = "csv", path = "items.csv", header_row = 1, data_start_row = 3 }]
```

省略 provider 时使用 CSV。单个文件也必须放入 sources 列表。

多 source（Stable，限 CSV provider；CollectionTable variant source mode 按声明顺序 append records，ObjectTable 按互斥 field path split merge 为 singleton object）：

```toml
sources = [
  { provider = "csv", path = "items_base.csv", header_row = 1, data_start_row = 3 },
  { provider = "csv", path = "items_event.csv", header_row = 1, data_start_row = 3 },
]
```

Override sources（Stable，支持 CSV/XLSX 混用；CollectionTable 按 primary index 整行覆盖，ObjectTable 按 exact field path patch 已存在字段）：

```toml
override_sources = [
  { provider = "csv", path = "items_hotfix.csv", header_row = 1, data_start_row = 3 },
  { provider = "csv", path = "items_shipping.csv", header_row = 1, data_start_row = 3, export_when = { all = ["shipping"] } },
]
```

覆盖顺序：列表越靠后越晚应用，晚应用的覆盖早应用的结果。

`override_sources[].export_when` 与 table / field 的 `export_when` 使用同一套 `{ any, all, none }` 结构，匹配当前构建的 **effective target tags**。不声明时表示对所有 target 生效。被 `export_when` 过滤掉的 override source 不读取、不参与覆盖、不产生 required/default/type/index 等校验诊断。

示例：S1 赛季临时把 Oak 材料售价从 3 调整为 5。基础材料仍在 `materials.csv` 中维护；赛季临时表 `materials_s1.csv` 与 `materials.csv` 使用相同 header，但只包含待覆盖的一行：

```csv
id,name,price,max_stack
ID,名称,价格,最大堆叠
2002,Oak Wood,5,999
```

`items.toml` 中的 `items` 表可以声明：

```toml
[[tables]]
name = "items"
kind = "collection"
polymorphic = true
primary_index = "by_id"
sources = [
  { provider = "csv", path = "materials.csv", fragments = ["stack"] },
  { provider = "csv", path = "weapons.csv", fragments = ["attributes", "skill"] },
  { provider = "csv", path = "armors.csv", fragments = ["attributes"] },
]
override_sources = [
  { provider = "csv", path = "materials_s1.csv", fragments = ["stack"], export_when = { all = ["s1"] } },
]
```

当 effective target tags 包含 `s1` 时，`materials_s1.csv` 中 `id = 2002` 的完整 row 覆盖 base `materials.csv` 中相同 primary index 的 row；未包含 `s1` 时该 override source 完全不生效，Oak 仍使用 base 售价 3。

ObjectTable 的多个 base source 使用相同 `key,value` / `key,title,value` CSV 布局，并合并为一个 singleton object；不同 base source 中的 field path 必须互斥。ObjectTable override source 是 patch：只替换 override source 中出现的 exact field path，且只能覆盖 base materialized object 已存在的 field path；找不到目标 field path 时失败，避免把 override source 误用为 append/upsert source。

### 3.4.1 本地 XLSX 输入

XLSX 使用显式 provider，不根据扩展名自动选择读取器。字符串简写仍表示 CSV；工作簿应声明为：

```toml
sources = [{ provider = "xlsx", path = "game.xlsx", sheet = "items", header_row = 1, data_start_row = 3 }]
```

- `sheet` 按名称精确匹配，支持中文名称。只有一个 sheet 时可省略；有多个 sheet 时必须指定，不静默采用第一张。空白 sheet 名非法，CSV 不接受 sheet 参数。
- 行号和诊断列号均为 Excel 物理位置、从 1 开始；CollectionTable 默认 header 1 / data 3，ObjectTable 默认 header 1 / data 2。自定义布局不因非 A1 起始区域、空行或空列而重新编号。
- CollectionTable 的非空 header 是字段名；空 header 列不参与读取，非空 header 不允许重复。仅在已命名列中含数据或公式的行生成记录，整行为空或只有格式时跳过。不存在的单元格和普通空单元格归一化为空字符串。
- ObjectTable 支持 `key,value` / `key,title,value`，允许列之间有空列；key 去除首尾空白且必须非空、唯一，value 保留原始文本。title 仅供阅读。
- 文本保持原值（含前导零）；bool 转为 `true/false`；有限数值使用与区域设置无关的十进制文本，再由 Meta 解释类型。Excel 显示格式不参与转换：数值 12 即使显示为 0012 仍读为 12；字符串 ID 应保存为文本。数值精度以工作簿实际保存值为准。
- 日期/时间/时长类型和 Excel 错误值阻止导出，要求日期/时长以业务约定文本填写，不把日期序列号隐式当作整数。
- 公式只读缓存、不重算：有效缓存值按以上类型处理；缓存为空字符串是有效空值；缺少缓存和错误结果必须诊断。缓存新鲜程度无法从文件可靠保证，保存前必须重算。
- 支持不同表混用 CSV/XLSX，以及同一表在合法多源或 override 模式下混用。CollectionTable 多 base 仍仅限 polymorphic fragment variant append；ObjectTable 多 base 仍是互斥 field-path merge；override 仍只能覆盖已有记录或 exact field path，不引入 join/upsert。
- 继续应用 target filtering 和 data root containment。未匹配 target 的 override 不读取文件。来源追踪保留独立的文件路径、sheet、物理行列，覆盖链保留被替换 source 的 sheet；human/JSON 诊断及 HTML/Markdown/JSON/CSV 报告均可定位工作表。
- 同一次 source read 复用工作簿，锁只串行化同一文件的读取；不同文件可并行。缓存随本次读取结束释放，下次 build 重新打开文件。无需 Excel、COM、Python 或新的 async runtime。

读取库和公式缓存 API 见 [XLSX 读取库](../Tech/development-environment.md#xlsx-读取库)。真实工作簿测试位于 `tests/fixtures/xlsx/`。

## 3.5 Target Config

Target Config 定义一次可构建的导出目标。一个 target 共享同一组 `TargetTags` 和同一套 Meta-level filtering 规则，并挂载一组 export task。每个 export task 通过 `type` 选择一个 artifact generator，声明输出目录和专属参数；generator 自身声明 input requirements（例如是否需要 Data）。Build 根据 requirements 拆分 MetaOnly / MetaAndData 调度分支，复用 Meta link、DataLoadPlan、normalize 和 validation 结果，再运行具体 generator。

### 3.5.1 统一 export task / generator 模型

Lua table 导出同时生成 Lua 代码和内嵌数据；gettext POT 依赖 Meta + Data 但不是 runtime data；format-agnostic codegen backend 只依赖 Meta；JSON/MessagePack/bin 依赖 Meta + Data；schema docs 只读 Meta 但输出文档 artifact。因此 target 下所有产物统一使用 `[[targets.exports]]` 建模，Build 层把它们都视为 artifact generator task，而不是用 “code / data / doc” 拆成多套用户配置：

```toml
[project]
input = "Data"

[[targets]]
name = "client"
tags = ["client", "shipping"]

[[targets.exports]]
name = "json"
type = "json"
output = "Generated/Data/Json"

[[targets.exports]]
name = "lua"
type = "lua_table"
output = "Generated/Lua"
module_name = "game_config"
lazy_require = true

[targets.exports.i18n]
mode = "global_function"
function = "globalTranslate"
returns = "optional"

[[targets.exports]]
name = "cpp"
type = "cpp"
output = "Generated/Cpp"
namespace = "game::config"

[[targets.exports]]
name = "pot"
type = "gettext_pot"
output = "Generated/I18n"
domain = "game_config"
```

统一 task 字段：

| 字段 | 默认值 | 说明 |
| --- | --- | --- |
| `name` | 单任务省略时为 `default`，多任务省略时取声明的 `type` | 当前 target 内稳定唯一的 task 名称；用于诊断、trace、artifact manifest 和未来 task 间依赖引用。 |
| `type` | 必填 | generator ID，例如 `json`、`messagepack`、`bin`、`gettext_pot`、`lua_table`、`schema_doc`、`rust`、`cpp`、`typescript`。不再用 `format` / `language` 两套字段区分。 |
| `output` | 必填 | 该 generator 的产物输出根目录。所有 artifact 在写入前做全局规范化路径冲突检查。 |
| generator 专属字段 | 未设置 | 直接摊平在当前 `[[targets.exports]]` 下；通用子表如 `i18n`、`naming`、`formatting` 可被适用 generator facet 复用。 |

Generator 注册表需要声明每个 `type` 的 input requirements。`MetaOnly` / `MetaAndData` 是从 requirements 派生出的调度属性，不是 generator 的继承体系或领域身份：

| 派生 dependency | 例子 | 说明 |
| --- | --- | --- |
| `MetaOnly` | `rust`、`cpp`、`typescript`、`schema_doc` | requirements 不包含 Data；只需要 linked Meta、effective target tags、project / task options 等上下文；不加载 Data。 |
| `MetaAndData` | `json`、`messagepack`、`bin`、`gettext_pot`、`lua_table` | requirements 包含 Data；需要 DataLoadPlan、normalized DataSet、target validation 和 target-aware ExportView。 |

Lua 把代码和数据写入同一组文件，属于 MetaAndData。Asset Manifest 与校验报告也需要数据。各类型参数见[导出与 CLI](06-export-cli.md)。

### 3.5.2 依赖分支编排原则

仅含 MetaOnly 任务的目标无需提供 `project.input`。同一目标的数据任务共享读取、归一化和校验结果。多个目标各自应用标签和覆盖来源，统一预留输出路径。详见[执行阶段](02-execution-pipeline.md)和[单目标与多目标的调度实现](../Implementation/10-build-module-detail-design.md)。

路径基准规则：

- `ConfigForge.toml` 是工程入口文件；工程根目录（project root）默认是入口文件所在目录。
- 写在入口 `ConfigForge.toml` 中的 `project.input` 和 `targets.exports.output` 相对路径都以 project root 为基准。
- 写在被 `imports` 引入的 Project Config 片段中的相对路径，以该片段文件所在目录为基准，并在加载阶段规范化为绝对路径后再合并；这样被复用的配置片段可以携带自己的相对资源目录。
- `project.input` 是 source data 根目录。Meta 中 table `source`、`sources[].path`、`override_sources[].path` 均相对该 data root 查找，而不是相对 Meta 文件、target 或代码输出目录。只依赖 Meta 的 project 可以省略 `project.input`；只要任一 target 包含 MetaAndData exporter，`project.input` 必须存在。
- `targets.exports.output` 是产物输出根目录；所有 artifact 在写入前必须做路径冲突检查。

```toml
[project]
input = "Data"

[[targets]]
name = "client_runtime"
tags = ["client", "shipping"]

[[targets.exports]]
name = "json"
output = "Generated/Data/Json"
type = "json"

[[targets.exports]]
name = "messagepack"
output = "Generated/Data/MessagePack"
type = "messagepack"

[[targets.exports]]
type = "rust"
output = "Generated/Code/Rust"
module_name = "game_config"

[[targets.exports]]
type = "typescript"
output = "Generated/Code/TypeScript"
module_name = "gameConfig"
```

一个 target 可以声明 0 个、1 个或多个 export task。MetaAndData exporter（如 JSON、MessagePack、bin、gettext POT、Lua table）统一使用 `project.input`；MetaOnly exporter（如 Rust、C++、TypeScript）不读取 Data。生成代码是格式无关的：MetaOnly codegen 不绑定某个数据 exporter，也不能配置 `data = "..."`。生成代码中的 table data file 常量使用逻辑表名（例如 `items`），实际打开 `items.json`、`items.msgpack` 或 `items.bin` 由接入方选择的 RuntimeDataLoader / RuntimeDataReader 实现负责。

`tags` 是 target 的核心上下文。每个 tag 代表一个导出特性，例如：

| Tag | 推荐语义 |
| --- | --- |
| `client` | 客户端目标。 |
| `server` | 服务端目标。 |
| `debug` | 开发、调试或内部验证目标。 |
| `shipping` | 正式发布目标。 |

这些名称只是推荐约定，机制本身允许项目继续扩展平台、地区、渠道、赛季或业务线 tag，例如 `ios`、`android`、`cn`、`global`、`playtest`、`s1`。表、字段、override source 和 collection 行根据这些 tags 生成 target 专属数据视图。

构建时实际使用的是 **effective target tags**：

```text
effective_target_tags = target.tags ∪ CLI extra tags
```

CLI extra tags 用于一次性构建上下文，例如 `--tag s1` 生成 S1 赛季包，而无需新增一个只多了 `s1` 的 target。重复 tag 去重；顺序只用于稳定诊断和 manifest，语义上按集合匹配。CLI extra tags 只能追加，不能移除 target 已声明的 tag。

示例：

```toml
[[targets]]
name = "client_shipping"
tags = ["client", "shipping"]
```

执行 `config-forge --project ConfigForge.toml --target client_shipping --tag s1` 时，effective target tags 为 `{ client, shipping, s1 }`。因此 `export_when = { all = ["s1"] }` 的 `override_sources` 会生效，`export_when = { none = ["s1"] }` 的表、字段或行级策略则不会生效。

```toml
[project]
input = "Data"

[[targets]]
name = "client_debug"
tags = ["client", "debug"]

[[targets.exports]]
name = "json"
output = "Generated/Data/ClientDebug"
type = "json"

[[targets]]
name = "client_shipping"
tags = ["client", "shipping"]

[[targets.exports]]
name = "messagepack"
output = "Generated/Data/ClientShipping"
type = "messagepack"

[[targets]]
name = "server_shipping"
tags = ["server", "shipping"]

[[targets.exports]]
name = "json"
output = "Generated/Data/ServerShipping"
type = "json"

[[targets.exports]]
type = "rust"
output = "Generated/Code/Rust"
module_name = "game_config"
file_header = "// Generated for {{project.name}} at {{datetime}}\n// {{project.copyright}}"
keyword_conflict = "suffix_underscore"

[targets.exports.naming]
type = "pascal_case"
enum_value = "pascal_case"
field = "snake_case"
function = "snake_case"

[targets.exports.formatting]
indent_style = "spaces"
indent_width = 4
trailing_newline = true
trailing_blank_line = false

[targets.exports.rust]
derive_serde = true

[[targets.exports]]
type = "typescript"
output = "Generated/Code/TypeScript"
module_name = "gameConfig"
file_header = "// {{project.name}} - {{project.desc}}\n// Generated at {{datetime}}"
keyword_conflict = "suffix_underscore"

[targets.exports.naming]
type = "pascal_case"
field = "camel_case"
function = "camel_case"

[targets.exports.typescript]
readonly_fields = true
```

`targets.exports` 字段：

| 字段 | 默认值 | 说明 |
| --- | --- | --- |
| `name` | 单任务省略时为 `default`，多任务省略时取声明的 `type`；多 task 省略时默认使用 `type` | 当前 target 内稳定唯一的 export task 名称。 |
| `type` | 必填 | generator type ID。当前内置 type 包括 `json`、`messagepack`、`bin`、`gettext_pot`、`lua_table`、`asset_manifest`、`schema_doc`、`validation_report`、`rust`、`cpp`、`cpp_unreal`、`typescript`、`csharp`、`java`、`gdscript`、`go`。当前权威注册清单以 `GeneratorRegistry::with_builtin_generators()` 为准。 |
| `output` | 必填 | 产物输出目录。相对路径以 project root 或所在 import 片段目录为基准。 |
| generator 专属字段 | 未设置 | 专属配置直接摊平在对应 `[[targets.exports]]` 下，例如 `type = "gettext_pot"` 可配置 `domain`、`file_name`；`type = "lua_table"` 可配置 `module_name`、`root_file`、`row_layout`、`lazy_require`；code-like generator 可配置 `file_name`、`module_name`、`namespace`、`i18n`、`naming`、`formatting` 等。 |

Export task 继承所在 target 的 effective target tags；当前没有 `[[targets.exports]].tags` 字段。CLI extra tags 对同一 target 下所有 export task 一致生效，因此同一个构建里的 JSON / MessagePack / bin / Lua 输出和格式无关 codegen 必须基于同一组 effective target tags。

同一 target 下多个 MetaAndData export task 共享 `project.input`，实现应复用同一次加载、归一化和校验结果后写出不同格式。不同 export task 的最终输出文件路径不能相互覆盖；冲突检查基于规范化绝对 artifact path。

`RuntimeDataFile.path` 表示相对当前 data artifact root / runtime loader root 的真实资源路径，例如 `items.json`。生成代码不再透传真实文件路径，而是使用逻辑表名（例如 `items`）；具体 runtime loader 决定如何把逻辑名映射到文件系统、包内资源或引擎资源中的具体格式文件。

Lua table 必须读取 `project.input` 中的数据，基于 Meta 与 target-aware ExportView 直接生成 Lua 数据模块。目标产物为一个 root facade 文件和每张表一个 `.lua` 文件；CollectionTable row 默认按数组存储，并通过 metatable 支持字段名访问。Lua 设计详见 [`../Implementation/09i-lua-embedded-data-generator.md`](../Implementation/09i-lua-embedded-data-generator.md)。

语言专用设置见[语言选项索引](#语言选项索引)。省略时 Rust 不派生 serde，C++ 继承任务的 namespace，TypeScript 不强制字段只读。

`targets.exports.i18n` 字段：

| 字段 | 默认值 | 说明 |
| --- | --- | --- |
| `mode` | `generic` | `generic` / `global_function`。`generic` helper 形如 `row.name_text(&translator)` / `row.NameText(translator)` / `itemsNameText(row, translator)`；`global_function` helper 不再接受 translator 参数，直接调用 `function(msgctxt, msgid)`。 |
| `function` | 未设置 | `global_function` 必填。按目标语言原样写入生成代码，例如 Rust `crate::i18n::translate`、C++ `GlobalTranslate`、TypeScript `globalTranslate`。 |
| `returns` | `string` | `string` 表示全局函数总是返回最终文案；`optional` 表示返回 missing/optional，helper 会 fallback 到 raw text。 |
| `cpp_include` | 未设置 | C++ `global_function` 可选 include，例如 `"<libintl.h>"` 或 `"\"i18n.hpp\""`。 |
| `typescript_import` | 未设置 | TypeScript `global_function` 可选 import 语句，例如 `"import { globalTranslate } from './i18n'"`。 |

`file_header` 支持以下模板变量：

| 变量 | 含义 |
| --- | --- |
| `{{project.name}}` | Project Config 中的 `project.name`。 |
| `{{project.desc}}` | Project Config 中的 `project.desc`，未配置时为空。 |
| `{{project.copyright}}` | Project Config 中的 `project.copyright`，未配置时为空。 |
| `{{datetime}}` | 代码生成执行时刻，推荐 ISO-8601 或工具定义的稳定 datetime 字符串。 |

`keyword_conflict` 可选值：

| 值 | 说明 |
| --- | --- |
| `suffix_underscore` | 自动追加 `_`，例如 `type` -> `type_`。推荐默认值。 |
| `raw_identifier` | 使用目标语言原生转义方式，例如 Rust `r#type`；不支持该能力的语言应报错。 |
| `error` | 直接报错，要求修改 Meta 名称或显式配置命名覆盖。 |

`targets.exports.naming` 是语言生成器的可扩展配置。当前统一支持以下 key：

| Key | 适用符号 | 常用值 |
| --- | --- | --- |
| `type` | enum type、struct type、table row type、repository type | `pascal_case` |
| `enum_value` | enum 成员 | `pascal_case`、`screaming_snake_case` |
| `field` | struct/table 字段、facade 成员 | `snake_case`、`camel_case` |
| `function` | lookup function、loader function | `snake_case`、`camel_case`、`pascal_case` |
| `constant` | data file 常量等 | `screaming_snake_case`、`pascal_case` |

大小写策略可选值：

| 值 | 示例 |
| --- | --- |
| `preserve` | `item_id` -> `item_id` |
| `pascal_case` | `item_id` -> `ItemId` |
| `camel_case` | `item_id` -> `itemId` |
| `snake_case` | `item-id` -> `item_id` |
| `screaming_snake_case` | `item-id` -> `ITEM_ID` |

`targets.exports.formatting` 是语言生成器的通用格式配置。支持以下字段：

| Key | 默认值 | 说明 |
| --- | --- | --- |
| `indent_style` | `"spaces"` | 缩进 token，可选 `"spaces"` 或 `"tab"`。 |
| `indent_width` | 语言默认 | `indent_style = "spaces"` 时每一级缩进的空格数；tab 模式下保留该配置但每级缩进输出一个 tab。 |
| `trailing_newline` | `true` | 文件结束是否至少保留一个换行。 |
| `trailing_blank_line` | `false` | 文件结束是否额外保留一个空行；启用时内容以两个换行结束，并优先于 `trailing_newline`。 |

语言默认缩进：Rust / C++ 使用 4 空格，TypeScript 使用 2 空格。Project Config 只需要声明与语言默认值不同的字段；未声明的 formatting 字段由对应语言生成器默认值补齐。

原则：

- Project Config 只声明“想要的命名策略”，不应写死生成器内部类型名。
- 新语言生成器可以扩展自己的 `targets.exports.<language_specific>` 配置，但不应要求修改通用 target schema。
- 若配置中的命名策略导致同一作用域生成名冲突，必须在写文件前报错。
- 同一 target 下多个 export task 的输出路径不能互相覆盖。

已注册的类型见[导出类型](06-export-cli.md)。扩展格式必须声明明确的生成器类型标识。

表、字段、enum、struct 等定义依赖稳定字符串 `name` 作为长期身份。

### 3.5.3 Builtin value type 与引擎类型映射（当前能力与扩展方向）

见[内置值类型与引擎映射](13-engine-mappings.md)，包括 Unity、Godot、Unreal、Cocos Creator 与 .NET 的配置片段和构造要求。

### 语言选项索引

下表列出 `targets.exports` 下的选项分组。用当前任务的语言子表配置，不能把多个语言的设置写在同一任务中。Lua 可以改用任务层平铺写法，两种形式不能混用。Go 仅使用公共选项，包名通过 `module_name` 设置，默认 `gamecfg`，没有 `[targets.exports.go]` 子表。Python 也只用公共选项，`file_name` 决定模块文件名，默认 game_config.py。

| 分组 | 可用字段 | 用途和限制 |
| --- | --- | --- |
| policies | `unsupported_index`、`unsupported_relation` | 适用范围及默认值见下节。 |
| rust | `derive_serde`、`runtime_interface`、`runtime_interface_emit`、`runtime_core_path`、`embedded_json_dir` | 控制派生、运行时路径和相对生成文件的嵌入 JSON 目录。 |
| cpp | `namespace`、`runtime_interface`、`runtime_interface_emit`、`runtime_core_header`、`runtime_core_namespace`、`type_mappings` | 指定命名空间、外部 Reader 头文件及类型。 |
| angelscript_unreal | `profile`、`type_name_prefix` | 默认 unreal 由调用方填充行。sdk 可调用 LoadJson 独立读表、构建索引、查询普通分组和正向关联。两者均支持唯一键查询。 |
| cpp_unreal | `support`、`api_macro`、`blueprint_category`、`namespace`、`type_name_prefix`、`blueprint_unsigned_policy` | 默认 containers。blueprint 要求 api_macro，不使用命名空间。 |
| java | `package`、`root_class_name`、`game_data_class_name`、`lazy_class_name`、`access_modifier`、`emit_final`、`runtime_interface`、`runtime_interface_emit`、`runtime_package`、`emit_runtime_adapters`、`runtime_adapter_formats`、`type_mappings` | 指定包名、类名、访问级别和 Adapter。启用适配器后可[按格式选择 Java 依赖](06-export-cli.md#java-读取器选择)。 |
| csharp | `profile`、`namespace`、`nullable`、`access_modifier`、`class_name`、`lazy_class_name`、`emit_partial`、`runtime_interface`、`runtime_interface_emit`、`runtime_namespace`、`emit_runtime_adapters`、`type_mappings`、`using` | 默认 dotnet，可选 unity 或 godot。nullable 和 emit_partial 默认开启。 |
| typescript | `profile`、`readonly_fields`、`runtime_interface_emit`、`cocos_import`、`uint_policy` | 默认 standard，可选 cocos_creator。readonly_fields 只影响静态类型。 |
| gdscript | `unsigned_64_policy`、`enum_policy`、`optional_policy`、`builtin_policy` | 见下节和 [Godot 接入](../Manual/runtime-integration.md#godot-gdscript)。 |
| lua | `file_header`、`module_name`、`root_file`、`table_file_naming`、`row_layout`、`object_layout`、`index_key`、`lazy_require`、`emit_schema`、`readonly`、`wide_integer_policy`、`i18n` | 默认延迟加载。布局和索引键仅支持 array_with_metatable、keyed_table 和 nested_table。详见 [Lua 模块](../Implementation/09i-lua-embedded-data-generator.md)。 |

`runtime_interface` 默认 inline，可选择 external。`runtime_interface_emit` 默认 copy，可选 none，reference 仅 Rust 和 C++ 支持。`type_mappings` 可分别指定 `color`、`vector2`、`vector3`、`vector4`、`vector2_int`、`vector3_int`、`vector4_int`。具体类型见[引擎映射](13-engine-mappings.md)。

### 生成器策略

同一 target 下的导出任务可分别选择策略。例如让 TypeScript 使用 bigint 读取 uint，同时在构建时拒绝无法完整生成的索引。

```toml
[[targets.exports]]
type = "typescript"
output = "gen"
[targets.exports.policies]
unsupported_index = "error"
unsupported_relation = "warn"
[targets.exports.typescript]
uint_policy = "bigint"
```

公共策略适用于 Rust、C++、Unreal、C#、Java、TypeScript、Lua 表、GDScript、Python 和 Go。两项均默认 `skip`，沿用原有生成结果，包括后端已有的部分支持和错误。选择 `warn` 时构建报告任务、表和缺失能力并继续，选择 `error` 时在写出前失败。可用 `--dry-run` 预检。`doctor` 在检查列表和 JSON diagnostics 中保留警告，警告本身不改变退出状态。策略不会补齐查询实现。

- `unsupported_index` 按目标可见性检查[索引能力](04a-index.md#跨语言索引能力矩阵)。非 Rust 后端检查倒排、区间、过滤、权重和 order_by。TypeScript、Lua、GDScript、Python 和 Go 还检查有序范围查询。每个索引报告首个缺失能力。
- `unsupported_relation` 检查非 Rust 后端可见外键的 `reverse_field` 反向访问器。普通外键校验仍按原规则执行。

下表中的分组位于 `targets.exports` 下。整数表示按任务固定，越界报错，不逐值切换类型。共享数据编码限制仍然适用。

| 分组 | 选项 | 默认值 | 其他选择 |
| --- | --- | --- | --- |
| typescript | uint_policy | number | bigint 允许读取完整 uint。默认要求安全整数。int64 和 uint64 保持原映射。 |
| lua | wide_integer_policy | string | int 要求 64 位 Lua 整数，uint、int64、uint64 超出有符号范围时导出失败。 |
| lua | readonly | false | true 保护根模块和模块 API 的普通赋值。行和内部表仍可修改。旧版本显式 true 未生效。 |
| gdscript | unsigned_64_policy | string | int 要求 uint 和 uint64 能用有符号 64 位整数表示。 |
| gdscript | optional_policy | presence_flag | nullable 使用 Variant，缺失值为 null。 |
| gdscript | enum_policy | integer | string 返回 Meta 枚举名。 |
| gdscript | builtin_policy | native | components 用字典保留颜色、向量的原始分量和数值尺度。 |
| cpp_unreal | blueprint_unsigned_policy | native | error 拒绝可见的 uint32、uint、uint64。仅 support 为 blueprint 时可显式配置。 |

Lua 表也支持原有的任务层平铺写法。GDScript 按 `keyword_conflict` 处理保留字，默认追加下划线，转义后重名会报错。数据中的原名保持不变。

## 3.6 Target Tags 与导出条件配置

表、字段和索引都可以声明 `export_when`，用于按 target tags 生成导出视图。`export_when` 是结构化条件，不使用字符串表达式。

```toml
export_when = { any = ["client"], all = ["shipping"], none = ["debug"] }
```

匹配语义：

| 字段 | 默认值 | 说明 |
| --- | --- | --- |
| `any` | `[]` | 若非空，target tags 至少命中其中一个。 |
| `all` | `[]` | 若非空，target tags 必须包含全部 tag。 |
| `none` | `[]` | 若非空，target tags 不能包含其中任何 tag。 |

空条件表示不限制 target。`export = false` 强制关闭字段导出，优先于 `export_when`。行过滤使用 `row_export`。

表级示例：

```toml
[[tables]]
name = "client_ui"
sources = [{ path = "client_ui.csv" }]
export_when = { any = ["client"] }

[[tables]]
name = "server_drop"
sources = [{ path = "server_drop.csv" }]
export_when = { any = ["server"] }
```

字段级示例：

```toml
[[tables]]
name = "skill"
sources = [{ path = "skill.csv" }]

[[tables.fields]]
name = "id"
type = "int"
unique = true

[[tables.fields]]
name = "icon"
type = "asset"
export_when = { any = ["client"] }

[[tables.fields]]
name = "damage_formula"
type = "string"
export_when = { any = ["server"] }

[[tables.fields]]
name = "debug_comment"
type = "string"
export_when = { any = ["debug"] }
```

索引规则：普通 index 只有在 index 自身满足 `export_when` 且所有 index fields 都可导出时才进入 ExportView；primary index 若在当前 target 下不可用必须报错，不能静默删除。

## 3.7 Row Export Policy 配置

collection 表可以通过 `row_export` 声明由哪些数据列控制行级导出。推荐用于 `debug` / `shipping` 行裁剪，也可用于平台、地区或渠道行裁剪。

```toml
[[tables]]
name = "item"
sources = [{ path = "item.csv" }]

[tables.row_export]
required_tags_field = "export_tags"
excluded_tags_field = "exclude_tags"
match = "any"

[[tables.fields]]
name = "id"
type = "int"
unique = true

[[tables.fields]]
name = "name"
type = "string"

[[tables.fields]]
name = "export_tags"
type = "string"
export = false

[[tables.fields]]
name = "exclude_tags"
type = "string"
export = false
```

`row_export` 字段：

| 字段 | 默认值 | 说明 |
| --- | --- | --- |
| `required_tags_field` | 未设置 | 行上声明“需要哪些 target tag 才导出”的字段；空值表示不限制。 |
| `excluded_tags_field` | 未设置 | 行上声明“target 包含哪些 tag 时不导出”的字段；空值表示不排除。 |
| `match` | `any` | `required_tags_field` 中多个 tag 的匹配方式，`any` 表示命中任意一个，`all` 表示必须全部命中。 |

数据列中的 tag 推荐用逗号分隔：

```csv
id,name,export_tags,exclude_tags
1,Potion,,
2,Debug Sword,debug,
3,Shipping Gift,shipping,
4,Internal Test Item,,shipping
5,Server Reward,server,
6,Client Preview Item,client,
```

在 `tags = ["client", "debug"]` 的 target 中导出默认行、debug 行和 client 行；在 `tags = ["client", "shipping"]` 的 target 中导出默认行、shipping 行和 client 行，并排除 `exclude_tags = "shipping"` 的行。

## 3.8 Field 基础配置

字段可控制类型、缺省值、是否强制不导出以及聚合 data exporter 辅助读取策略。

```toml
[[tables.fields]]
name = "test"
type = "bool"
default = false
export = false
```

默认值：

| 属性 | 默认值 | 说明 |
| --- | --- | --- |
| `required` | `false` | 是否必须有值；若有 `default` 可由 default 补齐。 |
| `default` | 未设置 | 源数据缺失时使用的默认值。 |
| `export` | `true` | 是否允许进入 runtime ExportView。`false` 表示强制不导出。 |
| `export_when` | 未设置 | 按 target tags 判断字段是否进入当前 ExportView。 |
| `data_exports` | 未设置 | 控制是否可被特定聚合 data exporter 作为辅助字段读取。 |

## 3.9 TOML 编辑器配置

VS Code 安装 Even Better TOML 并打开工程根目录。编辑器读取 JSON Schema Draft 7，提供键名、枚举值、必填项和部分参数组合的提示。仓库和示例 ZIP 均附带离线 Schema。用支持 Taplo 的编辑器打开仓库根目录或解压后的示例包根目录，使其发现 `.taplo.toml`。各文档只引用文件内的 definitions，可独立复制。

| 配置对象 | Schema | 应用范围 |
| --- | --- | --- |
| Project Config | [project](../../schemas/configforge-project.schema.json) | 工程入口和 imports 引入的工程片段，包括 project、assets、targets 和所有 Meta 声明 |
| Meta | [meta](../../schemas/configforge-meta.schema.json) | 纯 tables、structs、enums、asset_kinds。含 assets 的 common.toml 要选 project |
| Validator | [validator](../../schemas/configforge-validator.schema.json) | 单条规则对象，用于表单或工具集成。工程内的规则已按字段或表声明位置约束 |

在自己的工程根目录放置如下 `.taplo.toml`，将 project Schema 复制到对应路径。按实际目录调整匹配范围，避免匹配 Cargo.toml 等无关文件。

```toml
[[rule]]
include = ["ConfigForge.toml", "meta/*.toml"]
[rule.schema]
path = "schemas/configforge-project.schema.json"
```

编辑器逐个文件检查。生成器的专属导出选项保留开放，字段类型允许自定义 Enum 和 Struct 名。跨文件引用、字段兼容性、动态默认值、大小关系、运行时数据与目标过滤仍需执行 `--dry-run`。生成命令见 [CLI](06-export-cli.md#663-生成配置-schema)。

## 3.10 YAML 与 CFS 编辑器配置

Zed 可从源码安装 [ConfigForge 开发扩展](../../editors/zed/README.md)。CFS 使用 Tree-sitter 高亮和结构大纲，配套 CLI 提供补全、诊断、跳转、引用、重命名与快速修复。按工程启用 TOML 和 YAML 后可从这两种格式发起导航。完整数据校验和导出使用任务模板。下文的 Excel 预览、资源事务及资源管理器操作仅适用于 VS Code。

从工程根目录运行以下命令，升级 CLI 后重新生成。示例 ZIP 已包含五份 Schema 和两套关联配置，打开解压后的 README 所在目录即可发现配置。

```sh
mkdir -p schemas
config-forge schema yaml-project > schemas/configforge-yaml-project.schema.json
```

在 VS Code 中安装 Even Better TOML 和 Red Hat YAML。按实际路径和大小写调整匹配规则，把下面的关联并入工程根目录的 `.vscode/settings.json`。独立 Meta 可改用 `schema yaml-meta` 生成的 Schema，避免同一文件同时匹配两套规则。

```json
{
  "yaml.schemas": {
    "./schemas/configforge-yaml-project.schema.json": [
      "/ConfigForge.yaml", "/ConfigForge.yml",
      "/meta/**/*.yaml", "/meta/**/*.yml"
    ]
  }
}
```

在匹配的 YAML 文件顶层触发建议，应能看到 `tables`。若没有提示，检查工作区根目录、扩展启用状态、路径大小写和其他 Schema 关联。含 imports 的片段使用 project 版本。

从配套示例 ZIP 解压出 `configforge-cfs.vsix`，在 VS Code 扩展面板选择「… → 从 VSIX 安装」。打开 `editor/ConfigForge.cfs`，通过「触发建议」选择 `collection` 模板，用 Tab 切换占位符。扩展提供染色、行注释、括号配对、缩进、折叠和代码片段。

在受信任的工作区中，扩展会自动启动 PATH 中的 `config-forge lsp --stdio`。也可将用户设置 `configforge.languageServer.path` 指向配套可执行文件的绝对路径。输入 `字段名: ` 后触发建议，可选择内置类型以及本文件和直接导入文件中的 enum、struct。输入 `@range(1, ` 可查看第二个参数。编辑未保存的内容也能看到语法诊断和顶层声明大纲。关闭 `configforge.languageServer.enabled`、工作区未受信任或 CLI 不可用时仍有静态支持。

在示例包中打开 `editor/ConfigForge.cfs`，将光标放在 `state: State;` 的类型名上。悬停可以查看枚举值，F12 跳到 `Types.yaml`，在声明处用「查找所有引用」返回使用位置。CFS、TOML、YAML 可以相互引用。修改已打开文件时，语言服务优先使用未保存的内容。

工作区根目录下的 `ConfigForge.toml`、`ConfigForge.yaml`、`ConfigForge.yml`、`ConfigForge.cfs` 可作为默认入口。若入口在子目录，可在文件夹设置中添加 `"configforge.languageServer.projects": ["editor/ConfigForge.cfs"]`。已打开的 CFS 文件和名为 ConfigForge 的配置也会作为入口。编辑器只跟随同一工作区根内的相对导入，类型可见性限于当前文件和直接导入。数据和完整工程检查仍用 CLI。

在 `by_id(id)` 的 `id` 上按 F12 跳到字段声明，按 Shift+F12 查找已加载工程中的引用。把光标放进索引括号，执行「触发建议」可查看当前表的字段。CFS、YAML、TOML 中的字段、表、索引、外键关系、资源类型和搜索路径名都支持这三个操作。

- 在 `@ref(` 或 `target_table` 处选择当前文件或直接导入的表。在 `target_index` 处选择该目标表的索引，在校验规则的 `relation` 处选择当前表的外键关系。
- 在 `@asset_kind(`、`asset_kind` 或 `extends` 处选择可见的资源类型。在资源类型的 `search_paths` 列表中选择项目定义的搜索路径名。实际文件路径不参与符号查询。
- 输入嵌套字段路径时，点号后按所属结构体或片段筛选。若名称有歧义或语句不完整导致没有提示，请先核对导入、引号和括号。

将光标放在类型名 `State` 上，按 F2 输入 `ItemState`，选择预览即可核对 YAML 声明与 CFS 引用。也可以在示例的 `id` 上按 F2，预览字段声明和 `by_id(id)` 中的引用。其他表的同名字段保持不变。

重命名覆盖已加载的 CFS、YAML 和 TOML 中的 enum、struct、字段、表、索引、外键关系名、资源类型和资源搜索路径名。例如，修改表名会更新 `@ref` 和 `target_table`，修改资源类型会更新 `asset_kind` 和 `extends`。请先配置完整的工程入口。改名后自行同步 CSV/XLSX 列名、外部代码等，再执行工程预检。F2 不会移动文件或修改资源路径。若名称有歧义、文件解析失败或内容已变化，请先修复或重新发起重命名。

在 `by_id(id)` 的 `id` 上悬停可查看字段类型和说明。试着把它写成 `idd`，用「快速修复」改回 `id`。CFS、YAML 和 TOML 的已加载配置都支持以下操作。

- 悬停查看表字段、索引列、外键指向、资源类型的继承和搜索路径。语义染色区分声明和已解析的引用，具体颜色取决于主题。
- 在「问题」面板查看未知名称、重复声明、引用歧义和缺少直接导入的提示。快速修复按作用域建议拼写。若已加载的声明只有一个无冲突来源，且能安全插入导入项，还会提供导入建议。
- 省略 `target_index` 时检查目标表主索引。普通外键按声明顺序检查唯一性、列数和各列类型，列表源字段按元素类型比较。枚举须指向同一声明。普通外键区分整数类型，`@ref`、YAML `ref` 和 `foreign_key` 校验器允许整数类型互相引用。索引补全和修复会过滤不兼容的索引。只有一个源字段类型不匹配时，可能提供修改源字段类型的建议。接受前请核对数据范围、其他引用和生成代码。
- `asset` 字段必须指定 `asset_kind`。例如可在 `icon: asset;` 上选择工程已声明的资源类型。编辑器还会提示非资源字段误用该属性、资源类型继承环、默认引用的非法路径、挂载点和扩展名问题。能确定唯一相对路径时，检查名称前后缀、路径前缀及允许和拒绝模式。禁止扩展名时可预览移除扩展名的建议。

保存工程后，在受信任的本地工作区运行命令 `ConfigForge: Validate Project Data and Assets`。扩展使用配套 CLI 按目标读取 CSV 和 Excel 数据，检查字段类型、取值范围、外键及资源引用。资源默认值和数据行按 `require_existing`、`case_sensitive` 和 `require_sidecars` 检查文件、目录大小写和配套文件。这个过程不会生成导出产物。可设置 `"configforge.validation.onSave": true` 在保存配置或 CSV 后复检，默认关闭。单独修改资源文件后请重新运行命令。

在「问题」面板查看 `ConfigForge Data`。例如磁盘上只有 `UI/Icon.png`，输入为 `ui/icon.png`，修正后通过资源规则时，可按 Ctrl+. 替换引用。CSV 可以选择枚举成员、目标键或可用资源进行替换。Excel 问题优先定位到只读工作表中的单元格，缺少位置或索引时显示在工程入口。快速修复不会改写工作簿、创建配套文件或重命名磁盘文件。

**数据值重命名**需要在受信任的本地工作区使用同一构建的 CLI 和 VSIX。Rust 生成各目标的外键绑定计划，并分析重命名涉及的定义和引用。扩展根据编辑中的单元格选择条件分支，负责预览和写入。升级时请同时替换 CLI 和扩展，重载窗口。保存输入并关闭 Excel，在 CSV 或工作表预览的值上运行 `ConfigForge: Rename Data Value`。工作表中可直接按 F2。CSV 的 F2 提供纯文本改动预览，涉及工作簿时请使用上述命令。可在 editor-navigation 示例副本中把 uses.csv 的 42 改为 44，核对预览中的文件和位置再确认。

- 枚举成员连同声明、已索引的默认值和条件标签一起更新。外键连同目标键和匹配引用一起更新，涵盖列表、条件分支和嵌套 JSON。同值的其他表键保持原样。
- 资源引用可批量改指另一个符合所有相关规则的已有资源。磁盘上的资源和配套文件保持原样。
- 命令直接写盘并复检，失败时尝试恢复原文件。编辑器撤销不适用，请先备份。工程已有错误、绑定有歧义或命中公式、富文本等不支持的单元格时停止。

**资源文件改名**使用 `ConfigForge: Rename Asset File and Sidecars`。在 editor-navigation 副本中，右键资源管理器里的 art/Star.svg 或 Star.svg.meta，也可在 CSV 或 Excel 预览的 Star.svg 引用上运行命令。输入 Comet.svg，核对资源、配套文件和数据位置后确认。目录和扩展名保持不变。命令按 `{path}.meta` 等已声明后缀联动改名，更新列表、条件分支和嵌套 JSON 中绑定到同一文件的引用。请先备份、保存输入并关闭 Excel。写盘后会重新解析并逐处核对，失败时尝试回滚，编辑器撤销不适用。

**移动资源或重命名目录**时，先保存输入、关闭 Excel 并备份工程。在 editor-navigation 示例副本的 art 下新建 Icons 文件夹。右键 Star.svg 或 Star.svg.meta，运行 `ConfigForge: Move Asset File and Sidecars` 并选择 Icons。也可以从 CSV 或工作表预览的引用上发起。确认后，检查 uses.csv 和嵌套 JSON 中的 `Icons/Star.svg`。再右键 Icons，运行 `ConfigForge: Rename Asset Directory`，输入 Sprites。整个目录会改名，包括未引用文件和空子目录。

**直接在 VS Code 资源管理器操作**也能联动。保存工程、关闭 Excel 后，拖动已引用的资源或目录、剪切粘贴移动，或按 F2 改名。可同时选中多个资源和配套文件。VS Code 完成移动后，核对提示中的配套文件和引用，选择「Update references and sidecars」。用户设置 `configforge.assets.explorerSync` 默认为 `prompt`，可改成 `always` 自动写盘或 `never` 关闭联动。取消或失败时，VS Code 的原始移动会保留，必要时请撤销原始移动并重试。

**在 VS Code 外移动资源**前，在受信任的本地工作区保存输入、关闭 Excel，运行 `ConfigForge: Check External Asset Moves` 确认已有有效快照。在 Finder、文件管理器或终端移动或改名后，扩展会在收到文件事件、窗口重新获得焦点或重开工作区时检查变化。漏报时可再运行同一命令。核对预览后确认，扩展会补移配套文件，并更新 CSV 和 Excel 的引用，包括列表、条件分支和嵌套 JSON。用户设置 `configforge.assets.externalSync` 默认为 `prompt`，`always` 自动写盘，`never` 关闭检查。跨卷时请保持两卷在线，源和目标须位于参与检查的本地工作区所配置的资源根内。只有原路径消失且另一卷出现唯一的新增同内容文件或完整目录时才会联动。先复制再单独删除原件也可能符合条件，请核对预览。已有副本、多个候选、内容变化或工程输入同时修改时不会据此自动改写。请保留备份，外部移动没有资源管理器撤销记录。

**跨工作区移动**时，可在同一个受信任的多根窗口打开各工程。使用独立窗口时，请在本机用户设置中填写 `"configforge.assets.linkedWorkspaces": ["/Projects/Game", "/Projects/Art"]`，换成包含当前工作区在内的实际绝对目录。此设置允许读写关联目录中的配套文件和工程表格，即使对方工作区已关闭。仅添加可信目录。各工程须能通过资源搜索路径解析移动前后的资源。先保存所有窗口、关闭 Excel，再运行检查命令建立联合快照。参与的窗口须使用同一 VS Code 用户配置、相同的关联目录和支持协同检查的扩展版本。发现未保存的配置、表格、相关资源或配套文件，检测到工作簿锁，或其他参与窗口未响应时，扩展暂停写入。请在对应窗口保存或撤销修改，关闭 Excel，必要时选择 `Retry`。扩展会重新读取已保存的表格并计算引用位置。其他用户配置、未启用扩展的窗口和外部编辑器的未保存内容无法检测。

**从任一参与窗口撤销或重做**时，等待同步完成，再运行 `ConfigForge: Undo Workspace Asset Move` 或 `ConfigForge: Redo Workspace Asset Move`。命令按工作区组恢复上一步的资源、配套文件及各工程的 CSV 和 Excel。遇到较新的编辑、目标占用或未响应窗口会停止。各窗口需共用扩展存储和同一把 VS Code SecretStorage 密钥。本地索引及表格改动前后的完整副本均加密保存。在用户设置 `configforge.assets` 下可调整 `workspaceHistoryMaxSteps`（1–128，默认 24）、`workspaceHistoryMaxMiB`（1–256，默认 64）及 `workspaceHistoryRetentionDays`（1–365，默认 30）。每组撤销和重做合并计量，按加密前表格字节数计算容量。保留期从创建时算起，活动组每小时及回放前清理，关闭的组在下次打开时清理。运行 `ConfigForge: Check and Repair Workspace Asset History` 校验副本并移除损坏及不可达步骤。密钥丢失时请先恢复原配置，清除历史无法撤销。运行 `ConfigForge: Clear Workspace Asset History` 清除记录，或将用户设置 `configforge.assets.workspaceHistory` 设为 `false` 关闭。

原生移动联动成功后，保持焦点在资源管理器，使用「撤销」或「重做」即可同步恢复配套文件和 CSV、Excel 引用，包括列表、条件分支及嵌套 JSON。请等上一步同步完成再继续。会话内最多保留 24 步，文件快照合计最多 64 MiB。重载窗口会清空历史。数据已被修改或目标被占用时，扩展停止恢复，请先反向操作恢复资源位置并处理冲突。

**数据行导航与补全**　在受信任的本地工作区打开示例包中的 `editor-navigation` 文件夹，使用同版本 CLI 和扩展。索引首次使用时按需加载，独立于保存校验。

- 在 CSV 或 Excel 只读视图中悬停，可查看表、字段、目标、源行列、枚举说明、外键目标行或资源路径与配套文件要求。枚举、外键、资源使用不同的语义令牌，实际颜色由 VS Code 主题决定。
- 保存后运行工程校验，在有错误的值上按 Ctrl+.。CSV 会保留单元格引号。Excel 选择带工作表和行列的复制操作，再到原工作簿粘贴、保存并复检。候选只表示可选值，需自行确认业务含义。
- 在 `uses.csv` 的 `42` 上按 F12，跳到 `links.xlsx` 的 Links 工作表。对目标键按 Shift+F12 可反查引用。在 CSV 单元格中按 Ctrl+Space，补全会保留原有引号。复合外键会用其他已填键列筛选候选。
- 运行 `ConfigForge: Open Excel Data Sheet` 打开只读工作表。行首为源行号，各单元格显示列号、字段名和值。在 `item_id=2` 的值上按 F12 可跳回 CSV。在值上按 Ctrl+Space 或运行 `ConfigForge: Copy Cell Completion`，选择候选并复制，再粘贴到 Excel。
- 在 `Busy` 上按 F12 定位 YAML 枚举成员，从成员可反查 CSV 和 Excel 数据。资源值跳到实际文件，也可在资源管理器右键选择 `ConfigForge: Find Asset References`。示例中 `Sun.svg` 缺少配套文件，不进入补全列表。
- 索引采用已保存的工程结构，支持现有 CSV 单元格的未保存值。修改表头、增删行列或更改 Schema 后请先保存。单独改动资源文件后运行 `ConfigForge: Refresh Data Index`。
- 在 `bundles.csv` 或 `bundles.xlsx` 的 Bundles 预览中，对 `links` 数组里的单个编号按 F12，或在目标键上按 Shift+F12 反查每个出现位置。对 `payload.recipients` 内的 `key` 属性名按 F12 可跳到结构体字段，对它的值按 F12 则按同一元素的 `kind` 跳到 items 或 links。试着在 CSV 把 Item 改成 Link，再在对应编号按 Ctrl+Space，候选表随未保存内容切换。
- JSON 对象属性名、枚举成员、资源路径和外键值均支持按位置补全。在空对象 `{}` 中选择属性会插入带 `null` 占位值的成员。Excel 只读视图复制所选片段，粘贴时只替换对应部分。
- 悬停在 JSON 属性名上查看结构体、类型和声明位置。在判别字段上查看当前分支及其他可用目标。列表元素显示带下标的完整路径，属性名和各类值分别按语义染色。
- 在 `bundles.csv` 中把 `[42,43]` 改为 `[49,49]`，保存并校验。在第二个 49 上按 Ctrl+. 选择 43，只有第二个元素会改变。嵌套外键只提供当前分支的候选。未知属性的改名建议排除同一对象已有的名称。
- Excel 修复会复制标明行列和字段路径的 JSON 片段。若操作明确写着复制修正后的 JSON，则替换整个单元格。只有移除单个尾逗号后可完整解析时，才提供该语法修复。
- 外键按无过滤条件的索引键列文本匹配。未知分支不猜测目标。JSON 必须能按 Schema 辨认结构，重复属性或缺失括号时请先修正单元格。

在 CFS 文件使用「格式化文档」统一缩进和空格。在 `[configforge-cfs]` 中设置 `"editor.semanticHighlighting.enabled": false` 可保留基础染色。

在示例根目录执行 `config-forge --project editor/ConfigForge.cfs --all-targets --dry-run`，检查 CFS 表能否引用 YAML 枚举并读取 CSV。导航按工程复用索引，写入前后仍按磁盘状态校验。资源文件与表格修改共用回滚流程，原生已完成的移动由调用方负责。参见[语言服务实现与后续计划](../Implementation/16-editor-language-service.md)。

## CFS 语法迁移

**2026-12-30 · 源语法切换。** 按[语法参考](../Manual/dsl.md)改写 CFS 文件。解析器拒绝旧写法，工具和输入配套升级。TOML、YAML、表格、生成目标和运行时接口沿用各自契约。

| 旧 CFS | 当前写法 | 等价条件 |
| --- | --- | --- |
| `id: uint32 @range(1, 100);` | `@range(1, 100) id: u32;` | 固定位宽整数采用 `i32`、`u32`、`i64`、`u64`，范围和符号不变 |
| `costs: ItemCost[];` | `costs: list<ItemCost>;` | 保留列表元素类型、顺序和索引规则，不开放直接嵌套列表或映射 |
| `score: int @required(false) = 0;` | `@required(false) score: int = 0;` | 自然整数仍用 `int`、`uint`。输入必填策略与缺值时的默认值分开处理 |

字段保持 `name: Type;`，默认值写在类型之后。连续 `///` 在前，随后是按原求值顺序排列的前置注解。保留 Unicode 名称、`float`、`text`、`asset`、枚举、片段、数据源、外键和规则。此次不引入可空输出类型。保留 TOML 和 YAML 的类型拼写，避免对表头、字符串或资源路径做全局替换。

类型名 `list`、`i32`、`u32`、`i64` 和 `u64` 在 CFS 中保留。字段仍可同名。列表元素可以是标量、枚举或结构。类型错误和引用指向元素名称。CFS 字段路径中的 `[]` 仍表示遍历元素。

用[前端测试](../../tests/cfs.rs)核对合并模型、校验器顺序和混合导入。按[前端与编辑器迁移清单](../Implementation/16-editor-language-service.md#cfs-前端与编辑器迁移清单)同步 CLI、插件、示例和离线手册。升级时对照实际导出值与生成类型，源码位置和输入摘要随文本更新。回退时一起恢复源文件和工具版本。
