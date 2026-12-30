---
name: config-forge-agent-cleanup
description: 回收旧版调试库与程序。管理 ConfigForge 中 Agent 的临时脚本、测试文件、构建缓存和遗留任务。在执行一次性实验、隔离 Cargo 输出或回收磁盘空间时使用。
---

# ConfigForge 临时文件管理

在本仓根目录使用 Python 3.9+（macOS 或 Linux）。先区分可丢弃文件、共享缓存和交付物。保留 tests/fixtures 下的输入与既有 out 约定、正式导出物和 target 根目录的历史脚本及性能记录。临时导出使用一次性项目副本。

## 开发时

- 常规构建复用默认 target。临时脚本、输入副本、日志、测试数据和可重建输出放在同一次 run 的 "$AGENT_WORK"。避免在 /tmp 散建构建树或把手写文件塞进 target。
- run 保持当前工作目录，设置 TMPDIR、TMP、TEMP。显式指定的路径仍由命令决定。以下示例用单引号让子 shell 展开变量。

```sh
python3 tools/agent_work.py run -- sh -ec 'echo ok > "$AGENT_WORK/sample"; grep ok "$AGENT_WORK/sample"'
python3 tools/agent_work.py run --isolated -- cargo test
```

- 仅当需要独立编译时用 --isolated，它将 Cargo 输出放入任务目录，会增加峰值占用。不要另传 --target-dir。仅运行前台任务，等待所有子进程结束。不要在任务目录建 Git 工作树、挂载卷或保存唯一副本。
- 命令返回时，无论成功失败都回收本次目录并传回退出码。需要排错时在 run 后加 --keep，路径见 stderr。交付物应在命令退出前另存。保留任务仍会过期。

## 回收时

```sh
python3 tools/agent_work.py
python3 tools/agent_work.py sweep --apply
python3 tools/agent_work.py incremental
python3 tools/agent_work.py incremental --offline --apply
```

1. 每周或磁盘紧张时先运行第一行预览，大小单位为字节。第二行仅在获准后执行，重查本仓 .agent-work 下标记匹配、未锁定且整棵目录至少七天无修改的任务。busy 表示在用，recent 表示保留。不要手工复用旧目录。
2. 第三行单独估算共享 target 下 debug 和 release 的 incremental。第四行需要明确清理授权并确认所有 Agent、IDE 后台编译和 Cargo 已停止。--offline 是操作者声明，脚本无法检测外部构建。下次编译会重建缓存。
3. 历史 /private/tmp、deps、其他 target、无标记目录均不批量删除。按来源、用途和在用情况逐项确认。禁止用全仓 git clean、cargo clean 或通配删除兜底。
4. 回收后重复预览，报告删除路径、跳过项和 df -h . 的变化。脚本测试用 python3 tools/test_agent_work.py。

## 旧版调试库与程序（Unix）

在 ConfigForge 根目录检查 `git status --short`、`df -h .`、进程和打开的文件。确认没有相关构建、测试、调试和服务使用候选。配套工具缺失时跳过。单独预览，默认七天，磁盘紧张可加 `--hours 24`。

```sh
python3 -B ../GameServerFramework/tools/cargo_versions.py config-forge
```

工具只处理指定包在 `target/debug` 下的旧库、程序和测试。核对 Cargo 锁、指纹、依赖文件中记录的产物路径和二进制格式，兼容 deps、examples 和 build/包名/哈希/out。按包、目标和布局保留最新及同时间的成功构建。跳过硬链接、未知格式和近期修改。有多种 feature 时复用旧组合可能重编。保留依赖记录供对象检查。无论其他清理命令有无候选都可单独预览此项。

仅在已获准且确认停编后，原命令追加 `--offline --apply`。锁忙时等待并重新预览。完成后复查同期限候选、Git 状态和磁盘余量。其他独立 target 和 /private/tmp 仍按来源逐项核查，保护工作树和测试证据。
