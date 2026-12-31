# Kotlin/JVM 接入与验证

[产品范围](../Design/README.md#kotlinjvm-接入) · [Java 生成器](../Implementation/09l-codegen-java-backend.md) · [Java 示例](../Manual/runtime-integration.md#java-加载数据并查询关联)

Kotlin/JVM 直接调用 Java 产物。仅运行 Java 示例或导表无需安装 Kotlin。

## 哪些部分共用

- 沿用[标准工程的 client 目标](../../tests/fixtures/standard_project/ConfigForge.toml)和 `type = "java"`。同一份 Java 类负责构造行对象、建索引、关联、翻译、全量加载和按表缓存。Kotlin 直接持有这些对象，避免重复解析、复制行和维护第二套缓存。只导表无需安装 Kotlin。
- [Java 选项](../../src/generator/java/options.rs)默认关闭 `emit_runtime_adapters`。标准工程显式打开后，[生成器](../../src/generator/java/adapter.rs)一次引用全部三套读取器。自定义项目可用 `runtime_adapter_formats = ["bin"]` 只依赖 [binary_reader](../../runtime/java/binary_reader/)。已有自定义 loader 的工程可保持关闭并实现生成的接口。
- 数据格式、错误语义和[读取器支持等级](../Implementation/09e-codegen-runtime-adapters.md#当前目录与支持矩阵)随 Java。bin 为 stable，JSON 和 MessagePack 限于 ConfigForge 导出子集。两种语言使用相同的 Java 导出选项，无需 Maven 依赖。

## Kotlin 调用差异

| 场景 | 调用约定 |
| --- | --- |
| 表和字段 | Java 的 `getItems()`、`getName()` 可写成 `data.items`、`row.name`。带参数的 `getById(id)`、`rarity(data)` 仍是方法。与 Kotlin 关键字同名时可用反引号。 |
| 缺值和异常 | 生成的 Java 接口没有可空性注解。对[唯一查询](../../src/generator/java/table.rs)未命中和缺失的可选字段，用 `T?`、`?.` 或 `?:`，业务要求存在时用 `checkNotNull`。保留[必填关联](../../src/generator/java/relations.rs)失配、读文件和解码失败时的异常。 |
| 整数与列表 | 按[实际类型映射](../../src/generator/java/types.rs)，必填标量 `int`、`int64`、`uint32` 对应 Kotlin `Long`，`int32` 对应 `Int`，`uint` 和 `uint64` 保留 `BigInteger`。已有 `Int` 变量传给 `long` 参数需调用 `toLong()`。`list<int>` 映射为 `LongArray`，结构体列表为对象数组。只读使用，避免改动共享行内的数组。 |
| 加载 | [加载接口](../../src/generator/java/repository.rs)同步执行。需要异步 I/O 时由宿主调度。当前验证限于单线程，未验证多个协程并发首次访问同一份延迟缓存。 |

语言规则见 [Kotlin 调用 Java](https://kotlinlang.org/docs/java-interop.html)，尤其注意平台类型允许把可能为空的结果直接赋给非空引用，错误可能到运行时才暴露。

## 验证入口

[运行器](../../tools/distribution/cases/run.py)将 Java 生成代码、三套 reader 和 Java 测试编译到 classes。Kotlin 示例先运行 Java 基准，再用同一批类编译并运行 [KotlinCheck.kt](../../tests/fixtures/standard_project/harness/kotlin/KotlinCheck.kt)。[打包器](../../tools/distribution/case_bundle.py)只在 Java 目录分发一份 reader 源码。仅 Kotlin 示例需要 kotlinc，显式选择后缺工具会报错。

在仓库根目录执行以下命令。第一条测试命令直接使用源码，第二条重新打包并在独立目录解压，改价后只重新导表，原有类和 JAR 应读到新值。

```sh
cargo build --locked
python3 tools/agent_work.py run -- python3 tools/distribution/source_case.py kotlin --cli target/debug/config-forge
python3 tools/agent_work.py run -- python3 tools/distribution/check_kotlin.py target/debug/config-forge
```

2026-12-31 本地 JDK 11.0.12 和 Kotlin 1.7.20 验证三格式、翻译、复合关联、可选字段、缓存、预加载、缺件与截断后重试、改价 5 到 6。专用 [CI](../../.github/workflows/ci.yml) 选用 JDK 17 和 Kotlin 2.1.21，Java 与 Kotlin 均生成 JVM 11 字节码。见[测试矩阵](test-ci-matrix.md#generated-code-runtime-harness-matrix)。

## JVM readers

[按需选择配置](../Manual/runtime-integration.md#只编译需要的读取器) · [适配器契约](../Design/06-export-cli.md#java-读取器选择)

仅加载 bin 时，在已有 Java 任务的 `[targets.exports.java]` 里配置 `emit_runtime_adapters = true` 和 `runtime_adapter_formats = ["bin"]`，将 `runtime/java/binary_reader/src` 加入编译。原三套模板共 14 个 Java 源文件，单独编译 bin 需要 4 个，JSON 或 MessagePack 各 5 个。这里统计编译输入，发布包仍含全部可选源码。

### 运行与统计

在仓库根目录准备 JDK、kotlinc 和 Python 3，用同一个 CLI 生成三份独立目标。命令支持 `--extra` 和 `--samples` 覆盖默认增量和采样次数。

```sh
cargo build --locked
python3 tools/agent_work.py run -- python3 tools/jvm_acceptance/run.py
```

[脚本](../../tools/jvm_acceptance/run.py)在标准 client 工程副本中追加 10 万条材料。每个目标只生成一种数据格式，编译时只提供对应的读取器。每种格式分别启动独立的 Java 和 Kotlin 进程，运行相同的[计时逻辑](../../tools/jvm_acceptance/Measure.java)。[Kotlin 调用方](../../tools/jvm_acceptance/Client.kt)直接构造适配器并执行查询循环。

- 每个进程预热 3 轮、采样 11 轮。先全量加载，再新建延迟实例并访问 items，最后在全量实例上按固定顺序查 10 万个主键并累加价格。校验两种实例的总价、未命中、末行和品质关联。任一失败均退出。CI 记录耗时，不设置跨机器的速度门槛。
- 加载含本地文件读取、解码与建索引，全量还包括关联初始化。未清除系统文件缓存。查询按每轮总耗时除以查询数，再计算各轮 P50 和 P90。分位数使用向上取整的样本序号。
- 计时结束后测堆占用。保留一份全量数据作为基线，再逐份增加三份并保持引用。每次请求完整 GC，取三次已用堆增量的中位数。该数字估计每份数据的留存堆，不代表加载峰值或进程 RSS。

### 2026-12-31 本地样本

macOS ARM64，Microsoft OpenJDK 11.0.12（x86_64），Kotlin/JVM 1.7.20，JVM 11 字节码。每个进程使用 `-Xms128m -Xmx1g -XX:+UseSerialGC`。使用上述默认参数，时间列为 P50 / P90。

| 调用方 | 格式 | 全量 ms | 首次读取 items ms | 主键命中 ns/次 | 留存堆 MiB |
| --- | --- | ---: | ---: | ---: | ---: |
| Java | bin | 47.09 / 61.54 | 73.80 / 101.61 | 39.96 / 53.70 | 23.2 |
| Kotlin | bin | 49.79 / 63.21 | 51.80 / 103.67 | 44.36 / 62.36 | 23.2 |
| Java | json | 213.89 / 235.22 | 238.74 / 262.32 | 30.17 / 42.97 | 20.8 |
| Kotlin | json | 236.18 / 267.61 | 273.16 / 334.19 | 32.01 / 43.71 | 21.6 |
| Java | messagepack | 171.71 / 214.95 | 210.97 / 268.30 | 34.15 / 38.93 | 23.3 |
| Kotlin | messagepack | 197.23 / 274.76 | 177.22 / 258.29 | 41.52 / 46.91 | 20.1 |

本机两种调用方全量加载的中位数均以 bin 最低。items 包含几乎全部新增行，按表加载该表仍需读取这些数据。分配和 GC 可能落在相邻的测量区间。进程间的差异会受到预热、翻译执行和系统负载影响，不能据此判定语言快慢或推算生产容量。按需生成减少编译所需的源码，未对比裁剪前后的运行时间。

## 范围

保留 Java 接口。暂不生成 Kotlin 扩展。Android 包内资源需要宿主适配和设备测试。跨端共享查询需另评估公共 API、解码和平台 I/O，参见[多平台源码集规则](https://kotlinlang.org/docs/multiplatform/multiplatform-discover-project.html)。
