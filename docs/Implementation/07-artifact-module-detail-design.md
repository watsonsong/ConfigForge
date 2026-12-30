# 07. Artifact 模块详细设计

本文档描述 `src/artifact/` 模块的实现边界。Artifact 模块负责统一管理 ConfigForge 的所有文件制品：runtime data、generated code、POT / asset manifest 等聚合 data artifact、schema / validation report 等辅助输出。Artifact generator 和对应 toolkit 只负责生成制品内容与相对目标路径；Build 负责创建统一的 Artifact 写入协调器，由协调器打开每个 artifact 的写入流，并执行路径冲突检查、dry-run、direct 写入或 temp-commit 写入。

## 7.1 设计目标

Artifact 模块需要解决：

1. 统一 runtime data、generated code、report/doc/manifest 等制品模型，避免 generator / toolkit 各自定义写文件流程。
2. 通过中心协调器集中占用输出路径并检查冲突，覆盖跨 export task、runtime data 与 generated code 之间的冲突。
3. 支持 `dry-run`：完整执行配置加载、Meta link、data load、validation、serialization/codegen 和路径规划，但不写入最终文件。
4. 支持 `direct` 与 `temp-commit` 两种写入策略，并支持 `dry-run` 写入计划。
5. 生成稳定的写入结果：路径稳定排序、bytes/文本内容统一表达。
6. 保持模块依赖方向简单：artifact 是底层服务模块，不依赖 generator、data_artifact、code_artifact、build、project、data、validation。

非目标：

- 不决定哪些 runtime data / code-like / report / doc task 应该执行；task 编排属于 `build`。
- 不理解 Meta、DataSet、TargetTags 或运行时格式；语义生成属于 artifact generator 及其 data_artifact / code_artifact toolkit。
- 不负责 CLI 参数解析；CLI 只把 dry-run / write mode 传给 build options。
- 当前不实现远端上传、分布式 artifact store。

## 7.3 写入入口

[产物模型](../../src/artifact/model.rs)与[写入实现](../../src/artifact/writer.rs)分离。`ArtifactWriter::write` 兼容批量调用，构建中的各生成器共用同一个 sink。

- Build 先通过 `protect_paths` 登记 Project 递归加载的文件、声明的源表和显式 trace，再调用 `reserve_task_paths(paths)` 预留整个 target 的产物。保护路径只参与冲突检查，不计入待完成的产物。成功预留后才允许覆盖已有 trace。TempCommit 需要落盘时以独占新建方式打开临时文件，避免截断同名文件。
- `create(path)` 是唯一打开 artifact 写入流的入口。严格计划模式下只允许打开 `Reserved` 路径一次，并再次检查 filesystem conflict key；未声明路径或重复打开都会失败。独立调用 `open_sink()` 的低层调用方仍可使用动态路径模式。
- `write_text()` / `write_binary()` 是 convenience API，内部等价于 `create(path) -> write_all(...) -> finish()`；它们不是另一套写入机制。
- `ArtifactWriteStream` 实现 `std::io::Write`，使 JSON / MessagePack / bin / Lua / codegen 都可以使用同一套 `write_all()` / serializer-to-writer 接口。
- `finish()` 关闭当前 stream，记录 bytes 与暂存内容或临时文件路径；`ArtifactSink::finish()` 检查所有预留路径均已生成且所有 stream 已完成，并在 `TempCommit` 模式执行统一 commit。
- `ArtifactWriter::write(Vec<Artifact>)` 保留为兼容入口，但实现上应转调 `ArtifactSink`，避免长期维护两套写入路径。

`paths` 的 key 必须使用 artifact 模块统一的 path normalization 结果；filesystem-aware conflict key 也只在 artifact 模块中实现，不能让 build / artifact generator 各自维护不同规则。

## 7.4 Artifact Writer 流程

```text
Build creates ArtifactSink
  -> all generators plan paths after Meta link
  -> sink.reserve_task_paths checks and reserves all target paths
  -> artifact generator asks sink.create(path)
  -> sink claims a Reserved path atomically
  -> task writes bytes through ArtifactWriteStream::write_all / serializer.write_to
  -> stream.finish records bytes and stream status
  -> sink.finish returns stable ArtifactWriteResult
     -> if DryRun: no directories/files are created
     -> if Direct: files have been written to final paths
     -> if TempCommit: publish target diff after streams finish
```

Build 必须在生成开始前收集所有 export task 的完整输出清单，包括 MetaOnly、MetaAndData、report/doc 与附属 manifest。`ArtifactGenerator::plan_artifacts()` 是必需方法，没有默认空清单；具体 generator 负责根据 Meta、target tags 与 options 计算路径，不依赖 Data 内容或执行 serialization。Build 按 export task 声明顺序把所有路径交给同一个 `ArtifactSink::reserve_task_paths()`，存在冲突时任何 generator 都不得写文件，Direct 模式下已有文件内容也必须保留。

`reserve_paths()` 与 `create()` 共用 artifact 模块的 path normalization、output-root containment 与 filesystem-aware conflict key：解析已存在 ancestor 的 symlink / junction，macOS / Windows 使用 ASCII case-fold，Unix 对已存在文件使用 inode identity 检测 hardlink alias。不存在的 suffix 保留 lexical fallback，避免要求输出目录预先存在。`create()` 重新计算 conflict key，保留预留时的 key，并检查路径是否已被其他制品占用；路径从 `Reserved` 转为 `Open` 后不能再次打开。平台细节见 [`../Tech/platform-filesystem-semantics.md`](../Tech/platform-filesystem-semantics.md)。

### 7.4.1 中心协调式 ArtifactSink pipeline

runtime table exporter、aggregate exporter 和 codegen 可以并行生成 artifact。旧模型要求所有 generator 先返回 `Vec<Artifact>`，再一次性交给 `ArtifactWriter::write(Vec<Artifact>)`；大项目会在写入前同时持有大量 `Vec<u8>` / `String`，内存峰值接近“所有待写 artifact 内容之和 + 正在生成的 artifact 内容”。`ArtifactSink` pipeline 的目标是把写入边界前移：generator 不再把完整内容交给 build 收集，而是向中心协调器申请一个 artifact 写入流，然后直接通过 `Write` 接口序列化/写入。

设计目标：

1. 用一个中心协调器统一 path reservation、dry-run、direct、temp-commit、byte accounting 和 result entry 生成，避免 `Vec<Artifact>` writer 与 streaming writer 长期并存。
2. Build 在生成前统一规划并预留整个 target 的 artifact path；`create(path)` 校验计划契约并防止重复写入。路径规划只收集 metadata，不 materialize artifact 内容。
3. ArtifactSink 只负责返回标准同步 `std::io::Write` 流和管理文件生命周期，不承担全局资源调度职责。
4. 保持 `DryRun`、`Direct`、`TempCommit` 语义稳定；dry-run 不创建目录、不写临时文件，但仍执行内容生成并通过 counting writer 获得准确 bytes。
5. 保持 result entries、commit 顺序与错误优先级稳定。

#### CLI / BuildOptions 边界

当前 CLI 只暴露 artifact 写入模式。`BuildOptions` 只接收 `artifact_write_mode`；`--serial` / `--jobs` 仍控制 CPU 执行并行度。原因是 ArtifactSink 返回标准文件流后，sink 自身不持有完整 artifact 内容；当前设计接受 parsed Meta / DataSet 全量驻留内存，把复杂度控制在 artifact 输出边界：生成端应保持 streaming 写出，避免构建完整 `String` / `Vec<u8>`，而不是在 sink 内维护无法覆盖总 RSS 的预算，也不为了大表输出引入 out-of-core DataSet。

#### Pipeline 模型

当前 artifact 模块已经以 `ArtifactSink` 作为唯一写入协调器；`ArtifactWriter::write(Vec<Artifact>)` 是兼容入口，负责遍历旧 artifact 列表，对每个 artifact 调用 `sink.write_text()` / `sink.write_binary()`，最后调用 `sink.finish()`。Build 主流程已创建共享 `ArtifactSink` 并传入 generator 分支。runtime table、aggregate、language code-like generator 均作为 direct `ArtifactGenerator` 写入 sink，JSON / MessagePack / binary 已覆盖 writer-style serializer；[`Codegen backend capability matrix`](09-codegen-module-detail-design.md#941-codegen-backend-capability-matrix) 中的内置 code-like generator production path 均通过 `generate_to_sink()` 打开 sink stream 并使用 streaming code writer 写出。

接口定义见[写入实现](../../src/artifact/writer.rs)。
关键约束：

- `ArtifactSink::create(path)` 是 path authority；它必须在返回 stream 前完成 normalized path 占用。重复 path 即使发生在另一个 stream 失败之后，也应报 duplicate path，避免失败任务留下的路径状态被第二个任务复用。
- `ArtifactWriteStream::finish()` 成功只表示该 artifact 的内容已经被当前写入策略消费完；`TempCommit` 的最终可见性仍由 `ArtifactSink::finish()` 统一决定。
- 若任一 stream 写入失败，sink 记录第一个稳定错误；后续 `create()` 应尽快失败，最终 `finish()` 必须返回该错误并清理 temp files。
- ArtifactSink 不限制 in-flight bytes 或打开 stream 数量；资源控制依赖生成端 streaming 化与 Rayon jobs 的自然并行度。

#### Direct / TempCommit / DryRun 细节

- `DryRun`：仍执行 full build、validation 和内容生成，以获得准确 bytes；`ArtifactSink::create()` 返回 `CountingWriter`，`write()` 只累计 bytes，不创建目录、不写文件。若后续需要纯 path-only dry-run，可另加 `--dry-run=plan-only`，不能改变现有 dry-run 语义。
- `Direct`：`ArtifactSink::create()` 创建父目录并打开最终路径文件；`write()` 同步写入最终文件并统计 bytes。Direct 模式失败时可能已经留下部分最终文件，这是该模式的既有弱语义；需要“全部成功后再可见”时应使用 `TempCommit`。
- `TempCommit` 在工程级 `Publication` 中按输出路径独立暂存。只在完整计划全部完成且没有错误时，对照成功清单与正式文件执行差异提交。内容相同的 entry 保留原时间戳，`written=false`。报告路径独立使用 `NamedTempFile::persist`，即使某份失败也继续尝试其余报告。
- `TempDir` 负责本次暂存的生命周期。实际构建持有 `File::lock`，先恢复未完成事务，再清理带所有权标记的失效暂存。每次打开仍检查暂存基目录。首次需要落盘、暂存清单或创建事务时才创建本次子目录并写入所有权标记。缓冲流在溢写时短暂锁定 sink 取得路径，释放锁后独占创建文件。没有磁盘暂存和发布差异时不创建子目录。状态目录拒绝符号链接。清单使用 SHA-256 校验文件内容，按工程文件名和 target 区分所有者。
- 失败持久化：duplicate path、final/temp file open 失败、stream write/flush 失败、stream drop 未 finish 都会记录 `first_error`；即使调用方忽略即时返回的错误，后续 `ArtifactSink::finish()` 仍必须失败，并优先保留最早的真实根因。若存在 `Failed` path 但没有 `first_error`，`finish()` 会返回 fallback validation error。

#### Stream 生命周期与并发安全

Direct 使用标准库默认容量的 `BufWriter<File>`。TempCommit 每个打开的流使用 128 KiB 写缓冲，按调用方提交的字节计数。独立 Writer 仍使用磁盘暂存。工程级发布按以下规则处理。

- 代码生成器的内部写入器只完成结尾换行并传递错误，交由产物流统一完成刷新或保留内存内容。公开的 `StreamingCodeWriter::finish` 仍刷新底层写入器。
- 首次和增量构建均可在预算内暂存小文件。磁盘源在 macOS 上优先使用同卷克隆。
- macOS 上，若事务有至少两项变更且所有路径都是新增，未走下文分批路径时，先并行尝试独占克隆磁盘暂存文件，再用同一线程池执行同步和内容复核。无法克隆时仍走原有独占创建路径。内存项、更新和删除的处理不变，所有准备工作成功后才允许替换正式文件。
- 当上述克隆全部成功且每个文件的平均大小达到一个摘要缓冲区（32 KiB）时，先在池内并行逐文件同步，再并行复核摘要。其他情况保留同一任务内同步后立即校验的次序。文件大小只影响调度，不能用于推断内容相同。任一同步或复核失败仍走事务回滚。
- 允许内存暂存时，写缓冲溢出、大块直接写入或显式刷新非空缓冲才打开文件。流完成时，未落盘且满足预算的内容按实际长度保留，跳过缓冲析构时的磁盘刷新。所有目标的保留内容及内存中的待发布清单共享 8 MiB 预算。预算用尽时回到磁盘路径。此预算不含并行流缓冲、解析结果、清单序列化和路径元数据。
- 落盘流完成时显式 flush 后关闭，打开、写入或刷新失败阻止整次提交。内容未变化的内存项不创建临时文件。发生变化时，内存项直接写入独占新建的事务替换文件，仍执行 `sync_all` 和落盘 SHA-256 复核。中断恢复依赖日志、备份和正式文件，无需保留进程内暂存。

[本地复用提示](../../src/artifact/publication/reuse.rs)是可丢弃的 `.configforge/reuse-<清单标识>.txt`。每条摘要绑定输入、相对路径和成功清单中的任务与产物 SHA-256。以工程本地状态可信为前提，文件上限 4 MiB。版本不符、缺失、读取失败或条目损坏会回退到完整生成。提示不授予文件所有权。每个命中项仍通过 sink 登记实际字节数、完成流，并在提交前核对正式文件摘要，手改冲突仍报错。事务成功后才尝试原子写入变化的提示，写失败不影响正式提交。删除提示可强制下次重新生成。

- 工作簿片段位置索引放在按目标名排序的首个已启用提示的 `XLSX1` 附段中。附段最多 128 KiB，仍受提示总长限制，不另存字段值。旧版提示可继续使用。旧工具遇到新附段可能重算。多个目标只在事务成功且清理完成后，在本次构建的线程池内分别保存提示。写回前仍核对原文件或独占创建。
- 使用待提交日志临时文件的随机文件名作为事务 ID。全内存暂存的修改无须为取得 ID 单独创建和删除暂存子目录与标记。保留加锁时的旧目录回收，有落盘需求时仍创建标记。正式路径变更前仍完成预检、日志落盘和同步，备份复核、回滚与恢复规则不变。
- Unix 上若所有受保护输入均为现存普通文件，差异检查和事务预检分别建立设备号、inode 集合。候选名称不存在时无法与这些文件共享身份，已有硬链接仍会被拒绝。任一输入缺失、不是普通文件或无法读取元数据时，整批沿用原路径别名检查。输出路径中的链接检查、摘要复核、日志与逐文件同步保持不变。
- 清单及事务日志用 `BufReader` 分块读取后按原有 JSON 契约解析。DryRun 保持纯计数，独立报告的临时文件继续使用原有持久化路径。

`ArtifactWriteStream` 的生命周期必须显式结束：

```text
reserve_paths(paths) -> Reserved
  -> create(path) -> Open
  -> write(...)*
  -> finish() -> Finished
```

约束：

- `ArtifactWriteStream` 应是 move-only handle；drop 未 finish 的 stream 时，sink 必须把该 path 标记为 `Failed`，并让最终 `ArtifactSink::finish()` 返回错误。这样可以避免 exporter 因 early return 丢弃 writer 后构建仍然成功。
- `ArtifactSink` 可以是 `Arc<ArtifactSinkInner>` clone handle，便于多个 Rayon task 同时调用 `create()`；最终 `finish()` 需要消费 owner handle 或通过显式 `close()` 阻止新 stream 创建。
- `create()` 的 path reservation 必须在 `Mutex` 内完成；文件打开可以在 reservation 完成后执行，但如果打开失败，需要把 path 状态标记为 `Failed`，不能删除 reservation 后允许另一个任务重试同一路径。
- `entries` 的排序不依赖任务完成顺序；sink 在 `finish()` 中按 normalized path 输出 `ArtifactWriteResult.entries`。
- 对同一 path 的重复写入错误应尽量包含 normalized path；未来可在 registry 中保存 first owner task key，用于诊断“哪个 export task 首先占用了该路径”。

#### 超大单文件策略

streaming path 不要求一次性持有完整 artifact bytes；`write()` 直接转发到底层 counting writer / file writer，因此单文件大小不受 sink 内部预算限制。兼容入口 `ArtifactWriter::write(Vec<Artifact>)` 仍会先持有调用方传入的 materialized content；新 generator 路径应优先通过 `ArtifactSink::create()` 直接写入，避免重新引入完整 `Vec<u8>` / `String` materialization。

## 7.5 与 data-backed generator / data artifact toolkit 的关系

当前 JSON / MessagePack / `bin` / POT / Lua / Asset Manifest 都是 [src/generator](../../src/generator/) 下的 data-backed generator；data artifact toolkit 不再返回完整 `Vec<u8>` / `String` 内容，而是接收 `ArtifactSink` 或受限写入 context，为每个输出 path 打开 stream 并直接写入：

```rust
pub(crate) fn export_runtime_data_to_sink(
    ...,
    sink: &ArtifactSink,
) -> Result<Vec<RuntimeDataFile>>;
```

其中：

- `RuntimeDataFile` 是 runtime artifact metadata / manifest contract；当前默认 codegen 不消费真实 artifact path，而是使用逻辑 table name。
- 实际写入路径由 export task output root + runtime data file path 得到，并传给 `sink.create(path)`。
- Data artifact helper / generator 不再调用 `fs::create_dir_all` / `fs::write`，也不选择 `ArtifactWriteMode`。
- Serializer 应优先支持 `std::io::Write` 输出，避免先构造完整 `Vec<u8>`；暂时只能产出内存 buffer 的格式可以通过 `sink.write_binary()` 兼容。

旧 `RuntimeDataArtifact` / `Vec<Artifact>` table exporter 兼容入口已移除；测试若需要落盘断言，应使用 `ArtifactSink` / `ArtifactWriter` 辅助函数，不应让 data artifact helper 自己暴露 filesystem API。aggregate exporter 主路径已改为 required `export_to_sink()`；`export() -> Vec<Artifact>` 仅作为 legacy fallback。

## 7.6 与 code-like generator / code artifact toolkit 的关系

Code-like generator production path 已迁移到 `ArtifactSink`，避免 code artifact toolkit 与 data artifact toolkit 走两套写入路径。code artifact renderer facet API 是：

```rust
pub(crate) trait CodeGenerator {
    fn generate_to_sink(&self, input: &CodeExportInput<'_>, sink: &ArtifactSink) -> Result<()>;
}
```

`CodeGenerator` 当前是 crate 内部 renderer facet，不作为稳定外部 generator plugin API 暴露；因此它可以直接依赖内部 `ArtifactSink` 类型，而不要求 crate root 同步 re-export sink/stream 细节。外部用户应通过 Project Config 的内置 `type` 选择 artifact generator，而不是自行实现该 trait。language generator 直接实现 `ArtifactGenerator`，内部复用 code artifact toolkit。

典型 code-like generator 写出流程：

```rust
let mut stream = sink.create(output_path)?;
let mut writer = CheckedStreamingCodeWriter::new(stream, formatting);
render_language_file(&mut writer, input)?;
let stream = writer.finish()?;
stream.finish()?;
```

测试夹具通过生产 sink 生成文件后读取内容。构建过程不保留完整文件字符串。

## 7.7 与 Build / CLI 的关系

Build 是唯一编排者：

1. CLI 解析 `--dry-run`，写入 `BuildOptions`。
2. Build 正常执行 project/meta/data/validation/generator。
3. Build 创建 `ArtifactSink`，并把 sink 或受限 wrapper 传给 generator。
4. generator 通过 sink 打开 artifact stream 并写入内容。
5. Build 调用 `ArtifactSink::finish()` 获得 `ArtifactWriteResult`；dry-run 模式下 CLI 输出 artifact plan，但不写文件。

CLI dry-run 不应跳过 validation 或 serialization/codegen，因为用户需要确认完整构建能成功，只是不提交文件系统变更。

`ArtifactWriter::write(Vec<Artifact>)` 兼容层仍保留给测试、外部调用和少量旧 API 使用；Build 主流程不再收集全局 `Vec<Artifact>`，而是在 `build_target()` 创建共享 sink，generator 分支直接写入同一个 sink。不能让旧 writer 重新保留独立的 path conflict / temp commit 实现。

## 7.8 错误边界

当前使用共享 `ConfigForgeError` 与结构化 diagnostic：

| 场景 | 错误 |
| --- | --- |
| 路径冲突、越界、别名冲突 | `ConfigForgeError::ValidationReport`，携带对应 `CF_ARTIFACT_*` diagnostic |
| 未规划输出、流未完成、sink 状态错误 | `ConfigForgeError::ValidationReport`，携带 `CF_ARTIFACT_WRITE_STATE` |
| 创建目录失败 | `ConfigForgeError::WriteFile` |
| 写最终文件失败 | `ConfigForgeError::WriteFile` |
| temp commit rename 失败 | `ConfigForgeError::WriteFile`；已 rename 成功的文件可能保留在最终路径 |

diagnostic code 与定位由 artifact 层统一产生，各类 generator 不再各自包装另一套写入错误类型。

## 7.9 测试计划

Artifact 模块单元测试应覆盖：

1. 跨 MetaOnly / MetaAndData task 的路径冲突在 `reserve_paths()` 时失败，Direct 模式下已有文件保持原样；计划内路径重复 `create()` 也会失败。
2. dry-run 不创建父目录、不写文件，但返回稳定排序 entries。
3. direct 模式通过 `ArtifactWriteStream` 创建父目录并写入 text/binary 内容。
4. write entries 按 path 稳定排序。
5. runtime data artifact 与 generated code artifact 冲突时由统一 writer 报错。
6. temp-commit 模式先写临时文件再提交最终路径，写临时文件失败时清理临时文件。
7. stream drop without finish 会让 sink finish 失败，并清理 temp file。
8. `ArtifactWriter::write(Vec<Artifact>)` 与手动 sink 写入产生相同 `ArtifactWriteResult` 和文件内容。
9. `create()` duplicate / open file 失败即使被调用方忽略，`finish()` 仍失败。

集成测试应覆盖：

1. CLI `--dry-run` 对标准工程执行成功并输出 artifact plan，但不产生输出文件。
2. 正常 build 仍产生 JSON / MessagePack / generated code。
3. data output 与 code output 指向同一路径时报统一 artifact conflict。
4. CLI `--write-mode temp-commit` 产生与 direct 模式等价的最终 artifact。

## 7.10 发布与恢复

Windows 在以下三处使用构建线程池，Unix 维持原有串行探测和逐页写入。

- 受保护输入在登记冲突键、检查状态目录、计算差异和事务预检时分别解析。每次只并行读当前批次的路径，按输入顺序处理结果。先完成线程池工作再取得 sink 锁。没有构建线程池或只有一个工作线程时沿用串行检查。
- 使用 TempCommit 的受管文档先单独处理索引。其余页面每批最多 64 个，批内并行解析冲突键，按页面顺序登记、写出和分配内存预算。批内解析失败按原顺序返回。最终差异检查重新核对实际文件。Direct、DryRun 和独立 writer 保留逐页流程。
- 混合多目标工作簿按表并行检查 JSON 复用。不同表的单文件输出互不重叠，先在锁内登记本次配方，锁外查询普通文件及长度，成功后再登记命中。即使某个目标未命中，也要继续探测其他目标。所有表检查结束后，再展开必须加载和校验的依赖。多文件成组复用仍须全部命中。文件长度只用于记录大小，发布前仍须校验完整摘要。

### 各平台通用流程和同步策略

- 打开清单、预留路径和最终核对分别在本批内复用解析后的输出根。跨批次重新取根。在打开清单和最终核对时，先对规范工程根下的相对路径逐级排除链接和非目录父项，检查末项为普通文件。Unix 上仅当拼写与根加相对路径一致时直接使用这次检查取得的设备与 inode。Unix 最终差异检查时，若仅预留了发布锁、目标不存在、拼写一致且使用 TempCommit，该目标不可能与锁共享 inode，可省去再次查找所有者。Windows 对同一拼写在本批复用已校验的规范化大小写键，检查所有权和受保护输入。其他情况沿用原有路径检查。已确认不存在的目标不再为求旧摘要重复探测。事务预检、同步和提交前复核保持不变。保护输入、重查文件摘要和提交前检查保留。打开清单时在解码输入流上同步计算初始 SHA-256。最终差异检查重新打开清单并比较摘要。Unix 在本次差异检查内复用普通文件的元数据核对受保护输入，事务预检独立执行。状态文件最多预读 64 KiB，小于这一上限时直接从字节切片解码，达到上限时拼回前缀并继续流式解析，保留尾随数据检查。
- 在构建线程池内，macOS 对含内存源、无删除且至少两项变更的事务按日志顺序分批，每批最多 64 个替换文件，包含清单和磁盘源。每批先完成独占写入或克隆，再逐文件执行 `fsync` 预同步，随后每个成功的句柄都必须通过 `sync_all`。其他系统仍只对多线程、纯内存且无删除的 2 到 64 项变更分批，直接执行 `sync_all`。Unix 确认路径仍指向原设备和 inode 后从原句柄头部重读并计算 SHA-256。其他系统关文件后按路径复核。任一步失败保留各槽位首个错误，等本批任务结束后按日志顺序报错并回滚。所有批次完成后才能安装文件。
- CLI 支持 `--dry-run`、`--write-mode direct|temp-commit`；artifact 写入资源控制不再暴露独立参数。
- `src/artifact/publication/transaction.rs` 记录相对路径、提交前后摘要与事务 ID。发布时先按文件并行复核路径、归属和 SHA-256，按规范化路径顺序汇总差异。事务预检先串行验证日志结构、清单顺序和路径唯一性，再复用构建线程池并行检查各条目的输出路径、受保护输入和事务临时文件冲突，并复核已有文件摘要。按日志顺序报告首个文件系统错误，所有预检通过后才写入 pending 日志。同步 pending 日志后，在各正式文件旁并行创建独占副本（内存项直接写入，磁盘项在 macOS 优先尝试同卷克隆，失败则独占创建并复制），每份都执行 `sync_all` 和摘要复核。等待全部准备任务结束后，按日志顺序返回首个错误并回滚，或在全部成功后安装文件。整批均为新增或整批均为覆盖时，普通产物可在原线程池并行安装。每次覆盖由同一任务复核该文件、备份原件并安装新文件。全部任务结束后按日志顺序处理首个错误并回滚，或串行提交清单。恢复可处理任意已完成子集。增删混合或含删除的事务仍按日志顺序串行安装。所有受选 target 各自保留成功清单，变更的清单作为同一日志的最后一组操作。日志校验拒绝在清单之后出现普通产物。日志改名为 committed 前的失败按逆序回滚，之后的失败只重试清理。提交后有至少两份预期备份时，复用构建线程池并行核对和删除各自的备份。清理只构造备份路径。没有预期备份的项若发现同名文件，直接报告冲突，不读也不删除。预期备份仍核对完整摘要。清理失败时按日志顺序报告首个错误，保留被修改的备份和 committed 日志，允许下次恢复跳过已清理项。恢复前重新检查路径、输入和摘要，无法安全恢复时保留日志和备份，阻止后续实际构建。清单、归属和文件状态冲突使用 `CF_ARTIFACT_PUBLICATION_CONFLICT`，底层 I/O 失败保留原始路径和错误。详见[平台文件系统语义](../Tech/platform-filesystem-semantics.md)。
