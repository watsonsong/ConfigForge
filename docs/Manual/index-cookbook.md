# Index Cookbook · 六个运行时查询实例

用[标准工程](../../tests/fixtures/standard_project/ConfigForge.toml)的默认 client 目标复现第 7～12 课。不要附加 s1 标签，它会覆盖木材的价格。示例中的声明已经放进各表，复制到其他项目时放在对应 `[[tables]]` 下。Rust 片段假定 `data: &impl GameDataAccess`，示例用 `unwrap()` 断言已知记录存在。业务代码需分别处理加载错误和未命中。

```bash
config-forge --project standard/ConfigForge.toml --target client
```

从示例包 README 所在目录执行，查看 `standard/out/client_code/rust` 和同版数据。只下载示例包时到这里即可。

**可选 · 源码仓库验证**　准备 Rust 和相应的运行时工具链，切换到源码仓库根目录后执行。

```bash
cargo test --test cli_integration standard_project::standard_project_generated_code_loads_exported_runtime_data
```

此命令在测试目录内重新构建工程，用真实读取器运行[查询断言](../../tests/fixtures/standard_project/harness/rust/lib.rs)。如需跨端使用，先查[能力矩阵](../Design/04a-index.md#跨语言索引能力矩阵)。

## 07 查一个道具或一组道具

[动手试第 7 课](html/index.html#lab-lookup)

[道具表](../../tests/fixtures/standard_project/meta/items.toml)把材料、武器和护甲合并。`by_id` 是唯一主索引；多个道具可以有相同品质，`by_rarity` 使用非唯一分组。[掉落表](../../tests/fixtures/standard_project/meta/gameplay.toml)里同一条目号可以在不同池中重复，因此使用两个字段作主键。

```toml
[[tables.indexes]]
name = "by_rarity"
fields = ["rarity_id"]
```

```rust
let items = data.items().unwrap();
let drops = data.loot_pools().unwrap();
assert_eq!(items.get_by_id(2001).unwrap().price, 5);
assert_eq!(items.iter_by_rarity(2).len(), 4);
assert_eq!(drops.get_by_pool_entry(100, 1).unwrap().item_id, 2001);
assert_eq!(drops.get_by_pool_entry(200, 1).unwrap().item_id, 3001);
```

需要遍历时用 iter，只有确实需要一个引用列表时才用 find。缺失的唯一键返回 None，空组可以直接遍历。

## 08 用累计经验反查等级

[动手试第 8 课](html/index.html#lab-growth)

[职业等级表](../../tests/fixtures/standard_project/meta/characters.toml)按职业定位，再按最低累计经验排序。额外的唯一索引 `by_threshold` 防止同职业两级使用相同门槛。`classes.by_id` 的职业编号为 1、2、3，适合演示 dense 存储。

```toml
[[tables.indexes]]
name = "by_class_exp"
fields = ["class_id"]
order_by = ["min_exp"]
```

```rust
let levels = data.class_levels().unwrap();
assert_eq!(levels.floor_by_class_exp(1, 350).unwrap().level, 3);
assert_eq!(levels.floor_by_class_exp(2, 350).unwrap().level, 2);
assert_eq!(levels.next_by_class_exp(2, 350).unwrap().min_exp, 400);
```

游侠距离下一级还差 50。经验恰为 400 时，ceil 仍命中 400，next 已经没有下一条。示例只配置了三级，不能由此推断整款游戏的等级上限。

## 09 按权重分配票号

[动手试第 9 课](html/index.html#lab-tickets)

[池 100](../../tests/fixtures/standard_project/data/loot_pools.csv)的矿石、木材、药草权重依次为 50、30、20。

```toml
[[tables.indexes]]
name = "by_pool"
fields = ["pool_id"]
kind = "weighted"
weight = "weight"
storage = "prefix_sum"
```

```rust
let drops = data.loot_pools().unwrap();
let hit = drops.choose_by_pool(100, |n| { assert_eq!(n, 100); 50 }).unwrap();
assert_eq!(hit.item_id, 2002);
```

票号从 0 开始，50 是木材的第一张票。固定票号只用于测试。业务层应均匀生成 `[0, n)` 内的整数。改成 5、3、2 后比例不变，但标准工程单独设置了 `kind = "sum"`、`equals = 100` 的校验要求，实际改表还需同步调整校验器的 `equals`。

## 10 抽两件不同类别的奖励

[动手试第 10 课](html/index.html#lab-exclusion)

在 `by_pool` 旁另建 `by_family`，沿用相同键和权重，增加 `distinct_by = ["reward_group"]`。两个查询共享分组和前缀和。先后两张票都取 0 时，结果如下。

```rust
let drops = data.loot_pools().unwrap();
let rows = drops.choose_unique_by_pool(100, 2, |_| 0).unwrap();
let groups = drops.choose_unique_by_family(100, 2, |_| 0).unwrap();
assert_eq!(rows[1].item_id, 2002);
assert_eq!(groups[1].item_id, 2003);
assert!(drops.choose_unique_by_family(100, 3, |_| panic!()).is_none());
```

矿石、木材同属组 1，药草属组 2。首抽矿石后，按行移除还剩 50 张票，按组移除只剩 20 张。装备系统可把奖励组替换成词缀类别。若只需排除已拥有的道具再抽一次，用 `choose_filtered_by_pool(100, |r| r.item_id != 2001, draw)`。

## 11 按玩家等级取候选

[动手试第 11 课](html/index.html#lab-intervals)

```toml
[[tables.indexes]]
name = "by_eligible"
kind = "interval"
fields = ["pool_id"]
start = "min_player_level"
end = "max_player_level"
bounds = "closed"
overlap = "allow"
```

```rust
let drops = data.loot_pools().unwrap();
assert_eq!(drops.iter_active_by_eligible(100, 20).count(), 3);
assert_eq!(drops.iter_active_by_eligible(100, 23).count(), 0);
assert_eq!(drops.iter_active_by_eligible(200, 23).count(), 2);
```

同池多行可同时有效，使用 allow。若需要按等级抽一件，调用 `choose_filtered_by_pool` 并传入 `|r| r.min_player_level <= level && level <= r.max_player_level`。独立的 `by_pool` 单抽不会自动套用另一个索引的区间。

## 12 从道具反查掉落来源

[动手试第 12 课](html/index.html#lab-origins)

在 `loot_pools.item_id` 的原外键加入 `reverse_field = "drop_entries"`。要从一个前置任务查后继任务，在 quests 上展开数组。只看普通品质的某个价格时，给 items 单独建条件索引。

```toml
# quests
[[tables.indexes]]
name = "by_prerequisite"
fields = ["prerequisite_quest_ids"]
kind = "inverted"

# items
[[tables.indexes]]
name = "by_common_price"
fields = ["price"]
where = { rarity_id = 2 }
```

```rust
let items = data.items().unwrap();
let sources = items.get_by_id(2001).unwrap().drop_entries(data).unwrap();
assert_eq!(sources[0].pool_id, 100);
assert_eq!(items.iter_by_common_price(8).len(), 0);
assert_eq!(data.quests().unwrap().iter_by_prerequisite(5001).len(), 2);
```

价格 8 的药草品质为 3，所以仍可按 ID 查到，却不在普通品质价格索引中。客户端后继任务是 5002 和 5003，服务端过滤掉了 5002。倒排查询只表示直接依赖，是否解锁还需检查玩家状态。

[互动教程](html/index.html#lab-lookup) · [索引设计](../Design/04a-index.md) · [运行时接入](runtime-integration.md)
