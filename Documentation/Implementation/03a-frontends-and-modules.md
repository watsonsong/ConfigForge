# 03a. 多格式前端、直接导入与迁移计划

**状态**　P0 已建立[对照基线](../DevLogs/frontend-baseline.md)，P1 已落地[前端注册与 TOML 隔离](03-project-module-detail-design.md#33-文件前端)。P2 已实现[直接可见与文件互引](../Design/03-configuration.md#文件导入与可见性)。TOML 迁移随 P2 完成。P3 已实现[领域 YAML](../Design/03-configuration.md#领域-yaml)，原计划中的 YAML 阶段前移。P4 已实现 [ConfigForge DSL](../Design/03-configuration.md#configforge-dsl)。P5 已在 GameConfig 接入三格式入口与混合片段，见第 6 节。

## 1. 决策与范围

已确认：所有文件都只看得到自身和直接导入文件中声明的符号。允许文件相互导入。升级后不提供 global、隐式传递、按格式选择旧语义或失败后回退。原先依赖同一项目内其他文件自动可见的工程必须补齐导入。这是破坏性变更，需发布迁移说明。

目标：根文件与每个片段独立选择 TOML、领域化 YAML 或 ConfigForge DSL。三者均能声明 imports、项目设置、资源、类型、表、校验和导出目标。注册新前端时只扩展解析和装配入口。新增业务语义仍须扩展核心。保留 CSV/XLSX 数据读取、目标过滤、发布事务及生成器职责。

| 方案 | 收益 | 代价与选择 |
| --- | --- | --- |
| 全局或传递可见 | 少写导入 | 删除中间依赖会影响无关文件，已排除 |
| 直接可见，禁止文件环 | 依赖图易排序 | 无法自然表达双向外键，已排除 |
| 直接可见，先收集声明再解析 | 能区分合法互引和非法类型递归 | 需要保留声明归属与引用位置，采用 |
| 所有输入先转 TOML 文本 | 可复用旧入口 | 错误位置失真，值域受 TOML 限制，建议直接构造统一声明 |
| 每个格式单独实现导入与校验 | 单个前端起步快 | 规则、诊断与安全检查容易分叉，建议共用加载和链接 |

暂不引入模块别名、重导出、通配符导入、动态库插件、脚本执行或通用表达式解释器。普通 YAML 可作测试对照，首版仅维护一套领域 YAML 契约。

## 2. 可见性与加载算法

例：入口同时导入 A、B、C，A 导入 B，B 导入 A 和 C。A 可以引用 B，不能直接写 C 的类型名。B 声明的结构体内部可以引用 C，A 使用该结构体时无需复制 B 的依赖。若 A 自己又写出 C 的名字，必须新增 A → C。入口导入 A 也不会让 A 看到入口的声明。

1. **发现文件**。按规范路径选择前端，每个文件只解析一次，递归前登记节点。已访问的目标返回既有节点 ID，调用方仍记录该导入边，确保菱形与回边不丢失。导入相对声明文件目录解析，沿用现有路径归一化及受保护输入集合。表数据路径继续按 project.input 解释。
2. **收集声明**。保留文件内顺序，显式入口清单按声明顺序合并，嵌套独有文件按广度优先追加，根文件声明最后合并。配置设置及目标保持深度优先完成顺序。回边不重入。沿用项目标量后写覆盖、列表追加、重复目标与重名检查。文件环无需拓扑排序。固定入口和导入顺序须产生确定结果。建议 Doctor 展示环内多处覆盖同一项目标量的来源和生效值。
3. **建立符号表**。对类型、表和资源类型分开记录符号、所属模块与源码位置。重复定义交给现有链接器诊断，合并时保留每一处来源。
4. **解析引用**。解析每个显式引用时，检查目标所属模块等于引用声明所属模块，或在其直接邻接集中。只看一跳。先处理缺失、重名与不可见，再按现有规则检查类型、索引和约束。可见性按声明处决定，嵌套展开、目标过滤或数据行不会改变它。
5. **链接与运行**。保留已有结构递归检测、外键合法性、目标视图和业务校验。合法文件环和表自引用不报错。非法内联无限递归仍报错，数据层 no_cycle 仍按原规则执行。构建、Doctor、Review 和独立 Meta 加载共享同一解析结果与诊断策略。

| 引用类别 | 检查位置 |
| --- | --- |
| Enum、Struct、列表元素、类型化 Fragment | 写出类型名的声明，包括嵌套类型解析之前 |
| 字段外键、foreign_key Validator、条件外键 cases | 声明 target_table 的位置，覆盖所有分支 |
| 跨表校验与关系路径 | 直接命名的外部表须可见。沿用已声明的本地关系时，在关系声明处检查其目标 |
| 资源类型与其他有名声明 | 显式引用 asset_kind 等声明须检查。项目设置、目标标签、文件路径按各自配置语义处理 |
| 扩展 Validator | 由实现声明哪些参数是符号引用，经统一 resolver 查询。禁止猜测任意字符串或以 _id 后缀自动建边 |

**诊断示例**　Items 使用 CombatAttributes，但只导入 Inventory。应同时显示 Items 的引用行、Attributes 的定义行和相对路径建议。若定义文件根本不在可达图中，报告未知符号，不自动扫描目录。缺文件、未知扩展名、语法错误带导入链，环内链条截断于重复节点。Doctor 可列出互引组，不因互引失败。构建聚合导入不能简单按未使用符号判定为冗余。

## 3. 分层与扩展接口

建议保持 [Rust 模块单向依赖](01-module-outline.md)。配置文件可以有环，Rust 模块不能有环。

```text
CLI / build 组装注册表
  ├─ TOML / YAML / DSL 前端 → 共享输入契约 → 原始声明、位置、值与诊断
  └─ ProjectLoader → 共享输入契约
         → ModuleGraph + ProjectFragment
         → 合并配置与声明归属 → Meta 链接 → 已有验证和生成
```

拟议接口，名称和错误类型可在实施时调整。

```rust
pub trait ConfigFrontend: Send + Sync {
    fn descriptor(&self) -> FrontendDescriptor;
    fn parse(&self, source: &SourceFile) -> Result<ProjectFragment, Diagnostics>;
}
```

- FrontendRegistry 在装配期注册 Rust 实现，构建期只读。描述符含唯一 ID、显示名和扩展名。扩展名按 ASCII 小写匹配，重复注册立即失败，未知格式列出可用项。通过可注入的加载入口支持第三方 crate，默认 CLI 只装配内置实现。
- SourceFile 持有文件 ID、路径与 UTF-8 原文。SourceSpan 使用原文半开字节区间，展示时换算行列，覆盖中文、CRLF、重复声明和简写展开。一条简写映射到多条声明时保留同一来源。
- ProjectFragment 表示未链接的单文件声明，含带位置的 imports、项目及资源选项、Meta、targets 和来源信息。复用现有字段类型，避免复制整套 ProjectConfig。前端不读取其他文件，不决定可见性，不执行生成和校验。
- 共享值模型覆盖现有整数、浮点、布尔、字符串、数组、对象及 TOML 日期时间兼容需求。先盘点可达值和公开接口，再分批替换默认值、外键 cases、Validator 参数及导出 options。禁止通过 JSON 往返丢失整数精度、日期类型或顺序。
- 图和解析器接口放在两端都能依赖的下层。Meta 只接收声明来源与可见性查询，不能反向依赖 ProjectLoader。独立文件入口改由共享加载服务驱动，通过 facade 保留便利 API。内存构建的单一模型视为一个模块，多文件 API 按文件保留边界，调用者提供的文件列表只定义构建范围。
- 统一的声明构建器展开 range、ref、条件和规则。格式专属 AST 留在各前端，避免引入第二套运行时校验器。现有 generator 注册方式可参考，但其内部可见性不等于已经提供外部插件 API。

## 4. 格式设计

显式指定 --project 路径可选择任一入口，默认继续使用 ConfigForge.toml。暂不自动搜索多个候选入口。导入按被引用文件自身后缀分发。TOML、YAML 和 CFS 可在同一导入图中混用。

```toml
# ConfigForge.toml
imports = ["Meta/Attributes.yaml", "Meta/Inventory.toml", "Meta/Items.cfs"]
[project]
name = "GameConfig"
input = "Data"
```

```yaml
# Meta/Attributes.yaml
defaults: { required: true }
structs:
  CombatAttributes:
    fields:
      attack: { type: int, range: [0, 4294967295], desc: 攻击数值 }
```

```rust
// Meta/Items.cfs，省略表的其他声明
import "Attributes.yaml";
import "Inventory.toml";
polymorphic collection items {
    fragment attributes: CombatAttributes;
    fragment weapon {
        @ref(weapon_types)
        weapon_type_id: uint32;
    }
}
```

| 能力 | TOML | 领域 YAML | DSL |
| --- | --- | --- | --- |
| 导入 | imports 数组 | imports 列表 | import 语句 |
| 声明与顺序 | 保留现有数组 | 有序名称映射，重复键报错 | 按源码顺序收集声明 |
| 校验 | 保留完整参数 | range、ref 等简写与完整 validators | 注解与通用 validate 调用 |
| 表级约束 | 现有 Validator | 结构化 rules | requires、excludes、比较和受限算术 |
| 项目及导出 | 现有字段 | 同名结构化配置 | project、assets、target 和通用选项块 |

建议统一沿用现有缺省值，包含 required 缺省为 false。新格式可显式声明文件级 defaults，只作用于当前文件，字段显式值优先。同一约束简写与完整形式冲突时报双位置错误。YAML 拒绝重复键、隐式日期、自定义标签和合并键，明确空值策略。DSL 文档注释进入 desc。算术只接受可无损映射到现有 Validator 的形状，不能表达的公式报错，不能静默近似。完整语法、库选型和 API 稳定范围在对应阶段定稿。

## 5. ConfigForge 改动评估

| 范围 | 现状与实施影响 | 风险 |
| --- | --- | --- |
| [项目加载](../../src/project/mod.rs)、[Doctor](../../src/build/doctor/mod.rs) | 递归直接解析 TOML，普通构建去重，审计遇栈内文件报 Circular import。拆出图和合并顺序，替换[旧断言](../../tests/doctor.rs)，保留目标来源、导入链、输入保护 | 高 |
| [独立加载](../../src/frontend/loader.rs)、[声明定位](../../src/meta/provenance.rs) | from_paths 直接拼接，位置依赖 TOML Spanned。统一文件入口，补引用级位置，防止独立入口绕过可见性 | 高 |
| [原始模型](../../src/meta/model/raw.rs)、[链接模型](../../src/meta/model/linked.rs)、[诊断](../../src/diagnostic/error.rs) | 逐项解除 TOML 值和解析错误耦合，审计所有按名称查询和延迟编译的 Validator。检查公开结构体变更 | 高 |
| [构建](../../src/build/mod.rs)、[CLI](../../src/cli.rs)、[Review](../../src/cli/review.rs) | 统一选择项目、传入注册表，保留 dry-run、输入保护和退出状态。检查诊断及快照路径差异 | 中 |
| [配置 Schema](../../src/config_schema/model.rs)、[Schema 校验脚本](../../tools/docs/check-schemas.mjs) | 项目和独立 Meta 均允许 imports，完整片段使用项目 Schema。脚本支持递归与环去重，分别验证 YAML 编辑器契约和 DSL 样例 | 中 |
| [生成器](../../src/generator/)、数据与发布 | 复用原有语义。导出 options 读取、声明顺序和源码信息可能改变产物，需黄金回归。无需为每种格式新增生成器 | 中 |
| [架构约束](../../tests/architecture.rs)、示例、文档 | 覆盖新增模块依赖方向，更新配置指南、错误示例、术语、CLI 与手册 | 中 |

[标准项目](../../tests/fixtures/standard_project/ConfigForge.toml)也有隐式引用。按 type 和 target_table 静态扫描，characters 需 items，gameplay 和 misc 各需 characters、common、items，共七条候选边。P2 实施还补充了 items 对 common 的资源继承依赖，以及 Validators 入口下 showcase 对 items 的引用。实施时再检查关系、资源和扩展参数，覆盖 Validators 入口、独立 fixture 和测试内联的临时工程。扫描结果不能替代实际链接。

## 6. GameConfig 迁移清单

P5 验收时 GameConfig 使用 bfb98c4 工具锁。保留 ConfigForge.toml 的八项清单和工作簿，试点切换 Attributes.yaml、Items.cfs。25 张表的外部引用仍为六条直接依赖，无文件环。TOML 的 imports 放在第一个表头之前，CFS 每条 import 单独书写。

| 文件 | 直接导入 | 依据 |
| --- | --- | --- |
| Attributes.yaml | 无 | CombatAttributes 只使用基础类型 |
| Inventory.toml | Attributes.yaml | role_levels 和 enhancement_levels 的 attributes |
| Items.cfs | Attributes.yaml、Inventory.toml | 两个 CombatAttributes 片段，weapon_types 和 belt_layouts 外键 |
| Avatar.toml | Items.cfs | item_appearances.item_id |
| Face.toml | Avatar.toml | avatar_parameters、appearances |
| Market.toml | Items.cfs | market_rules.item_id |
| CampShop.toml、Rules.toml | 无 | 尚无跨文件声明引用 |

Items 的强化材料引用本表，Inventory 的 affix 关系在文件内。未导入的 Economy.toml 仍排除。复制文件用于隔离构建，不会将目录中的所有文件加入声明图。

- GameConfig 脚本从工程根目录选择唯一的 ConfigForge.toml、ConfigForge.yaml、ConfigForge.yml 或 ConfigForge.cfs。多入口时传 --project。此策略属于 GameConfig 包装脚本，ConfigForge CLI 自身默认仍为 ConfigForge.toml。
- Tools/project_inputs.py 为复制和监听提供相同的文件集合。保存相对路径，拒绝符号链接。导出、失败重试、双端快照和引用查询使用同一入口，--base-project 支持独立指定基线目录或入口文件。
- TOML 和 YAML 各有工程与独立 Meta Schema，CFS 调用锁定 CLI 校验。Face、Market 业务锁和双端发布回滚保持原有约束。
- 对照时固定工具版本和数据，分别导出迁移前的纯 TOML 与迁移后的配置，按相对路径和 SHA-256 核对 26 份服务端、20 份客户端、45 份文档和 3 份 Review 快照。源码基线评审覆盖逻辑差异，运行时文件比较需使用快照。发布清单单独记录工具版本。

## 7. 分阶段实施与放行条件

P0 和 P1 的实际验收范围见文首记录。直接可见与 TOML 迁移在 P2 完成，P3 落地 YAML。无需等待两门语言都完成才迁移现有 TOML。

| 阶段 | 交付 | 放行条件 |
| --- | --- | --- |
| P0 基线与盘点 | 固定工具与输入版本，保存标准 fixture 和 GameConfig 双端产物、顺序、诊断。列出全部符号引用入口和公开 API | 重复构建差异可解释，建立补边前后对照，确定顺序兼容策略 |
| P1 前端隔离 | 引入注册表、共享位置和值、TOML 前端与加载 facade。先保留现行发布行为做内部重构 | 现有 TOML 契约回归通过，测试 crate 注册虚拟后缀，无需改 Loader。未知后缀和注册冲突有明确诊断 |
| P2 模块图与解析 | 建图、声明归属、直接可见检查、互引、Doctor、独立入口和迁移诊断。同步修正仓内 fixture、配置 Schema 及手册 | A↔B 成功，A→B→C 的 A 引用 C 失败，补边成功。无 global 分支。架构检查、CLI 与现有业务校验通过 |
| P2 TOML 项目迁移 | GameConfig 先在旧工具下补六条边，再切换新工具锁。保持工作簿、根文件格式及目标不变 | 两仓 CI 和隔离导出对照通过，Review 无未解释的语义差异。此阶段可单独发布直接导入契约 |
| P3 领域 YAML | YAML 前端、名称映射、简写、完整参数、项目与导出配置、位置映射、编辑器 Schema | 独立 YAML 根与 TOML 混合可构建。Items 全量样例展开后与 TOML 等价。拒绝重复键和冲突简写 |
| P4 DSL | 语法规范、解析与恢复、AST 转换、受限规则、配置块、通用 Validator、文档描述 | DSL 可独立作根；用 Items 验证片段、外键、条件、算术与类型复用，非法表达式准确定位 |
| P5 混合发布 | 三格式交叉矩阵、项目脚本、手册和分文件迁移指南。已试点 Attributes.yaml 与 Items.cfs | 全链路生成和双端消费通过。监听、隔离复制、快照、回退演练通过。保留纯 TOML 项目的正常使用 |

**成本集中点**　P1 和 P2 影响面最大，取决于公开类型兼容和引用覆盖。TOML 迁移配置编辑量小，联调风险取决于顺序。P3 可复用 YAML 语法生态，主要投入在规范化与定位。P4 需独立维护语法和错误恢复，长期投入最高。完整 LSP、格式化器和自动转换工具单独估算，不作为直接导入上线依赖。

### 最小回归矩阵

- **图**：自环、双向和三文件环、菱形、重复相对路径、缺文件、环内语法错误、同名定义、路径归一化、标量覆盖和目标来源。断言解析次数、导入边、稳定顺序与诊断位置。
- **语义**：入口同级不可见、禁止传递、声明处可见、直接导入成功、条件外键每个分支、资源类型、合法自引用、非法内联递归及 no_cycle 数据错误。不同 targets 下按原有规则过滤。
- **格式**：三种根格式 × 三种直接子格式共九组，另测 TOML → YAML → DSL → TOML。断言去除源码定位后的声明与链接语义一致，保留声明序。检查中文、CRLF、整数边界、文档注释、默认值与扩展参数。
- **两仓**：ConfigForge 运行 cargo fmt --check、cargo test、可用时 cargo lint、Schema 与文档检查。GameConfig 按工具锁运行隔离 validate、review、check 与脚本测试，核对进程退出状态、双端字段和快照。未通过前不向游戏仓库发布。

**回退**　保存可配对的工具锁、输入与产物基线。TOML 迁移失败先回退工具锁，确认旧工具可读取补边后的 TOML；若顺序不兼容则连同配置回退。P3 至 P5 失败时先恢复对应文件及所有导入路径的 TOML 版本，再按需回退工具。不得以启用 global 绕开错误。

## 8. P6 统一加载与扩展

`ProjectLoader` 借用已注册的 `FrontendRegistry`，同一请求的构建、环境检查、快照和反向引用均使用调用方选择的注册表和导入策略。使用 `run_with_registry` 接入自定义 CLI。所有入口默认严格匹配后缀。ProjectLoader 和 MetaModel::from_paths_with_policy 共享 ProjectLoadPolicy，其中 FormatPolicy 控制兼容读取，InputPolicy 控制导入和项目输入边界。新增语法实现 `ConfigFrontend` 并在应用入口注册，通过 `frontends --json` 发布后缀。GameConfig 根据工具锁缓存该列表，复制、监听和根文件选择共享规则。

模块图在读取前检查导入范围。导入失败时统一在原诊断上附加完整路径链，保留错误码与源位置。限制作用于模块文件，不能替代对其他文件系统操作的控制。见[入口与第四格式](../../tests/frontends.rs)及[九种配对和路径限制](../../tests/modules.rs)。

### P6.1 输入隔离与错误兼容

GameConfig 使用 `isolate_inputs()` 和默认严格格式。Doctor 在打开源文件前与构建共用 resolve_source_path。各命令共用 CLI 的 LoadOptions。图发现先检查导入，项目层在归一化之前按各自声明文件检查数据和资源目录。GameConfig 单独创建历史输入临时目录，导出、失败重试和快照使用相同策略。导出路径仍由写入层约束。

Rust 调用方可继续匹配 `ReadFile`、`ParseProject` 和 `ParseMeta` 并访问原始 source。三个变体增加了 `import_chain`，手工构造时无上下文传 None，匹配建议使用 `..`。结构化诊断保留错误码、位置与导入链。校验报告选项拆分为 `project_root` 和 `project_file`，相对路径优先使用显式根目录，否则使用入口的父目录。序列化报告保留 project_path 字段。

## 9. 待定项

- P2 已分离声明与设置的合并顺序。相互导入模块同时覆盖项目设置时的提示级别仍待定。
- DSL 后缀为 .cfs。词法、语法和模块组合测试见 [CFS 回归](../../tests/cfs.rs)。
- 是否承诺外部 crate 的长期公开 API、是否提供项目根路径前缀和自动迁移命令，分别评估。首版可沿用相对路径与显式入口。
