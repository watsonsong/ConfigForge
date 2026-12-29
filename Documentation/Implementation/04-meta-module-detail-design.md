# 04. Meta 模块详细设计

## 4.1 入口与职责

[产品语义](../Design/04-meta-model.md)定义配置。[Project](03-project-module-detail-design.md)先处理工程导入和路径。Meta 负责模型加载、引用解析、结构校验与声明定位，不读取表数据。

## 4.4 Load-then-Link 架构

### 4.4.1 阶段划分

```text
TOML input
  --serde load--> MetaModel
  --merge paths-> MetaModel
  --link--------> LinkedMetaModel<'meta>
  --validate----> diagnostics
```

Load 阶段只得到可拥有、可序列化、可反序列化的配置数据；Link 阶段要求所有 Meta 都已加载完成，因此能用 Rust 生命周期表达“linked view 不能长于原始 MetaModel”。

### 4.4.2 为什么不把引用写回 `MetaModel`

如果把 `LinkedField` 或 `&FieldMeta` 写回 `MetaModel` 内部，会形成“结构体拥有数据，同时字段又引用自己内部数据”的自引用结构，普通 Rust 安全借用模型不适合这样表达。

当前设计避免该问题：

```text
MetaModel owns all strings/vectors
LinkedMetaModel<'meta> borrows from &'meta MetaModel
```

因此：

- `MetaModel` 可以自由移动、序列化、测试比较。
- `LinkedMetaModel<'meta>` 不能比被借用的 `MetaModel` 活得更久。
- Link 完成后整体只读，不需要单独释放其中某个对象。
- 运行期索引可以保存 `&'meta str`、`&'meta FieldMeta`、`&'meta EnumMeta` 等引用。

## 4.5 纯配置数据结构

[原始模型](../../src/meta/model/raw.rs)持有配置值和名称。[字段类型](../../src/meta/model/types.rs)与[条件](../../src/meta/model/conditions.rs)共享解析规则。新增配置同时核对 [Schema](../../src/config_schema/)、[验证规则](../../src/meta/validate/)和声明位置。

## 4.6 Linked 数据结构

[链接模型](../../src/meta/model/linked.rs)借用原始模型。标量、枚举和结构体均可作为列表元素。JSON 单格与字段路径展开由[数据层](12-struct-expanded-value-detail-design.md)按出现位置判断，不能固定到类型。

[外键](11-foreign-key-detail-design.md)区分表级关系、字段简写和结构体成员引用。标量列表逐元素匹配单列键，结构体列表可用同一元素的多个成员匹配复合键。

## 4.7 Link 流程

入口：

```rust
pub fn link_meta_model<'meta>(
    model: &'meta MetaModel,
) -> (Option<LinkedMetaModel<'meta>>, Vec<MetaDiagnostic>);

impl MetaModel {
    pub fn link(&self) -> Result<LinkedMetaModel<'_>, Vec<MetaDiagnostic>>;
}
```

`link_meta_model` 只收集类型、索引、fragment、foreign key 等引用解析阶段的 diagnostics；`MetaModel::link()` 面向外部调用方，会合并 `link_meta_model` 与 `validate_meta_model` 的结果，避免手工构造 raw model 时绕过结构校验。

流程：

1. 从 `model.enums` 构建临时 `HashMap<&str, &EnumMeta>`。
2. 从 `model.structs` 构建临时 `HashMap<&str, &StructMeta>`。
3. 遍历 tables：
   - 为当前 table 构建 field name -> `&FieldMeta` 的临时 HashMap。
   - 调用 `link_fields` 解析每个 field 的 `field_type`。
   - 调用 `link_indexes` 将 `IndexMeta.fields` 解析为 `Vec<&FieldMeta>`。
   - link table fragments，解析 inline / typed fragment payload。
   - link foreign keys，解析 source fields、target table、target index、`allow_empty` 默认值和可选 `linked_field`。
   - 根据 `TableMeta.primary_index` 或 `IndexMeta.primary` 解析当前 table 选中的 primary index。
   - 构造 `LinkedTableMeta<'meta>`。
4. 遍历 structs，按同样方式构造 `LinkedStructMeta<'meta>`。
5. 如果没有 Link diagnostics，返回 `Some(LinkedMetaModel<'meta>)`；否则返回 `None` 和 diagnostics。

字段类型解析顺序：

```text
PrimitiveFieldType::parse(field.field_type)
  -> enum_index.get(field.field_type)
  -> struct_index.get(field.field_type)
  -> list_element_type_name(field.field_type) recursive resolve
  -> UnknownFieldType
```

实现中先识别 `T[]` / `list<T>` 并递归解析 element type，形成 `LinkedField::List(Box<...>)`；非 list 再按 primitive / enum / struct 解析。

Foreign key link 规则：

- table-level FK 使用 `ForeignKeyMeta.fields` 查找 source table 字段；字段级 FK 使用所属 `FieldMeta` 作为唯一 source field。
- 字段级 FK 必须引用目标表单字段 unique / primary index；如果目标 index 是复合索引，应在 link/validate 阶段报错并提示改用 table-level FK。
- 省略 `target_index` 时，从 target table 的 primary index 解析；如果目标表没有 primary index，报 missing target index / invalid foreign key diagnostic。
- target table 必须是 CollectionTable；target index 必须 unique 或 primary。
- source field 类型与 target index field 类型兼容性可在 link 阶段做结构检查，也可在 data validation 编译阶段做；但 CodeModel 构建前必须保证不把不兼容 FK 暴露给 codegen。
- list FK 只允许单个 list source field 对单字段 target index，link 时使用 list element type 与 target field type 比较；复合 list FK 或多个 list source fields 必须报 unsupported/invalid diagnostic。
- `allow_empty = None` 时，字段级 FK 按 source field `required` 推导；table-level FK 按 source fields 的 `required` 组合推导，所有 source fields 都 optional 时允许全空，否则不允许全空。
- `linked_field` 不改变 link 的引用解析结果，只额外保留 helper name。raw name 为空、同表重复、与 source field/fragment raw name 冲突应由 Meta validate 报错；目标语言命名冲突由 Codegen validate 报错。

## 4.8 Loader 与配置片段边界

入口：

```rust
impl MetaModel {
    pub fn from_toml_str(input: &str) -> Result<Self>;
    pub fn from_path(path: impl AsRef<Path>) -> Result<Self>;
    pub fn from_paths<I, P>(paths: I) -> Result<Self>;
    pub fn finish_loading(self) -> Result<Self>;
}

```

加载策略：

- `from_toml_str`：直接 TOML 反序列化为 `MetaModel`，随后执行 `finish_loading`。
- `from_path`：读取指定 Meta TOML 文件并执行 `finish_loading`。
- `from_paths`：按参数顺序保留显式文件的位置，递归读取独立 Meta imports，按规范路径去重并检查直接可见性。
- 独立 Meta 和 Project 加载复用相同模块图。独立 Meta 文件只能包含 imports 和 Meta 声明，带 targets、project、assets 的片段使用 Project 入口。无文件上下文的 from_toml_str 仍只解析单份内存声明。
- `merge_models`：按传入顺序合并 enums、structs、tables。
- `finish_loading` / `MetaModel::finish_loading()`：统一复用 `MetaModel::link()` 的 link + validate 诊断生命周期，排序并去重后返回；该方法只返回已完成校验的 owned raw model，不保存 borrowed linked view。

## 4.9 校验与诊断

结构诊断定义见 [diagnostic.rs](../../src/meta/diagnostic.rs)。

### 4.9.3 当前校验内容

`validate_meta_model` 当前覆盖：

- table name 全局唯一。
- enum name 全局唯一。
- struct name 全局唯一。
- enum value name 在 enum 内唯一。
- struct field name 在 struct 内唯一。
- table field name 在 table 内唯一。
- table index name 在 table 内唯一。
- index fields 非空。
- index fields 引用存在字段。
- `index.primary = true` 时 index 必须 unique。
- table `primary_index` 必须引用存在的 index。
- table `primary_index` 指向的 index 必须 unique。
- 多个 `primary = true` 或 `primary_index` 与 `primary = true` 冲突时产生 `PrimaryIndexMismatch`。
- ObjectTable 不支持 indexes / primary_index / row_export / fragments / preserve_source_order / polymorphic / unique field indexes；支持 CSV/XLSX `sources` / `override_sources`，但 base `sources[].export_when` 仍显式 unsupported。ObjectTable 可以声明 table-level `foreign_keys` 或 field-level `foreign_key` 作为 FK source。
- 任意 table 的 foreign key target 不能指向 ObjectTable。
- `linked_field` raw name 非空、在同一 source table 内唯一、不能与 source table common field name 或 fragment name 直接重复。
- 字段级 FK 的 `linked_field` 与 table-level FK 的 `linked_field` 使用同一 source table scope 检查重复；同一字段不能同时通过字段级 FK 和 table-level FK 生成同名 relation helper。
- `linked_field` 只做 Meta raw scope 检查；大小写折叠、case style 转换、目标语言关键字和与生成 runtime helper 冲突仍属于 Codegen validate。

`link_meta_model` 当前覆盖：

- field type 不是 primitive、enum、struct、list 时产生 `UnknownFieldType`。
- foreign key source field、target table、target index 和 primary-index fallback 的引用解析。
- foreign key `allow_empty` 默认派生和 list/composite FK 基础结构约束。

## 4.10 回归入口

[Meta 测试](../../src/meta/tests.rs)覆盖解析、链接和非法组合。配置示例见 [Meta 手册](../Design/04-meta-model.md)，目标可见性和实际数据校验查 [Validation](06-validation-module-detail-design.md)。

## 4.13 与下游模块的接口约束

- Loader 返回 `MetaModel`，因为它是 owned 数据，便于调用方控制生命周期。
- 下游在需要类型解析或快速查询时，应在持有 `MetaModel` 的作用域内调用 `meta.link()` 得到 `LinkedMetaModel<'_>`。
- `MetaModel::from_toml_str` / `from_path` / `from_paths` 返回的是已完成 link + validate 检查的 raw model；raw model 本身不保存 borrowed links。
- `MetaModel::finish_loading()` 是给外部已构造 raw model 使用的统一收口入口，例如 Project 模块抽取出的 raw `MetaModel`；它不重新实现诊断合并逻辑，而是复用 `MetaModel::link()`。
- `link_meta_model()` 每次调用都会基于 raw model 构造 runtime borrowed view并只返回引用解析 diagnostics；它不再从 `meta` 模块入口 re-export，外部调用方应优先使用 `MetaModel::link()`。`MetaModel::link()` 会额外合并结构校验 diagnostics，调用方只能在 diagnostics 为空时消费 linked model；如果 diagnostics 非空，linked model 视为不可用。
- `ProjectConfig::raw_meta_model()` 只抽取 raw model，不做 Meta 校验；`build_target()` 对该 raw model 调用 `MetaModel::link()`，由 Meta 模块统一完成 link + validate 并返回当前执行阶段使用的 borrowed view。
- `LinkedMetaModel<'_>` 不应跨越 `MetaModel` 生命周期；通常应在 export/validate 函数栈内临时创建并传递引用。
- validation/exporter 不应再自行解析 `FieldMeta.field_type` 字符串；应读取 `LinkedFieldMeta.linked_field` 或 `primitive_type()`。
- 对 index 逻辑，应优先使用 `LinkedIndexMeta.fields`，避免重复做 field name 查找。

## 4.14 回归约束

Meta 模块回归约束：

- `MetaModel` 可从 TOML 字符串、路径、多路径加载。
- standalone Meta loader 支持显式多路径合并；ProjectConfig imports 能递归加载，重复 canonical path 只加载一次。
- 所有 Meta 文件加载完成后再执行 Link。
- `MetaModel` 保持纯配置；运行期 HashMap 索引只存在于 `LinkedMetaModel<'meta>` 及子结构。
- field type 从字符串 Link 为 primitive / enum / struct 引用。
- index field 从字符串 Link 为 `&FieldMeta` 引用。
- primary index 从 table/index 声明 Link 为 `LinkedTableMeta` 上可查询的 selected linked index。
- Link 和 validate diagnostics 会在加载完成前合并返回，避免下游使用不完整模型。
- 单元测试覆盖基础加载、primitive 兼容、自定义类型、显式多路径合并、未知类型、重复命名和 primary index 校验；ProjectConfig imports 由 exporter / CLI 相关测试覆盖。

## 4.15 声明来源与语义诊断定位

`MetaModel.declaration_sources` 是 `#[serde(skip)]` 的 `DeclarationSources` sidecar，不改变用户 TOML schema。[独立 Meta loader](../../src/frontend/loader.rs) 和 Project loader 复用 [TOML 前端](../../src/frontend/toml_input.rs) 与 SourceFile 定位，读取 table / field、struct / field、enum、asset kind 的 name token span，并保存文件、1-based 行列。每份文档预计算换行起点，通过二分查找定位声明，避免为每个 name 重扫文件前缀。

sidecar 使用 `tables/<name>/fields/<field>` 等路径映射到按声明顺序保存的位置列表。`from_paths` / Project imports 合并时同时合并来源；重复声明以最后声明为主位置，其余为 related locations。Link / validate 优先使用具体字段位置，再回退到所属声明。`MetaDiagnostic.related_locations` 经 `DiagnosticEntry` 保留到通用诊断。

当前粒度是 name 声明起始位置，不是所有属性的完整 token span；fragment / index / validator 的独立属性位置仍可能回退。程序构造模型没有来源时保持逻辑定位，内存字符串可有行列而没有文件路径。诊断消费方不得假设每条问题都有完整物理坐标。
