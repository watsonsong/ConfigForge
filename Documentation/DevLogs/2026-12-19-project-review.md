# ConfigForge 工程评审（2026-12-19）

这是基于提交 `ebd0223` 的源码审查快照，不替代当前产品与模块设计，也不表示下列建议已经完成。审查同时参考了 `F:\SoulTarkov_Client\DataSrc\Config` 中实际使用的 XML Schema、数据文件和手写 checker；目标是提炼可迁移的实践，不是复刻旧工具。

## 结论摘要

工程基础明显强于参考工具：单一类型化 Meta、单向模块依赖、共享校验视图、结构化诊断、工程级事务发布，以及覆盖较完整的单元/集成测试都值得保留。本次没有发现需要推翻整体架构的问题。

主要风险集中在两处：

1. **已有 Stable 语义仍有静默放行或静默丢值**。下面的主索引、嵌套结构体列表两项会直接产出错误数据或接受重复主键，应优先于新增生成器、远端 provider 或更多通用规则。
2. **真实项目适配还未形成可重复的验证样本**。测试和基准以小型合成 CSV 为主，而参考工程有 376 个工作簿、580 个 CSV、一个逻辑表跨 6～11 个文件、22 个手写领域 checker。ConfigForge 当前最缺的不是另一种输出格式，而是普通表多文件合并、项目内自定义领域规则、面向策划的紧凑单元格写法和一个来自真实数据的迁移试点。

建议顺序：先修语义缺陷和补回归；再补发布门禁；然后用一个脱敏的真实业务切片验证“多文件普通表 + 紧凑列表 + 领域校验”三项能力，最后再扩展领域规则库。

## 审查基线与已执行验证

- 工作树起始状态干净，审查对象为 `ebd0223`。
- `src` 与 `tests` 下约 293 个 Rust 文件、10.5 万行（含测试）。内置 generator 共 14 个，运行时与文档生成面较宽。
- 执行 `cargo build --locked --bin config-forge` 成功。
- 执行 `cargo test --locked --lib --test architecture --test cli_integration`：729 个库测试、6 个架构测试、138 个 CLI 集成测试全部通过，2 个手工基准 ignored。
- 本次**没有**执行完整跨语言 runtime harness、C++/C#/Java/TypeScript 独立 runtime crate 测试或实际 GitHub Actions Release。测试通过的范围只以上述命令为准。
- 以下缺陷都用系统临时目录中的最小工程通过当前 debug CLI 复现；没有修改仓库 fixture，也没有修改任何 Rust 源码。

## 已验证的问题

### 高：被 target 隐藏的 primary index 被静默忽略

**契约**：[Design 04 §4.5](../Design/04-meta-model.md#45-target-tags-与-exportview-过滤) 和 [Design 03](../Design/03-configuration.md#35-target-config) 明确要求：primary index 在当前 target 下不可用时必须报错，不能静默删除。

**触发**：表声明 `primary_index = "by_id"`，该 index 设置 `unique = true`、`primary = true`、`export_when = { any = ["server"] }`，构建目标为只有 `client` tag 的 target，并导出 JSON。

**实际**：CSV 中放入两条主键都为 `1` 的记录，`--target client --dry-run` 仍退出 0 并规划 `items.json`。原因是 [validation/table.rs](../../src/validation/table.rs) 在计算 `is_primary_index` 之前就 `continue` 掉不可见 index；[code_artifact/ir.rs](../../src/code_artifact/ir.rs) 同样先过滤 `export_when`，所以生成的 `CodeTable.primary_index` 也可变为 `None`。

**影响**：唯一性检查没有运行，目标端拿到重复主键；代码生成还会缺少 loader 所需的 primary index 契约。这不是“正常隐藏次级索引”，而是主契约被删除。

**建议**：在两处都先识别 primary（`primary = true` 或由 `primary_index` 指定），再应用可见性过滤；隐藏 primary 时走现有 `index.visibility` 错误路径。分别覆盖 `export = false`、`export_when` 不匹配、通过 `primary_index` 指定三种写法，并回归“普通 secondary index 可随 target 消失”。

### 高：struct list 元素内层 struct 混用 JSON 与展开列时，展开值被静默丢弃

**契约**：[Design 05 §5.3](../Design/05-data-validation.md#53-validation-scope) 规定 JSON cell 与 expanded path 对同一 struct occurrence 不能混用，且规则必须递归作用于 nested struct。

**触发**：`Cost[]` 字段的 CSV 列为 `id,costs[0].reward,costs[0].reward.count`，数据为：

```csv
id,costs[0].reward,costs[0].reward.count
1,"{""count"":1}",2
```

其中 `costs` 是 `Cost[]`，`Cost.reward` 是 struct `Reward { count: int required }`。

**实际**：普通构建退出 0 并写出 JSON，但 `reward.count` 是 `"1"`；展开列里的 `2` 被静默忽略。元素级检查只发现 `costs[0]` 整格 JSON 与 `costs[0].x` 的混用；进入 `reward` 后，[data/resolver/structure.rs](../../src/data/resolver/structure.rs) 看到父 JSON cell 就解析并返回，不再检查后代路径。更内层的 `costs[0].reward.count` 从未进入混用校验。

**影响**：用户明确填写了两个互相矛盾的值，构建既不报错也不告警，最终值取决于布局优先级。这是稳定支持功能组合上的静默数据丢失。

**建议**：把混用校验实现为对每个 struct occurrence 的递归检查，并进入列表元素内的嵌套 struct 及更深列表；不要只在顶层或元素路径做字符串判断。补充三层嵌套、父 JSON 为 `{}` 且子字段 required、以及 JSON 子字段与 expanded 子字段并存的回归。

### 中：合法 TOML 但作用域错误的 `foreign_key` validator 配置会 panic

**触发**：在顶层 `int` 字段下声明 field-scope `foreign_key` validator，同时写 `fields = ["item_id", "kind"]`、`discriminator = "kind"` 和 `cases = [...]`。

**实际**：进程在 [validation/builtins/constraints/reference.rs](../../src/validation/builtins/constraints/reference.rs) 的 `path.rsplit_once('.').expect("list child")` 处 panic，退出码 101；没有配置诊断。普通非 `cases` 路径本来可以用 `invalid(...)` 返回可读错误，因此这是遗漏而不是不支持该写法的契约。

**建议**：把 `expect` 换成 `ok_or_else(|| invalid(...))?`，或更早拒绝“声明了 `fields` 但当前 path 不是成员路径”的组合。回归应断言返回 `CF_VALIDATION_INVALID_CONFIG` 类诊断而不是 panic。顺手审计 validator 配置编译路径中的其余 `expect`/索引假设。

### 中：单 `source` 简写上的 `fragments` / `export_when` 被静默忽略

**触发**：`polymorphic = true` 的 CollectionTable 使用

```toml
source = { provider = "csv", path = "items.csv", fragments = ["stats"], ... }
```

并声明 fragment `stats` 的 `atk` 为 required；CSV 只有 `id` 列。

**实际**：`--dry-run` 退出 0。原因是 [data/plan.rs](../../src/data/plan.rs) 的 `table.source` 兼容分支手写 plan 时把 `fragments` 固定为空；[meta/validate/fragment.rs](../../src/meta/validate/fragment.rs) 也只遍历 `sources` 与 `override_sources`，不包含 `table.source`，所以未知 fragment 名、非 polymorphic 表上的 fragment 等也绕过了 Meta 校验。`source.export_when` 同样未进入该分支。

**建议**：让单 `source` 的 object 形态复用 `from_source_ref`，或明确拒绝这些不支持的字段；不要保留“看起来有效但被忽略”的第三种路径。回归应验证与 `sources = [{...}]` 相同配置行为一致。

### 中：`field.unique = true` 对非标量字段退化为原始文本判重

**触发**：字段 `tags` 为 `int[]`、`unique = true`，两行分别为 `"[1,2]"` 和 `"[1, 2]"`。

**实际**：`--dry-run` 通过。显式 index 路径会先检查 key 类型，但 [validation/table.rs](../../src/validation/table.rs) 的字段级 `unique` 直接进入 `validate_uniqueness`；[validation/key_policy.rs](../../src/validation/key_policy.rs) 的 `unique_key` 对非 `DataValue::Scalar` 回退到 raw cell，因此两个解析后相同、文本不同的列表没有被判重。契约说 `field.unique` 应按类型化标量判重，那么列表本身应被拒绝，而不是按 JSON 文本比较。

**建议**：让字段级 unique 与显式 unique index 共用 key 类型校验，拒绝 struct/list/color/vector 等未支持的 key；`unique_key` 不应再为非标量回退 raw。补 `unique = true` 与等价显式 index 的语义一致性测试。

### 中：部分聚合生成器的 `file_name` 可以逃出 task 的 `output` 目录

**触发**：`[[targets.exports]]` 使用 `type = "gettext_pot"`、`output = "out"`、`file_name = "../escape.pot"`。

**实际**：构建成功并在工程根目录写出 `escape.pot`，而不是在 `out/` 下。POT 在 [gettext_pot/mod.rs](../../src/generator/gettext_pot/mod.rs) 直接 `out_dir.join(options.file_name())`，[gettext_pot/options.rs](../../src/generator/gettext_pot/options.rs) 没有单文件名约束。静态检查显示 `asset_manifest` 和 `validation_report` 也走同类 `join`；这两项本次只确认了代码路径，没有分别运行探针。

**影响**：默认 temp-commit 仍限制在工程根内，不会逃到任意系统路径；但会绕过该 task 的输出目录边界。`--write-mode direct` 下可覆盖未受保护的工程内文件。这是配置可信前提下的误写风险，不是远程任意文件写漏洞。

**建议**：复用 codegen/schema_doc 已有的单文件名校验：非空、非 `.`/`..`、不含 `/` 或 `\`、无盘符/前缀。规划阶段再断言每个 artifact 位于 task 的规范化 `output` 目录下，而不只是 project root 下。为三类 generator 加 `../x` 的负例和 direct 模式不覆盖测试。

### 中：发布归属绑定 target 名与精确路径，正常重命名后没有可用的迁移入口

**复现**：构建一次 `client`，生成 `out/items.json`；只把 target 名和 tag 改成 `client2`，输出目录不变，再构建 `client2`。

**实际**：第二次构建失败：`CF_ARTIFACT_PUBLICATION_CONFLICT: path already managed by a target or aliased to a managed file`。旧 manifest 仍把该路径登记给 `client`；[artifact/publication/mod.rs](../../src/artifact/publication/mod.rs) 的放行条件同时要求所属 target 相等且相对路径字符串相等。大小写不敏感卷上仅调整路径大小写也有同类问题，但本次没有在大小写不敏感卷上复跑。

**影响**：target 改名、删除后重建、整理路径时会被自己的旧清单阻塞；当前没有 `forget` / `adopt` / 清理归属的 CLI，文档也没有恢复步骤，用户只能手工删除状态文件，同时失去该 target 的增量与防篡改基线。

**建议**：提供显式、带确认的归属迁移/释放流程，并在冲突诊断中列出占用 manifest 与安全处理办法；大小写等价路径可记录为一次受控迁移。至少先在文档中明确手工恢复方法，避免诱导用户删除整个 `.configforge/`。

### 低：循环 imports 在普通 build 中被接受，但 doctor 拒绝

**复现**：`a.toml` 导入 `b.toml`，`b.toml` 再导入 `a.toml`。`--target docs --dry-run` 成功退出 0；`doctor --scope export` 报 `Circular import` 并退出 1。

**契约**：[Design 02 §2.4](../Design/02-execution-pipeline.md#24-project-imports-与-meta-加载) 要求解析 imports 时检测循环。

**原因**：普通加载只靠 `visited` 去重，没有维护当前递归栈；只有 doctor 的 `ImportAudit` 路径检查 `stack.contains`。

**建议**：循环检测与“是否收集来源审计”解耦，普通 build 同样报错。保留重复导入 DAG 的去重行为，增加 build + doctor 双重断言。

### 低：文档状态标记已经出现漂移

- [Design 04](../Design/04-meta-model.md) 仍把 `preserve_source_order` 标为“规划”，但字段校验、数据顺序、Rust/C++/TypeScript 代码生成和测试都已实现。
- [Design 09 §9.2.2](../Design/09-builtin-validators.md) 仍写“不支持跨表聚合 validator”，而状态矩阵与 09c 已实现 `group_count` 等关联计数/序列覆盖。

这类漂移不会直接造成错误导出，但会误导实现者和使用者。建议规则目录/状态矩阵继续做唯一状态来源；在评审清单中加入“已实现能力从文档删除 Planned 措辞”的自动或人工检查。

## 工程与发布风险

以下为静态核对，没有实际打 tag 或改 GitHub 配置：

1. **Release 没有质量门禁**。[release.yml](../../.github/workflows/release.yml) 在任何 `v*.*.*` tag push 上直接构建并发布，没有依赖本仓库的测试/检查，也不校验 tag 版本与 `Cargo.toml` 版本一致。通过 CI 的分支与被打 tag 的具体提交之间没有程序保证。建议抽出可复用的 quality job 供 Release 依赖，并显式校验版本；为发布 environment 增加保护。
2. **发布链使用可移动的 Action/tag 引用**。workflow 使用 `actions/checkout@v7`、`dtolnay/rust-toolchain@master` 等可变引用，构建 job 中的第三方代码与发布凭据之间应做最小权限隔离。建议固定完整 commit SHA，给 CI 顶层设置 `permissions: contents: read`，仅发布 job 提升 `contents: write`，并考虑生成构建 provenance。
3. **真实规模基准缺失**。基准脚本只生成 CSV 场景，最近几轮性能记录也明确说未直接测 XLSX。参考工程有数百个工作簿、单个 CSV 可超过 20 MiB、真实数据包含大量多文件逻辑表。建议把 XLSX 打开/读取/校验/峰值内存与多 target 共享来源纳入单独基准，不设易抖动的 CI 墙钟门槛。
4. **部分聚合产物仍整份物化**。POT 去重、asset manifest JSON、Lua 表和 schema doc 都有完整中间字符串/集合，与“artifact 边界流式写出”的目标不完全一致。当前规模可以接受的话不必立即重构，但应在大表试点中用峰值 RSS 决定优先级。

## 对参考工程实践的取舍

参考工程价值最高的不是 XML 或打包语法，而是它暴露出的真实业务形状。以下按对 ConfigForge 的收益排序。

### 1. 把普通 CollectionTable 的多文件合并变成一等能力

参考 Schema 中 `Localization.I18NText` 一个逻辑表读取 11 个 CSV，`Region` / `RegionGroup` 各读取 6 个普通 CSV 及对应的 6 个 PVE 文件。它们共享同一套逻辑列，进入同一索引和引用空间。

ConfigForge 已支持 `sources`，但当前普通 CollectionTable 的多 base 只支持带 `fragments` 的 polymorphic append；ObjectTable 的 field-path merge 与 override 都不能替代普通表追加。建议新增显式的 `append` / `partition` 语义，而不是复用 override 或伪装成 fragment：

- 每个 source 提供完整记录、共享逻辑 schema；
- 按声明顺序追加，保留文件级来源与物理行；
- 合并后做全局 primary/composite unique、FK 和集合规则；
- 重复主键报错；不做按列 partial join，不自动改变 override 的“后者覆盖前者”语义；
- 现有 polymorphic variant 行为保持不变。

这项能力直接对应真实大表拆分，收益高于再造更多通用 validator。

### 2. 为项目内领域规则提供明确扩展接口

参考工程有 22 个手写 checker，例如商品引用、活动货币独占、奖励递归闭包、敏感词、排期重叠。它们说明真实规则常常是“推导后比较”或带业务语义的图遍历，不可能全部由 `sum`、`unique`、`foreign_key` 等参数化规则覆盖。ConfigForge 的规则目录由核心维护，项目无法加入自己的高频不变量。

建议提供一个**显式、可信的项目扩展边界**：插件/项目规则 consumes 当前 target 的 typed ExportView（或只读表访问层），返回 ConfigForge 的结构化 diagnostics，遵守 severity、稳定规则 ID、位置、模板和排序，不允许校验器自行写文件或启动外部进程。它可以先做成稳定的 Rust 扩展 API 或受控外部 checker 协议，不急着做动态加载器。

不要照搬参考的包扫描/反射实例化：规则启用、参数、适用范围应可静态枚举；也不要把任意脚本直接塞进 `params`。真正的领域规则（商品、奖励、排期）应作为使用该接口的独立模块，而不是无限膨胀核心 builtin 列表。

### 3. 给紧凑列表单元格一个正式、类型化的入口

参考数据大量使用 `list:int sep=";"` 这样的声明，实际单元格如 `10;15`、`1;2.5`；ConfigForge 目前依赖 JSON 数组字符串或逐项展开列。对 Excel 策划来说，JSON 转义和固定槽列都不够自然，这也是迁移阻力。

建议把它做成字段/来源级显式 **cell codec**：声明分隔符、转义、空值与空列表规则，读取后仍交给现有 typed list 解析和校验，不改变 runtime payload。先支持 primitive/enum 列表，不引入参考工程那种 `format="*,*,(*)"` 隐式打包文法。必须补齐：分隔符出现在字符串/文本中、尾随空项、空白项、转义与 round-trip 测试；同名的紧凑格式不能因 CSV/XLSX 来源不同产生不同含义。

### 4. 用 target 对照代替 `isPve` 布尔参数

参考工具在 `IChecker` 上为每个规则传 `isPve`，并对普通/PVE 各跑一遍。优点是至少两种模式都被校验；缺点是规则作者必须一直记得这个布尔参数，且数据差异只能靠手工维护。

ConfigForge 的 `target tags + export_when + override_sources[].export_when` 是更好的模型，不应退回布尔开关。值得补的是一个只读的**成对 target 有效数据对照**：按逻辑唯一键对齐，声明必须一致的字段/集合，区分“本 target 不可见/被过滤”“缺失”“值不同”，两边各自仍在自己的 ExportView 上校验。真实 PVE 表既有行差也有列差，所以不要做原始文件文本 diff 或按行号对齐。

### 5. 少量参考规则可以成为后续领域需求样本

- **递归资源闭包**：奖励 → 奖励/奖励库 → 条目的递归引用，检查环与叶子缺失；节点去重必须区分当前递归路径与已完成结果，不能把合法 DAG 误报为环。ConfigForge 目前 `no_cycle` 只覆盖本表自引用，递归分派引用可作为专用扩展规则。
- **周期排期**：把开放日、每日窗口、有效期和显式时区归一为半开区间，再检查重叠/覆盖；继续复用现有区间校验后端，不照搬参考对系统默认时区的依赖。
- **资产目录 provider**：允许用导出的 CSV/JSON 目录作为只读资产存在性来源，校验、补齐和 manifest 共用同一解析结果，并记录目录来源/哈希；不要把生成目录当源码事实。

这些适合在扩展接口和真实试点之后逐项落地，不建议现在全部硬编码进核心。

### 不应借鉴的部分

- 名字叫 fast 的入口跳过校验却仍报告成功；所有产物都必须来自通过校验的同一 ExportView。
- validator 直接写 HTML 文件、读取环境变量后启动外部 node，或在缺依赖时静默跳过；校验应保持纯函数式、可重复，报告和环境检查属于单独阶段。
- 靠反射按名称找字段、自动发现并实例化规则；字段改名会只在运行时暴露，规则启用也无法静态审计。ConfigForge 的显式 catalog/registry 更可靠。
- 隐式打包字符串格式、逗号串联的 input 路径，以及把生成 Java、编译缓存和二进制数据全部放进版本库；需要兼容旧表时做独立 legacy importer，先产出规范化数据再进入核心模型。
- 把 `ref=` 一律当成强制非空外键；参考数据里有 `0`、空表示“无套装”的业务约定。ConfigForge 应继续用 `allow_empty`、索引与显式条件表达真实语义。
- 老脚本的“删除旧产物再生成/压缩”流程。ConfigForge 的 ArtifactSink、路径预留、临时提交、回滚和恢复测试明显更好，应保留。

## 建议的落地顺序

1. **先修语义正确性**：隐藏主索引、struct-list 内层混用、validator panic、单 `source.fragments`；每项带一个最小失败测试，再修到通过。
2. **再修边界和运维**：字段级 unique、file_name 越界、发布归属迁移、循环 import；同时给 Release 加测试门禁和版本检查。
3. **做一个真实业务切片试点**：从参考数据中选取脱敏的 3～5 张表，覆盖多文件普通表、PVP/PVE 两 target、一个真实多 sheet XLSX、一个紧凑列表字段和两个手写领域不变量。先人工转换到 ConfigForge 当前格式，记录迁移成本和失败点，再决定多文件 append、cell codec、扩展接口的实现顺序。
4. **用试点数据驱动扩展**：优先普通表多文件 append 和项目规则接口；领域 validator 每次只做一个、带正反例和目标范围，不追求“内置规则越多越好”。
5. **最后扩生成器/格式**：在这些基础稳定前，不建议继续增加更多语言后端、远端表格 provider 或通用表达式 DSL。

## 复现用临时工程说明

复现工程均由当前 debug CLI 在 `%TEMP%` 下创建，典型名称：

- `cf-review-primary`：隐藏主索引 + 重复主键，dry-run 退出 0。
- `cf-review-struct-mix`：嵌套 struct list 混用，构建后输出 `reward.count = "1"`，忽略展开列 `2`。
- `cf-review-fk-panic`：非法 field-scope 复合 foreign_key 配置，panic，退出 101。
- `cf-review-source-frag`：单 `source.fragments` 被忽略，required fragment 未校验，退出 0。
- `cf-review-field-unique`：`int[]` 字段 unique，两种文本写法通过，退出 0。
- `cf-review-pot-escape`：`file_name = "../escape.pot"`，在项目根而不是 `out/` 写出文件。
- `cf-review-rename`：target 改名后同路径发布冲突，退出 1。
- `cf-review-cycle`：循环 import，build 退出 0，doctor 退出 1。

这些工程只用于本次验证，不是仓库 fixture；修复后应把其中最小场景转成对应的永久回归测试。
