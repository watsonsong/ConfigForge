# ConfigForge 编辑器语言服务方案

[当前编辑体验](../Design/03-configuration.md#310-yaml-与-cfs-编辑器配置)已覆盖 P0～P3 的类型导航。P4 为后续计划，未承诺版本。示例以 [CFS 工程](../../tests/fixtures/editor_project/ConfigForge.cfs)及其 [YAML 枚举](../../tests/fixtures/editor_project/Types.yaml)为基准。

## 已交付的静态支持

- P0 用 Taplo 和 Red Hat YAML 分别加载 TOML 和 YAML 的本地 JSON Schema。项目片段与独立 Meta 分开关联。生成及维护见[维护指南](../Tech/documentation-maintenance.md)。
- P1 的 [VS Code 扩展](../../editors/vscode/package.json)注册 configforge-cfs，使用 TextMate、语言配置和 snippets。升级 CFS 语法时同步更新语法文件、模板和 [TextMate 测试](../../editors/vscode/test.cjs)。构建流程见 [CI 矩阵](../Tech/test-ci-matrix.md)。VSIX 可独立安装，无需启动 CLI。

## P2 单文件实现

[CLI 入口](../../src/cli/lsp/mod.rs)采用 lsp-server 的帧读写和 lsp-types 的参数类型。当前使用同步请求处理，串行执行能保持编辑顺序，也省去 tower-lsp-server 所需的异步运行时和共享状态同步。响应发出前不会交叉应用后续变更。暂不支持中途取消，大型工程需再评估后台任务。

- [文档状态](../../src/cli/lsp/document.rs)按 URI 保存文本和版本。按顺序应用同批 UTF-16 范围编辑，也接受全文替换。忽略过期版本；关闭时删除状态并清空诊断。每次变更重新解析当前文件，按依赖关系刷新诊断。
- 严格 CfsFrontend 生成诊断。[词法器](../../src/frontend/cfs/lexer.rs)另有编辑模式，保留注释和未闭合输入中的可用 token，供本文件大纲与[补全和签名提示](../../src/cli/lsp/hints.rs)使用。补全按光标前的块和语句判断，支持常用声明、注解、内置类型与本地 enum、struct。提示覆盖 range、length、ref、required、validate、export_any、csv、xlsx。未闭合块可能影响后续作用域判断。
- [VS Code 客户端](../../editors/vscode/extension.cjs)支持 CFS 文件、未命名的 CFS 文档及工作区的 TOML 和 YAML 文件。每个扩展宿主启动一个进程。CLI 启动失败时静态贡献仍可用。客户端由 esbuild 和 vscode-languageclient 打包，使用者无需 npm。
- [协议测试](../../tests/lsp.rs)启动真实二进制，覆盖生命周期、过期变更、UTF-16、CRLF、局部残缺文本和关闭清理。[扩展宿主测试](../../editors/vscode/smoke.cjs)在隔离 VS Code 中验证未保存文本的补全与诊断修复。数据校验仍由 CLI 完成。

## P3 跨格式类型导航

VS Code 客户端 → `config-forge lsp --stdio` → 打开文档与磁盘文件 → 三种前端 → 导入图和类型索引 → 定义、悬停、引用、诊断、补全。每个扩展宿主共用一个进程，用规范路径区分不同工作区根。

- [工作区](../../src/cli/lsp/workspace.rs)从默认或显式入口、打开的 CFS 和 ConfigForge 配置开始，按相对路径迭代加载可识别的文件，已访问集合终止循环。VS Code 监听文件增删改，重命名对应删除和创建。打开文件的内存副本优先，关闭时回到磁盘。客户端提交的其他 YAML/TOML 仅保留文本，未进入导入图时不提供语言结果。
- [索引](../../src/cli/lsp/symbols.rs)使用前端声明位置和[可见性模块](../../src/frontend/visibility.rs)的类型引用遍历，记录 enum、struct 和字段、片段的类型引用。将行列转换成 UTF-16 范围，跳过字符串引号和列表标记。找不到对应原文字面量时跳过该位置，不猜测转义后的偏移。悬停显示声明摘要和说明。查找引用只遍历声明文件及其直接使用方，按绑定归属过滤，同名歧义不跳转。
- 编辑前后导入相同时只替换该文件索引，按反向边刷新直接依赖方诊断。文件打开、关闭、导入变化或磁盘变更触发可达性遍历，复用未失效的解析结果。相关证据见 [缓存与全量重建对照](../../src/cli/lsp/workspace.rs)和 [stdio 集成测试](../../tests/lsp.rs)。
- CFS 残缺语句使用完整的顶层 import 和容错词法结果。YAML/TOML 类型补全临时插入占位类型并用前端确认它确实处于类型位置，输入残缺时尽量保留开头的 imports 段。语法和结构提示交给 Taplo 和 Red Hat YAML。复杂残缺语句可能需要先补齐分隔符。
- 当前范围为类型声明及其使用。未覆盖表外键、资源、字段重命名或全部构建语义。磁盘变更依赖客户端通知。服务器使用同步文件读取和分析，无后台取消。未设置 workspaceFolders 或 rootUri 的独立客户端应仅打开可信工程，无法按工作区根隔离。

## 实施顺序与验收

| 阶段 | 工作 | 通过条件 |
| --- | --- | --- |
| P2 基础服务（已实现） | 实现协议生命周期、文档快照、CFS 位置与容错解析、语法诊断、上下文补全和参数提示 | stdio 集成测试覆盖打开、连续编辑、关闭和退出。未保存的错误可定位并清除。中文、非 BMP 字符和 CRLF 位置正确。缺半个声明时仍可补全。无数据源也能分析 |
| P3 跨格式导航（类型已实现） | 补齐 YAML/TOML 源码范围，建立导入图和增量索引，提供类型补全、Hover、定义、引用与文档大纲 | 覆盖三种格式九种导入组合。示例中从 CFS 的 State 跳到 YAML，修改未保存的枚举后提示更新。撤销 import 后符号消失。覆盖循环、同名冲突、删除和多根隔离，与 CLI 对完整文件的可见性一致 |
| P4 编辑与优化 | 按能力逐项启用重命名、CFS 格式化、语义染色和快速修复 | 重命名预览仅含绑定引用，冲突、歧义或版本失效时拒绝改写。格式化保留注释、顺序和语义，重复执行结果一致。关闭语义染色后仍有 TextMate 支持 |

每阶段保留静态扩展测试和 CLI 回归。用小型混合示例和大型导入图记录冷启动、增量诊断及补全延迟分位数、内存和重算文件数，基于实测制定预算。P3 对比全量重建结果，验证缓存失效正确且无关文件无需重算。
