# 10. Build 模块详细设计

本文档描述 `src/build/` 的工程构建编排职责。Build 是顶层业务 orchestrator，负责把 Project / Meta / Data / Validation / Generator / Artifact 串成完整 target build；其他业务模块不能反向依赖 Build。历史上的 `exporter` / `codegen` 不再作为 Build 直接编排的产物分类，共享能力已收敛为 data artifact toolkit / code artifact toolkit，由具体 generator 按需依赖。

资源默认值、生产调度的实际作用、兼容 provider 与扩展触发条件见 [任务系统与并发执行](../Tech/task-system-design.md)；本文负责当前模块和执行拓扑。

## 10.1 设计目标

Build 模块需要解决：

1. 从 CLI options 加载工程配置。
2. 选择并归一化 target。
3. 创建和管理 CPU worker pool。
4. 按 target tags 和 generator requirements 组织 artifact generator 执行。
5. 在导出前加载、归一化、校验数据。
6. 支持一个 target 内多个 export task，并按 generator 声明的 requirements 复用 Meta / Data / Validation 节点。
7. 运行时数据格式选择停留在具体 data-backed generator / runtime loader 层，不进入 MetaOnly code-like generator 绑定。
8. 创建共享 `ArtifactSink`，按工程配置文件名与 target 打开 `Publication`。锁在 CLI 写完 trace 后释放。按任务预留路径，并将支持 report-only 的任务标记为独立报告，详见 [Artifact](07-artifact-module-detail-design.md)。

非目标：

- 不把 Project Config schema 放在 build 内；schema 属于 `project`，export task 的具体 option 解析属于对应 generator 或其 toolkit helper。
- 不把 runtime data export type 实现放在 build 内；具体 JSON / MessagePack / `bin` 等格式属于 `src/generator/`，共享 payload / serialization 能力属于 data artifact toolkit。
- 不把语言生成器实现放在 build 内；具体 Rust / C++ / TypeScript 等语言产物属于 `generator/<language>`，共享 CodeModel / writer 能力属于 code artifact toolkit。

## 10.2 模块结构

```text
src/build/
  mod.rs              # build_target 入口、共享 sink 生命周期与错误 facade
  options.rs          # BuildOptions / ExecutionOptions / BuildOutput / BuildTrace
  target.rs           # target / export task 归一化与 requirements 校验
  plan.rs             # 单 target 的 MetaOnly / MetaAndData indices 与 trace summary
  pipeline.rs         # source 准备、scoped join 与 generator 分支执行
  artifact_plan.rs    # 全 target 路径规划屏障与 sink 预留
  runtime.rs          # normalize / target validation / Data generator / report-only 失败导出
  trace.rs            # 阶段计时、状态与生成时间
```

职责：

| 子模块 | 责任 |
| --- | --- |
| `options.rs` | CLI 传入 build 的稳定参数对象；执行资源限制默认值与合法性；BuildTrace / stage metrics 输出模型。 |
| `target.rs` | target tags、export task 默认命名、export task 名称校验、requirements 与禁止 task-level input/data 的字段校验。 |
| [validation/asset.rs](../../src/validation/asset.rs) | 校验阶段完成资源解析，更新类型化值，原始单元格与 JSON 布局保持不变。 |
| `runtime.rs` | MetaAndData export task 执行：消费已准备的 `RawSourceData`、共享 ValidatedExportView、收集 validation warning、调用 data-backed generator。 |
| `artifact_plan.rs` | 在任何 generator 执行前并行收集整个 target 的输出路径，按 export task 声明顺序交给共享 `ArtifactSink` 一次性检查并预留。 |
| `plan.rs` | 保存两类任务 indices；从原始 exports 声明顺序生成 trace summary。 |
| [pipeline.rs](../../src/build/pipeline.rs) | 根据目标数量执行单目标并行分支或多目标共享读取，见 [Build 主流程](#104-build-主流程)。 |
| `trace.rs` | 稳定阶段的计时、结果状态与 trace detail。 |
| `mod.rs` | `build_target()` 入口、共享 `ArtifactSink` 创建与 finish、错误 facade。 |

[target.rs](../../src/build/target.rs) 输出 `NormalizedExportTask`。[plan.rs](../../src/build/plan.rs) 按 `needs_data` 将任务分组。`build_execution_view` 仅记录目标、数据需求、两组任务数量与声明顺序，供 trace 和调试使用。

## 10.2a 统一 Export Task 与依赖分支

`TargetConfig` 使用统一 `exports` 描述 Lua data+code 合一导出、gettext POT、asset manifest、schema manifest、runtime data 和 language code 等混合产物。Build 的内部模型为：

```rust
pub(crate) struct NormalizedTargetConfig {
    pub(crate) name: String,
    pub(crate) tags: Vec<String>,
    pub(crate) exports: Vec<NormalizedExportTask>,
}

pub(crate) struct NormalizedExportTask {
    pub(crate) name: String,
    pub(crate) type_id: String,
    pub(crate) output: PathBuf,
    pub(crate) requirements: GeneratorRequirements,
    pub(crate) options: BTreeMap<String, toml::Value>,
}
```

`requirements` 不应由用户手写，而应来自 artifact generator registry。Build normalization 阶段会按 `type_id` 查询已注册 generator 的 input requirements，并写入 `NormalizedExportTask.requirements`。当前实现通过统一 `GeneratorRegistry` facade 查询 build-facing `ArtifactGenerator`；language code generator、data-backed generator 和 direct artifact generator 都直接实现同一种调度接口。所有具体 export type 位于 `src/generator/` 并直接注册，`code_artifact` / `data_artifact` 仅作为 toolkit：

- [`Codegen backend capability matrix`](09-codegen-module-detail-design.md#941-codegen-backend-capability-matrix) 中的内置 code-like generator：`MetaOnly`。
- JSON / MessagePack / bin runtime data exporter：`MetaAndData`。
- gettext POT：`MetaAndData`。
- Lua table：`MetaAndData`。
- schema_doc：`MetaOnly`。

`MetaOnly` / `MetaAndData` 是调度属性，不是 trait 继承体系。一个 generator 可以组合多种能力 facet：Rust / C++ / TypeScript 是 requirements 只含 Meta 的 code artifact generator；`schema_doc` 是 requirements 只含 Meta 的 doc artifact generator；`lua_table` 是 requirements 包含 Meta + Data、同时复用 code artifact 选项和 aggregate artifact 写出能力的 mixed generator。输入依赖不应决定 generator 的领域身份，避免 Lua 这类 data-backed code artifact 被迫在 “CodeGenerator vs DataExporter” 之间二选一。

不提供 `DataOnly` 模式：当前和可预见的 generator 都需要 Meta 来完成类型解释、target 可见性、校验和 artifact 规划。若未来出现不需要 Meta 的纯文件搬运类能力，应作为独立 build step 重新设计，而不是复用 target export task 的 requirements branch。

当前实现不维护 target-local DAG node key。Build 基于 requirements 中的 `needs_data` 得到一个 target-local execution summary，并按两类输入需求执行分支：

| 分支 / 阶段 | 输入 | 产出 | 说明 |
| --- | --- | --- | --- |
| effective target tags | target config + CLI extra tags | `TargetTags` | 在 `build_target()` 中计算，作为后续 context 注入。 |
| dependency plan | normalized target | `TargetBuildPlan` | 只记录 MetaOnly / MetaAndData export indices；由 Data 分支是否为空判断是否需要加载数据。target tags 与 input 仍由执行 context 提供，不复制到计划或构造未消费的 cache key。 |
| build execution view | `TargetBuildPlan` | trace detail string | 仅用于 `--trace-tasks` debug，不作为调度或缓存权威。 |
| artifact planning barrier | linked Meta + target tags + all export task options | shared sink path reservations | 并行调用所有 generator 的 `plan_artifacts(common)`，按声明顺序合并；任何冲突或规划错误均在写文件前失败。 |
| MetaOnly branch | linked Meta + target tags + artifact reservations | codegen / doc / manifest artifacts / warnings | `LinkMeta` 和全局产物规划完成后运行不需要 Data 的 generator。单目标时可与读取重叠，多目标时等待共享读取。 |
| MetaAndData branch | linked Meta + raw sources + target tags | runtime / aggregate / mixed artifacts / warnings | 共享一次 source read、normalize 和 validation；validation 成功后执行 requirements 包含 Data 的 generator。 |
| finish artifacts | shared `ArtifactSink` | `BuildOutput` | 由 `ArtifactSink::finish()` 完成 dry-run / direct / temp-commit。 |

当前 branch executor 已满足的执行约束：

1. 单目标构建中，`MetaOnly` generator 的业务输入只依赖 `LinkMeta` 和 `EffectiveTargetTags`；mixed target 中 link 后先完成全 target 产物规划与预留，再启动 MetaOnly codegen / schema doc 等任务，不等待 source read / normalize / validation。SourceRead 仍与 link / planning / MetaOnly generation 并行。
2. `MetaAndData` generator 依赖对应 `(project.input, effective_tags)` 的 validation 成功结果。
3. 同一 target 下的 JSON / MessagePack / bin / gettext / Lua 等 data-backed generator 共享一次 DataLoadPlan、DataSet、normalize 和 validation。
4. 单目标构建中，数据任务在 raw `MetaModel` 和 effective tags 可用后即可构造 `SourceReadPlan` 并读取 `RawSourceData`，不等待 `LinkedMetaModel`；normalize 必须等待 `LinkMeta + RawSourceData` join。
5. 当前 Build 在 `build_target()` 创建共享 `ArtifactSink` 并传入 generator 分支；分支执行只按 export task 的 `type_id` 调用 `GeneratorRegistry::require_generator()`，再根据 requirements 传入 common input 或 data input。内置 data-backed generators（JSON / MessagePack / bin / POT / Lua / Asset Manifest 等）、language codegen、`schema_doc`、`validation_report` 均已作为 direct `ArtifactGenerator` 注册；不再保留 registry adapter 或多输入 compatibility constructor。各 concrete generator 内部继续复用 table serialization、code writer、doc renderer 等 toolkit 能力。
6. dry-run artifact plan 由 `ArtifactSink::finish()` 返回的 entries 按 normalized path 稳定排序；诊断仍按稳定阶段边界合并。
7. `ArtifactGenerator::plan_artifacts()` 必须显式实现；所有路径在生成前确定，包括语言生成器的主文件、C++ / Unreal C++ 的配套源文件、Rust / C++ 的可选 runtime interface manifest、schema docs 和 validation report。Build 不维护独立 lexical 冲突集合，path normalization、filesystem alias 与 root containment 均由 sink 统一处理。严格计划模式拒绝未规划的输出，成功 finish 要求预留路径全部完成。

单目标的错误优先级：scoped join 后先返回左支 LinkMeta / 全局规划 / MetaOnly generation 的错误，再返回 source read 错误。相关测试覆盖 code-only 不启动读取、mixed target 的 MetaOnly 提前执行，以及双分支失败时的稳定优先级。历史迁移步骤见 [phase-0008](../Archive/phase-0008.md)。

### 内置生成器索引

[注册表](../../src/generator/registry.rs) 按唯一配置标识查找生成器。目录名以实现为准，尤其注意 `bin` 和 `lua_table`。语言能力和运行时支持见[后端矩阵](09-codegen-module-detail-design.md#941-codegen-backend-capability-matrix)。

| 配置标识 | 实现模块 |
| --- | --- |
| `rust` | [rust](../../src/generator/rust/mod.rs) |
| `cpp` | [cpp](../../src/generator/cpp/mod.rs) |
| `cpp_unreal` | [cpp_unreal](../../src/generator/cpp_unreal/mod.rs) |
| `csharp` | [csharp](../../src/generator/csharp/mod.rs) |
| `java` | [java](../../src/generator/java/mod.rs) |
| `typescript` | [typescript](../../src/generator/typescript/mod.rs) |
| `python` | [Python](../../src/generator/python.rs) |
| `go` | [Go](../../src/generator/go.rs) |
| `angelscript_unreal` | [AngelScript](../../src/generator/angelscript.rs) |
| `gdscript` | [gdscript](../../src/generator/gdscript.rs) |
| `json` | [json](../../src/generator/json/mod.rs) |
| `messagepack` | [messagepack](../../src/generator/messagepack/mod.rs) |
| `bin` | [binary](../../src/generator/binary/mod.rs) |
| `gettext_pot` | [gettext_pot](../../src/generator/gettext_pot/mod.rs) |
| `lua_table` | [lua](../../src/generator/lua/mod.rs) |
| `asset_manifest` | [asset_manifest](../../src/generator/asset_manifest/mod.rs) |
| `schema_doc` | [schema_doc](../../src/generator/schema_doc/mod.rs) |
| `validation_report` | [validation_report](../../src/generator/validation_report/mod.rs) |

## 10.3 Target normalization

Build 把 project-level `TargetConfig` 归一化为 10.2a 中的内部结构。

规则：

- 单个未命名 export task 归一化为 `default`；多个 export task 省略 `name` 时默认使用 `type`。
- export task name 只能使用 ASCII 字母、数字、`_`、`-`，且首尾必须是字母或数字。
- 同一 target 内 export task name 不能重复。
- export task 禁止设置 `input`；source data root 统一来自 `project.input`。`MetaOnly` task 还禁止设置 `data`。
- 无论 target 有 0 个、1 个还是多个 MetaAndData task，MetaOnly generator task 都只依赖 Meta 和 target tags。
- 生成代码使用逻辑 table name，由运行时 loader / reader 决定实际加载 `.json`、`.msgpack` 或 `.bin` 等具体格式文件。
- BuildOptions 可以携带 CLI extra tags。`TargetConfig::normalize()` 保留 Project Config 中声明的原始 `target.tags`；Build 主流程通过 `NormalizedTargetConfig::effective_target_tags(extra_tags)` 将 `target.tags` 与 `extra_tags` 合并为 effective target tags：去重、保持稳定顺序，并用于 DataLoadPlan、Validation 和 generator 输入。
- CLI extra tags 只能追加，不能删除 Project Config 中声明的 target tags。

## 10.4 Build 主流程

[构建入口](../../src/build/mod.rs) 根据最终选中的目标数量选择执行路径，包括使用 `--all-targets` 只选中一个目标的情况。两条路径都通过共享的 `ArtifactSink` 预留全部输出，成功后统一调用一次 `finish()`。

**单目标**调用 [execute_target_pipeline](../../src/build/pipeline.rs)。下图中并行分支的错误顺序仅适用于此路径。

```text
build_target(options)
  -> create rayon CPU worker pool
  -> ProjectConfig::from_path
  -> select target
  -> target.normalize()
  -> target.effective_target_tags(options.extra_tags)
  -> project.raw_meta_model()
  -> ArtifactWriter::new(mode).open_sink()
  -> execute_target_pipeline(...)
      -> record build execution view summary for trace/debug
      -> prepare build inputs:
          build optional SourceReadPlan when target requires data
          no SourceReadPlan when target is code-only
      -> split export tasks by requirements.needs_data
      -> run generators:
          (LinkMeta -> plan and reserve all target artifacts -> MetaOnly generators) || optional SourceReadPlan + RawSourceData
          after join: MetaAndData branch NormalizeTable[*] + deterministic merge / validation / generators
      -> collect export diagnostics
  -> sink.finish()
  -> BuildOutput { diagnostics, warnings, artifacts, trace }
```

**多目标**调用同一文件的 `execute_multiple`。共享工程、线程池、链接后的 Meta 和时间戳。链接与路径规划成功后，按各目标的生效标签制定读取计划。[共享读取](05-data-module-detail-design.md#55-csvxlsx-reader)完成后才进入目标循环。

```text
link → plan_artifacts → read_shared
  → for each target: merge_sources → meta_only → optional runtime
  → sink.finish()
```

目标按选择顺序执行，遇错停止。每条受管路径保留目标和任务名。相邻目标的完整 SourceReadPlan 相同时，只合并和归一化一次。每组最多保留一份已验证视图。若有效标签和任务的标量分批模式相同，且模型无资源种类，复用视图与报告，trace 记录 `reuse_validated_data`。否则只共享归一化数据并记录 `reuse_normalized_data`，重新过滤和验证。任务仍按原顺序接收自己的目标名、标签、目录和选项。组结束即释放视图。验证失败时仍可单独写出报告。默认发布与回滚规则见 [CLI](../Design/06-export-cli.md#66-cli-总体形式)。

回归入口包括[单目标分支测试](../../src/build/mod.rs)、[多目标隔离、冲突与回滚测试](../../tests/cli_integration/multi_target.rs)和[写入模式测试](../../tests/cli_integration/artifact_modes.rs)。

### 多目标独立表复用

[增量入口](../../src/build/incremental.rs)在读取计划合并前登记完整来源计划的所有消费者。只接受默认暂存、无附加选项的 JSON、bin 和 MessagePack，所有表均为单 CSV 来源 Collection。沿用单目标的资源、片段、默认值、覆盖与字段约束限制，独立表路径额外排除表级校验器和外键。允许结构体和结构体数组。来源快照最多 32 MiB，每份同时受 128 MiB 除以线程数的上限约束，超限按原路径读取。

每个唯一读取计划只对快照计算一次内容摘要。按目标将其与表名、模型、标签、任务、包版本及独立的 `shared-runtime-v1` 版本绑定。更改输入、校验或输出语义时相应升级版本。各目标独立登记待保存的提示，全部命中才省去行读取。部分命中时仍解析对应快照，未命中目标正常生成，已命中路径在发布时同样复核归属和内容。只有成功提交后才保存提示，复用数量见 `reused_files`。

多目标 CSV 的完整来源计划一致且存在外键时，复用[依赖图](#外键依赖与局部失效)，按 `shared-related-v1` 绑定每个目标、表名、自身内容和直接依赖。全部目标共同计算未命中表的依赖闭包。各标签仍独立判断能否跳过序列化。允许错误级表 sum。若各目标读取的表集合不同、存在动态外键或不能冻结全部输入，则走原有完整加载。跨目标命中测试见[增量集成测试](../../tests/cli_integration/incremental.rs)。

### 混合导出复用

[混合导出探测](../../src/build/mixed_reuse.rs)用于多目标 TempCommit 中同时有数据输入和 Rust 或 Unreal C++ 导出的目标。相同读取计划使用同一组合并后的原始行，按目标分别计算摘要。除下述工作簿路径外，仍按原路径进行默认值处理、外键和自定义校验，保留警告和报告。

- 公共摘要绑定版本、目标、标签、Meta 和项目信息。每个任务继续绑定类型、名称、目录和选项。改变解析、默认值、渲染或输出语义时升级 `mixed-v1`。不含自定义文件头的 Rust 或 Unreal C++ 任务按整组计划路径探测。生成器仍执行预检，仅跳过命中文件的渲染。
- [工作簿探测](../../src/build/mixed_reuse/workbooks.rs)要求每个目标都满足上述混合导出条件，只有一个需要数据的任务且为默认 JSON，没有资源种类，所有数据源均为 XLSX 提供方。最多支持 128 个不同路径，每个文件的快照预算为 32 MiB 除以路径数。读取失败、长度变化或超限时，在登记任何工作簿命中之前回到原读取路径。上限仅约束压缩输入，不含解压、校验和产物内存。
- 快照批次只解析一次数据根目录。每个来源仍要做词法边界检查，解析完整路径并核对真实根目录，从已核对的路径读取，诊断保留原路径。不能确认时回退。每个路径在本次构建中读取一次，完整字节计算 SHA-256，再按需从同一份字节打开一次工作簿。多张工作表共享读取器。任一页变化会使使用该文件的表重新检查。表摘要覆盖所有使用方的来源，包括片段和覆盖来源。按 `workbook-links-v1` 绑定表摘要、直接引用表名和内容，再叠加各目标公共摘要与任务配置。仅当所有使用方都命中才允许跳过该表。解释规则有变化时升级版本。
- 对需要加载的 Collection，尝试索引多文件表声明了片段的来源，以及该表直接引用或被引用的其他单文件表的来源。后者不要求片段标签，只扩展一层，不沿依赖图继续扩散。两类都只允许指定工作表的基础记录来源。详见[片段索引](../../src/data/xlsx/fragment.rs)。索引键绑定 `xlsx-index-v1`、包版本、来源路径、工作表、表头与起始行，另用 SHA-256 绑定键、完整工作簿摘要和索引内容。改变 XLSX 解释方式时升级该版本。命中只重建原始行。目标、片段标签、覆盖次序、主键和引用校验继续使用本次计划。
- 从未打开的快照中限量解压 `xl/worksheets/sheet1.xml` 作为字节来源，最多 256 KiB。首次依照正常解析结果，在 XML 中按物理列顺序匹配全部表头和原文，仅保存偏移、长度、物理列号和行号，含表头最多 4096 格。任何值无法逐字匹配、工作簿已打开、输入变化、索引不合法或超限，都可直接使用正常读取器。恢复时检查偏移顺序、UTF-8 边界和表格形状，按本次快照的路径重建行列位置。受信本地提示的边界见[发布实现](07-artifact-module-detail-design.md)。
- 依赖取自链接后的表外键、字段和嵌套或片段的固定引用，包含跨表比较使用的关系。允许字段 range、string_length、unique_within_list 和固定 foreign_key，允许表 compare、cross_table_compare、fragment_presence 和 arithmetic。对象表、有警告的表和带 continuous 或 group_count 的表始终加载。未知规则、动态分支引用回退到原路径。将未命中与必须加载的表作为起点，沿出边递归补齐真实行，环内表只访问一次。已命中的 JSON 仍可省去渲染。
- 其余命中表保留空行占位和来源顺序，不执行行解析或逐行校验，不再按空行计算提示。所有登记的路径和正式文件摘要仍须在发布前复核。`load_shared_sources.detail` 记录不同路径数 `workbooks` 和实际省去行读取的表数 `skipped_tables`。后者按表名去重，与目标数无关。
- 对其余表，无资源种类、无额外选项的 JSON 按表独立探测。小于等于 4,096 行时依次记录表名、来源序号、物理行号、字段数量、字段名和原始值。字符串带长度，来源序号和模型共同确定片段。超限时直接生成。改动未导出字段也可能触发重算，最终按字节决定是否替换文件。
- 每个目标仍用自己的清单和可选提示文件，提交成功后再保存提示。缺文件触发重算，已修改的受管文件仍报冲突。多目标或包含 schema_doc 时，`finish_artifacts.detail` 用 `reused_files=N` 统计代码、数据和文档索引命中数，与未改写文件数区分。
- [文档生成器](../../src/generator/schema_doc/format.rs)还可单独用于仅含 Meta 的目标。先将结构化时间字段置空，按固定顺序绑定索引和所有表页的路径与渲染字节，各段带长度，摘要域为 `schema-doc-edition-v1`。不在用户文本中搜索时间串。只将索引绑定到该摘要，未命中时填回本次时间重新渲染索引。各表页照常输出，命中索引仍校验归属和磁盘内容，损坏文件不能被静默覆盖。
- 路径预留在获取 sink 锁之前使用局部线程池计算冲突键。检查清单时也可并行解析路径。按计划和清单原有顺序处理冲突。同一次预留且根目录一致时复用冲突键，写入与最终发布重新检查。受保护文件在 Unix 上可以直接按设备和 inode 识别。保留临时文件独占创建、逐文件落盘、摘要验证、事务日志和回滚。

### 独立表增量构建

[增量入口](../../src/build/incremental.rs)仅用于单目标、工程级 TempCommit。所有导出任务须为无附加选项的 json、messagepack 或 bin。全部表须为单来源 Collection，读取计划中来源路径不重复（下述整本 XLSX 除外），且无覆盖、片段、资源或默认值。允许索引、错误级别的表 sum 和字段 range。含警告规则、其他校验器、动态结构体外键或不可见依赖时走完整流程。

- 将缓存版本、包版本、生效标签、目标、完整序列化 Meta、任务名、位置和格式纳入公共摘要。再绑定表名与源文件原始字节。更改解析、校验或产物语义时同步升级 `runtime-v1`。不依赖 mtime。
- 单源快照上限为 32 MiB 和 128 MiB 除以并发来源数两者中的较小值。未命中时直接解析同一份字节。超限、读失败或读取期间长度变化时走常规读取。预算只约束原始快照，不包含数据行、工作簿内部结构和导出缓冲。
- 每张表只有在所有格式均可复用且没有其他表需要它的行时才跳过行加载和逐行校验。仍链接 Meta 和预留全部路径。发布时复核摘要，trace 的 `finish_artifacts.detail` 记录 `reused_runtime_files=N`。缺少此项表示没有复用文件。
- [回归用例](../../tests/cli_integration/incremental.rs)覆盖源数据与模型变更、缺文件、手工编辑、损坏提示和非默认模式。

当单目标的全部表共用一个 XLSX 路径时，读取一次至多 32 MiB 的不可变快照，按 `workbook-v1` 和整个文件的摘要探测全部表。所有命中才跳过打开工作簿。部分缺文件时复用同一个 calamine 实例依次读取所有表，仍可复用命中产物。任何字节变化使整个工作簿失效，包含共享字符串、关系、样式、缓存公式和未导出页。混合来源中存在重复路径或快照超限时沿用原有共享读取。

### 外键依赖与局部失效

- 由表级、字段级和嵌套结构体的固定外键声明建立有向图。逐表遍历可达结构体，含列表元素和复合外键，每种结构体只访问一次。保守计入隐藏字段，目标不在计划中时不复用。每张表的复用键绑定自身完整内容摘要和直接外键目标的依赖摘要。模型变化仍使整个目标失效。
- 单目标与读取计划一致的多目标共用这套规则。对无行导出策略、非多态的 CSV 目标表，每条外键使用显式指定的索引，省略时用主索引。索引无过滤、去重或区间条件，字段均存在且只覆盖部分列时，按字段名排序去重。同一来源的等价列集合共享摘要。单次扫描最多并行维护 8 组摘要，超出部分用整表摘要。[键摘要](../../src/data/csv.rs)按同一份快照的 CSV 逻辑记录读取表头和数据，按行序逐格写入 8 字节小端长度及解码后的原始字节。保留前导零、空值、复合键边界和重复行。表头有歧义、解析失败、没有可用索引或条件不满足时仍使用整表摘要。键摘要带独立标识，旧提示首次遇到新规则时会失效。
- 主索引与其他唯一索引可以分别失效。一个引用方依赖多个索引时，任一引用键变化都会使其失效。改动的表仍须按全部内容重新解析、校验并生成，任一错误阻止提交。若未命中表需要其他表，仍加载其完整依赖闭包。此优化会额外扫描符合条件的目标 CSV，重建并非零开销。
- 在首次探测复用前冻结所有输入。每份快照最多 32 MiB，所有表均分 128 MiB 上限。任一来源超限或无法取得快照即整组回退，避免部分命中。无外键的工程沿用按并发数分配的快照预算。
- 从全部未命中表沿外键方向查找依赖，用访问标记处理环。该集合全部读取和校验真实行，已命中的依赖可跳过序列化。其他表保留空行集合供调度。新增可能跨表读取的规则或生成器时，先扩展依赖分析或禁用复用。

### 10.4a Build tracing / metrics

`finish_artifacts` 仍为最后一项且包含发布子步骤。按完成顺序可见 `publication_diff`（从开始收尾到生成差异，包含准备受保护输入 `publication_inputs`、并行检查路径和内容 `publication_inspect`、汇总文件及清单变更 `publication_records`）、`publication_preflight`（事务和路径检查）、`publication_journal`（预写日志的编码、写入、同步和改名）、`publication_clone`（克隆路径）或 `publication_write`（批次写入，含混合批次内的克隆）、`publication_sync`（仅独立同步批次）、`publication_prepare`（剩余准备和摘要）、`publication_apply`（含提交决定）与 `publication_cleanup`。分批发布时写入、同步和复核可重复出现，按样本累加同名步骤。macOS 的独立同步计时包含批内预同步和逐文件完整同步。仅列出已完成的步骤，失败状态看父阶段，父子耗时不能相加。

当前实现不引入通用 DAG executor，但 `build_target_with_trace()` 会在阶段式 executor 的稳定边界记录轻量 trace；`build_target()` 仍作为兼容 wrapper 返回原有错误类型：

```rust
pub struct BuildTrace {
    pub target: String,
    pub jobs: usize,
    pub serial: bool,
    pub total_duration_us: u128,
    pub stages: Vec<BuildTraceStage>,
}

pub struct BuildTraceStage {
    pub name: String,
    pub started_at_us: u128,
    pub duration_us: u128,
    pub status: BuildTraceStageStatus,
    pub detail: Option<String>,
}
```

多目标的 `link_meta`、`plan_artifacts` 和 `load_shared_sources` 位于逐目标的 `run_exporters` 之前。每个目标记录 `merge_sources`、`meta_only` 和按需执行的数据阶段。

单目标已记录的阶段包括：`create_cpu_pool`、`load_project`、`normalize_target`、`plan_dependencies`、`build_execution_view`、`prepare_build_inputs`、`run_exporters`、`collect_export_diagnostics`、`finish_artifacts`。其中 `build_execution_view` 只记录 summary detail，不暴露或承诺 DAG node 形状；`prepare_build_inputs` 记录 dependency plan / 可选 `SourceReadPlan` 准备；`run_exporters` 记录 `LinkMeta -> MetaOnly generators` 与 source read 的 pipeline 以及后续 MetaAndData generators，并且 generator 在该阶段写入共享 `ArtifactSink`；`collect_export_diagnostics` 合并 warning / metadata side effects；`finish_artifacts` 记录 `ArtifactSink::finish()`。CLI 传入 `--trace-tasks <FILE>` 时，`src/cli.rs` 会把成功路径的 `BuildOutput.trace` 或失败路径的 `BuildErrorWithTrace.trace` 以 pretty JSON 写入指定路径；stdout 仍保持原有成功 / dry-run 输出，避免破坏 integration golden。单目标的 `run_exporters` 保留总耗时，其后按执行顺序列出子阶段。`prepare_export_branches` 覆盖 link、路径规划、MetaOnly 和并行的 source read。数据分支按需记录 `normalize_data`、`validate_data` 和 `generate_data_artifacts`。验证失败时，报告写出计入 `validate_data`，跳过常规产物生成。父阶段包含子阶段及资源释放等额外耗时，不可累加。失败阶段记录为 `failed`，未开始的后续阶段不会出现在 trace 中。该 trace 只描述阶段级耗时，不承诺 node-level critical path、resource wait、cancellation propagation 或 per-generator span；这些能力只有在未来确实需要完整 DAG executor 时再引入。

## 10.5 MetaAndData export task 编排

`runtime.rs` 负责 target 内 MetaAndData export task 编排：

- 使用 build input preparation 已读取的 `RawSourceData`；`runtime.rs` 不再负责 source I/O，只负责 normalize / validation / export。
- normalize 使用 `normalize_data_set_with_pool()` 将默认值填充和来源记录拆成 table 粒度 CPU task，并按 `RawSourceData.as_data_set().tables()` 顺序稳定合并。当前 normalize 规则保持 table-local：ObjectTable singleton、struct expanded value、defaults、typed fragment payload 等规则不访问跨表可变状态。
- 单目标读取调用 `DataLoader::read_sources_with_pool()`，多目标调用 `DataLoader::read_shared()` 后逐目标合并来源。
- 构造 `SourceReadPlan` 时传入 effective target tags，用于过滤 `override_sources[].export_when`。例如 Project target 只有 `client, shipping`，CLI 传入 `--tag s1` 后，`materials_s1.csv` 才会进入 plan 并覆盖 Oak row；ObjectTable 的 tag-gated override source 同样只在匹配时读取并按 exact field path patch singleton object。
- 同一个 target 内多个 MetaAndData export task 基于 `(project.input, effective target tags)` 复用同一个 `RawSourceData` 和 normalized `DataSet`，避免重复读取和重复 validation。
- `runtime.rs` 在整个并行导出阶段持有 `ValidatedExportView`，各任务只读借用同一份表解析结果。资源补齐仅改变视图中的类型化字符串，归一化的 `DataSet` 保留文本键和来源信息。
- 只有同一目标的全部数据任务都声明 `accepts_scalar_rows` 时，才尝试[标量大表分批校验](05-data-module-detail-design.md#标量大表的分批校验)。当前 JSON、MessagePack 和二进制声明该能力。目标包含校验报告等依赖完整数据的任务时继续共享完整解析视图，纯 Meta 任务不参与判断。
- 每个 export task 可使用不同 `type` 和 `output`，例如 JSON + MessagePack + Lua。
- 单个 export task 直接返回 generator 的 `Result<()>`；runtime 分支只聚合 warnings / diagnostics，不回传任务名或数量供 pipeline 与输入比对。indexed Rayon `collect::<Vec<_>>()` 等待所有任务执行结束，并按声明顺序检查结果，保证多个任务失败时仍返回声明顺序中首个失败任务的错误。产物契约由共享 `ArtifactSink` 的路径预留、写入检查和 `finish()` 完整性检查负责，遗漏预留产物仍导致 build 失败。
- runtime table data generators 当前作为 `src/generator/` 下的 concrete `ArtifactGenerator` 直接注册到 `GeneratorRegistry`，并复用 data artifact toolkit 的 `export_runtime_data_to_sink()` / `RuntimeTableFormat::serialize_table_to_stream()` 生成 runtime artifacts；写出时直接通过 `sink.create(path)` 打开 shared sink stream 后 `stream.finish()`，并保留 `RuntimeDataFile` 列表供未来 manifest 或诊断使用。code-like generator 不绑定该列表。同一 target 内多个 MetaAndData export task 通过 Rayon `par_iter()` 并行执行；JSON / MessagePack 已使用 writer-style serializer，binary serializer 也直接写 stream，不再为最终 artifact 先构建完整 `Vec<u8>`。POT、Lua、Asset Manifest 等 aggregate / mixed generator 也已作为 concrete `ArtifactGenerator` 注册并直接写入 shared sink；不再存在 legacy data-backed registry adapter。
- validation 使用 target-aware `TargetValidation` 入口：基础 required/type/enum/unique、registry validator、FK 与 target-aware checks 会先尽量收集为原始 `ValidationReport`，再统一判断 error / warning。`BuildOutput.diagnostics` 保留结构化诊断，`warnings` 保留兼容的 human 字符串；export / sink finish 或 CLI trace 写入失败时带回已收集的 validation diagnostics。error 仍以 `ConfigForgeError::ValidationReport` 阻断依赖该 Validated ExportView 的 data-backed export，但 runtime 会先把显式 `validation_report` export task（包括 CLI `--report` 注入的 `cli-validation-report`）通过 generator 共享 helper 逐个尝试写出，写入失败附加到主错误。所有报告遵守共享路径预留，单份写入失败不阻止后续报告。失败路径不从通用 `DiagnosticReport` 回转或重复解析 report options。

单目标错误顺序按 10.2a 的左支优先契约执行。当前本地 CSV `DataLoader` 无 cancellation token，左支失败时已启动的 source read 会等待完成并丢弃结果；未来远端 provider 的取消机制按实际 transport 需求设计。

路径冲突分层：

- Build 在所有 export tasks 维度提前规划并预留路径，覆盖 MetaOnly、MetaAndData 和辅助文件；按 export task 声明顺序合并并报告稳定冲突。
- data-backed generator / data artifact toolkit helper 在单个 export task 内检查 table artifact path 冲突。
- sink 的 `reserve_paths()` 与 `create()` 统一使用文件系统感知 path key，处理平台大小写与 symlink / junction 等别名；边界、限制和测试由 [平台文件系统语义](../Tech/platform-filesystem-semantics.md) 维护。Build 和 generator 不再各自实现平台路径规则。

## 10.6 MetaOnly generator export 编排

`execute_meta_only_generator_nodes()` 负责所有 MetaOnly generator export task，包括 language code-like generator 和 direct `schema_doc` artifact generator。Build 调用统一 artifact generator facade，generator 自身声明 requirements，并按需组合 code / doc / manifest 等 capability facet。

当前行为：`schema_doc` 与语言 codegen 一样读取 linked Meta、project 信息和 effective target tags，然后通过 `ArtifactSink` 输出制品；它不属于 `DataFormatRegistry`，因为不消费 source data / resolved data：

- 内置 language codegen 已迁入 `src/generator/<language>/`，并由各 concrete language module 直接实现 build-facing `ArtifactGenerator` 后注册到 `GeneratorRegistry`。Build 不直接查询 `CodeGenerator`，`codegen` 只保留 code artifact toolkit；`CodeGenerator` 不再通过 `CodeArtifactGenerator` adapter 暴露为 registry entry。`schema_doc` 直接实现 doc artifact generator 并由 `GeneratorRegistry` 注册，而不是实现 code-specific `CodeGenerator`。
- code-like / schema_doc export task 不选择数据 export task，也不消费 `RuntimeDataFile`。
- Build 从 `ProjectConfigMeta` 构造共享 `ArtifactProjectInfo`，并为每个 export task 构造统一 `GeneratorCommonInput`；执行时将 prepared inputs 放入 `GeneratorTaskInput`，由具体 generator 借用所需输入。
- language generator 从 `GeneratorCommonInput` 派生 `CodeExportInput`，包含 linked meta、target tags、project 信息、project root、target name、target generator config、空 runtime data file list、generated_at；这个转换属于 generator / code artifact toolkit 细节，不属于 Build 调度分支逻辑。
- 传给 CodeModel 的 target tags 必须是 effective target tags，而不是仅 Project Config 中的 target tags；否则 CLI `--tag s1` 影响了 runtime data override，却没有同步影响 table/field/index codegen 过滤，会造成 schema 与数据不一致。
- MetaOnly generator export task 可以并行生成，并统一通过 `ArtifactGenerator::generate()` 直接写入 shared `ArtifactSink`；全局路径冲突由 artifact 模块在 `create()` / convenience write API 中统一检查，dry-run / finish entries 由 sink 按 normalized path 稳定输出。
- `schema_doc` 的 generator language/type id 为 `schema_doc`，当前稳定支持 `format = "markdown"` / `format = "html"`、`index_file`、`title`、`include_hidden`、`include_internal`、`include_struct_details`、`include_asset_rules`、`include_i18n`，未知格式或未知选项显式报错；它基于 linked Meta 构建 `SchemaDoc` normalized model，并通过 Markdown renderer 写出 `index.md` 和每表 `<table>.md`，或通过 HTML renderer 写出 `index.html` 和每表 `<table>.html`。
- 未来 JSON Schema、Mermaid ER 等如果仍是“只读 Meta 并输出 artifact”，优先按统一 artifact generator + requirements + doc facet 扩展，而不是在 build 中增加特殊分支，也不要继续把非代码文档任务塞进 code-specific `CodeGenerator` trait。

当前 generator 抽象：

```rust
pub(crate) struct GeneratorRequirements {
    pub(crate) needs_data: bool,
    pub(crate) supports_report_only: bool,
}

pub(crate) trait ArtifactGenerator: Send + Sync {
    fn type_id(&self) -> &'static str;
    fn requirements(&self) -> GeneratorRequirements;
    fn plan_artifacts(&self, input: &GeneratorCommonInput<'_>) -> Result<Vec<PathBuf>>;
    fn generate(&self, input: &GeneratorTaskInput<'_, '_>, sink: &ArtifactSink) -> Result<()>;
}
```

构建通过 `requirements` 查询输入需求，通过 `require_generator` 定位任务实现。配置 Schema 使用 `type_names` 枚举标识。模块位置见[内置生成器索引](#内置生成器索引)。

- `CodeArtifactOptions` / `StreamingCodeWriter` / naming / formatting / keyword conflict：供 Rust/C++/TypeScript/Java/C# 和 Lua 这类 code-like generator 复用。
- `RuntimeTableFormat` 与 runtime table / payload helpers：供 JSON / MessagePack / bin 复用逐表导出算法。
- POT / Asset Manifest / Lua：各具体模块维护私有路径、业务提取和渲染 helper，按需复用共享 payload。
- `schema_doc` 的 normalized model 与 Markdown / HTML renderer：由具体 generator 模块维护。未来文档产物出现真实复用时再提取共享 toolkit。

Lua 是该模型的关键校验用例：它 requirements 包含 Meta + Data，但输出形态明显是 code-like artifact，因此应复用 code artifact options，而不应因为需要 Data 就被排除在 code 能力之外。

当前已收敛为单一 task generator 模型：从任务调度角度看，`RuntimeTableFormat`、聚合 generator 私有 helpers、`CodeGenerator` 都不是调度对象，而只是 toolkit 内部的实现复用方式。Build 只面向一种对象：根据 export task 的 `type_id` 匹配到 generator，读取其 requirements，准备满足 requirements 的上下文，然后把 task instance 输入交给 generator 执行。generator 内部可以再把输入转换成 `CodeExportInput`、`TargetDataConfig`、table payload、doc model 或 report renderer 所需的形态；这些转换不应回流到 Build 分支逻辑。

当前收口状态：production `GeneratorRegistry` 构造只接受 direct `ArtifactGenerator` 列表；内置 data-backed generators 和内置 language generators 均已直接注册。`CodeArtifactGenerator`、`DataArtifactGenerator` 和 `from_compat_parts()` 已删除；`CodeGenerator` 缩小为 renderer / naming / formatting / file header 等 code artifact facet，`RuntimeTableFormat` 保留为逐表序列化接口；聚合 generator 的私有 helpers 位于各自模块，两者均不参与 registry 构造。

执行输入使用当前的 `GeneratorTaskInput`：owned common context 加借用的 `PreparedGeneratorInputs`，后者只有 `MetaOnly`、`MetaAndData`、`ValidationReportOnly` 三种有效状态。规划直接接收 common context，没有 `Planning` 执行状态或另一层规划转发。Data generator 通过 `data_input()` 借用 common、ValidatedExportView 内的 TypedExportView 与 pool，不克隆 common/options；report generator 从 prepared input 读取报告。

所有 generator 都需要 linked Meta，因此不保留恒真的 `needs_meta`。Assets 由 data validation 准备，不保留没有调度消费者的 `needs_assets`。`needs_data` 决定正常执行分支；`supports_report_only` 明确表示 validation 失败时仍允许执行的策略，当前仅报告生成器启用。task name 属于 export task instance；generator 不能反向依赖 build 的 normalized task 类型。只有新的真实输入需求出现时才扩展输入状态，不提前维护另一套 `TaskGenerator` 接口。

## 10.6a 稳定性与回归基线

并行执行、阶段式 pipeline 和不同 artifact write mode 都不能改变用户可见产物语义。Build 稳定性基线按四层覆盖：

1. **执行资源稳定性**：同一 Project / target / effective tags 下，`--serial` 或 `--jobs 1` 与 `--jobs N` 必须生成相同 artifact manifest 和相同文件内容。若代码生成默认文件头包含 `{{datetime}}` 或当前时间，则测试应使用固定 `file_header` 消除时间因素，避免把有意的时间戳差异误判为并发非确定性。
2. **写入模式稳定性**：`direct` 与 `temp-commit` 应写出相同相对路径、字节数和文件内容；`dry-run` 应返回同一 artifact plan（路径 + bytes），但所有 entry 的 `written` 必须为 `false` 且不得创建输出文件。
3. **分支结果顺序稳定性**：每个分支的任务列表保持声明顺序，indexed Rayon collect 直接保留该顺序；不重复包装 index 并排序。两个分支重新拼接为全 target 规划列表时仍按原 export index 排序，恢复跨分支声明顺序。
4. **Artifact result 顺序稳定性**：不论 artifact generator 完成顺序如何，build 不再在 Artifact Writer 前汇总 artifact 内容；所有任务直接写入 shared `ArtifactSink`，由 artifact 模块完成路径规范化、冲突检查，并在 `finish()` 中按 normalized path 稳定输出 `ArtifactWriteResult.entries`。并行完成顺序不能影响 dry-run stdout、manifest 或第一个稳定冲突。

回归测试建议组合：

- CLI integration 使用混合 target（至少包含一个 MetaAndData data-backed generator 和一个 MetaOnly code artifact generator）比较 `--serial` 与 `--jobs N` 的实际输出树。
- 使用同一 mixed target 分别运行 `--write-mode direct`、`--write-mode temp-commit` 和 `--dry-run`：direct/temp-commit 比较文件内容；dry-run 比较 plan 中的相对路径与 byte count，并断言未写出文件。
- 单元测试继续覆盖内部 branch 时序，例如 `LinkMeta -> codegen` 可在 `SourceRead` 完成前开始；CLI 测试覆盖端到端产物稳定性。

## 10.7 依赖边界

Build 是顶层业务编排层，可以依赖：

- `project`：工程配置和 Meta 抽取；
- `meta`：linked meta 和 target tags；
- `data`：load plan / loader；
- `validation`：normalize 和 validation report；
- `generator`：build-facing artifact generator registry、requirements 查询和 generator 执行；
- `runtime_contract`：`RuntimeDataFile` 和 binary schema revision 等共享底层契约；
- `artifact`：统一制品写入、dry-run 和写入结果。

但反向依赖禁止：上述模块不能为了调用方便引用 `build` 中的 normalized target 类型或 runtime export result。若类型需要跨模块共享，应下沉到更合适的模块，或由 build 做转换。Build 中不得新增对 `exporter` / `codegen` toolkit 的直接调度引用；相关转换应保留在 concrete generator 内部，新增 Build 逻辑不得直接按 data/code toolkit 分类分发。

## 10.8 测试边界

Build 模块测试应覆盖：

- execution options 默认值和非法值。
- export task 默认命名、重复命名、非法命名。
- export task 禁止 `input` 字段；MetaOnly export task 禁止 `data` 字段；包含 MetaAndData export task 时必须设置 `project.input`。
- 多 export task 之间输出路径冲突在写文件前失败。
- CLI dry-run 完整执行但不写输出文件。
- MetaAndData export task warning 不阻断 build，但 error 阻断 build。
- CLI extra tags 与 target tags 合并，并驱动 table/field/export_when、override source selection、runtime export 和 codegen。
- 同一 `project.input` 在不同 effective target tags 下不能复用 DataSet；同一 effective target tags 下多个 MetaAndData export task 可以复用 DataSet。
- code-only target 不加载数据。
- JSON + MessagePack + bin + Lua 等多个 MetaAndData export task 不影响同一份格式无关 codegen 输出。
- `--jobs 1` / `--serial` 与 `--jobs N` 的 artifact manifest 和文件内容一致；并行调度不能改变产物。
- `dry-run` / `direct` / `temp-commit` 的 artifact plan 一致；direct 与 temp-commit 写出内容一致，dry-run 不写文件。
- CLI integration 覆盖完整 build target 流程。

## Doctor 环境检查

[命令契约](../Design/06-export-cli.md#68-项目环境检查)由 CLI 的 Doctor 请求转交给 `src/build/doctor/`。Project 的 `inspect_imports` 复用构建加载器，额外记录递归栈、文件和目标来源。普通构建保留原有导入去重行为。Doctor 依次执行 Meta link、target normalize、按标签创建 SourceReadPlan 和生成器 plan_artifacts。检查期间不开 Publication、不创建 ArtifactSink、不执行 generate。

所有选中目标规划完成后，按注册生成器的规范 type ID 和 C# profile 汇总需要调用的工具。一次检查共用一个 project root，缓存按工具复用结果，每个使用者单独输出记录。工具探测使用固定参数、5 秒超时和临时文件捕获 stdout/stderr，最多读取 64 KiB。Lua 使用 `-v`，.NET 在工程目录检查选中的 SDK 和运行时列表。

## 10.9 只读反向查询

[query_references](../../src/build/mod.rs) 加载工程、归一化目标并合并 tags，复用 source_reader_for_target、CPU pool 和默认值归一化流程。构造目标视图后交给 [Validation](06-validation-module-detail-design.md#683-只读反向查询) 查找直接引用。该路径独立于常规发布，不打开 ArtifactSink、Publication 或项目写锁。用户入口见 [refs](../Design/06-export-cli.md#69-反向引用查询)。
