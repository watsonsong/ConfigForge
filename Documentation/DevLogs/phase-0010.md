# Phase 0010：文档结构与一致性审查

## Timebox

2026-10-31。

## Scope 与结论

本次审查 README（含中文）、AGENTS 和 Documentation，对照 CLI、source/resolver、validation、runtime metadata 和标准 fixture 修正现状。

- README 使用了不存在的 full_game_demo 和旧 export 子命令；更新为标准 fixture 的可运行命令，移除失效的 AI extension / CONTRIBUTING 入口与过度能力承诺。
- Design 混用了 Meta imports/XML、插件 registry、远端 source、异步/DAG 和 multi-target 目标态；改为当前 TOML Project imports、CSV/XLSX、单 target branch pipeline，并保留明确标注的未来边界。
- Data/Validation/Struct 文档把已经完成的 resolved view、typed fragment、scalar list 仍当作待开发；清除假想类型、旧迁移步骤与重复说明，保留当前职责、source provenance、key policy 和测试边界。
- reader contract 稳定性与 adapter 支持级别必须分开：C# MessagePack、Java JSON/MessagePack 仍为 legacy-bootstrap；删去无文件对应的 Todo 链接和未来目录树。
- 术语表曾把 tool_only/filter_field/validator_only、color_rgb/color_rgba、CLI 子命令列作推荐词；改为当前名称并区分 Planned 类型/插件能力。
- 删除未注明版本和运行范围的 coverage 百分比，今后只保留可复现测量规范，历史结果/临时待办归本目录。
- Design HTML 改为从 Markdown 完整生成，固定 Marked 依赖并检查同步与链接，避免手工摘要继续漂移。

## Validation Snapshot

- docs:check：52 份当前 Markdown，525 个本地链接，Design HTML 12 份文档与 322 个唯一锚点。
- README 的 client dry-run/build、schema_docs、XLSX client 均成功。
- 手册 CSV/TOML 代码块组装成临时工程后构建成功，断言 shipping 仅输出 Iron Sword。
- CLI 帮助与参数/配置/报告组合失败退出码核对为 0/2/1/1。
- 故意引入断链与过期 HTML 的检查均正确失败，恢复原文后检查成功。
- HTML 本地资源与无外部 JS/CSS 依赖检查成功；浏览器宿主不可用，未完成截图级视觉复核。
- 未改 Rust 行为，未重复执行完整 Rust/runtime 测试。

## Actions run 告警评审快照

[run 41168923791](https://github.com/watsonsong/ConfigForge/actions/runs/41168923791)
的五个 job 均成功，5 条 warning 是同一类 Node 20 弃用提示：quality job 引用了
`actions/checkout@v4` / `actions/setup-node@v4`，四个构建 job 各引用了 `checkout@v4`。
它们在 `action.yml` 中声明 Node 20，由 GitHub 强制切换到 Node 24；这不是 Rust 编译告警，
也不是项目通过 `setup-node` 安装的 Node 版本错误。

处理方式与维护规则：

- 检查被引用版本的官方 `action.yml` 中 `runs.using`，以及 release notes 的迁移约束。
  项目 `node-version: "24"` 只影响后续 shell 命令，不能替换 Action 自身的 runtime。
  不用屏蔽告警或设置强制 runtime 环境变量代替 Action 升级。
- CI / Release 的 checkout 统一使用 `actions/checkout@v7`，Node 安装使用
  `actions/setup-node@v7`。这两者原生使用 Node 24；当前仅使用普通 checkout、显式 npm cache，
  没有使用 v7 迁移涉及的 fork privileged checkout 或 registry token fallback。
- 同时检查较少运行的 Release：`upload-artifact@v7`、`download-artifact@v8` 和
  `softprops/action-gh-release@v3` 均原生使用 Node 24，避免发布 tag 时才遇到同类告警。
  产物上传显式 `archive: true`，下载显式 `merge-multiple: false`，保留每个 artifact
  一个目录、目录内包含 release archive / checksum 的布局，供后续 SHA256SUMS 和发布步骤使用。
- Node 24 Action 至少要求 Actions Runner 2.327.1；checkout 的跨 Docker 认证还要求
  2.329.0。该 run 的 hosted runner 为 2.338.2，满足要求；未来使用 self-hosted runner
  时须先核实 runner 版本。Action major、项目 Node major 和 runner agent 是三个独立版本。
- 该 run 另外有 **3 条 notice**：两个 Ubuntu job 的镜像迁移通知，以及 macOS ARM64
  容量通知。它们不是上述 5 条 warning，也不是失败信号。
  Linux job 固定 `ubuntu-24.04`，延续该次成功运行实际使用的 Ubuntu 24.04，避免
  `ubuntu-latest` 自动迁移至 Ubuntu 26 改变系统库和预装工具。固定 OS label 不会冻结
  镜像的每周软件更新；升级 OS 时仍要运行整个目标矩阵，并同步 CI / Release。
- macOS ARM64 排队容量由 GitHub 管理；不通过删除 ARM64 job、替换 Intel 架构或关闭检查
  消除提示。只有持续影响交付时，才评估服务容量或 runner 方案。
