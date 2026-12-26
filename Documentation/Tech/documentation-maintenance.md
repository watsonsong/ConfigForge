# 文档维护与 Design HTML

## 职责与阅读入口

| 文档 | 面向读者与职责 |
| --- | --- |
| [根 README](../../README.md)、[中文 README](../../README.zh-CN.md) | 用户入口：产品能力、可运行的示例和文档链接；两种语言保持相同功能范围。 |
| [AGENTS.md](../../AGENTS.md) | Agent 的简短入口、选文档规则和工作约束，不复制完整文档目录。 |
| [Documentation/README.md](../README.md) | 唯一完整文档地图与维护规则。 |
| [Design/README.md](../Design/README.md) | 当前产品决策、状态矩阵与专题索引；专题描述当前契约和明确的未来边界。 |
| [Implementation 大纲](../Implementation/01-module-outline.md) | 当前模块、单向依赖、接口职责与实现专题。 |
| [Guides](../Guides/README.md) | 按使用任务组织步骤与示例，规则链接到 Design。 |
| Tech | 工具链、三方依赖、测试/CI 和工程实践。 |
| [DevLogs](../DevLogs/README.md) | 讨论证据、历史方案、评审/coverage 快照和临时实施清单，不作为当前契约。 |

一个主题选择一个权威位置，其他文档用链接引用。新增术语同步 [glossary](../glossary.md)；当前支持、部分支持和未来能力采用 Design 状态词。不要把已完成 Phase/Step 计划、无日期测试数字、失效 Todo 链接保留在当前设计正文；保留必要历史时写入 DevLogs，当前文档只留下现状和真实限制。

## Design HTML 生成

[`Design/html/index.html`](../Design/html/index.html) 是 Design README 和[渲染脚本](../../tools/docs/render-design.mjs)列出的全部 Design 专题的完整静态阅读版，不是另一份手工摘要，也不是 `schema_doc` generator 的输出。Markdown 是唯一编辑源。

在仓库根目录执行：

```bash
npm ci --prefix tools/docs --include=dev
npm run docs:build --prefix tools/docs
npm run docs:check --prefix tools/docs
```

维护工具要求 Node.js 20+，使用 lockfile 固定的 Marked；不会修改 Rust/runtime 依赖。首次安装需要 npm 网络访问，安装后生成与检查均可离线执行。生成器先渲染 README，再按文件名排序收录 Design 根目录全部 Markdown。专题名使用两位编号和可选小写字母（如 `09c-expected-groups.md`），章节锚点沿用编号，插入子专题不会改变后续章节编号。输出统一使用 LF，不写时间戳；内部 Design 链接转换为页面锚点，其余相对链接调整到 HTML 所在目录。重复或缺失内部锚点导致失败。

HTML 提供响应式目录、代码块、表格与打印样式，不加载外部 JS/CSS/CDN；离线阅读不要求 Node。不要直接修改 HTML，刷新结果和 Markdown 一起提交。Design 的 fenced text 流程图按原文保留。

## 文档变更验证

1. 核对涉及的 CLI、config、源码符号、fixture 与状态矩阵。当前源码和可执行示例用于确认实现事实，目标设计必须明确标记。
2. 运行 `docs:check` 检查本地链接、标题锚点和行内代码中的具体 `src/` 路径。带占位符的路径和围栏代码块不参与路径检查。除 DevLogs 外，Documentation 下的每份 Markdown 都应从[总索引](../README.md)直接链接。
3. README 命令使用真实 fixture 验证；配置片段要注明是否完整可执行。不要把不存在的目录或尚未编写的文档当作入口。
4. Design 变化运行上述 build/check，并检查 HTML 的桌面/窄屏阅读、目录锚点和表格溢出。
5. 纯文档不需要重复运行无关的完整 Rust/runtime 测试；涉及代码、配置或 fixture 行为时仍遵守 [代码规范](../code-style.md)和 [测试矩阵](test-ci-matrix.md)。

仓库内历史文件名 `08-exporter-*` / `09-codegen-*` 为链接稳定保留，正文分别使用 Data Artifact Toolkit / Code Artifact Toolkit；具体生成器见 [generator 目录](../../src/generator/)，例如 `bin` 对应 [binary](../../src/generator/binary/)。不因术语收敛反复重命名专题文件。

## CLI 与手册回归

在仓库根目录构建当前版本，安装上文列出的 Node 依赖后执行：

```bash
cargo build --locked --bin config-forge
npm run docs:cli --prefix tools/docs
```

[CLI 检查](../../tools/docs/check-cli.mjs)默认读取仓库下的 `target/debug/config-forge`（Windows 加 `.exe`）。自定义构建目录可在命令后追加 `-- <可执行文件路径>`，相对路径从仓库根目录解析。CI 在 Rust 集成测试构建 CLI 后运行。

- 比对 [Design 06](../Design/06-export-cli.md) 构建参数表和实际 `--help` 的长选项名称。检查示例中的子命令集合与脚本的预期清单完全一致，并逐个运行 `config-forge <子命令> --help`。增删或重命名子命令时，同步更新示例和预期清单。参数取值及退出码仍由集成测试覆盖。
- 对照 [生成器索引](../Implementation/10-build-module-detail-design.md#内置生成器索引)与当前 CLI 输出的 project Schema，检查配置标识和别名集合。用[引擎映射示例](../Design/13-engine-mappings.md)的 TOML 和 CSV 在临时目录预览所有目标。
- 读取[用户手册](../Design/07-user-manual-and-qa.md)中三个文件名下方的 CSV 和 TOML 代码块，在独立临时目录准备占位资源并运行 doctor 和 dry-run，再对标准校验器示例执行 dry-run。命令采用固定参数，不执行 Markdown 中的任意脚本。修改示例文件名、目标或命令时同步更新检查。

## TOML Schema 更新与校验

`schemas/` 中三份文件是有意纳入版本管理的编辑器输入，可随示例 ZIP 一起分发。修改字段结构、导出类型或校验器时，从仓库根目录重新生成并检查。

```bash
cargo run --quiet -- schema project > schemas/configforge-project.schema.json
cargo run --quiet -- schema meta > schemas/configforge-meta.schema.json
cargo run --quiet -- schema validator > schemas/configforge-validator.schema.json
npm ci --prefix tools/docs --include=dev --ignore-scripts
npm run schemas:check --prefix tools/docs
cargo test --test cli_integration validators::
```

使用 Node.js 20 以上版本。smol-toml 将工程片段解析为普通对象，Ajv 按 Draft 7 检查 Schema、全部内置示例及非法组合。版本由 tools/docs/package-lock.json 固定。两者只用于开发和 CI，已分发的 CLI 离线生成 Schema 无需 Node.js。新增规则需同时补充 [校验器示例](../../tests/fixtures/standard_project/Validators.toml)。
