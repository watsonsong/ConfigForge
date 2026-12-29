# Index 选型、性能与排错

先从[查询实例](index-cookbook.md)选择能表达业务规则的索引，再看[跨语言矩阵](../Design/04a-index.md#跨语言索引能力矩阵)。本页的存储选项和抽取方法面向 Rust。其他后端共用 Meta 时仍会执行导表校验。

## 先确定查询范围

| 业务问题 | 首选 | 容易忽略的区别 |
|---|---|---|
| 找一个道具，或找某池的第一个条目 | 唯一键 id，或复合键 pool_id、entry_id | 池内编号单独使用会冲突 |
| 找职业当前等级 | class_id 分组，按 min_exp 排序，取 floor | 全表 ordered 的相邻行可能属于另一职业 |
| 找现在有效的所有奖励 | interval，允许重叠时遍历 active | 只查起点无法识别过期行 |
| 抽两件不同类别的奖励 | weighted、distinct_by 和 choose_unique | 普通单抽不会自动去重 |
| 按前置任务找后继，或按道具找掉落来源 | 数组元素用 inverted，已有外键用 reverse_field | 两者都只查直接关系 |
| 只收录某品质道具 | 固定条件用 where | 玩家等级、已拥有物品等动态条件在调用时判断 |

在已解压的示例包根目录运行下列命令。第二条会写入 standard/out，打开 schema_docs/loot_pools.md 或 schema_docs_html/loot_pools.html。先看 Export，再对照 Query (Rust)、Rules 和 Storage。标准工程的 schema_docs 合并 client 与 server 标签，不能替代单端验证。

```sh
config-forge --project standard/ConfigForge.toml --target client --dry-run --diagnostic-format json
config-forge --project standard/ConfigForge.toml --target schema_docs
```

## 13 连续 ID 的存储成本

[打开槽位实验](../Design/html/index.html#lab-dense)。classes 的 ID 为 1、2、3。平移为 1001、1002、1003 仍只需三个槽位。改成 1、2、12 则需要十二个槽位，刚好达到三行的限制。把 12 改为 13 就会失败。

按目标可见行算跨度，必须同时满足跨度 ≤ 4 × 行数和跨度 ≤ 16,777,216。64 位环境中每槽位按 8 字节估算，不含行数据、容器头和额外排序结构。只想按来源行号访问时考虑 preserve_source_order。保留稀疏业务编号时省略 storage。

## 14 权重池的构建和查询成本

[打开权重成本实验](../Design/html/index.html#lab-cost)。先确认每次抽取的候选是否固定。小池、低频抽取可以先用默认线性实现。大池频繁单抽时，prefix_sum 将组内查找降为二分，读取总权重也能复用缓存。动态过滤和无放回仍需重算候选。两个权重索引的键、顺序、过滤等配置一致且权重列相同，可以共享前缀和，详见[存储规则](../Design/04a-index.md#rust-索引存储选择)。

以下是 2026-12-29 在 macOS arm64 上运行一次[百万行基准](../Tech/build-benchmarks.md#rust-运行时索引基准)的五轮中位数。精确查询为一百万次，权重查询为两万次，分成一千组，每组一千行。峰值为整个进程 RSS。只比较同一对场景，数值不作为 CI 性能门槛。

| 场景 | 构建 ms | 整批查询 ms | 峰值 MiB |
|---|---:|---:|---:|
| 哈希 | 27.109 | 49.774 | 100.5 |
| dense | 1.626 | 8.974 | 39.8 |
| 线性权重 | 6.673 | 38.751 | 48.1 |
| prefix_sum | 17.235 | 6.200 | 55.7 |
| 两个索引共享 | 16.764 | 6.211 | 55.7 |
| 两个索引独立 | 29.409 | 5.069 | 79.3 |

本次前缀和多花约 10.6 ms 构建，整批查询节省约 32.6 ms。共享主要减少重复构建和内存，单次查询不保证更快。评估自己的项目时按一次加载到下一次重载之间的抽取量比较总耗时，并先核对查询结果。

## 常见故障的复现与修复

在副本中一次只改一处。对同一目标和标签重跑预检。运行时案例用固定票号复现，导表成功也要验证业务查询。

| 复现条件 | 现象 | 修复与复验 |
|---|---|---|
| 把复合键写成两次 pool_id | CF_META_DUPLICATE_FIELD_NAME | 恢复 pool_id、entry_id 两列，检查关联和调用参数顺序 |
| 两个 Lua 索引命名为 ByCode 和 bycode | 归一化后产生相同的 get_bycode | 取不同名称，更新调用者，再实际加载模块 |
| 可选键缺失，Lua 查不到某行 | 二级索引省略不完整键，主键缺失则导出失败 | 先按完整主键查原行，区分 nil、0 和 false，见[空值规则](../Design/04a-index.md#空值与缺失键) |
| 外键依赖仅服务端可见的目标索引 | 客户端文档默认省略该关系，代码生成可能报错 | 按同一组标签检查两端表、字段和目标索引，必要时只在服务端导出外键 |
| 把第二个道具 ID 改成 2001 | CF_DATA_DUPLICATE_KEY | 核对主键、覆盖源与引用，恢复唯一 ID，再查 2001 和缺失的 404 |
| 只在 server 导出权重列 | 客户端缺少整个二级索引 | 检查索引及依赖列的 export_when，核实目标语言，避免为补方法泄露服务端字段 |
| 把池 100 改成 5、3、2 | 比例不变，但 sum 校验失败 | 恢复 50、30、20，核对项目 equals。另查单项非正、总和溢出或票号等于上界导致的 None |
| 池 100 按组抽三件 | 只有两组，直接返回 None | 降为两件，两轮取票 0，应得 2001、2003 |
| 游侠经验 400 用 next | 跳过相等行，结果为空 | 当前等级用 floor，恰好命中三级 |
| 三行的 ID 跨度达到 13 | spans too many slots | 省略 dense，保持外键不变，再验证首尾键和空洞 |
| 池 100 改成 overlap = "forbid" | overlapping intervals | 同时生效的奖励应允许重叠。闭区间 20 级命中三行，21 级零行 |
| 以 3 为 ordered 范围上界 | 部分后端包含 3，部分不含 | 对 1、2、3 做端点测试，按矩阵处理。修改 interval.bounds 不会改变范围查询 |

[索引设计](../Design/04a-index.md) · [运行时接入](runtime-integration.md) · [实战回归](../../tests/fixtures/standard_project/harness/rust/lib.rs)
