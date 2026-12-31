# Python 后端开发计划

[产品提案](../Design/README.md#python-后端规划) · [新语言接入](../Implementation/09h-codegen-generator-api-and-tests.md) · [读取契约](../Implementation/09a-codegen-runtime-reader-contract.md) · [标准工程](../../tests/fixtures/standard_project/ConfigForge.toml)

**P0–P6 本地实现**。Python 3.9.6 与 3.12.16 已通过[真实导出与读回](../../tests/fixtures/python/check.py)。[生成器](../../src/generator/python.rs)和[运行时](../../runtime/python/config_forge_runtime.py)支持 JSON、bin、MessagePack 全量和同步按表加载。下表保留原估算。远端结果见[三平台验收](#三平台验收)。

## 用户第一次能做什么

给标准工程的 client 目标增加一个代码任务，与已有 JSON 任务一起导出。把生成模块和同版运行时放到 Python 导入路径下，脚本就能按 ID 查道具。以下配置放在 client 目标的导出任务中。

```toml
[[targets.exports]]
type = "python"
output = "out/client_code/python"
file_name = "client_config"
```

```python
from client_config import GameData
from config_forge_runtime import FileLoader

data = GameData.load(FileLoader("out/client_data/json", format="json"))
ore = data.items.get_by_id(2001)
assert ore is not None and ore.price == 5
assert ore.stack is not None and ore.stack.max_stack == 999
```

生成文件只包含类型、解析和查询逻辑。这样一次导出可供不同语言共用，单纯改价也无需更新 Python 源码。首版建议用纯 Python 标准库，随 Runtime ZIP 提供源码，避免为离线工具准备本地扩展或下载依赖。暂缓 PyPI 发布、异步接口、进程内热更新和高级索引。

## 交付顺序

按一名熟悉 Rust 与 Python 的开发者全职投入估算，含每步的测试和说明。人日为规划值，不含外部评审、业务迁移或正式发布等待。

| 阶段 | 前置 | 人日 | 交付和通过条件 |
| --- | --- | ---: | --- |
| P0 验证接入方式 | 无 | 1–2 | 用真实导出数据和最小手写样例验证上述 API、只读字段、错误路径与宽整数。用现有[示例脚本](../../README.zh-CN.md)的 Python 3.9 基线和 [CI](../../.github/workflows/ci.yml) 的 3.12 做兼容性试验，再定最低版本、模块名及类型检查工具。 |
| P1 接入导出任务 | P0 | 2–3 | 注册仅需 Meta 的生成器，打通路径规划、命名校验、Schema、编辑器提示和 doctor。移走数据文件并在无 Python 的环境中执行仅代码任务，仍可生成语法有效的模块。非法配置在写出前失败。 |
| P2 生成类型并读 JSON | P0，联调需 P1 | 3–4 | 提供运行时源码包和文件加载器，生成集合行、单例、枚举、结构体、片段和列表的解析函数。用实际生成的模块完成全量加载。静态检查应能发现字段拼错和对只读字段赋值。 |
| P3 验收 JSON 试用版 | P1、P2 | 2–3 | 提供主键、唯一键、复合键、分组查询。为声明了 `linked_field` 的单值、复合和列表外键生成正向访问器。跑通下文的客户端查询、改价和错误恢复。 |
| P4 接通服务端 bin | P3 | 3–4 | 按 [CFGB v1](../Implementation/13-runtime-binary-format-detail-design.md)实现读取器。标准工程分别生成 client_config 和 server_config，两个模块可在同一进程导入。客户端 JSON 与 bin 查询一致，服务端 bin 通过字段隔离和错版检查。 |
| P5 按表加载与性能 | P3，双端验收需 P4 | 2–3 | 提供同步按表访问和预加载。验证只打开访问的表、成功后复用、失败后可重试。测量标准工程和增加 10 万行材料后的导入耗时、全量加载、首次查表、重复查询及峰值内存。 |
| P6 分发与回归 | P4、P5 | 3–4 | 接入运行时包、示例、双语手册与三平台 CI。在仓库外解压同版 CLI、Runtime 和 examples，离线完成导出、导入、查询、改价及整套回退。 |

**累计估算**　P0–P3 为 8–12 人日，适合先给工具作者试用。到 P4 为 11–16 人日，可验证标准双端。完成 P6 为 16–23 人日。若安排两人，P0 后可并行开发 P1 和 P2 的通用读取器。注册表、Schema、标准工程和目录示例在 P3 联调通过后一起合入。

**MessagePack 已本地实现**　按[实际导出器](../../src/generator/messagepack/mod.rs)限定支持范围。JSON 和 MessagePack 都使用具名字段，只有 bin 校验布局版本。见[三格式验证](#messagepack-三格式验证)。

## 各阶段易漏的检查

- **P1 工具链**　参考 [Go](../../src/generator/go.rs) 和 [GDScript](../../src/generator/gdscript.rs)，在 [generator](../../src/generator/) 下实现 `ArtifactGenerator` 和 `CodeGenerator`，复用 CodeModel、目标投影和 ArtifactSink。[注册表](../../src/generator/registry.rs)接入后同步[策略](../../src/generator/policies.rs)、[配置 Schema](../../src/config_schema/model.rs)、[LSP](../../src/cli/lsp/hints.rs)、[语言目录](../../tools/docs/catalog.mjs)与[双语示例](../../tools/docs/catalog-examples.mjs)。[doctor](../../src/build/doctor/tools.rs) 仅在所选任务检查运行环境时探测解释器。验证 TOML、YAML、CFS、dry-run 和默认写出失败后保留原产物。
- **P1 导入与命名**　文件名决定导入名，生成注释用 `#`。检查关键字后缀和报错策略、转义后重名、生成方法冲突，以及与运行时或其依赖模块同名的文件。保留数据原名，测试中文、引号、换行和反斜杠。导入模块时不读表。
- **P2 数据边界**　运行时按逻辑表名打开 reader，生成代码按 Reader 1.0 解析字段。新增表或字段无需修改 loader。建议用冻结的 dataclass、Enum、元组和类型注解。必填缺失或 null 报错，可选缺失或 null 返回 `None`，保留零、空串、空列表和 `False`。对整数按声明检查范围，禁止经浮点中转，布尔值不得充当整数键。文本布尔按契约解析，覆盖 `"false"`。
- **P3 查询边界**　单条未命中返回 `None`，空分组返回空元组，重复唯一键使加载失败。复合键按声明顺序构造元组。隐藏主键报错，依赖隐藏字段的次级索引跳过。沿用[生成器策略](../Design/03-configuration.md#生成器策略)的 skip、warn、error。对 ordered 仅保留精确查找，对 order_by 和 weighted 仅保留分组，含 where 的索引不得生成无过滤查询。
- **P4–P5 失败恢复**　错误保留 `CF_RT_*` 码、表名和可用的行号、字段路径。验证长度上限、可选位图边界、截断和多余尾部。完成解码、尾部检查和建索引后才能缓存。全量加载失败不返回部分实例，预加载失败保留已成功的表。首次按表加载用计数 loader 验证。首版按单线程同步使用估算，共享实例并发首次加载另行评估。

## 用同一份业务数据验收

规划时在临时副本用本地 `config-forge 0.1.0` 导出[标准工程](../../tests/fixtures/standard_project/)和[整数工程](../../tests/fixtures/integer_widths/)。已核对两个目标的格式、JSON 值、改价前后的 bin 文件头与负载。当前 Python 验证范围以[集成测试](../../tests/python_runtime.rs)为准。

1. **查表与关联**　物品 2001 的价格为 5，堆叠上限为 999。职业等级复合键 (1, 2) 的最低经验为 100。稀有度 2 的分组依次为 2001、2002、3001、4001。单例 game_rules 的初始物品关联按顺序返回 2001、2002。检查服务端物品类型不暴露[客户端专属字段](../../tests/fixtures/standard_project/meta/items.toml) name 和 skill。
2. **只改数据**　在副本中把[材料表](../../tests/fixtures/standard_project/data/materials.csv)的 2001 价格从 5 改成 6，导出到新目录。默认文件头下生成源码逐字节不变，用已导入模块创建新实例读到 6，旧实例仍为 5。按表加载期间保持各实例的数据目录不变。启用 Python 前后，其他语言和数据产物保持一致。
3. **JSON 错误和整数边界**　在 items.json 副本中删除首行的 price，加载应报 `CF_RT_NOT_FOUND` 并指向 `rows[0].price`。恢复文件后可重新加载。整数工程精确还原最小 int64、最大 uint64 和列表元素。复用[共享读值与错误样本](../../tests/fixtures/runtime_reader_compliance/)核对错误类别和路径。
4. **bin 错配**　客户端读取服务端的 items.bin 应报 `CF_RT_SCHEMA_MISMATCH`。更改可见字段布局后读旧 bin 也应失败，换回匹配文件可重试。
5. **交付检查**　参照[现有集成测试](../../tests/go_runtime_compliance.rs)用 Rust 驱动真实 Python 进程。执行 `cargo fmt --check`、`cargo test --locked` 和可用时的 `cargo lint`。按[测试矩阵](test-ci-matrix.md)在 Linux、Windows、macOS 验证必需任务确实运行。按[文档流程](documentation-maintenance.md)复验 Schema、目录及示例。扩展[运行时打包器](../../tools/distribution/runtime_bundle.py)和[示例打包器](../../tools/distribution/case_bundle.py)，覆盖缺件、混版、仓库外导入和非零退出。通过后按实测范围更新能力矩阵。

## P4–P6 本地验收

2026-12-31，macOS ARM64。使用 release CLI 0.1.0、标准工程和[测试脚本](../../tests/fixtures/python/check.py)核对客户端 JSON 与 bin 的可见表及单例值，检查服务端 bin 的字段隔离。测试覆盖整数极值、7/8/9 和 255/256/257 个可选槽、错版、混用目标、截断、尾部垃圾、行数限制与失败重试。mypy 1.15 检查运行时和生成模块，并用错误字段名与只读赋值验证诊断。

- 生成模块包含每表 revision。Loader 按逻辑名返回 JSON 对象或 CFGB 字节串。bin 解码先核对版本、头长度与 revision，完成尾部检查后才交给表构造函数。默认上限是 64 MiB 文件、100 万行、列表 100 万项、单字符串 16 MiB、嵌套深度 128，可通过 `FileLoader(..., limits=Limits(...))` 调整。
- `LazyGameData` 的每个属性只在成功返回后缓存。加载某行时不展开关联。查询关联才读取目标表，预加载按模型顺序执行。全量入口使用相同的访问器构造独立的 GameData。支持单线程同步调用。
- [包验收](../../tools/distribution/check_python.py)在隔离目录用解压后的 macOS ARM64 CLI、examples 和 Runtime 完成内置与外置两种读取。移走内置模块后外置读取仍成功，移走外置模块或修改版本号时失败。验证了物品改价 5 → 6 → 5 和三个附件的摘要。此处记录本地验收，未发布正式版本。

### 大表测量

运行 `python3 tools/agent_work.py run -- python3 tools/python_acceptance.py`，测量工具需要 Python 3.11+。下表用 Python 3.12.16 在标准工程增加 10 万行材料。各组合使用独立进程，每项一次，首次查询含文件读取、解析及建索引，已排除模块导入。重复查同一 ID 10 万次取平均。峰值包括解释器。结果用于记录量级，不能据此设回归阈值。

| 目标与格式 | 方式 | 导入 ms | 至首次查到物品 ms | 重复查询 µs | 峰值 MiB |
| --- | --- | ---: | ---: | ---: | ---: |
| client JSON | 全量 | 25.88 | 862.59 | 0.246 | 148.4 |
| client JSON | 按表 | 16.96 | 782.13 | 0.241 | 148.8 |
| client bin | 全量 | 17.59 | 675.72 | 0.229 | 78.7 |
| client bin | 按表 | 19.89 | 683.59 | 0.243 | 78.6 |
| server bin | 全量 | 29.21 | 678.97 | 0.237 | 70.7 |
| server bin | 按表 | 17.16 | 576.21 | 0.258 | 70.8 |

首次查询正好访问扩大的 items 表，因此按表加载仍要解析这 10 万行。若只需要其他表，可以通过按表入口避开这部分代价。

## MessagePack 三格式验证

2026-12-31。纯 Python 读取器解码字符串键映射、数组、UTF-8 字符串和 float64，复用具名字段解析器、索引及关联查询。默认限制每个文件 4,194,304 个节点，键和值各计一个。通过 `Limits(max_messagepack_nodes=...)` 可调整该预算。另检查嵌套深度、剩余字节、行数及列表和字符串长度。未知标记、二进制值、扩展、非字符串键返回 CF_RT_UNSUPPORTED。截断、重复键和尾部垃圾返回 CF_RT_DECODE。

[运行测试](../../tests/fixtures/python/check.py)比较 client 的 JSON、bin、MessagePack 和 server 的 bin、MessagePack，覆盖全量与按表读取、复合键、分组、关联、宽整数、坏包修复后重试。用[发行示例](../../tools/distribution/cases/python_example.py)复验十种目标、格式、加载方式组合及改价还原。命令见[测试矩阵](test-ci-matrix.md#python)。

同一台 macOS ARM64、Python 3.12.16，使用[测量脚本](../../tools/python_acceptance.py)增加 10 万行材料。下表为这轮各组合的单次测量，包含加载及首次物品查询，排除导入。延迟方式首次访问的就是大表。

| 目标与格式 | 全量 ms | 按表 ms | 全量峰值 MiB | 按表峰值 MiB |
| --- | ---: | ---: | ---: | ---: |
| client JSON | 705.50 | 674.11 | 148.8 | 149.2 |
| client bin | 585.99 | 538.18 | 79.2 | 79.2 |
| client MessagePack | 1057.68 | 943.71 | 149.2 | 149.3 |
| server bin | 475.95 | 440.60 | 70.7 | 71.0 |
| server MessagePack | 833.73 | 813.46 | 130.8 | 131.1 |


## 三平台验收

[独立分支](https://github.com/watsonsong/ConfigForge/tree/ci/python-three-formats)从远端主线 `b8ab34f` 引入 Python 验收所需的改动。[首轮运行时测试](https://github.com/watsonsong/ConfigForge/actions/runs/52988626490)在 Windows x64、Ubuntu 24.04 x64、macOS 15 Intel 上分别使用 Python 3.9 和 3.12，六组均通过。每组都由本机 CLI 生成配置，核对 client 的 JSON、bin、MessagePack 和 server 的 bin、MessagePack。

[完整验收 135cb46](https://github.com/watsonsong/ConfigForge/actions/runs/52989023777) 的 15 项任务均成功，含 6 项运行时测试、3 项原生 Release 构建和 6 项解压验收。三个平台使用各自的 CLI 和同一份 Linux 构建的完整 examples、Runtime ZIP（0.1.0）。每个 Python 版本均验证内置与独立运行时、全量与按表加载、主键与复合键、分组与关联查询、改价 5 → 6 → 5，并确认拒绝错版、缺少 MessagePack 映射或缺少读取模块的包。

独立分支仅运行 Python 相关任务，未发布正式版本。[主线工作流](../../.github/workflows/ci.yml)复用已有打包任务，Python 验收步骤与独立分支一致。运行条件见[测试矩阵](test-ci-matrix.md#python)。
