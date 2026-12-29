# ConfigForge 下载与发布评审

2026-12-29，P0 与 P1 已按评审结论在本地实施，尚未正式发布。下文保留改动前基线与取舍。现行工作流以[测试矩阵](../Tech/test-ci-matrix.md)为准。

## 哪些内容已经交付

- [最近成功的 CI](https://github.com/watsonsong/ConfigForge/actions/runs/52462922363) 对应 e3a04db，上传 Linux x64 GNU、macOS arm64 / x64、Windows x64 和 examples，版本为 dev-e3a04dbe95a1。该提交的[打包脚本](https://github.com/watsonsong/ConfigForge/blob/e3a04dbe95a1/tools/distribution/package.py)尚未包含扩展。查询时 Release 列表为空。
- 盘点时远端 main 为 907cb58，本地 a513c47 还包含数据导航增强。[打包 action](../../.github/actions/package/action.yml) 已在 GNU 任务构建 VSIX，脚本仅将其放入 examples。不能据此宣称上述成功构建已有插件。
- [Release](../../.github/workflows/release.yml) 已由标签自动触发，增加 musl，生成 SHA256SUMS。它没有依赖 CI 质量检查。CLI 可从环境变量取得版本，单查二进制版本无法发现 Cargo 和扩展清单仍为 0.1.0。

## 首版下载清单建议

一个标签对应一个 Release。独立下载解决用户只需要一项的问题，独立发版还需维护跨版本兼容关系，首版不引入。以下 V 为去掉 v 的正式版本。

| 附件 | 内容与校验 |
| --- | --- |
| config-forge-V-平台.tar.gz 或 .zip | 沿用五个目标，Windows 使用 ZIP。含 CLI、许可证、简短安装说明和离线手册。首版保留现有 Skill 路径，便于离线部署。 |
| configforge-cfs-V.vsix | GNU 任务只打一次，独立上传。过渡期保留 examples 中同一份文件，比较哈希。静态功能可单用，完整功能依赖配套 CLI。 |
| config-forge-V-examples.zip | 标准工程、混合入口、CSV/XLSX 导航案例、五份 Schema 和编辑器配置。CLI 也能导出 Schema，暂不再单拆。 |
| config-forge-V-skill.zip | 解压直接得到 config-forge/SKILL.md、agents、references 和许可证。用外部配套 CLI 检查命令和相对链接。 |
| config-forge-V-docs.zip | 根目录 index.html、版本信息和许可证。复用平台包手册，验证离线链接。 |
| SHA256SUMS | 精确覆盖上述九个文件，缺件、多件、版本冲突时停止。 |

PR 验证归档，main 上传四平台和四项通用产物，保留 14 天。开发包名称用 dev-SHA 标明来源，VSIX 内部版本单独核对，不能仅凭文件名判断已安装版本。稳定版要求标签、Cargo、VSIX 清单和 CLI 一致。只有扩展明确兼容多个 CLI 版本或 Skill 有独立消费者时，再引入单独版本和兼容矩阵。

## 发布入口与失败处理

1. 保持普通 CI 无发布权限。复用质量检查和平台矩阵，确保标签所指提交通过文档、CLI、运行时和插件检查。新增 VSIX 安装后启动配套 CLI 的冒烟测试，覆盖混合工程跳转与一次数据修复。
2. 标签推送默认生成草稿。另加 [workflow_dispatch](https://docs.github.com/en/actions/how-tos/manage-workflow-runs/manually-run-a-workflow)，手动指定已有标签，模式为 verify、draft 或 publish，默认 verify。校验稳定版本格式、标签对应 SHA 属于 main，按该 SHA 检出。禁止用运行分支的 HEAD 代替标签。
3. 同一标签串行处理。当前上传条件限定 push，接入手动触发时须同步放行受信任的手动构建。更新下载匹配范围以包含 configforge-cfs，校验清单和 Release 上传列表共用一处文件定义。
4. 仅发布任务可写。用 [gh release create --verify-tag --draft](https://cli.github.com/manual/gh_release_create) 创建草稿，附件齐全并回读校验后，首版人工发布。后续 publish 模式可在审批后自动公开同一草稿。重跑遇到已公开版本停止，草稿不一致时报告差异，避免静默替换。验证模式仅留 Actions 产物。
5. 演练错误版本、缺 VSIX、校验失败、重复触发和手动运行。确认均不会误公开，且可从完整草稿恢复。Marketplace 与 crates.io 不随此流程发布。

## 手册与开发文档分工

现有单文件 HTML 支持离线、打印、标题检索、锚点和互动课，适合保留。当前渲染器自动纳入全部 Design，打包脚本还复制 Implementation 和 Tech。新增用户版显式目录，沿用同一套 Markdown、样式和渲染器。仓库保留完整设计版和原有锚点。

- 下载首页显示版本、系统选择、插件与 CLI 配对、首次预检和成功标志。区分示例目录命令与源码仓库命令。
- Manual 按任务组织改表、三种格式与直接导入、编辑器、校验修复、导出、运行时接入和升级。保留互动课，索引专题放入进阶区。
- 从 Design 选取已支持的语法、命令、校验器和兼容限制。QA、内部架构、CI、备选和历史留在仓库。项目生成的 schema_doc 单列为业务表字典。
- Skill 只保留代理操作顺序、命令和按需参考。版本更新时执行无工程查询、混合工程和标准工程预检。文档勘误随主干更新，已发布快照保留。
- 拆包前同步修改双语 README、示例说明、Release 正文及 check_manual，验证断网导航、禁用脚本阅读、章节锚点、平台包和独立版内容一致，再移除平台包中的开发文档。
