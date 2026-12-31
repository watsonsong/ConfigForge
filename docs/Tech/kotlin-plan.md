# Kotlin/JVM 接入与验证

[产品范围](../Design/README.md#kotlinjvm-接入) · [Java 生成器](../Implementation/09l-codegen-java-backend.md) · [Java 示例](../Manual/runtime-integration.md#java-加载数据并查询关联)

Kotlin/JVM 直接调用 Java 产物。仅运行 Java 示例或导表无需安装 Kotlin。

## 哪些部分共用

- 沿用[标准工程的 client 目标](../../tests/fixtures/standard_project/ConfigForge.toml)和 `type = "java"`。同一份 Java 类负责构造行对象、建索引、关联、翻译、全量加载和按表缓存。Kotlin 直接持有这些对象，避免重复解析、复制行和维护第二套缓存。只导表无需安装 Kotlin。
- [Java 选项](../../src/generator/java/options.rs)默认关闭 `emit_runtime_adapters`。标准工程显式打开后，[生成器](../../src/generator/java/adapter.rs)一次引用全部三套读取器。即使只加载 bin，编译该文件也要带齐 [runtime/java](../../runtime/java/) 三套源码。已有自定义 loader 的工程可保持关闭并实现生成的接口。
- 数据格式、错误语义和[读取器支持等级](../Implementation/09e-codegen-runtime-adapters.md#当前目录与支持矩阵)随 Java。bin 为 stable，JSON 和 MessagePack 限于 ConfigForge 导出子集。首版不新增导出类型、Schema 选项或 Maven 依赖。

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

## 范围

保留 Java 接口。暂不生成 Kotlin 扩展。Android 包内资源需要宿主适配和设备测试。跨端共享查询需另评估公共 API、解码和平台 I/O，参见[多平台源码集规则](https://kotlinlang.org/docs/multiplatform/multiplatform-discover-project.html)。
