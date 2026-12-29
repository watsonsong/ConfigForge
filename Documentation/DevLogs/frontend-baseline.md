# 文件前端 P0 基线与 P1 回归

2026-12-29，macOS arm64，Rust 1.99.1。当前接口见[项目加载](../Implementation/03-project-module-detail-design.md#33-文件前端)，计划见[多格式前端与模块](../Implementation/03a-frontends-and-modules.md)。

## 对照方法

ConfigForge 基于 1b3d1533031e8248a166df1589c0b9a857f8d0b0。开始前工作区已有索引存储等未提交变更，这些索引变更后续单独提交为 41f6a37。先从当时工作区执行 cargo build --locked --bin config-forge 并保存副本。GameConfig 取 c7f52f7bab5f248c50d6c53a0377c4fbb0cafff3，工具锁指向 b10cdeb94583594170561dfe11b026741fd556c9。开发版前后对照与锁定版本核验分开进行。

1. 复制标准项目输入，排除遗留 out。另取两份 GameConfig 的入口、Meta 和 Data，第二份按计划仅补六条导入边。均在隔离目录执行，不发布到游戏仓库。
2. 在同一绝对路径依次用改动前后 CLI 执行 --project 和 --all-targets。GameConfig 还执行源数据审计、业务检查和双端 Review 快照。文档与报告带生成时间，配对运行在同一秒进行。比较文件集合与 SHA-256，排除锁文件，不删改产物字段。
3. 比较独立 schema project、meta、validator 输出。对环、语法错误、缺失文件、重复声明分别比较构建和 Doctor 的退出状态及 JSON 诊断。用隔离副本运行 GameConfig 的 Python 工具测试，每份副本只登记对应本地测试二进制的摘要，保留原仓库的锁和 Schema。
4. 单独从锁定提交归档离线构建，复核三份已入库 Schema 和双端数据。无需切换两个仓库的分支。

## 结果与边界

| 输入 | 输出目录内文件数 | 重构前后 |
| --- | ---: | --- |
| 标准工程 | 126 | 完全一致 |
| GameConfig 原始输入 | 94 | 完全一致 |
| GameConfig 补导入的副本 | 94 | 完全一致 |

三份 CLI Schema 逐字节一致。八组错误路径对照一致。ConfigForge 全套测试通过 956 项，忽略 3 项。首次基线中 C++ 缺少 algorithm，临时 Rust 工程无法访问 registry。显式提供 SDK 中的 libc++ 头文件目录、解析依赖后离线重跑通过。可选 C++ 标准工程运行时依赖不可用，此项未覆盖，Unreal 读取器和 C++ 编译测试通过。

**版本差异**。锁定提交的三份 Schema 均与 GameConfig 入库内容相符。工作区在 P1 之前已新增索引和反向外键选项，project 和 meta 两份 Schema 与锁定版本不同。在 GameConfig 隔离副本中分别运行 51 项工具测试，前后均通过 50 项，只有 test_pinned_schemas 失败。以锁定提交重新构建的 CLI 单独运行此检查通过。未更改生产锁或入库 Schema。锁定版和本次开发版的服务端 25 份、客户端 18 份数据文件逐字节一致。

**顺序风险**。另行比较同一旧版工具处理原始输入与补边副本，Inventory 会先于 Items 合并。两端 JSON 一致，但 Rust、Unreal 源码、文档及产物摘要发生变化。P1 保持原始顺序。P2/P3 应将导入可达性与发布顺序分开验收，以入口原有清单顺序作为候选，先验证覆盖关系、目标及声明顺序，再决定切换。不能仅凭数据一致批准替换已发布代码。

**值模型边界**。外部前端可通过 ConfigValue、ConfigTable 构造声明，不需要先拼装 TOML。底层暂沿用原类型，避免破坏外部 Rust 结构体字面量、日期和选项反序列化。P1 没有引入独立的新值域、直接可见、YAML 或 DSL。
