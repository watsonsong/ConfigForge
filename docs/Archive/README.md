# 历史记录

保留可复现的问题、测量条件和决策依据。旧路径与能力描述仅适用于记录时的版本。现状查[文档地图](../README.md)。

## VS Code 工作区明文历史迁移（已移除）

早期插件校验表格摘要后用文件修改时间估算记录年龄，以新 ID 写入加密副本，原子替换索引后再删除明文副本。该流程只用于解释旧目录中出现的两组 ID。现行[工作区历史](../Implementation/16-editor-language-service.md)仅支持加密记录。

## 评审与备选

- [未采纳的设计草案](deferred-designs.md)
- [下载产物、发布流程与用户手册分工](distribution-review.md)

- [工程评审与问题复现](2026-12-19-project-review.md)
- [架构评估](2026-10-31-architecture-review.md) · [行为修复](2026-10-31-behavior-fixes.md)
- [产品与工程备选](2026-12-19-design-candidates.md)

## 阶段记录

- [Go 后端初始计划](2026-12-30-go-plan.md) · [实际验收](../Tech/go-plan.md)

- [多格式前端的备选方案和迁移依据](frontend-design.md)

- [文件前端 P0 基线与 P1 回归](frontend-baseline.md)

- [phase-0001](phase-0001.md) — foundation, targets, fragments and foreign keys.
- [phase-0002](phase-0002.md) — runtime helpers, module boundaries and artifact writing.
- [phase-0003](phase-0003.md) — runtime loading, concurrency and tracing.
- [phase-0004](phase-0004.md) — streaming output, Unreal/C#/Java and runtime readers.
- [phase-0005](phase-0005.md) — schema docs and builtin Color/Vector values.
- [phase-0006](phase-0006.md) — ObjectTable multi-source and overrides.
- [phase-0007](phase-0007.md) — artifact planning and simplification review snapshot.
- [phase-0008](phase-0008.md) — incremental simplification and revised decisions.
- [phase-0009](phase-0009.md) — CLI naming research and implementation decisions.
- [phase-0010](phase-0010.md) — documentation audit and Actions warning evidence.

## 性能测量

- [第十九阶段发布与零变更联合验收](2026-12-30-paired-publication.md) · [配对记录与平台基线](2026-12-30-paired-publication.json)
- [三平台首次发布、差异检查与片段依赖复用](2026-12-30-platform-publication.md) · [配对记录和分平台基线](2026-12-30-platform-publication.json)
- [片段复用、单字段发布和跨平台实测](2026-12-30-fragment-publication.md) · [配对记录](2026-12-30-fragment-publication.json)
- [工作簿依赖复用、变化输入和跨平台趋势](2026-12-30-workbook-reuse.md) · [逐轮记录](2026-12-30-workbook-reuse.json)
- [分批同步、结构体解析与真实工程门禁](2026-12-30-batched-publication.md) · [逐轮记录](2026-12-30-batched-publication.json)
- [动态文档、发布清理与零变更构建](2026-12-30-document-reuse.md) · [逐轮记录](2026-12-30-document-reuse.json)
- [发布准备、JSON 编码和增量固定开销](2026-12-30-publication-sync.md) · [逐轮记录](2026-12-30-publication-sync.json)
- [覆盖发布、分索引复用与解析回归检查](2026-12-30-parsing.md) · [逐轮记录](2026-12-30-parsing.json)
- [发布预检、索引列依赖与复杂结构体生成](2026-12-30-encoding.md) · [逐轮记录](2026-12-30-encoding.json)
- [复杂规则、发布安装与跨表增量](2026-12-30-rules.md) · [逐轮记录](2026-12-30-rules.json)
- [发布长尾、千万行校验、混合工作表与多目标结构体增量](2026-12-30-latency.md) · [逐轮记录](2026-12-30-latency.json)
- [发布、真实项目增量、整数工作表与大表内存](2026-12-30-publication.md) · [逐轮记录](2026-12-30-publication.json)
- [依赖增量、多目标共享与单表首构](2026-12-30-dependencies.md) · [逐轮记录](2026-12-30-dependencies.json)
- [增量构建、XLSX 与首次发布实测](2026-12-30-incremental.md) · [逐轮记录](2026-12-30-incremental.json)

- [暂存、嵌套结构体、项目与 XLSX 实测](2026-12-30-staging.md) · [逐轮记录](2026-12-30-staging.json)
- [复杂解析、宽表与多格式吞吐实测](2026-12-30-throughput.md) · [逐轮记录](2026-12-30-throughput.json)
- [复杂字段与二进制导出实测](2026-12-30-binary.md) · [逐轮记录](2026-12-30-binary.json)
- [复杂表内存与校验优化实测](2026-12-30-validation.md) · [逐轮记录](2026-12-30-validation.json)

- [发布与大表内存优化实测](2026-12-30-optimization.md) · [逐次测量](2026-12-30-optimization.json)
- [CSV 导出规模和发布成本](2026-12-30-export.md) — 千万行内存与吞吐、首次发布和日常改表。
- [phase-0011](phase-0011.md) — Heavy validation and artifact publication measurements.
- [phase-0012](phase-0012.md) — million-row and multi-table scaling regression.
- [phase-0013](phase-0013.md) — CSV source allocation and collection buffer reuse.
- [phase-0014](phase-0014.md) — shared row source metadata and override traces.
- [phase-0015](phase-0015.md) — typed field path sharing and row allocation measurements.
- [Rust 运行时索引](rust-index-storage.md) — 百万行稠密索引、权重前缀和及存储复用对照。
