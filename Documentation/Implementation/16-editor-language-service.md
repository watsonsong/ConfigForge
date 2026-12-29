# ConfigForge 编辑器语言服务方案

[当前编辑体验](../Design/03-configuration.md#310-yaml-与-cfs-编辑器配置)已覆盖 P0、P1 和 P2 单文件服务。P3、P4 为后续计划，未承诺版本。示例以 [CFS 工程](../../tests/fixtures/editor_project/ConfigForge.cfs)及其 [YAML 枚举](../../tests/fixtures/editor_project/Types.yaml)为基准。

## 已交付的静态支持

- P0 用 Taplo 和 Red Hat YAML 分别加载 TOML 和 YAML 的本地 JSON Schema。项目片段与独立 Meta 分开关联。生成及维护见[维护指南](../Tech/documentation-maintenance.md)。
- P1 的 [VS Code 扩展](../../editors/vscode/package.json)注册 configforge-cfs，使用 TextMate、语言配置和 snippets。升级 CFS 语法时同步更新语法文件、模板和 [TextMate 测试](../../editors/vscode/test.cjs)。构建流程见 [CI 矩阵](../Tech/test-ci-matrix.md)。VSIX 可独立安装，无需启动 CLI。

## P2 单文件实现

[CLI 入口](../../src/cli/lsp/mod.rs)采用 lsp-server 的帧读写和 lsp-types 的参数类型。当前只处理内存中的短请求，串行执行能保持编辑顺序，也省去 tower-lsp-server 所需的异步运行时和共享状态同步。响应发出前不会交叉应用后续变更。暂不支持中途取消，跨文件阶段再评估后台任务。

- [文档状态](../../src/cli/lsp/document.rs)按 URI 保存文本和版本。按顺序应用同批 UTF-16 范围编辑，也接受全文替换。忽略过期版本；关闭时删除状态并清空诊断。每次变更重新分析当前文件，不重算其他打开文件。
- 严格 CfsFrontend 生成诊断。[词法器](../../src/frontend/cfs/lexer.rs)另有编辑模式，保留注释和未闭合输入中的可用 token，供本文件大纲与[补全和签名提示](../../src/cli/lsp/hints.rs)使用。补全按光标前的块和语句判断，支持常用声明、注解、内置类型与本地 enum、struct。提示覆盖 range、length、ref、required、validate、export_any、csv、xlsx。未闭合块可能影响后续作用域判断。
- [VS Code 客户端](../../editors/vscode/extension.cjs)只选择文件和未命名的 CFS 文档。每个扩展宿主启动一个进程。CLI 启动失败时静态贡献仍可用。客户端由 esbuild 和 vscode-languageclient 打包，使用者无需 npm。
- [协议测试](../../tests/lsp.rs)启动真实二进制，覆盖生命周期、过期变更、UTF-16、CRLF、局部残缺文本和关闭清理。[扩展宿主测试](../../editors/vscode/smoke.cjs)在隔离 VS Code 中验证未保存文本的补全与诊断修复。当前没有跨文件分析或数据校验。

## P3 及以后

静态 Schema 能约束键和值，但无法知道当前文件能否引用其他文件中的 State。用 TypeScript 在扩展里重写解析器容易造成可见性规则分叉。计划扩展现有 Rust 语言服务适配层，复用三种前端与工程加载器的符号规则，使用标准 LSP 兼容其他客户端。

拟议数据流为 VS Code 客户端 → 每个工作区的 `config-forge lsp --stdio` → 版本化文档快照 → 前端解析与导入图 → 公共符号索引和诊断。仅适配层依赖协议类型。跨文件分析应按工作区隔离，避免不同根目录中的同名类型互相污染。

- 客户端只在受信任的工作区启动已配置或 PATH 中的 CLI。通过 initialize 协商能力，stdout 仅承载协议。缺少 CLI 或版本不兼容时保留静态支持。TOML/YAML 只为选定入口和导入闭包提供业务语义，避免接管 Cargo.toml、CI YAML 或重复报告 Schema 错误。
- didOpen、didChange、didClose 管理内存文本，未打开文件读取磁盘。保存、重命名、删除和 imports 变化更新依赖及反向依赖。按 URI 和版本缓存，为每次请求固定快照，取消过期计算，禁止旧诊断覆盖新版本。删除文件或修复错误后清除旧诊断。
- 解析阶段记录声明和引用的字节范围，按协商编码转换 LSP 行列，默认 UTF-16。保留注释。为残缺语句提供局部错误恢复，在分号或同层声明处继续。严格构建路径仍拒绝非法输入。编辑分析只读配置，不加载 CSV、XLSX 或资源，不写导出文件。
- 按工程、文件、作用域、符号种类和声明身份建立索引。区分工程可达性与当前文件的可见性，复用显式导入规则。重复声明报告两处位置。引用关系只使用已解析的绑定，禁止用同名文本匹配替代。

## 实施顺序与验收

| 阶段 | 工作 | 通过条件 |
| --- | --- | --- |
| P2 基础服务（已实现） | 实现协议生命周期、文档快照、CFS 位置与容错解析、语法诊断、上下文补全和参数提示 | stdio 集成测试覆盖打开、连续编辑、关闭和退出。未保存的错误可定位并清除。中文、非 BMP 字符和 CRLF 位置正确。缺半个声明时仍可补全。无数据源也能分析 |
| P3 跨格式导航 | 补齐 YAML/TOML 源码范围，建立导入图和增量索引，提供类型补全、Hover、定义、引用与文档大纲 | 覆盖三种格式九种导入组合。示例中从 CFS 的 State 跳到 YAML，修改未保存的枚举后提示更新。撤销 import 后符号消失。覆盖循环、同名冲突、删除和多根隔离，与 CLI 对完整文件的可见性一致 |
| P4 编辑与优化 | 按能力逐项启用重命名、CFS 格式化、语义染色和快速修复 | 重命名预览仅含绑定引用，冲突、歧义或版本失效时拒绝改写。格式化保留注释、顺序和语义，重复执行结果一致。关闭语义染色后仍有 TextMate 支持 |

每阶段保留静态扩展测试和 CLI 回归。用小型混合示例和大型导入图记录冷启动、增量诊断及补全延迟分位数、内存和重算文件数，基于实测制定预算。P3 对比全量重建结果，验证缓存失效正确且无关文件无需重算。
