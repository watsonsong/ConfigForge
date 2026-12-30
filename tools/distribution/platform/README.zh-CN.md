# ConfigForge

将本目录加入 PATH，运行 `config-forge --version` 核对版本。打开 [index.html](index.html) 阅读离线手册并体验互动课程。

从[正式发布页](https://github.com/watsonsong/ConfigForge/releases)或[同一次 CI](https://github.com/watsonsong/ConfigForge/actions/workflows/ci.yml) 下载 VSIX 和示例 ZIP。VS Code 支持直接从 VSIX 安装。使用 Agent 时，将整个 `skills/config-forge/` 目录复制到其 Skill 搜索目录。

在示例包解压后的 README 所在目录运行 `config-forge --project standard/ConfigForge.toml --target client --dry-run`。核对输出位置后，去掉 `--dry-run` 执行导出。

接入游戏工程时，从同一次 CI 或同一版本 Release 下载 `config-forge-<version>-runtime.zip`。核对 `runtime.json` 的 version 与 CLI 版本，按包内 README 选择语言和格式。运行示例无需另装 Runtime。
