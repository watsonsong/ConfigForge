# 08. Data Artifact Toolkit 详细设计（历史文件名：Exporter）

Runtime table planning 与生成共用同一可见表 / format plan helper，保留写出前的重复路径检查；逐表并行结果使用 indexed Rayon collect 保持声明顺序，不再额外携带 index 并排序。不缓存整个产物或改变 streaming serializer。

[Data Artifact Toolkit](../../src/data_artifact/) 提供共享的载荷模型、逐表序列化和二进制布局。具体格式及聚合任务由[内置生成器](10-build-module-detail-design.md#内置生成器索引)实现。

`RuntimeTableFormat` 服务于共享逐表导出算法。聚合任务各自维护路径、提取和渲染逻辑。例如 [Lua](09i-lua-embedded-data-generator.md) 需要数据，也复用代码制品工具箱的 `CodeArtifactOptions`。

## 8.1 设计目标

当前 data artifact toolkit 需要达成：

1. 定义 toolkit 内部配置 `TargetDataConfig`，由 build-facing generator 从统一 `NormalizedExportTask` 适配得到。
2. 定义 runtime table format 与 aggregate artifact facet；具体 export type 直接作为 `ArtifactGenerator` 注册。
3. 为 JSON、MessagePack 与 `bin` 三种 runtime data generator 提供共享 runtime table helper；为 gettext POT、Lua 和 Asset Manifest 等聚合 / mixed generator 提供 payload、resolved value 和 sink 写出辅助能力。
4. 对 CollectionTable 与 ObjectTable 生成正确 runtime payload shape。
5. 复用类型化表视图中的 struct JSON cell / expanded value / target visibility，避免 data artifact generator 自己重复实现 source layout 解析。
6. 为未来二进制格式、自定义 export type、聚合数据产物和 artifact writer 留出扩展点。

非目标：

- 不执行数据加载计划；DataLoader 属于 `data` 模块，由 `build` 编排调用。
- 不执行 validation；validation 属于 `validation` 模块，由 `build` 在导出前调用。
- 不生成代码；code-like generator 如 Rust/C++/Lua 可按需依赖 code artifact toolkit。当前 format-agnostic language code 默认不消费 data artifact toolkit 真实写出的 runtime data artifact path / format，而是使用逻辑 table name 作为 runtime load key。
- 不执行翻译或读取外部 `.po` / 文本库；gettext POT generator 只生成待翻译模板，运行时翻译由业务 translator / localization runtime 处理。

## 8.2 模块结构

当前 data artifact toolkit 与已迁移的具体 generator 按职责拆分为：

```text
src/data_artifact/
  mod.rs              # 对外 API 与 re-export
  config.rs           # TargetDataConfig
  model.rs            # ExportedTable / ExportedTablePayload / ExportedValue
  registry.rs         # RuntimeTableFormat 逐表序列化接口
  runtime.rs          # runtime table data artifact plan、并行导出编排、artifact 写入入口
  payload.rs          # CollectionTable / ObjectTable 共享 payload builder
  named.rs            # JSON 和 MessagePack 共用的逐行序列化视图
  tests.rs            # data artifact toolkit 核心行为测试

src/generator/
  json/               # type = "json"
  messagepack/        # type = "messagepack"
  binary/             # type = "bin"
  gettext_pot/        # type = "gettext_pot"
  lua/                # type = "lua_table"
  asset_manifest/     # type = "asset_manifest"
```

`mod.rs` 仅保留模块声明和公共 re-export，确保既有消费者仍可通过 `crate::data_artifact::*` 访问稳定的 toolkit API。新增具体 export type 不应继续扩大 `src/data_artifact/`，而应优先新增 `src/generator/<type_id>/` 并依赖这里的 payload / runtime table helper；核心 runtime / payload 不内联具体格式逻辑。

`TargetDataConfig.format` 是 data artifact toolkit 内部使用的规范 export type，来自 Project TOML 的 `[[targets.exports]].type`。运行时表数据 export type（JSON、MessagePack、`bin`）通常是“一张 table 一个 artifact”；聚合 export type（POT、Lua、asset manifest、summary manifest）可能跨所有 table 汇总成一个或多个文件、读取非 runtime 辅助字段，artifact path 规划也不是 `table -> extension` 的简单映射。具体 export type 不再归属于 data artifact registry，而是平级注册到 build-facing `GeneratorRegistry`，运行时表格式按需复用 `RuntimeTableFormat`，聚合产物在具体 generator 模块内实现。

## 8.3 配置与 registry

JSON / MessagePack / bin 没有专属 task option；规划和生成都拒绝额外键。POT / Lua / Asset Manifest 的 options 使用 `deny_unknown_fields`；`TargetDataConfig::parse_options` 保留 flat 与 nested 两种输入形式，但 nested table 旁的其他选项会明确报错，不再忽略。动态外层 map 仍保留，具体语义由 generator 解释。

```rust
pub struct TargetDataConfig {
    pub name: Option<String>,
    pub output: PathBuf,
    pub format: String,
    pub options: BTreeMap<String, toml::Value>,
}
```

语义：

- `name`：可选 export task 名称。单个未命名 task 由 build 归一化为 `default`；多个未命名 task 默认使用 `type`。
- `output`：数据产物输出目录。运行时表数据按 table 规划文件；POT / manifest 等聚合格式按格式选项规划文件。
- `format`：toolkit 内部字段，由 `[[targets.exports]].type` 归一化而来；当前内置支持 runtime data 的 `json`、`messagepack`、`bin`；当前内置聚合 export type 支持 `gettext_pot`、`lua_table`、`asset_manifest`。Asset Manifest 的 `format = "csv"` 是其专属选项，不拆分为 `asset_manifest_csv` export type；`bin` 紧密二进制格式详见 `13-runtime-binary-format-detail-design.md`。
- `options`：export type 专属配置，由 `[[targets.exports]]` 下除通用字段外的 flattened 字段归一化得到，例如 `type = "gettext_pot"` 下的 `domain`、`file_name`、`source_reference`，或 `type = "lua_table"` 下的 `module_name`、`root_file`、`row_layout`。

```rust
pub trait RuntimeTableFormat: Send + Sync {
    fn name(&self) -> &'static str;
    fn extension(&self) -> &'static str;
    fn plan_table_artifact(&self, table_meta: &LinkedTableMeta<'_>) -> Result<RuntimeArtifactPlan>;
    fn serialize_table_to_stream(..., stream: &mut ArtifactWriteStream) -> Result<()>;
}
```

Build-facing 查询和执行通过统一 `GeneratorRegistry` facade 完成：内置 data-backed generators 作为 concrete `ArtifactGenerator` 直接注册，production registry 构造只面向 `Vec<Box<dyn ArtifactGenerator>>`。`RuntimeTableFormat` 只提供逐表序列化能力，不参与 registry 构造。当前 data-backed generator 均进入 `MetaAndData` 分支；没有单独的 `DataOnly` 模式，因为缺少 Meta 时无法可靠完成类型解释、target 过滤、索引语义和 validation。这里的 `MetaAndData` 是 Build 对 `GeneratorRequirements::needs_data` 的执行分组，不是 trait 继承分类。Runtime table format implementation 必须是 thread-safe 和 reentrant，因为 `build` 会在 CPU worker pool 中并行规划多个 export task、并行序列化多个 table artifact，并在 validation gate 通过后并行执行多个 data-backed generator；aggregate exporter 也不得在实例内保存本次 build 的可变状态。table format 必须实现 serialize_table_to_stream()。聚合 generator 直接实现 ArtifactGenerator，通过私有 path/render/sink helpers 写出；不再定义重复的 aggregate trait。仅 Lua 的内存产物 helper 在测试中保留，POT / Asset Manifest 不保留无消费者的 materialized export。新增 data-backed generator 应优先实现 streaming writer / sink writer，并作为 concrete `ArtifactGenerator` 注册。

内置 runtime table export type 已由 `GeneratorRegistry` 直接注册，runtime table generators 包括 `JsonDataExporter`、`MessagePackDataExporter` 和 `BinaryDataExporter`。`JsonDataExporter`、`MessagePackDataExporter`、`BinaryDataExporter`、`GettextPotExporter`、`LuaTableExporter` 与 `AssetManifestExporter` 已分别迁入 `src/generator/json/`、`src/generator/messagepack/`、`src/generator/binary/`、`src/generator/gettext_pot/`、`src/generator/lua/` 和 `src/generator/asset_manifest/`。格式名、扩展名和序列化逻辑由 generator 自己维护；data artifact toolkit 只负责共享 payload、runtime table iteration / path planning、binary layout 和 streaming helper。JSON 使用 `serde_json::Serializer` 与[两空格缩进格式器](../../src/generator/json/indent.rs)，在串行和分块路径合并分隔符、换行和缩进写入，保留 serde_json 的标量编码及转义，MessagePack 串行路径使用 `rmp_serde::encode::write_named()`，`bin` 的 encoder 可直接写 `ArtifactWriteStream`，不再为最终 artifact 先构建完整 `Vec<u8>`；POT、Lua 和 Asset Manifest 也直接写入 shared sink，不再经 `Vec<Artifact>` 回到 build。`bin` 属于私有 positional wire layout，不直接 serde 序列化 `ExportedTablePayload`，而是与 JSON / MessagePack 共享 target-aware resolved export view 后渲染为 positional layout。

当前内置 runtime data、aggregate、language codegen、schema doc、validation report 均由 `GeneratorRegistry` 直接注册 concrete generator，已不保留 registry adapter。Build 只按照 export task 声明的 type id 查询 generator requirements，并把 common input 或 data input 传给匹配的 generator 执行。

## 8.4 Runtime payload contract

JSON 和 MessagePack 的内存接口与流式接口共用 [named.rs](../../src/data_artifact/named.rs)。Collection 先检查解析状态和可见行数量，再按原顺序写入已知长度的行序列。纯标量行直接借用有序字段名和导出文本，保持资产补齐后的字符串及数字原文。当行内仅有标量和成员均为标量的单层 Struct 时，核对 Struct 类型及成员名后，按局部键顺序借用成员文本，保留显式空对象。标量列表和仅含标量成员的 Struct 列表也可直接写入有序序列，保留元素原始拼写、空数组和空对象。对于嵌套 Struct、含列表的 Struct 和嵌套成员的 Struct 列表，在开始写出该行前递归核对成员名和链接类型，核对成功后直接借用有序成员和列表元素。单层结构体与普通列表保留原有专用路径。含 Fragment、Color、Vector 或不能匹配的复杂行调用与物化路径相同的转换函数，每次只保留一行临时映射。转换失败时保留原始结构化诊断。ObjectTable 继续使用单个对象，Lua 可继续使用整表 payload。

当前共享 payload enum：

```rust
#[serde(untagged)]
pub enum ExportedTablePayload {
    Collection(ExportedTable),
    Object(BTreeMap<String, ExportedValue>),
}
```

### 8.4.1 CollectionTable

CollectionTable 输出包含 table meta envelope 和 rows：

```json
{
  "meta": { "name": "items" },
  "rows": [
    { "id": "1001", "name": "Potion" }
  ]
}
```

导出规则：

- 按 target tags 过滤 table / field。
- 按 `row_export` 过滤 rows。
- variant source row 只导出该 source 激活的 fragments。
- struct value 输出为 nested object。
- list value 输出为 array；JSON / MessagePack 中 scalar list element 仍输出 string-compatible value，`bin` 中按元素类型写入 typed value。
- `bin` record 的 optional bitmap 由统一的 `PresenceSlot -> write_optional_bitmap` 路径写入：table record 先按可见字段顺序记录 optional field slots，再按可见 fragment 顺序记录 fragment slots；struct / fragment record 只记录可见 optional field slots。required field 不占用 bitmap bit，presence bit 使用 little-endian bit order（第 0 个 optional slot 对应 byte bit 0）。

### 8.4.2 ObjectTable

ObjectTable runtime payload 语义已并入 data artifact toolkit：ObjectTable 不输出 rows array，而输出单个 object。

```json
{
  "max_level": "100",
  "start_gold": "500",
  "economy": { "gold_rate": "1.2", "drop_rate": "0.8" }
}
```

导出规则：

- ObjectTable 必须已经归一化为一个 logical row。
- table 可见但所有字段被 target 过滤时输出 `{}`。
- JSON 与 MessagePack 必须通过同一序列化视图，确保逻辑 shape 一致；`bin` 复用同一份 resolved export view，但 wire layout 按 schema 顺序紧密排列，不保存字段名。
- JSON / MessagePack 的 scalar runtime contract 当前仍为 string-compatible；如果未来改为 typed scalar，必须作为 named payload 的全局 runtime data contract change 同时影响 CollectionTable。`bin` 是 schema-aware typed binary encoding，按 Meta type 写 int/float/bool/enum bytes，不改变 JSON / MessagePack 的 named payload contract。
- ObjectTable 中的 list 字段输出为 array，例如 `"starter_item_ids": ["2001", "2002"]`。

ObjectTable source layout、校验限制和 code artifact 表达分别记录在 Data / Validation / Code Artifact 文档。

## 8.5 共享表视图

Data artifact toolkit 不应直接解释 raw `DataRow` 中的 JSON 字符串或 dotted path。完整解析视图的读取路径如下。

```text
TypedExportView -> ExportTableView::resolved_rows()
  -> ResolvedValue
  -> ExportedValue
```

仅当校验阶段已逐行验证字段与导出文本完全一致时，JSON 与 MessagePack 可从[已分批校验的视图](05-data-module-detail-design.md#标量大表的分批校验)按可见行顺序直接序列化标量文本。生成器无需重新解释类型或过滤字段。

同一格式可用的表内并行度取线程数除以该格式的产物表数，下限为 1。命中增量复用时只统计仍有可见行的表。并行度大于 1 且可见行列数乘积至少为 131,072 的已验证标量表，JSON 走[有序分块写出](../../src/generator/json/parallel.rs)。标量表每块约 16,384 个单元格，按完整行划分。完整解析的 Collection 在有多个可用工作线程且可见行至少达到 4,096 时也按窗口编码，每块 512 行。按可见行序号读取已解析的嵌套值，沿用通用命名序列化的成员检查、回退转换和结构化错误。Serde 处理表名和行对象转义，按现有缩进写入。每个窗口占用最多 8 个 512 KiB 缓冲区，依次写入同一输出流。若缓冲区不足，丢弃尚未写入该块的临时结果，直接流式编码该块。实际输出流错误照常上报。其他场景走通用序列化。

完整解析的 Collection 达到 4,096 行且有多个可用工作线程时，[MessagePack](../../src/generator/messagepack/mod.rs)按 1,024 行一块并行生成。主任务沿用 meta.name 与 rows 的映射顺序，借助 rmp 写入标准映射头与数组长度。每行先用与 JSON 相同的 can_borrow_row 递归检查形状。可直接读取的行使用 rmp 写入映射、数组和字符串，沿用已排序的字段名、标量导出文本和列表元素的原文。内置特殊类型、片段或未知成员沿用 collection_row 转换和 rmp-serde 命名序列化。按可见顺序合并，每个窗口最多 8 个 256 KiB 缓冲区。单块溢出回到流式写出，其他错误正常传播。二进制嵌套结构和片段只在缺失必填字段时才把上下文格式化为诊断文本，位图与字段顺序不变。

这样可保证：

- validation 和 data artifact generator 使用相同的 struct JSON cell / expanded value 解析结果。
- default、target-hidden child、empty struct occurrence 等语义不分叉。
- array/list JSON cell 支持已通过 `DataValue::Array(Vec<ArrayElementValue>) -> ExportedValue::Array` 转换接入；scalar list element 只常驻 element value 与 raw value，元素级诊断路径由 parser 按需构造。后续 map 或 expanded array path 仍应继续复用该转换边界。

## 8.6 Artifact path 约束

Runtime / aggregate helper 负责在单个 export task 内检查 artifact path 冲突：

- `plan_table_artifact()` 给出每张 table 的相对输出路径。
- `ensure_unique_runtime_artifact_paths()` 拒绝同一个 runtime table format 计划出的重复路径。
- 聚合 data-backed generator 通过 `plan_artifacts()` 给出一个或多个相对输出路径，例如 POT 单文件或多 domain 多文件。
- 跨 export task 的输出路径冲突由 build 在目标级别提前检查，因为多个 export task 可能写入不同或相同 output root；该 planning step 会在 CPU pool 中按 export task 并行执行，再按 export task 声明顺序稳定合并 path key。

POT 这类单文件聚合 data-backed generator 的 artifact key 建议使用 `(target_name, data_name, format)`；未来多 domain POT 可扩展为 `(target_name, data_name, format, domain)`。

## 8.7 聚合数据生成器

聚合生成器由 `GeneratorRegistry` 直接注册，通过具体模块的私有 helper 组织实现；TOML 层使用统一的 export task 配置。

实现边界：

1. Build 层只负责解析统一 export task 配置、按 `type_id` 查询 `GeneratorRegistry`，并把满足 requirements 的 common / data input 传给 generator。Concrete generator 可通过 `GeneratorCommonInput::target_data_config()` 转为 `TargetDataConfig` 复用 data artifact toolkit helper；Build 不应直接按 data/code toolkit 分类查询具体实现。
2. 聚合 data-backed generator 默认读取 target ExportView，而不是 Full DataSet。若需要读取 `export = false` 辅助字段，必须通过 Meta 字段策略或 generator policy 明确允许。
3. 聚合 data-backed generator 通过 `ArtifactGenerator::generate()` 及私有 sink helper 直接写入 shared `ArtifactSink`；Lua 的内存产物 helper 只在测试中编译，不回到 Build 主路径。
4. 聚合 data-backed generator 不绕过 validation；若需要 text placeholder / context 诊断，应在 validation 增加规则或由 generator 产出 warning/error diagnostic，但不能静默修复数据。
5. 聚合 data-backed generator 与 runtime table generator 共享同一份 resolved rows，避免再次解释 CSV raw cell。
6. 需要 project name/desc/copyright 等 artifact header 信息时，应优先复用共享的 `ArtifactProjectInfo`，不依赖 code artifact toolkit 的 `CodeExportProject`，避免 data artifact toolkit 与 code artifact toolkit 之间形成依赖倒置。

### 8.7.1 GettextPotExporter (`type = "gettext_pot"`)

`GettextPotExporter` 当前模块为 `src/generator/gettext_pot/`，目录名与 `[[targets.exports]] type = "gettext_pot"` 保持一致，按该 ID 注册。它直接作为 data-backed artifact generator 注册，并继续复用 data artifact toolkit 的 text extraction / payload helper。

输入模型建议：

```rust
pub struct TextExtractionEntry {
    pub msgid: String,
    pub msgctxt: Option<String>,
    pub table_name: String,
    pub field_path: String,
    pub record_key: Option<String>,
    pub source_reference: Option<SourceReference>,
    pub translator_comments: Vec<String>,
}
```

抽取流程：

1. 遍历 target ExportView 中所有可见 table。
2. 对 CollectionTable 按导出后的 row order 遍历；对 ObjectTable 使用 singleton logical row。
3. 首版遍历可见 top-level field，筛选 Meta primitive type 为 `text` 的字段；不把 `string` 自动纳入 POT。fragment / struct child text 深度抽取保留为后续扩展。
4. 从 resolved scalar value 读取 raw text 作为 `msgid`；optional empty text 不产出 entry。
5. 构造 `msgctxt`：默认 `table.field_path`，如果未来 Meta/source/target policy 提供 context，则使用显式 context。
6. 构造 source reference：当前优先使用 DataResolver 保留的 source path / row；cell 来源已保留 CSV/XLSX 物理列；当前 POT reference 只按既有 source location 格式输出，不承诺包含所有 provenance 字段。`source_reference = "record_key"` 当前不生成 gettext `#:` 行，而是将 primary index record key 写入 translator comment（例如 `record=id=2001`）；`both` 当前只合并 source location，record key 仍作为 translator comment 输出。
7. 合并 translator comments：field `desc`、未来 text option、source comment column/row、自动生成的 `table/field/record` 描述。
8. 当 `deduplicate = true` 时，以 `(msgctxt, msgid)` 做稳定分组，合并 references/comments；当 `deduplicate = false` 时，按抽取顺序原样渲染 entries。
9. 渲染 gettext `.pot` 文本 artifact。

POT 渲染要求：

- 输出 UTF-8 text artifact。
- header entry 固定在首位；首版不写 `POT-Creation-Date`，保证测试可确定。未来若接入 `generated_at`，应继续保证 deterministic 测试路径可控。
- escape 函数覆盖 `\\`、`"`、`\n`、`\t`、`\r` 与其他控制字符。
- comments 顺序稳定：translator comments (`#.`) -> extracted metadata comments -> source references (`#:`) -> flags (`#,`) -> `msgctxt` -> `msgid` -> `msgstr ""`。
- 同一 `(msgctxt, msgid)` 的多个 source reference 按 table order / row order / field order 排序并去重。

配置选项建议：

| 选项 | 默认 | 说明 |
| --- | --- | --- |
| `domain` | `messages` | POT header 的 domain / Project-Id-Version 来源，未设置时使用 `messages`。 |
| `file_name` | `<domain>.pot` | 单文件 POT 输出文件名，相对 `TargetDataConfig.output`。 |
| `context` | `table_field` | `none` / `table_field` / `field`。显式 context 列属于未来扩展。 |
| `source_reference` | `source_location` | `source_location` / `record_key` / `both` / `none`。当前 `record_key` 不写 `#:`，record key 始终作为 translator comment 输出；`both` 只合并 source location。 |
| `include_translator_comments` | `true` | 是否写入 field desc 和显式 comment。 |
| `deduplicate` | `true` | 是否按 `(msgctxt, msgid)` 合并。关闭时按抽取顺序原样输出，调用方需自行处理 gettext 工具对重复 key 的行为。 |
| `strict_placeholder` | `false` | 未来启用 placeholder 诊断时，是否将不一致升级为 error。 |

未来扩展：

- `TextExtractionEntry` 不应绑定 gettext；后续可复用同一抽取模型输出 CSV、XLIFF、Android strings、Unity localization table 或自定义翻译平台 JSON。
- 新增 `I18nTextKind` 或 field option 后，extractor 根据 kind 生成普通 msgid、plural、ICU message 或 rich-text segments。
- 外部 `.po` / localized catalog 导入不属于 POT generator；如果未来需要“导入翻译并生成 runtime localization bundle”，应作为新的 localization build task 或 data provider，而不是 POT generator 的职责。

### 8.7.2 AssetManifestExporter (`type = "asset_manifest"`)

`AssetManifestExporter` 当前模块为 `src/generator/asset_manifest/`，通过 `[[targets.exports]] type = "asset_manifest"` 启用。它是与 JSON、MessagePack、`bin`、POT、Lua 平级的 data-backed artifact generator；它读取 校验和补齐后的共享视图，只抽取当前 target ExportView 中可见且非空的 primitive `asset` 字段。

配置选项：

| 选项 | 默认 | 说明 |
| --- | --- | --- |
| `file_name` | `asset_manifest.json` 或 `asset_manifest.csv` | 单文件 manifest 输出名；未设置时随 `format` 选择默认扩展名。 |
| `format` | `json` | 支持 `json` 与 `csv`。CSV 为 Unreal DataTable 可导入格式。 |
| `csv_mode` | `unreal_datatable` | 仅 `format = "csv"` 生效。`unreal_datatable` 输出完整 Unreal DataTable 兼容列；`simple` 只输出去重后的 `AssetRef` 一列。 |
| `deduplicate` | `true` | 是否把相同 `(kind, path)` 合并为一个 entry。 |
| `include_referenced_by` | `true` | 是否输出 / 展平引用来源。 |
| `include_source_location` | `false` | 是否附带 source path / row。 |

抽取流程：

1. 遍历当前 target 可见 table；CollectionTable 按导出后 row 过滤语义处理，ObjectTable 使用 singleton logical row。
2. 遍历可见 top-level field、active fragment field 和 fragment struct child field，筛选 `PrimitiveFieldType::Asset` 且声明了 `asset_kind` 的字段。
3. 从 `ExportTableView` 读取非空 asset string，不重新解析资源路径。
4. CollectionTable 使用 primary index field 生成 record key，缺少 primary index 时回退 source row；ObjectTable 使用 `<object>`。
5. 默认按 `(kind, path)` 去重并用 `BTreeMap` / `BTreeSet` 保持 deterministic output。
6. JSON 输出固定 `version`、`target_tags`、`assets`；默认 CSV 输出固定列 `Name,AssetRef,AssetKind,ReferencedBy,Tables,Fields,RecordKeys,Sources`，其中 `Name` 是 ASCII-safe Unreal row name；`csv_mode = "simple"` 时只输出 `AssetRef`，并按 canonical asset string 去重排序。

## 8.8 测试边界

Data artifact toolkit 与 data-backed generator 测试应覆盖：

- `GeneratorRegistry` 能解析内置 data-backed generator 的正式 ID。
- 自定义 data-backed `ArtifactGenerator` 可以注册和执行。
- runtime data artifact path 冲突在写文件前失败。
- CollectionTable 输出 rows envelope。
- ObjectTable 输出单 object shape，包括 only-header、default、target field filtering、all fields filtered。
- JSON 与 MessagePack 对 struct / ObjectTable 使用同一逻辑 payload。
- `bin` 写出 CFGB header、schema revision 与 target-aware positional payload。
- runtime table export 直接通过 `sink.create(path)` + `serialize_table_to_stream()` + `stream.finish()` 写出。
- aggregate export 直接通过 required `export_to_sink()` 写出；custom aggregate facet 测试覆盖 legacy `export() -> Vec<Artifact>` fallback 不参与主路径，POT / Lua / Asset Manifest 测试覆盖直接落盘内容。
- struct expanded value 和 JSON cell 都能导出为 nested object。
- 聚合 data-backed generator 测试覆盖 POT 抽取、去重、context、source reference、translator comment、target filter、ObjectTable、artifact path conflict；Asset Manifest 测试覆盖 JSON deterministic output、Unreal DataTable CSV header / row name、simple CSV 资源去重清单、默认文件名、target-aware row filter 和类型 ID 校验；fragment/struct child text 深度抽取仍属于后续扩展测试。
