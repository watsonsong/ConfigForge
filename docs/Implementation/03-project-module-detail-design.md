# 03. Project 模块详细设计

本文档描述 `src/project/` 的实现边界。Project 模块负责工程配置文件的读取、imports 合并、路径归一化、target 配置聚合和 Meta 抽取；它不负责任务执行，也不直接加载数据或生成产物。

## 3.1 设计目标

Project 模块解决以下问题：

1. 从指定入口读取工程配置，默认使用 `ConfigForge.toml`。
2. 支持 Project Config 顶层 `imports`，递归加载配置片段并通过 canonical path 去重。
3. 将不同配置片段中的 `project`、`assets`、`enums`、`structs`、`tables`、`asset_kinds`、`targets` 合并成一个 `ProjectConfig`。
4. 将相对路径按声明文件所在目录归一化，避免 imports 后路径相对根目录漂移；其中包括 project input、export output 和 asset search path root。
5. 保留 target 聚合结构：每个 target 可声明多个统一 export task，由 build 根据 generator requirements 派生出的 dependency 分发到 MetaOnly 或 MetaAndData generator 分支。
6. 从工程配置中抽取 raw `MetaModel`；Meta 的 link / validate 生命周期统一由 `src/meta/` 提供，Build 只负责按流程调用。

非目标：

- 不执行 build；执行编排属于 `src/build/`。
- 不读取 CSV 数据；数据读取属于 `src/data/`。
- 不序列化 runtime data；数据格式导出属于 `src/data_artifact/`。
- 不生成代码；代码生成属于 `src/code_artifact/`。

## 3.2 加载入口

[Project 实现](../../src/project/mod.rs)负责工程片段、目标和资产配置。字段和示例查[配置手册](../Design/03-configuration.md)。

## 3.3 文件前端

[注册表与接口](../../src/frontend/mod.rs)对每个规范路径按扩展名分发，根文件和传递导入使用同一实例。前端返回单个 ProjectFragment，内部复用 [ProjectConfig 字段](../../src/frontend/model.rs)。公共加载器处理导入、相对路径、访问集合、审计和合并，前端无需访问其他文件。

- 库调用方用 FrontendRegistry::default() 获得内置 TOML、YAML 与 CFS 前端，或用 new() 创建空注册表。register 对整组扩展名进行原子校验。重复标识、冲突后缀及未知格式产生结构化配置错误。
- `ProjectConfig::from_path_with_registry`、`build_target_with_registry` 和 `MetaModel::from_paths_with_registry` 复用同一注册表。独立 Meta 也按导入图收集声明，合并后链接。
- CLI、Doctor、Review、独立 Meta 和 Rust 工程加载按注册后缀分发。未注册或无后缀时直接返回错误，不尝试其他解析器。
- `ProjectLoader::with_policy` 和 `MetaModel::from_paths_with_policy` 直接接收 `InputPolicy`。工程加载可用 `restrict_imports()` 限制导入范围，或用 `isolate_inputs()` 同时限制数据与资源根。见[模块与边界回归](../../tests/modules.rs)和[前端注册回归](../../tests/frontends.rs)。
- [共享配置值](../../src/config_value.rs)以 ConfigValue 和 ConfigTable 统一默认值、外键分支、校验参数和导出选项。保留原 TOML 值的 Rust 类型身份，允许已有调用方直接构造结构体并使用原有选项解码。当前尚未替换底层值存储和 TOML 错误类型。

## 3.4 Imports 与合并规则

加载流程：

```text
ProjectConfig::from_path(root)
  -> canonicalize(root)
  -> FrontendRegistry -> ConfigFrontend::parse -> ProjectFragment
  -> recursively load imports relative to current file
  -> normalize paths relative to each declaring file
  -> record edges, including self / back edges
  -> validate direct references in the declaring file
  -> merge declarations in entry order, settings in completion order
  -> validate duplicate target names
```

合并规则：

- [ModuleGraph](../../src/frontend/graph.rs) 以规范路径分配节点，在遍历子文件前登记 ID。重复访问直接复用节点并保留每条边。Doctor 与构建均允许文件环。
- [可见性检查](../../src/frontend/visibility.rs) 在合并前按文件检查类型、片段、资源继承、外键与条件分支。只检查符号声明处的直接依赖。重复定义和未知符号保留链接器或原校验器诊断。参见[模块测试](../../tests/modules.rs)。
- `project.name` / `desc` / `copyright` 后加载片段覆盖先加载片段的非空值。
- `assets.case_sensitive` / `require_existing` / `root` 后加载片段覆盖先加载片段的非空值；`assets.search_paths` 和 `targets` 按深度优先完成顺序追加。
- `enums` / `structs` / `tables` / `asset_kinds` 以根文件显式清单为先，嵌套独有文件按广度优先追加，根内联声明最后合并。
- 重复 table / enum / struct 等 Meta 语义错误不在 Project merge 阶段处理，而交由 Meta validate 输出 `MetaDiagnostic`。
- 重复 target name 是 Project 层错误，因为 target 不属于 MetaModel。
- 重复 asset search path name 和非 `filesystem` search path kind 是 Project 层错误；`asset_kind.search_paths` 引用未知 search path 也在 Project load 阶段报错，避免 runtime build 到 resolver 阶段才失败。

## 3.5 路径归一化

Project 模块负责将 Project Config 中的路径归一化：

- project-level `input`；
- asset root / search path root；
- export task `output`。

路径以声明它的配置片段所在目录为 base，而不是以 root project 文件为 base。这样被 imports 的配置片段可以自包含地声明相对路径。

`lexical_normalize_path()` 只做词法归一化，折叠 `.` 和可安全折叠的 `..`，不要求目标路径已经存在；它不访问文件系统，因此不会解析 symlink，也不会按平台文件系统大小写规则折叠路径。当前 Project path normalization、runtime planned output conflict check 与 Artifact Writer final conflict check 都属于 lexical path level。macOS 默认大小写不敏感卷上的 `Out/items.json` 与 `out/items.json`、或指向同一目录的 symlink alias，当前不会被 lexical key 识别为同一路径；中期平台增强策略见 [`../Tech/platform-filesystem-semantics.md`](../Tech/platform-filesystem-semantics.md)。

## 3.6 与 Meta / Build 的关系

Project 模块位于 Meta 与 Build 之间：

```text
build
  -> project
      -> meta       # 复用 Meta 数据结构，不执行 Meta link/validate
```

关键约束：

- `project` 不能依赖 `build`。
- `project` 不调用 `DataLoader`，不创建线程池。
- `project.raw_meta_model()` 把合并后的 `enums` / `structs` / `tables` / `asset_kinds` 和声明来源 sidecar 克隆为 raw `MetaModel`，不调用 `link_meta_model()`、`validate_meta_model()` 或 `MetaModel::link()`。
- Meta link / validate 的唯一业务入口属于 Meta 模块：standalone loader 通过 `MetaModel::finish_loading()` 完成加载后校验，Build 对 Project 抽取出的 raw model 直接调用 `MetaModel::link()` 获取当前执行阶段使用的 borrowed view。

## 3.7 测试边界

[CFS 前端](../../src/frontend/cfs/mod.rs)按 UTF-8 字符记录行列，在词法阶段识别分隔符、注释与引号。递归下降解析器按声明、值和规则拆分。CFS 字段只在名称前接收注解。`list<u32>` 在类型位置转换为模型的 `uint32[]`，元素的位置指向 `u32`，默认值和任意字符串不做替换。分隔符完整时，语法错误可同步到下一个顶层声明，收集错误后整份文件拒绝加载。算术只降为已有校验器能无损表达的结构。CFS 与 YAML 共用[有序节点与领域展开](../../src/frontend/domain/mod.rs)，各自的语法解析器独立，不生成另一种语言的文本。共享节点只用于这两种前端，第三方注册仍只依赖公开输入契约。

[YAML 前端](../../src/frontend/yaml_input/mod.rs)用事件流收集有序映射与行列，在解析前端内展开名称映射、文件默认值及校验简写，生成共享 ConfigValue 和 ProjectConfig。先按源码顺序合并校验，再为每条校验记录下标。声明路径用于链接诊断，带数组下标的反序列化路径用于定位配置错误。扩展参数中的同名键保持原样。[跨格式回归](../../tests/yaml.rs)检查顺序、选项、可见性及冲突位置。

[TOML 前端](../../src/frontend/toml_input.rs)用 `toml::Spanned<String>` 提取 Meta 声明 name 的文件和 1-based 行列，保存在 `ProjectConfig.declaration_sources`（`#[serde(skip)]`，不增加 TOML 配置字段）。imports 合并按声明顺序追加来源，供 Meta 重复定义和语义诊断使用；来源模型和粒度见 [Meta 声明来源](04-meta-module-detail-design.md#415-声明来源与语义诊断定位)。

Project 模块测试应覆盖：

- imports 递归加载和去重。
- 不同目录配置片段中的相对路径归一化。
- target name 重复时报错。
- export type alias / 默认值属于 build-facing `GeneratorRegistry` 与 build normalization 行为，但可通过 project 解析测试覆盖 TOML shape。
- path lexical normalize 对 absolute root、leading parent、`.` / `..` 的处理。
- `[assets]` / `[[assets.search_paths]]` 解析、root 归一化、重复 search path、unsupported kind、未知 search path 引用。
