# 04a. Index 索引设计

本专题定义 CollectionTable 的查询契约。ObjectTable 只含一个对象。外键声明见 [Meta 4.12](04-meta-model.md#412-foreign-key)，导表检查见[索引校验](05-data-validation.md#57-index-validation)。可运行的声明与查询见 [Index Cookbook](../Manual/index-cookbook.md)。

| 要解决的问题 | 选择 | 注意事项 |
|---|---|---|
| 按 ID 或多个字段查一条 | [唯一与分组](#唯一与分组) | 唯一键重复会在导表时报错 |
| 按职业查一段成长数据 | [有序查询](#有序查询) | 全表键和组内键的查找范围不同 |
| 按票号抽一行或多行 | [权重抽取](#权重抽取)、[加权互斥组](#加权互斥组) | 业务提供随机数 |
| 找包含某个点或元素的行 | [区间、倒排与条件索引](#区间倒排与条件索引) | 先区分条件过滤与目标过滤 |
| 从被引用对象找来源 | [反向关联](#rust-反向关联) | 需要可见的外键 |
| 多端共用 Meta | [跨语言索引能力矩阵](#跨语言索引能力矩阵) | 检查范围端点和缺省行为 |
| 减少查询开销 | [Rust 索引存储选择](#rust-索引存储选择) | 先验证键跨度和抽取频率 |

## 唯一与分组

`fields` 按声明顺序组成键。`unique = true` 最多返回一行，省略时同键可有多行。每张表最多有一个主索引，可同时拥有多个二级索引。`export_when` 选择生成索引的目标，`where` 控制目标内哪些行进入该索引。

```toml
[[tables.indexes]]
name = "by_id"
fields = ["id"]
unique = true
primary = true
ordered = false
desc = "按物品 ID 精确查找。"
```

规则：

- `primary_index = "by_id"` 和 index 上 `primary = true` 都可表达主索引；如果两者同时存在必须一致。
- Primary index 必须是 unique index。
- Foreign key 默认指向目标表 primary index。
- Override source 对 CollectionTable 的行替换依赖 primary index。
- `ordered = false` 是默认值，保留精确查询。Rust 可另用 `order_by` 指定组内顺序，或用 `storage = "dense"` 优化整数唯一键。
- `ordered = true` 请求按 `fields` 的声明顺序做字典序边界查询。TypeScript 和 Lua 只提供精确查询。
- ordered index 的推荐运行时结构是一次构建后排序的数组（`Vec<(Key, RowHandle)>` / `std::vector<std::pair<Key, RowHandle>>` / array），而不是红黑树或其它以频繁插入删除为目标的在线结构。ConfigForge 生成数据加载后默认只读，构建阶段一次性 sort 更符合读取多、修改少的场景。

### 命名与键顺序

建议以 by_ 开头，按查询含义命名，如 `by_id`、`by_class_level` 和 `by_pool`。同一个 `fields` 中的列不能重复。不同索引可以复用列。比如池内条目用 `["pool_id", "entry_id"]`，写成 `["pool_id", "pool_id"]` 会触发 `CF_META_DUPLICATE_FIELD_NAME`。该检查在生成代码前执行。

索引名参与生成 API。重命名或调整复合键顺序前，检查 primary_index、外键 target_index、业务调用和 refs 参数。Lua 按位置传参，索引可以与字段同名，内部存储不使用业务名。可见方法名归一化后必须唯一，例如 ByCode 和 bycode 都生成 get_bycode，Lua 导出会拒绝冲突。

### 空值与缺失键

先看目标过滤和默认值解析后的实际记录。CSV 空格或空单元格的输入语义由字段解析规则决定，不能只看单元格外观。跨语言共享的键优先使用必填标量，主键每一列都应有值。

| 情况 | 处理 |
|---|---|
| 数值 0、布尔 false、已解析为字符串的空串 | 有效的标量值。Lua 只检查 nil，不以真假或长度判断缺失。 |
| 多行缺失同一可选唯一键 | 导表仍对完整键判重。两个相同缺失分量且其余分量相同的键会冲突，不能依靠运行时跳过来规避。 |
| Lua 主键任一分量缺失 | 导出报错，指出表、索引、字段及从 1 开始的导出行序号。补值后重新导出。 |
| Lua 二级索引任一分量缺失 | 唯一和非唯一索引都跳过该行，原行及其他完整索引保留。查询含 nil 的键返回 nil。 |
| Rust 普通可选标量键 | 使用 Option 表示，可按 None 和 Some(value) 分开查询。其他后端的缺失键行为不作统一保证，按生成签名和实际读取器验证。 |

例如 `by_pair(code, enabled)` 中，缺少 code 的行仍可按完整 ID 查到。Lua 不把该行放入 by_pair，而 code 为 0、enabled 为 false 的行能用 `get_by_pair(0, false)` 查到。

## 有序查询

- 未声明 `ordered` 时等价于 `ordered = false`。
- ordered index 的排序 key 由 `fields` 顺序定义；复合索引按第一个字段、第二个字段……依次比较，第一阶段只定义升序。若未来需要降序或自定义 collation，应扩展为独立字段（例如 `order = [{ field = "level", direction = "desc" }]`），不能改变 `fields` 的现有含义。
- ordered index 的 exact lookup 语义与 unordered index 相同：unique 返回 0/1 条，non-unique 返回所有同 key rows。对于 non-unique ordered index，同 key rows 应保持当前 target visible row 的稳定相对顺序。
- 边界查询的 lower bound 从第一个键 ≥ 输入值的位置开始，upper bound 从第一个键 > 输入值的位置开始。范围查询是否包含上界取决于后端，见[跨语言索引能力矩阵](#跨语言索引能力矩阵)。
- 复合 ordered index 的边界 key 第一阶段使用完整 key（例如 `by_class_level(class_id, level)`）；后续可在保持兼容的前提下为 leftmost prefix 生成便捷 API（例如 `range_by_class(class_id)`），本质仍由完整 key 的 lower/upper bound 推导。

### Rust 全表有序查询与组内排序

```toml
[[tables.indexes]]
name = "by_role_level"
fields = ["role_type_id", "level"]
unique = true
ordered = true

[[tables.indexes]]
name = "by_role"
fields = ["role_type_id"]
order_by = ["level"]
```

`ordered = true` 按完整索引键升序查询全表。单列边界传标量，复合边界传元组，如 `levels.floor_by_role_level((role, level))`。全表查询可能跨职业。若需要限定职业，用 `levels.floor_by_role(role, level)`，未找到时返回 None。

`order_by` 适用于不设 `ordered = true` 的非唯一索引。先按 `fields` 定位组，再按指定列稳定排序。可混写 `order_by = [{ field = "priority", direction = "desc" }, "id"]`，字符串简写为升序，方向可选 `asc` 或 `desc`。排序列必须是不同的必填可索引标量，不能重复分组键。目标隐藏排序列时跳过该索引。Rust 的 find、iter 和随机票号映射都遵循组内顺序，同值保持原行序。其他后端目前不执行组内排序，建议用 `export_when` 限定依赖该顺序的目标。

| Rust 方法示例 | 按声明的排序顺序解释 |
|---|---|
| `first_by_role(role)`、`last_by_role(role)` | 首行、末行 |
| `floor_by_role(role, x)`、`prev_by_role(role, x)` | 最后一条键 ≤ x、< x 的行 |
| `ceil_by_role(role, x)`、`next_by_role(role, x)` | 第一条键 ≥ x、> x 的行 |
| `lower_bound_by_role(role, x)`、`upper_bound_by_role(role, x)` | 从第一条键 ≥ x、> x 的行开始直到组尾的借用迭代器 |
| `range_by_role(role, lo, hi)` | 半开区间 [lo, hi) 的借用迭代器，反向或相等边界返回空 |

单行查询返回 `Option<&Row>`。组内复合排序的边界也传元组，降序列按反向比较解释上述关系。全表接口去掉分组参数即可，例如 `levels.first_by_role_level()`。

## 权重抽取

```toml
[[tables.indexes]]
name = "by_pool"
fields = ["pool_id"]
kind = "weighted"
weight = "weight"
export_when = { any = ["server"] }
```

加权索引是非唯一二级索引，支持复合分组键。`weight` 引用本表必填整数字段。目标隐藏分组键或权重字段时，代码生成跳过整个索引。省略 `kind` 和 `weight` 保持普通索引行为。

Rust 保留 `find_by_pool` 和 `iter_by_pool`，增加 `total_weight_by_pool(pool_id) -> Option<i64>` 和 `choose_by_pool(pool_id, draw)`。其他语言仅提供原有分组查询。调用方提供 `FnOnce(i64) -> i64`，按传入上界从半开区间 `[0, total)` 抽取。空组、非正权重或总和超出 i64 时两种加权方法都返回 `None`，不调用 draw。合法组即使只有一行也调用一次，越界返回 `None`。

Rust 为有分组键的非唯一索引提供等概率抽取。省略 fields 的全表 interval 只提供区间匹配，不生成 random。过滤抽取和无放回抽取仅用于 weighted。调用方负责均匀生成半开区间内的整数，生成代码不保存随机状态。

| 方法 | 行为 |
|---|---|
| `random_by_pool(pool_id, draw)` | 按行等概率抽取，传入 `usize` 行数，返回 `Option<&Row>`。即使索引声明了权重，该方法也忽略权重。空组不调用 draw，越界返回 None。 |
| `choose_filtered_by_pool(pool_id, keep, draw)` | 仅加权索引。按组内顺序对每行调用一次谓词，使用保留行的权重抽一次。无候选或保留行权重非法时不调用 draw。 |
| `choose_unique_by_pool(pool_id, count, draw)` | 仅加权索引。返回 `Option<Vec<&Row>>`，每次用剩余总权重调用 `FnMut(i64) -> i64`，移除命中行，按抽取顺序返回。默认按行去重，声明 `distinct_by` 后按互斥组移除。零次返回空列表，数量超过组大小时返回 None，两者均不调用 draw。非法权重或任一次抽取越界返回 None，已发生的回调不会回滚。 |

## 区间、倒排与条件索引

以下运行时查询由 Rust 后端生成。其他代码后端跳过 interval、inverted 和带非空 where 的索引，普通 weighted 索引仍保留分组查询。若索引依赖的字段在目标中隐藏，跳过该二级索引。可用 `export_when` 限定目标。所有示例均使用默认命名。

```toml
[[tables.indexes]]
name = "by_level"
kind = "interval"
start = "min_level"
end = "max_level"
bounds = "closed"
overlap = "forbid"

[[tables.indexes]]
name = "by_region_time"
kind = "interval"
fields = ["region_id"]
start = "begin_time"
end = "end_time"
bounds = "left_closed"
overlap = "allow"
```

- 省略 `fields` 时全表共用一组。指定时按字段精确分组，支持复合键。两端必须是同类型必填整数。默认 `left_closed` 表示左闭右开，`closed` 包含两端。左闭右开要求起点小于终点，闭区间允许两端相等。
- 默认 `forbid` 禁止组内重叠，导表和 Rust 加载都会检查。调用 `drops.match_by_level(23)` 返回包含 23 的行，落在空档时为 None。允许空档。
- `allow` 允许重叠，调用 `activities.iter_active_by_region_time(region_id, now)` 返回所有命中行，按起点升序，同起点保持源行相对顺序。调用方负责时间单位与时区。
- 区间和倒排均为非唯一二级索引，不能声明 `ordered = true` 或非空 `order_by`。

```toml
[[tables.indexes]]
name = "by_tag"
kind = "inverted"
fields = ["tags"]

[[tables.indexes]]
name = "by_sale"
fields = ["item_type"]
where = { sellable = true, region = 1 }
```

`items.iter_by_tag(tag)` 按数组元素查询。只接受一个必填标量键数组，支持整数、布尔、字符串、文本、资源和枚举。单行重复元素只收录一次，空数组不入索引。也可用 `find_by_tag` 和 `random_by_tag`。

`items.iter_by_sale(item_type)` 只返回可售且地区为 1 的配置。`where` 对必填布尔、整数、字符串、文本和资源列做类型匹配的等值比较，多个条件全部满足才进入索引。整数常量须能用 TOML 的有符号 64 位整数表示，并符合字段取值范围。仅支持非唯一索引。条件应用于该索引的全部查询及区间检查，不改变导出行、其他索引或外键。动态条件请在业务层处理。

## 加权互斥组

```toml
[[tables.indexes]]
name = "by_pool"
fields = ["pool_id"]
kind = "weighted"
weight = "weight"
distinct_by = ["affix_group"]
```

`affixes.choose_unique_by_pool(pool_id, 2, draw)` 先按所有候选行各自的权重抽一行，再移除相同互斥键的所有行。例：攻击类两行权重 2、3，防御类一行权重 4，第一次总权重为 9。命中任一攻击行后，下次上界为 4。若要求抽取 3 行，只有两组，直接返回 None 且不调用 draw。可指定多个不同的必填标量键列，按完整元组分组。此选项只影响无放回抽取，单抽、过滤抽取、总权重保持原义。

## Rust 反向关联

在商品表的外键中声明目标道具行上的反向方法。

```toml
[[tables.foreign_keys]]
name = "goods_item"
fields = ["item_id"]
target_table = "items"
linked_field = "item"
reverse_field = "shop_goods"
```

`item.shop_goods(&data)?` 返回引用此道具的所有商品行，类型为 `Vec<&GoodsRow>`（假设来源表名为 goods）。没有引用时返回空列表，来源表加载错误向调用方传播。可单独声明 `reverse_field`，无须先调用 link。字段内联外键也可声明它。支持 CollectionTable 的必填单列、复合键和单列标量数组外键。数组中多次引用同一目标只返回一次来源行。来源表、外键、来源字段、目标表、目标唯一索引及其键字段均须对当前目标可见。Schema Doc 的 hidden 或 internal 行只供审阅，不代表可调用。目标行方法名应避开字段和其他生成方法。结构体成员、可选来源字段和 ObjectTable 不提供反向方法。

## 跨语言索引能力矩阵

表中列出显式声明的 CollectionTable 索引。标准 C++ 与 Unreal C++ 分列。Lua 指 `lua_table` 内嵌数据模块。以下按目标可见、字段类型可用、使用默认命名说明。

| 查询或声明 | Rust | C++ | Unreal C++ | C# | Java | TypeScript | Lua | GDScript | Go | Python |
|---|---|---|---|---|---|---|---|---|---|---|
| 单列或复合键、主键及唯一精确查询 | 支持 | 支持 | 支持 | 支持 | 支持 | 支持 | 支持 | 支持 | 支持 | 支持 |
| 非唯一精确分组 | 支持 | 支持 | 支持 | 支持 | 支持 | 支持 | 支持 | 支持 | 支持 | 支持 |
| `ordered` 的 lower / upper bound | 后缀迭代器 | 行指针 | 行指针 | 位置 | 位置 | 仅精确 | 仅精确 | 仅精确 | 仅精确 | 仅精确 |
| `ordered` 的 range | [lo, hi) | [lo, hi) | [lo, hi] | [lo, hi] | [lo, hi] | 无 | 无 | 无 | 无 | 无 |
| floor / ceil、prev / next、first / last | 支持 | 无 | 无 | 无 | 无 | 无 | 无 | 无 | 无 | 无 |
| `order_by` 组内排序及边界查询 | 支持 | 仅分组 | 仅分组 | 仅分组 | 仅分组 | 仅分组 | 仅分组 | 仅分组 | 仅分组 | 仅分组 |
| 非唯一索引等概率随机（有分组键） | 支持 | 无 | 无 | 无 | 无 | 无 | 无 | 无 | 无 | 无 |
| `weighted` 总权重、单抽、过滤、无放回和 `distinct_by` | 支持 | 仅分组 | 仅分组 | 仅分组 | 仅分组 | 仅分组 | 仅分组 | 仅分组 | 仅分组 | 仅分组 |
| `interval` 区间、`inverted` 倒排、非空 `where` | 支持 | 跳过 | 跳过 | 跳过 | 跳过 | 跳过 | 跳过 | 跳过 | 跳过 | 跳过 |
| 外键 `reverse_field` 反向方法 | 支持 | 无 | 无 | 无 | 无 | 无 | 无 | 无 | 无 | 无 |
| `dense`、`prefix_sum` 与相容索引存储复用 | 支持 | 默认存储 | 默认存储 | 默认存储 | 默认存储 | 默认存储 | 默认存储 | 默认存储 | 默认存储 | 默认存储 |

- **仅精确 / 仅分组** 表示仍能按完整键取行或行组，不提供该行所述增强。Lua 统一通过 `get_<索引名>` 返回一行或行数组，未命中为 `nil`。Go 直接使用索引名的 PascalCase 形式。GDScript 按唯一性分别生成 get 和 find，跳过缺失可选键的行。支持通过[生成器策略](03-configuration.md#生成器策略)报告缺失能力。
- **跳过** 表示整个索引及其查询方法都不生成。该规则优先，例如带非空 `where` 的 weighted 索引在非 Rust 后端连普通分组也不生成。**默认存储**表示保留原查询接口，导表仍检查 Meta 和数据约束。
- 主索引或主键列隐藏会报错。二级索引自身不可见，或键、排序、权重、互斥、过滤、端点任一依赖列隐藏，均跳过该索引。跨端共用 Meta 时，可用 `export_when` 限定索引目标。
- **端点示例**：键为 1、2、3 时，范围参数 (1, 3) 在 Rust 和标准 C++ 返回 1、2，在 Unreal C++、C# 和 Java 返回 1、2、3。请传入 lo ≤ hi。`kind = "interval"` 的 `bounds` 只控制点落入区间的规则，不改变 ordered 的范围查询。

测试按语言表头核对矩阵每一行，并在同一批测试中检查生成的查询接口。验证见[八种代码生成器对照](../../src/generator/index_tests.rs)和 [Lua 导出与执行测试](../../src/generator/lua/tests.rs)。

## Rust 索引存储选择

默认精确查询使用哈希表，默认加权单抽按组内顺序线性扫描。需要优化时给索引增加 `storage`，查询方法和返回值保持不变。其他语言沿用各自的存储实现。存储选择不改变数据文件内容。

```toml
[[tables.indexes]]
name = "by_level"
fields = ["level"]
unique = true
storage = "dense"

[[tables.indexes]]
name = "by_pool"
fields = ["pool_id"]
kind = "weighted"
weight = "weight"
storage = "prefix_sum"
```

| 选择 | 适用情况 | 成本与限制 |
|---|---|---|
| `dense` | 等级、连续编号等单列必填整数唯一键，可作主键，也可叠加 ordered | 按最小键偏移做 O(1) 查询，每个槽位一个 usize。支持负数、非零起点和少量空洞，空洞与范围外均返回 None。 |
| `prefix_sum` | 反复对同一个静态权重池单抽或读取总权重 | 组定位后总权重 O(1)，单抽 O(log n)，n 是组大小。构建前缀和时每份缓存按全表行数额外分配每行 8 字节，含被 where 排除的行。 |

稠密索引按当前目标可见行计算跨度 `max - min + 1`。跨度不能超过行数的 4 倍，也不能超过 16,777,216 个槽位。空表允许加载。导表及 Rust 加载都会检查上限。稀疏 ID 请省略 storage。仅需要访问连续的行序号时可使用 preserve_source_order。

前缀和保留排序、过滤后的票号映射。空组、非正权重、总权重超出 i64 或票号越界的处理与线性单抽一致。动态过滤和无放回抽取会改变候选集合，仍按当次候选求和。

同一张表内，键列、唯一性、存储形式、过滤、排序、列表展开和区间配置相同的索引自动复用底层行号，每个名字仍生成各自的方法。普通分组可以和加权分组共用行号。只有权重列也相同的前缀和索引才会共用累计值。先看[选型、实测与排错](../Manual/index-operations.md)，再按项目复测。详见[性能测试方法](../Tech/build-benchmarks.md#rust-运行时索引基准)。
