# 多格式前端与模块迁移的备选方案

以下是引入 YAML 与 CFS 时的设计讨论。现行规则见[配置](../Design/03-configuration.md)和[项目加载](../Implementation/03-project-module-detail-design.md)。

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

建议保持 [Rust 模块单向依赖](../Implementation/01-module-outline.md)。配置文件可以有环，Rust 模块不能有环。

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
