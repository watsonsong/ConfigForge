---
name: config-forge-agent-cleanup
description: 在 ConfigForge 排查磁盘占用、清理旧构建、独立 Cargo 缓存和临时验证目录时使用。隔离编译、管理 Agent 工作区时也适用。跨仓验证前后用于隔离构建和回收 .agent-work 缓存。仅查询占用时只读。
---

# ConfigForge 磁盘清理

## 跨仓验证与缓存回收（macOS、Linux）

在本仓根目录运行。只查占用时仅运行汇总或预览。先确认脚本存在。汇总按硬链接去重，Cargo 统计与目录总量重叠，并非可删除量。

```sh
python3 -B ../GameServerFramework/tools/cache_usage.py . --top 8
python3 -B tools/agent_work.py caches --hours 24
```

- 需要保留验证证据时，用 `python3 -B tools/agent_work.py run --verify -- 命令` 包住整个前台验证。该模式隔离默认 Cargo 输出。副本、额外 target 和报告放在 `$AGENT_WORK` 内，所有步骤完成再退出。命令自行指定输出到任务外时，包装器不能回收那部分。不要把长期服务放入临时任务。
- 成功和非零退出均尝试清理任务内有 Cargo 标记和锁的 debug、release 产物，保留 Git 检出、输入和报告。需要交付的程序应先复制到缓存外。普通 run 默认删除整个一次性目录，`--keep` 留任务但回收缓存，`--keep-builds` 跳过退出回收。以上均不改变七天整任务过期策略，长期证据另存。
- 对遗留任务先检查 lsof、任务标记和报告。caches 仅处理归属明确且空闲的任务，按 profile 最新候选时间筛选，默认 24 小时，已确认结束的任务最低 1 小时。可追加 `--job 32位任务ID` 限定范围。清理授权覆盖后，原预览命令追加 `--offline --apply`，然后同条件复查和 df。输出为文件数、单链接字节和路径。回收硬链接时实际释放量可能不同。
- 缺少标记、路径异常、任务或 Cargo 锁忙、存在打开文件时保留并调查。不要按整个 .agent-work、/private/tmp 或 target 批删，不停止其他任务。

### 共享目录的旧版本

同级工具可用时先 `git status --short` 和 `df -h .`，检查本仓进程、交付物及锁，按 profile 单独预览。

```sh
python3 -B ../GameServerFramework/tools/cargo_prune.py --profile debug --hours 24 --untagged-main
```

程序、库和元数据按 crate 和种类保留最新及并列产物。老对象可能影响旧程序的源码调试。仅对确认停用且有清理授权的候选，在原命令追加 `--offline --apply` 后复查。release 需重新预览。保留在用工具、交叉编译输出和基准证据。

示例中的 `--untagged-main` 仅用于缺失 CACHEDIR.TAG 的旧主 target。必须受 Git 忽略，具有三把 Cargo 锁和可核验的指纹布局，至少保留 24 小时。有有效标记时去掉该选项。无效标记或检查失败时跳过，不自行补写标记。

在本仓根目录使用 Python 3.9+（macOS 或 Linux）。先区分可丢弃文件、共享缓存和交付物。保留 tests/fixtures 下的输入与既有 out 约定、正式导出物和 target 根目录的历史脚本及性能记录。临时导出使用一次性项目副本。

## 开发时

- 常规构建复用默认 target。临时脚本、输入副本、日志、测试数据和可重建输出放在同一次 run 的 "$AGENT_WORK"。避免在 /tmp 散建构建树或把手写文件塞进 target。
- run 保持当前工作目录，设置 TMPDIR、TMP、TEMP。显式指定的路径仍由命令决定。以下示例用单引号让子 shell 展开变量。

```sh
python3 tools/agent_work.py run -- sh -ec 'echo ok > "$AGENT_WORK/sample"; grep ok "$AGENT_WORK/sample"'
python3 tools/agent_work.py run --isolated -- cargo test
```

- 仅当需要独立编译时用 --isolated，它将 Cargo 输出放入任务目录，会增加峰值占用。不要另传 --target-dir。仅运行前台任务，等待所有子进程结束。普通可丢弃任务中不要创建 Git 工作树、挂载卷或保存唯一副本。
- 普通任务退出时回收一次性目录并传回退出码。保留报告或构建时按上面的跨仓验证说明选择参数。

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

## 空间仍不足时逐项定位（macOS、Linux）

从本仓根目录开始。保留 fixtures、正式导出物、target 根脚本和性能证据。检查覆盖率任务、CLI 和 GameConfig 的 gameconfig-* 私有工具副本。常规清理没有候选时仍检查独立构建。dev 和 test 常共用 debug，release、不同特性、工具链和独立 target 可能各有副本。incremental 为空时继续看 build 下的哈希目录、deps 和测试程序。

```sh
git status --short
df -h .
for dir in target .agent-work; do
  if [ -d "$dir" ] && [ ! -L "$dir" ]; then
    du -x -k -d 2 "$dir" | sort -rn | head -30
    find "$dir" -xdev -name CACHEDIR.TAG -print
  fi
done
```

按实际路径区分共享缓存、任务副本和交付物。不要累加父子目录或重复计算硬链接。先做可用的常规清理。操作前用 ps 和 lsof -nP 检查目标目录、工作目录和在用二进制，包括 IDE、构建、测试、服务与调试器。无法确认空闲、锁忙、存在链接跳转、挂载点或用途不明时跳过，不停其他任务。

缺少 CACHEDIR.TAG 时，仍可按上文预览 tools/agent_work.py incremental 和 cargo_versions.py。前者需要自行核对停编和锁状态，后者会检查 Cargo 锁。

## 按包深度回收

优先预览已结束的独立任务，避免影响主构建。只在用户授权舍弃相应包的构建缓存时执行。会连同该包最新的本地程序和测试一起清除，下次需要重编。先核对 Cargo.toml、Cargo.lock、环境变量和 .cargo 配置，确认构建目录未重定向。检查 git ls-files -- target 和 Cargo 缓存标记。先预览一个包和一个配置。

```sh
cargo clean --frozen -p config-forge --profile dev --target-dir "$PWD/target" --dry-run -v
```

检查完整路径清单和退出状态。确认仅涉及该包的可重建文件且没有跟踪文件、在用文件或交付物后，原命令只去掉 --dry-run。release 需单独将 dev 换成 release 再预览。其他包按本仓清单逐包选择。禁止省略 -p 或整仓清空。Cargo 拒绝、缺标记、版本不支持或输出越界时停止该项，不补造标记。--frozen 只约束联网和锁文件，不证明没有进程在用。

## 临时验证目录

仅在请求覆盖临时目录时，按具体任务检查 .agent-work 和 /private/tmp。先看任务标记、锁、时间、Git 工作树、补丁和测试记录。保留近期或受保护的任务，禁止通配删除。对于已结束、归属明确的独立构建，切到对应副本根目录，用副本自己的清单及锁文件，把 --target-dir 指向经核对的单个 Cargo 目录，按上节逐包预览。不能只凭目录名或时间判断。保留源码、日志、唯一副本和非构建数据。

完成后重复预览、git status --short 和 df -h，报告删除范围、剩余候选、跳过原因、实测空间变化和重编影响。不要为验证清理立即重建全部缓存。
