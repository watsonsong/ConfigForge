# CLI 构建性能基线

[发布与大表内存优化实测](../Archive/2026-12-30-optimization.md)记录单项对照、端到端结果、样本与正确性检查。

在 macOS、Linux 或 Windows 上使用 Python 3.9+ 运行 [benchmark.py](../../tools/benchmark.py)。脚本只使用标准库，按场景在临时目录生成确定性的 TOML 与 CSV。每次采样都启动独立 CLI 进程，结束后移除临时工程。先验证场景，再测量正式规模。

```bash
cargo build --release --locked
python3 tools/benchmark.py heavy --smoke --jobs 1
python3 tools/benchmark.py small --repeat 5 > target/small.jsonl
python3 tools/benchmark.py errors --jobs 1 4 > target/errors.jsonl
python3 tools/benchmark.py publication --jobs 1 4 --repeat 3 > target/publication.jsonl
```

| 场景 | 表数 × 每表行数 | 负载 |
| --- | --- | --- |
| small | 10 × 100 | 启动与固定开销 |
| regular | 10 × 1,000 | 每行 30 个整数字段，检查常规列宽下的耗时和内存 |
| text | 10 × 1,000 | 每行两个整数和十个 259 字节的 UTF-8 字符串，衡量原文与解析结果同时保留的成本 |
| nested | 5 × 2,000 | id 和一个 JSON Struct，每个 Struct 含 11 个 53 字节 UTF-8 字符串子字段，检查重复路径及派生文本成本 |
| nested-large | 4 × 25,000 | 与 nested 同构，用于对照多格式导出 |
| lists | 4 × 25,000 | id、16 个整数及 4 个含整数和字符串的结构体，每行 25 个叶子值 |
| short-default | 5 × 2,000 | id 和 11 个空列，整数默认值为 1 |
| long-default | 5 × 2,000 | id 和 11 个空列，使用 53 字节 UTF-8 字符串默认值 |
| medium | 100 × 1,000 | 常规 CSV 导出 |
| large | 200 × 10,000 | 多表调度与内存 |
| ten-million | 100 × 100,000 | 3,000 万个整数单元格，检查千万行多表 CSV 导出 JSON 的耗时和进程峰值 |
| wide | 1 × 1,000 | 每行 500 个整数字段 |
| deep | 1 × 50,000 | 每行一个嵌套结构体，包含子结构体、结构体数组和整数数组，共 13 个叶子值 |
| wide-large | 1 × 5,000 | 每行 500 个整数字段，覆盖分批校验 |
| lists-single | 1 × 50,000 | 每行 16 个整数和 4 个双成员对象，两个数组的首元素随行变化 |
| nested-single | 1 × 50,000 | 每行一个 11 成员结构体，第一个字符串带行号 |
| million | 1 × 1,000,000 | 单表序列化与内存 |
| three-million | 1 × 3,000,000 | 单一 CSV 超过 32 MiB，验证常规读取路径 |
| heavy | 100 × 1,000 | 主键、99 个引用同一索引的 FK、每表 10 组 sum |
| errors | 1 × 10,000 | 每行一条 range 错误，检查失败退出、JSON 报告 issue 数和无正式产物 |
| multi | 100 × 1,000 | JSON、bin、MessagePack、Rust、TypeScript |
| unchanged | 100 × 1,000 | 同目录连续构建两次，iteration 0 为首次，1 为无变更 |
| publication | 100 × 1,000 | 依次首次发布、无改动重建、每表修改一个值后重新发布 |

`publication` 的 `phase` 依次为 `new`、`unchanged`、`updated`。比较同一 phase 和 jobs 下 `trace.stages` 中 `finish_artifacts` 的 `duration_us` 中位数，并对照总耗时。脚本在计时结束后校验无变更文件的摘要和修改时间，检查更新轮内容变化的文件集合符合预期，并核对其余文件的修改时间，并记录按相对路径排序的摘要集合指纹 `artifacts_sha256`，便于对比不同版本。

默认三列整数并导出 JSON。`width` 按叶子字段数计，nested 的 12 个叶子字段对应 CSV 两列。`--smoke` 缩小到最多两表、每表 20 行。large、million、ten-million 建议在有足够内存的独立机器上逐个运行。千万行组在本机约需 6 GiB 进程内存，另需为系统、输入、暂存和正式产物预留空间。先用 --smoke 验证环境。errors 以独立单元格错误衡量报告成本，避免旧版 sum 造成平方级资源消耗。

每行 JSON 记录 CLI 墙钟秒数、子进程峰值 RSS 字节数、完整 BuildTrace（各阶段用微秒计时，时间区间可能重叠）、正式产物数量与总字节数、报告及 stderr 字节数。输入大小包含工程配置与 CSV。产物大小为构建后存量，无变更时仍包含已有文件。input_blocks 和 output_blocks 来自 wait4 的系统 I/O 计数，受缓存和平台支持影响，零值不能证明没有读写。需要物理读写字节时另用平台 I/O profiler。

比较时固定机器、工具链与电源模式，记录 Git revision、脚本版本和硬件信息，核对记录中的二进制 SHA-256、平台与规模。默认每轮依次使用 --serial 和 --jobs 4，另可用 --jobs 4 1 反向复测。生成输入、编译和清理不计时，文件系统缓存未清空。每组先预热，再按场景、jobs、iteration 分别取多次样本中位数，串行耗时除以并行耗时得到加速比。对比两个版本可通过 `--binary` 指定不同构建。单目标的 `run_exporters` 包含 [分支准备和数据处理子阶段](../Design/06-export-cli.md)，`finish_artifacts` 单独记录发布耗时。保留原始 JSONL 供阶段对比，避免将单次测量用作 CI 门槛。


## 更新公开样本

[公开样本](../../tools/docs/benchmark.json)保存两种 Excel 输入的 CLI 逐次结果、四组 Criterion 原始采样及[第十九阶段实测](../Archive/2026-12-30-paired-publication.md)的归档路径。真实项目直接读取 `platforms` 的候选版本统计，保留操作系统、文件系统和虚拟机差异。首次、零变更和单字段修改独立展示。Windows 跨秒改字段中位数下降，P90 上升，不能据此宣称全面提速。

先编译 Release，再按下列顺序在 macOS 或 Linux 上运行。两个参数指向同一个 Release 文件，以复用现有配对脚本。每种负载、每个阶段分别剔除第 0 对的两个预热值，合并其余五对，取十次墙钟耗时的中位数和最近秩 P90（第九个值）。仅衡量当前版本，不据此计算加速比。重建检查文件摘要和时间戳。混合表读取已保存的公式结果，未计 Excel 重算时间。

```bash
cargo build --release --locked
python3 tools/agent_work.py run -- sh -ec '
  export TMPDIR="$AGENT_WORK"
  for kind in xlsx mixed-xlsx; do
    rows=500000
    if [ "$kind" = mixed-xlsx ]; then rows=200000; fi
    python3 tools/benchmark_projects.py --"$kind" --rows "$rows" --jobs 4 --repeat 6 --rebuild \
      --baseline-binary target/release/config-forge > "$AGENT_WORK/public-$kind.jsonl"
  done
  export CRITERION_HOME="$AGENT_WORK/public-micro"
  cargo bench --locked --manifest-path tools/microbench/Cargo.toml \
    --bench parsing --bench encoding --bench validation --bench rules -- --noplot
  python3 tools/docs/collect_benchmarks.py --input "$AGENT_WORK" --revision "$(git rev-parse --short HEAD)" \
    --cpu "$(sysctl -n machdep.cpu.brand_string)" --platform "$(uname -srm)" \
    --paired docs/Archive/2026-12-30-paired-publication.json
'
npm run docs:build --prefix tools/docs
npm run docs:check --prefix tools/docs
```

示例用 macOS 的 `sysctl` 取 CPU 型号。Linux 可用 `lscpu` 核对后显式传入型号。运行前确认工作区的源码与提交一致。需要更新跨平台数值时先完成[同机配对](#分平台真实项目基线)，再更换 `--paired` 指向的归档。发布流程只校验与渲染记录，不重新计时。

<!-- generated:measurements -->

### 本轮公开测量

Apple M5 Pro · macOS 26.6.2 arm64 · a04fa19 · 4 线程

4 线程将 500,000 行整数 Excel 表首次导出为 JSON、二进制和 MessagePack，中位数 761.12 ms。输入不变时再次构建为 66.74 ms。

| Excel 行数 | 构建 | 中位数 | P90 | 峰值 RSS | 行/秒 | 产物大小 |
| --- | --- | --- | --- | --- | --- | --- |
| 500,000 · 整数 | 首次导出 | 761.12 ms | 1104.45 ms | 289.4 MiB | 656,927 | 206.2 MiB |
| 500,000 · 整数 | 无改动重建 | 66.74 ms | 129.45 ms | 23.9 MiB | — | 206.2 MiB |
| 200,000 · 混合 | 首次导出 | 397.33 ms | 402.10 ms | 134.0 MiB | 503,358 | 92.5 MiB |
| 200,000 · 混合 | 无改动重建 | 33.18 ms | 34.16 ms | 18.4 MiB | — | 92.5 MiB |

单张 XLSX，每行 10 列。混合表含中文、布尔值、小数与公式缓存。每组预热两次后计 10 次独立 Release CLI 运行，含启动与写盘。表中峰值内存取中位数。

### 真实游戏工程 · 首次、重建与改字段

GameConfig c6d9253 · CLI 4b39abd · 每种操作 40 次，4 线程。Windows 11 在 Parallels 中运行。重建跨秒并重启 CLI。平台环境不同，仅在同一平台内比较。

| 平台 | 操作 | 中位数 | P90 | 峰值内存 |
| --- | --- | --- | --- | --- |
| macOS ARM64 | 首次构建 | 329.32 ms | 750.53 ms | 14.8 MiB |
| macOS ARM64 | 无改动重建 | 36.17 ms | 63.93 ms | 13.5 MiB |
| macOS ARM64 | 改一个字段 | 73.66 ms | 141.62 ms | 13.9 MiB |
| Windows ARM64 VM | 首次构建 | 293.87 ms | 484.47 ms | 17.0 MiB |
| Windows ARM64 VM | 无改动重建 | 86.09 ms | 109.10 ms | 15.2 MiB |
| Windows ARM64 VM | 改一个字段 | 72.78 ms | 119.47 ms | 15.8 MiB |

### Criterion 微基准 · 解析、校验与编码

Apple M5 Pro · macOS 26.6.2 arm64 · a04fa19 · 每例 30 个样本，各样本按迭代次数折算后取均值。编码使用内存计数流。各组输入不同，不能相加推算 CLI 时间。

| 用例 | 每轮输入 | 平均耗时 |
| --- | --- | --- |
| encoding/bin | 8,192 行 | 2.33 ms |
| encoding/json | 8,192 行 | 753.37 µs |
| encoding/messagepack | 8,192 行 | 446.36 µs |
| encoding/resolve | 8,192 行 | 2.54 ms |
| encoding/resolve_distinct | 8,192 行 | 6.88 ms |
| encoding/resolve_varied | 8,192 行 | 6.25 ms |
| encoding/sha256_1mib | 1 MiB | 310.13 µs |
| normalized/nested | 512 行 | 296.73 µs |
| normalized/scalar | 2,048 行 | 174.00 µs |
| parsing/ints_64 | 2,048 行 | 2.57 ms |
| parsing/mixed | 2,048 行 | 1.06 ms |
| parsing/object_pair | 2,048 行 | 574.56 µs |
| parsing/objects_16 | 2,048 行 | 1.86 ms |
| rules/combined | 4 × 16,384 行 | 7.96 ms |
| rules/dense_fk | 4 × 16,384 行 | 6.07 ms |
| rules/grouped_sum | 16,384 行 | 1.90 ms |
| rules/shuffled_index | 16,384 行 | 1.37 ms |
| rules/sparse_fk | 4 × 16,384 行 | 8.84 ms |

<!-- /generated:measurements -->

## 复查历史 CSV 样本

先构建 Release，在同一台机器上顺序测量。下例保留原始记录以便复查。用实际 CPU 名称替换示例值，确认构建所用源码与记录的提交一致。

```bash
cargo build --release --locked
python3 tools/agent_work.py run --keep -- sh -ec '
  for scenario in heavy multi text million large ten-million; do
    python3 tools/benchmark.py "$scenario" --jobs 1 4 --repeat 6 --verify-json > "$AGENT_WORK/$scenario.jsonl"
  done
  python3 tools/benchmark_report.py "$AGENT_WORK" --revision "$(git rev-parse --short HEAD)" \
    --cpu "Apple M5 Pro" --rustc "$(rustc -V)" > "$AGENT_WORK/benchmark.json"
  echo "$AGENT_WORK/benchmark.json"
'
```

[汇总脚本](../../tools/benchmark_report.py)按场景和并发度保留六轮耗时、峰值 RSS、四个子阶段耗时及共同的规模、产物字节数和 JSON 指纹。缺轮、混用二进制、正式规模变化或摘要不一致都会失败。运行 `python3 tools/test_benchmark_report.py` 检查汇总。第 0 轮仅预热，页面分别取后五轮墙钟时间和峰值的中位数。吞吐量用输入总行数除以未舍入的 4 线程墙钟中位数，多格式构建只计一次输入。输出大小含全部正式产物。JSON 指纹仅覆盖 JSON 文件。

## 跨并发度复测

`--verify-json` 在每次 CLI 计时结束后检查 JSON 文件数、相对路径和 SHA-256，并将集合指纹写入 `artifacts_sha256`。同一次调用中，所有 jobs、轮次和对照二进制共用按 iteration 区分的参考结果，差异会使脚本失败。分两次运行时需另行比对指纹。该选项只检查 JSON，适用于会正式发布 JSON 的场景，不能配合 errors 或 `--dry-run`。摘要计算可能预热文件缓存。

```bash
for scenario in million large; do
  python3 tools/benchmark.py "$scenario" --verify-json --jobs 1 4 8 --repeat 4 > "target/$scenario-forward.jsonl"
  python3 tools/benchmark.py "$scenario" --verify-json --jobs 16 8 4 1 --repeat 4 > "target/$scenario-reverse.jsonl"
done
```

每个方向分别去掉 sample 0，再按场景和 jobs 合并。多峰内存分布应同时报告各档实测值及出现次数，避免把两档之间的中位数当作典型内存需求。阶段 RSS 另行采样，避免将采样开销混入性能对照。

## 复杂字段与二进制导出

[第三阶段实测](../Archive/2026-12-30-binary.md)对照内存和耗时。用 `--output-format` 指定 `json`、`messagepack`、`bin` 或 `mixed`。后者同时写三种格式。每次发布后脚本核对文件数量和扩展名，在 CLI 计时外按相对路径汇总所有格式的 SHA-256，比较不同版本、并发度和轮次。该选项与 `--verify-json`、multi、errors、publication 和发布更新测试互斥。单次构建可另加 `--dry-run` 排查发布开销，届时只验证未写正式文件。两种模式都不进入公开基线。

```bash
python3 tools/benchmark.py million --output-format bin --jobs 4 --repeat 6 --baseline-binary "$BASELINE"
python3 tools/benchmark.py lists --output-format mixed --jobs 4 --repeat 6 --baseline-binary "$BASELINE"
python3 tools/benchmark.py nested-large --output-format mixed --jobs 4 --repeat 6 --dry-run --baseline-binary "$BASELINE"
python3 tools/benchmark.py heavy --heavy-shape 10 1000000 --interleave-ids --output-format bin --jobs 4 --repeat 4 --baseline-binary "$BASELINE"
```

## 发布、混合目标增量和行存储

[第八阶段实测](../Archive/2026-12-30-publication.md)以 `a782482` 为基线，保留发布长尾、首次与重建数据。以同一台机器、相同线程数交替运行两版。用 `--dry-run` 检查读取、校验与序列化开销，实际发布组另行验证输出摘要。工作簿和发布脚本沿用下方命令。

```bash
python3 tools/benchmark_projects.py --game-config ../GameConfig --game-update --baseline-binary "$BASELINE"
python3 tools/benchmark.py million --output-format mixed --jobs 4 --repeat 6 --rebuild --baseline-binary "$BASELINE"
python3 tools/benchmark.py three-million --output-format mixed --jobs 4 --repeat 6 --dry-run --baseline-binary "$BASELINE"
python3 tools/benchmark.py ten-million --output-format bin --jobs 4 --repeat 6 --rebuild --baseline-binary "$BASELINE"
```

`--game-update` 适用于记录中的 GameConfig 数据布局。第三次运行前仅在临时副本里编辑 Items.xlsm 的一项客户端名称，核实新值进入客户端 JSON。所有阶段跨版本比对产物集合与内容，更新后仅允许客户端 items.json 和两份文档首页的生成时间变化，其他文件还要保持原修改时间。归档时仅保存汇总与摘要。

## 外键增量和共享视图

[第七阶段实测](../Archive/2026-12-30-dependencies.md)使用 `cab47d2` 的 Release 作为 `BASELINE`。从当前脚本分别运行以下对照。Heavy 的第 0 张表是所有其他表的外键目标。更新范围从 `--publication-start` 开始，默认从 0 开始。改引用方和改公共主表要分组统计。

```bash
python3 tools/benchmark.py heavy --publication-start 1 --publication-updates 10 --jobs 4 --repeat 6 --baseline-binary "$BASELINE"
python3 tools/benchmark.py heavy --publication-updates 1 --jobs 4 --repeat 6 --baseline-binary "$BASELINE"
python3 tools/benchmark.py heavy --heavy-rules index --publication-updates 10 --jobs 4 --repeat 6 --baseline-binary "$BASELINE"
python3 tools/benchmark_projects.py --targets same --rows 50000 --rebuild --baseline-binary "$BASELINE"
python3 tools/benchmark_projects.py --targets split --rows 50000 --rebuild --baseline-binary "$BASELINE"
python3 tools/benchmark.py three-million --output-format mixed --jobs 4 --repeat 6 --baseline-binary "$BASELINE"
```

两个合成目标共用嵌套表，分别写入 server 和 client 目录。`same` 使用相同标签并检查两个 JSON 完全相同。`split` 只向 server 导出 weights，并检查两个 JSON 不同。两种场景都与基线逐文件比对，重建时核对时间戳。结合 trace 的 `reuse_validated_data` 和 `reuse_normalized_data` 判断共享范围。真实工程、百万行 CSV 和工作簿沿用下节命令。

## 增量构建和首次发布

[第六阶段实测](../Archive/2026-12-30-incremental.md)区分首次导出、输入不变的重建和局部更新。将 `BASELINE` 指向旧版 release 可执行文件，当前版默认使用 `target/release/config-forge`。在同一台机器顺序执行以下命令。

```bash
python3 tools/benchmark.py publication --publication-updates 10 --jobs 4 --repeat 6 --baseline-binary "$BASELINE"
python3 tools/benchmark.py deep --output-format mixed --rebuild --jobs 4 --repeat 6 --baseline-binary "$BASELINE"
python3 tools/benchmark.py million --output-format mixed --rebuild --jobs 4 --repeat 6 --baseline-binary "$BASELINE"
python3 tools/benchmark_projects.py --xlsx --rows 200000 --rebuild --baseline-binary "$BASELINE"
python3 tools/benchmark_projects.py --xlsx --rows 500000 --rebuild --baseline-binary "$BASELINE"
python3 tools/benchmark_projects.py --game-config ../GameConfig --baseline-binary "$BASELINE"
```

`--rebuild` 在同一目录再次运行并核对内容与时间戳。普通数据场景需要 `--output-format` 且实际发布。GameConfig 默认重建。查看 `finish_artifacts` 的复用文件数以区分整表命中与完整生成后不改写。比较 XLSX 读取时可参考 `prepare_export_branches`，该阶段包含并行链接及规划，不能当作独立的解压时间。

## 暂存、复杂结构体与工程输入

[第五阶段实测](../Archive/2026-12-30-staging.md)把正式构建、重建和不落盘对照分开。所有命令的 `$BASELINE` 应指向同机编译的基准 Release。建议在低负载时运行，保留预热后的全部样本并分别按阶段统计。

```bash
python3 tools/benchmark.py publication --publication-updates 10 --jobs 4 --repeat 6 --baseline-binary "$BASELINE"
python3 tools/benchmark.py deep --output-format mixed --jobs 4 --repeat 6 --baseline-binary "$BASELINE"
python3 tools/benchmark.py deep --output-format mixed --jobs 4 --repeat 6 --baseline-binary "$BASELINE" --dry-run
python3 tools/benchmark_projects.py --game-config ../GameConfig --baseline-binary "$BASELINE"
python3 tools/benchmark_projects.py --xlsx --rows 200000 --baseline-binary "$BASELINE"
python3 tools/benchmark_projects.py --xlsx --rows 500000 --baseline-binary "$BASELINE"
```

[工程基准脚本](../../tools/benchmark_projects.py)默认 4 线程、6 对交替样本。工作簿生成、创建副本、产物校验及清理不计入 CLI 时间。

- `--game-config` 适用使用 `ConfigForge.toml`、`Data`、`Meta` 和 `Out` 布局的 GameConfig 工程。只复制配置和输入目录，使用 `--all-targets --isolate-inputs` 构建服务端与客户端，每次在同一副本继续重建。比较相对路径及各文件 SHA-256，仅对两份文档首页的 Generated 时间做归一化。其余文件重建时还核对修改时间。输入包含真实项目数据，发布基准报告时只保留汇总与摘要。
- `--xlsx` 用标准库流式生成单工作表，第一行列名，其后每行 10 个随行变化的整数。数据行数上限 1,048,575。实际导出 JSON、MessagePack 和二进制，并跨版本与轮次检查路径、文件数量和内容摘要。该负载不包含公式、样式和共享字符串。

## 表内解析和多格式吞吐

[第四阶段实测](../Archive/2026-12-30-throughput.md)比较单表和多表、宽表分批前后、实际发布和 dry-run。用单次调用的多个并发度检查顺序与文件摘要，比较性能时使用固定的线程数。

```bash
python3 tools/benchmark.py lists-single --output-format mixed --jobs 4 --repeat 6 --baseline-binary "$BASELINE"
python3 tools/benchmark.py nested-single --output-format mixed --jobs 4 --repeat 6 --baseline-binary "$BASELINE"
python3 tools/benchmark.py wide --output-format bin --jobs 4 --repeat 6 --baseline-binary "$BASELINE"
python3 tools/benchmark.py wide-large --output-format mixed --jobs 4 --repeat 6 --baseline-binary "$BASELINE"
python3 tools/benchmark.py million --output-format mixed --jobs 4 --repeat 6 --dry-run --baseline-binary "$BASELINE"
python3 tools/benchmark.py wide-large --output-format mixed --jobs 1 4 8 --baseline-binary "$BASELINE"
```

## 复杂表规模对照

[第二阶段实测](../Archive/2026-12-30-validation.md)包含逐项对照、真实发布和诊断校验。仅 `heavy` 支持 `--heavy-shape 表数 每表行数` 和 `--interleave-ids`。后者将各表 ID 改为 1、N、2、N−1 等交错顺序，保持键集合及外键关系。默认规模和顺序不变。额外负载不并入公开基线。

```bash
python3 tools/benchmark.py heavy --heavy-shape 4 250000 --interleave-ids --heavy-rules all --jobs 4 --repeat 6 --dry-run --baseline-binary "$BASELINE"
python3 tools/benchmark.py heavy --heavy-shape 10 1000000 --interleave-ids --jobs 4 --repeat 4 --verify-json --baseline-binary "$BASELINE"
```

## 分离校验和发布成本

Medium 与 Heavy 使用相同的表数、行数和数据内容。运行以下命令，排除每组首轮，按 `jobs` 和规则组合比较 `trace.stages` 的 `validate_data` 耗时。`--dry-run` 仍执行加载、校验和序列化，跳过正式发布。脚本会检查没有写出正式文件，不能用该模式比较产物摘要。

```bash
python3 tools/benchmark.py medium --dry-run --jobs 4 --repeat 8 > target/medium-dry.jsonl
for rules in index fk sum grouped all; do
  python3 tools/benchmark.py heavy --heavy-rules "$rules" --dry-run --jobs 4 --repeat 8 > "target/heavy-$rules.jsonl"
done
```

`--heavy-rules` 仅用于 Heavy。所有组合都保留各表主键索引。`index` 只保留索引，`fk` 额外加入外键，`sum` 加入整表求和，`grouped` 加入分组求和，默认 `all` 同时启用外键和分组求和。记录中的 `heavy_rules` 标识组合。用 `grouped` 和 `sum` 的差异估算分组增量，不能把各次运行的中位数相加当作阶段总耗时。

```bash
for scenario in medium heavy; do
  python3 tools/benchmark.py "$scenario" --publication-updates 10 --jobs 4 --repeat 6 > "target/$scenario-publish.jsonl"
done
```

`--publication-updates N` 使 Medium、Heavy 或 publication 按三阶段运行。第三轮仅把前 N 张表第一条记录的 amount 从 1 改成 2。N 取 1 到实际表数，不能和 `--dry-run` 同用。记录中的 `publication_updates` 表示第三轮计划更新的表数。修改输入、校验摘要和时间戳均在 CLI 计时之外。使用 `--baseline-binary` 可逐阶段对比两个版本的 JSON 内容。

## 分阶段内存采样

在允许 `ps` 读取子进程 RSS 的 macOS 或 Linux 上，先预热二进制，再运行 `python3 tools/benchmark.py million --jobs 4 --rss-ms 10`。默认关闭采样。每个 `stage_rss` 项记录阶段名、采样数和最大 RSS 字节数。采样按 trace 文件写入时间减去 trace 总时长估算起点。进程启动、写 trace 和采样本身都会产生误差，短阶段可能没有样本，此时最大值为 null。

各阶段的数值反映整个进程在相应时间段的内存，包含此前保留的分配和并发任务。阶段可以重叠，不能相加。用独立的无采样运行比较构建耗时与 wait4 记录的进程峰值。

## Typed ExportView 性能对照

优化前先执行 `cargo build --release --locked`，将二进制复制为 `target/baseline-config-forge`。候选版本使用相同工具链重新构建。在仓库根目录执行以下命令，每个场景按轮次交替运行两个版本，分别使用独立的临时目录。

```bash
for scenario in small regular text medium wide heavy; do
  python3 tools/benchmark.py "$scenario" --baseline-binary target/baseline-config-forge \
    --jobs 4 --repeat 6 > "target/compare-$scenario.jsonl"
done
```

按 `variant` 和 `jobs` 分组，排除首轮预热，分别比较其余轮次的墙钟时间、峰值 RSS、`validate_data` 和 `generate_data_artifacts` 中位数。优先保证常规工程的构建速度。若端到端变慢，应先分阶段排查并重复验证。JSON 数据场景逐文件校验相对路径与 SHA-256，`multi` 和 `errors` 不做跨版本哈希比对。进程峰值包含原始表、解析值和产物等分配，不能作为 Typed ExportView 的独占内存。

普通场景通过后，再按可用内存顺序运行 `million` 和 `large`。单次大规模运行主要用于验证容量和正确性，避免据此设定 CI 耗时门槛。

## 资源规则和展开列表微基准

在相同编译模式、机器和输入下逐项复测，避免与其他构建并发运行。

```bash
cargo test --lib asset::tests::benchmark_asset_rules -- --ignored --nocapture
cargo test --release --lib benchmark_indexed_list_lookup -- --ignored --nocapture
```

- 资源规则在同一 AssetResolver 上执行 5 轮，每轮解析 1,000 个路径，覆盖 allow、deny 和忽略大小写的 stem 规则。记录中位耗时，初始化在计时外，第一轮包含首次编译。
- 列表查询固定 16 个元素，分别加入 32 和 2,048 个无关列。每种宽度测量 10,000 次收集和 10,000 对命中与未命中的存在性查询。
- 两项微基准只测局部调用，不计入普通测试，也不代表 CLI 构建耗时。

### 第九阶段复测

[发布与大表对照](../Archive/2026-12-30-latency.md)记录中位数、发布 P90、RSS、产物和逐轮样本。先准备两个同工具链编译的 Release 二进制。将上版路径写入 shell 变量 `BASE`，本版默认使用 `target/release/config-forge`。测量发布长尾时连续进行四组，分别排除首对预热，保留其余全部慢样本。`finish_artifacts` 已包含 `publication_*` 子项。

```bash
python3 tools/benchmark.py publication --publication-updates 10 --baseline-binary "$BASE" --jobs 4 --repeat 6
python3 tools/benchmark_projects.py --game-config ../GameConfig --game-update --baseline-binary "$BASE"
python3 tools/benchmark.py ten-million --output-format bin --rebuild --baseline-binary "$BASE" --jobs 4 --repeat 6
python3 tools/benchmark.py heavy --heavy-shape 10 1000000 --output-format bin --baseline-binary "$BASE" --jobs 4 --repeat 6
python3 tools/benchmark.py three-million --output-format mixed --baseline-binary "$BASE" --jobs 4 --repeat 6
python3 tools/benchmark.py wide-large --output-format mixed --baseline-binary "$BASE" --jobs 4 --repeat 6
python3 tools/benchmark_projects.py --mixed-xlsx --rows 300000 --rebuild --baseline-binary "$BASE"
python3 tools/benchmark_projects.py --xlsx --rows 200000 --rebuild --baseline-binary "$BASE"
python3 tools/benchmark_projects.py --targets same --rows 50000 --target-update --baseline-binary "$BASE"
python3 tools/benchmark_projects.py --targets split --rows 50000 --target-update --baseline-binary "$BASE"
```

`--mixed-xlsx` 包含简单共享字符串、内联 Unicode、布尔、小数、前导零文本和带缓存公式。与纯整数表分开统计。`--target-update` 复制第二张独立表，在第三轮修改第一张表的嵌套文本。检查两个目标的改动集合、输入投影、时间戳和内容摘要。各版本均需使用同一套脚本。

### 第十阶段复测

[第十阶段实测](../Archive/2026-12-30-rules.md)记录顺序与乱序千万行、发布安装、带结构体外键的增量和整本工作簿复用。沿用上一节的 `BASE` 和候选版本路径，两个版本共用本次脚本。为避免额外的磁盘与 CPU 干扰，分开运行编译、CLI 批次和 Criterion。每个场景执行 6 对，第 0 对预热。发布组连续执行 3 批，按每个版本 15 个正式样本汇总。最终版本的 GameConfig 另追加 6 批，合并 45 对评估 P90，首次、重建和改一格分别统计。

```bash
for rule in fk index grouped sum all; do
  python3 tools/benchmark.py heavy --heavy-shape 10 100000 --heavy-rules "$rule" --output-format bin --jobs 4 --repeat 6 --baseline-binary "$BASE"
done
python3 tools/benchmark.py heavy --heavy-shape 10 100000 --heavy-rules index --interleave-ids --output-format bin --jobs 4 --repeat 6 --baseline-binary "$BASE"
python3 tools/benchmark.py heavy --heavy-shape 10 100000 --interleave-ids --output-format bin --jobs 4 --repeat 6 --baseline-binary "$BASE"
python3 tools/benchmark.py heavy --heavy-shape 10 1000000 --output-format bin --jobs 4 --repeat 6 --baseline-binary "$BASE"
python3 tools/benchmark.py heavy --heavy-shape 10 1000000 --interleave-ids --output-format bin --jobs 4 --repeat 6 --baseline-binary "$BASE"
python3 tools/benchmark_projects.py --targets split --linked --target-update --rows 20000 --baseline-binary "$BASE"
python3 tools/benchmark_projects.py --targets same --linked --target-update --rows 20000 --baseline-binary "$BASE"
python3 tools/benchmark_projects.py --two-sheets --rows 50000 --rebuild --baseline-binary "$BASE"
```

`--linked` 给 Bonus.id 增加对 catalog 的固定引用，覆盖子对象与数组。第三轮修改一张引用表，检查两个目标的更新内容和未改变文件。双工作表组使用同一 XLSX 的两个混合数据页，每页各生成三种产物。按表名和目录校验六份产物及重建时间戳。发布复测沿用上一节普通工程和 GameConfig 参数，分别观察 `publication_apply`、`finish_artifacts` 和墙钟的分位数。独立同步只在部分批次记录，缺失不能解释为未落盘。

### 第十一阶段复测

[第十一阶段实测](../Archive/2026-12-30-encoding.md)比较独立的 Release CLI。下列命令使用第十阶段的 `BASE` 变量约定，候选版本默认为 target/release/config-forge。基线和候选用同一个脚本。第 0 对预热，余下 5 对交换启动顺序。发布单独运行多批，预检与第十阶段对比时将新版的 publication_preflight 与 publication_journal 相加。后者包含 pending 日志写入、同步和改名。

```bash
python3 tools/benchmark.py publication --publication-updates 10 --baseline-binary "$BASE" --jobs 4 --repeat 6
python3 tools/benchmark_projects.py --game-config ../GameConfig --game-update --baseline-binary "$BASE"
python3 tools/benchmark_projects.py --targets split --catalog-update --rows 20000 --baseline-binary "$BASE"
python3 tools/benchmark_projects.py --targets split --linked --target-update --rows 20000 --baseline-binary "$BASE"
python3 tools/benchmark.py deep --output-format json --jobs 4 --repeat 6 --baseline-binary "$BASE"
python3 tools/benchmark.py deep --output-format mixed --jobs 4 --repeat 6 --baseline-binary "$BASE"
python3 tools/benchmark.py deep --output-format bin --jobs 4 --repeat 6 --baseline-binary "$BASE"
python3 tools/benchmark.py deep --output-format messagepack --jobs 4 --repeat 6 --baseline-binary "$BASE"
```

MessagePack 并行写入直接使用 rmp 0.8.15 编码标准容器头。它已由 rmp-serde 1.3.1 引入，锁文件沿用同一版本。该接口允许在行数据之前写入完整数组长度，避免把所有行暂存在内存中。升级时必须对比逐字节输出，并验证超大行的流式回退。

`--catalog-update` 修改目录表中一个非键字段并核对两份目录产物的内容。两张嵌套表的四个产物都应保持内容与时间戳不变。`--target-update` 改动引用方，覆盖另一种失效方向。

Unix 可独立测量受保护路径检查，避免把同步时延计入算法开销。运行 `cargo test --release --locked --lib benchmark_protected_paths -- --ignored --nocapture --test-threads=1`。输出每行按是否覆盖、样本号、原通用分支纳秒、新文件身份分支纳秒排列。相同的 4 线程池依次检查 100 组路径，每组一个正式路径、两个事务临时路径。每次互换运行顺序，去掉第 0 对预热，保留其余 50 对。

## Criterion 微基准

**已实施**　Criterion 只负责进程内的 CPU 测量。下表区分常规回归对照与按需诊断。所有用例都要在计时前核对夹具或输出，完整的用户体验另用 CLI 复测。

| 测量组 | 选择场景 | 实施方式 |
| --- | --- | --- |
| `parsing` | 解析内联对象、列表与混合输入 | 常规对照，4 项 |
| `encoding` | 解析与建表、三种编码、内存哈希 | 常规对照，7 项 |
| `validation`（结果名 `normalized`） | 完整标量与嵌套字段校验 | 专项运行，2 项 |
| `rules` | 乱序索引、分组求和、稀疏和密集外键、组合校验 | 专项运行，5 项 |

自动对照以 [SUITES](../../tools/performance_guard.py) 为准。保留双向配对和独立复测。专项组先积累稳定的同机结果，再决定是否加入自动对照。首要改进是把校验与解析成本分开观察，在新增热路径时补支持真实输入分布的夹具。启用严格模式前检查误报率与额外运行时间。详细门槛见[回归检查](#第十二阶段与回归检查)。

### Criterion 微基准试用

保留 Python 子进程基准作为产品指标。对照需要独立启动 CLI、控制输出目录状态、复核产物与时间戳并采集进程峰值 RSS。首页同时保留首次导出和原目录重建两个口径。

[独立微基准工程](../../tools/microbench/Cargo.toml)使用 Criterion 0.8.2，保留独立锁文件，只开启 cargo_bench_support。主工程的普通编译和测试无需编译 Criterion。通过 [Criterion 的基线与抽样设置](https://docs.rs/criterion/0.8.2/criterion/struct.Criterion.html)进行同机对照。不要把一次显著性检验设为共享 CI 的时间门槛。

```bash
cargo bench --locked --manifest-path tools/microbench/Cargo.toml --bench validation -- --save-baseline before
# 切换待测实现，保持输入、锁文件、工具链和 target 目录相同
cargo bench --locked --manifest-path tools/microbench/Cargo.toml --bench validation -- --baseline before
```

[验证用例](../../tools/microbench/benches/validation.rs)在计时外链接模型、建立数据并执行一次成功检查。分别用 2,048 行整数与 512 行含子结构体和数组的数据调用公开的完整校验入口。每组预热 1 秒、目标测量 2 秒、30 个样本。这里不经过 CLI 的分批导出捷径。仅将可独立构造、可验证的 CPU 热点纳入微基准，端到端收益仍用上面的 CLI 对照确认。

[规则组](../../tools/microbench/benches/rules.rs)通过公开的目标校验 API 分别测量乱序主键、分组求和、密集和稀疏外键以及组合规则。每表 16,384 行，有外键的场景包含 4 张表。复用局部 4 线程池，先检查结果无诊断，再以固定迭代采样模式测 30 个样本。夹具创建、模型链接、建池、序列化和文件系统不计时。此入口仍做完整解析，整数位图读取已解析数字，求和读取已解析标量。分批导出使用原始单元格的路径需参考上面的 CLI 数据。

```bash
cargo bench --locked --manifest-path tools/microbench/Cargo.toml --bench rules -- --save-baseline before
cargo bench --locked --manifest-path tools/microbench/Cargo.toml --bench rules -- --baseline before
```

若基线版本尚无规则组，在隔离的基线副本中放入同一份 tools/microbench。对照时使用同一 CARGO_TARGET_DIR，核对两次实际编译的主库源码路径。计时只作回归排查，仍需验证正常输入、失败诊断和落盘结果。

[生成微基准](../../tools/microbench/benches/encoding.rs)复用 4 线程池和 8,192 条嵌套记录，分别计量解析、JSON、bin、MessagePack 和独立的 1 MiB SHA-256。编码使用正式生成器和 DryRun 计数流，计时包含建流与结束，不包含落盘和输入解析。只在独立工程中启用 `bench-internals`，普通构建无此入口。验证串并行输出长度后再采样，完整字节和发布行为另用 CLI 验证。旧版本缺少入口时仅复制基准工程、Cargo 特性和 bench_encode 适配函数，不替换被测实现。

```bash
cargo bench --locked --manifest-path tools/microbench/Cargo.toml --bench encoding -- --save-baseline before
cargo bench --locked --manifest-path tools/microbench/Cargo.toml --bench encoding -- --baseline before
```

### 第十二阶段与回归检查

[实测与限制](../Archive/2026-12-30-parsing.md) · [自动化脚本](../../tools/performance_guard.py) · [GitHub Actions](../../.github/workflows/performance.yml)

在 macOS、Linux 或 Windows 上准备两个源码目录，以候选版本的脚本为准。以下命令假设相邻的 ConfigForge-before 是基线源码，输出目录尚不存在。也可对 main 的相关 PR 自动运行，或在 Actions 中指定基线提交。CI 请求保留原始记录和 report.json 60 天。两版必须兼容当前基准接口、锁文件和 CLI 参数。比较时保持相同硬件、线程数和本机负载，避免在同机同时跑其他构建。

```bash
python3 tools/performance_guard.py ../ConfigForge-before target/performance/run-01
python3 -m unittest discover -s tools -p 'test_*.py'
```

- 两版使用相同的微基准工程和 Cargo.lock，分别指向被测库。先编译再计时，分别保存可执行文件。CLI 依源码目录分隔 Cargo 目标目录，避免同名可执行文件被另一版覆盖。
- [解析组](../../tools/microbench/benches/parsing.rs)以 2,048 行内联 JSON 分别测 2 个和 16 个叶对象、64 个整数和混合数组。复用 4 线程池，计时包含按目标解析与释放。原有 encoding 组同步执行，覆盖嵌套对象、三种编码和内存哈希。
- 两组均先旧后新、先新后旧各一次。每例预热 1 秒，测量目标 2 秒，固定迭代模式 30 个样本。反向对照先将变化区间转成相同分母。两轮均值都慢 10% 以上，且两轮 95% 置信区间下界均大于零时触发该用例的双向复测。加 `--strict` 仅在同一 CPU 用例复测仍达到该标准时返回 1。阈值是初始预警策略，仍需同机复核。
- CLI 组使用 4 线程。双目标结构文档、目录表非键字段更新、备用索引更新、深层三格式导出和 100 表更新 32 表分别跑 6 对，先后顺序交替，第 0 对只预热。墙钟或峰值 RSS 中位数上升超过 20% 且 5 对中至少 4 对上升时告警。按工程复测一次，同一阶段和指标再次触发才列入持续告警。以上合成 CLI 工程的性能告警不阻断。样本缺失、可执行文件摘要或并行度不符、构建失败或产物差异会直接失败。
- PR 检查只提供当次同机对照。工具链或夹具升级时应保留新旧两轮原始结果，不能直接跨机器比较绝对值。单独查看发布长尾时追加多批样本，分开查看整体发布、安装与端到端时间。

单项复测沿用上文的 BASE 约定。覆盖安装计时在相同目录中交换串行和并行顺序，复用 32 个 64 KiB 文件和一份清单，每轮验证新文件和备份并还原夹具。计时不含准备、同步与清理。

```bash
cargo test --release --locked --lib benchmark_replacement_install -- --ignored --nocapture --test-threads=1
python3 tools/benchmark_projects.py --targets split --secondary-update --rows 20000 --baseline-binary "$BASE"
python3 tools/benchmark.py publication --publication-updates 32 --baseline-binary "$BASE" --jobs 4 --repeat 6
cargo bench --locked --manifest-path tools/microbench/Cargo.toml --bench parsing
```

### 第十三阶段复测与历史对照

[实测与逐项对照](../Archive/2026-12-30-publication-sync.md) · [摘要实现](../../tools/performance_summary.py)

```bash
python3 tools/performance_guard.py ../ConfigForge-before target/performance/run-02 --history target/performance --recheck encoding/json
cargo test --release --locked --lib benchmark_incremental_costs -- --ignored --nocapture --test-threads=1
```

- `--recheck` 可重复指定需额外双向复测的 CPU 用例。初测与复测分别保存在输出目录和 recheck 子目录，report.json 中的 unconfirmed 标记仅触发一次的指标。正确性失败直接中止。
- CI 将 summary.md 写入任务摘要。CPU 变化取两种顺序的相对变化均值，CLI 最大值超过本组中位数三倍时标星。可选的 `--history` 读取其直接子目录内的 report.json，排除当前目录，按修改时间取最近五次系统、架构、逻辑核数、rustc、夹具指纹及基线 CLI 摘要一致的初测变化中位数。历史仅供参考，相同字段不能保证硬件相同。只有定时任务自动恢复历史。
- 100 个路径和 100 项清单的独立对照交替执行 51 对，第 0 对预热。发布准备对比按样本累加 write、sync、prepare 子阶段，旧路径未拆出的时间已经包含在 prepare 中。克隆路径需另计 clone，分析前先核对实际出现的步骤。

### 第十四阶段真实项目与文档回归

[实测报告](../Archive/2026-12-30-document-reuse.md) · [逐轮记录](../Archive/2026-12-30-document-reuse.json)

```bash
python3 tools/performance_guard.py ../ConfigForge-before target/performance/run-03 --game-config ../GameConfig
python3 tools/benchmark_projects.py --game-config ../GameConfig --game-update --cross-second --stable-docs --baseline-binary "$BASE"
python3 tools/benchmark_projects.py --docs --cross-second --stable-docs --baseline-binary "$BASE"
cargo test --release --locked --lib benchmark_fresh_cleanup -- --ignored --nocapture --test-threads=1
```

- 合成双目标 HTML 项目默认随 CI 运行。真实工程由本地 `--game-config` 选择，仅复制 ConfigForge.toml、Meta 和 Data。两版必须兼容所选工程与脚本中的 Items.xlsm 修改位置。历史比对额外匹配输入文件名和内容摘要。不要把真实工程直接放进公开 CI。
- `--cross-second` 在首次发布完成后等待进入下一秒，等待不计入构建时间。去掉此参数可测立即重建。两版跨项目比较只忽略规定位置的两处时间。另按原始 SHA-256 和纳秒修改时间统计索引重写次数，`--stable-docs` 要求候选版重建和数据修改均不改写文档。内容、文件集、其他文件时间、更新目标和目标数据仍独立校验。
- report.json 与任务摘要列出正式样本的事务日志数、索引重写数、准备和清理中位数与最大值。没有该步骤时耗时计零。任一 CLI 最大值大于本组中位数三倍时，自动复测该工程一次，仅凭长尾不触发持续回归判定。小样本的最大值不作为稳定 P90，正式验收应合并多批并分开报告跨秒与立即重建。
- 独立清理计时使用 93 条无预期备份的记录和真实 committed 日志，在同目录交替执行 51 对，样本 0 预热。路径构造和删除日志在计时内，准备夹具与检查结果在计时外。

### 第十五阶段真实工程门禁

[对照报告](../Archive/2026-12-30-batched-publication.md) · [比较和判定](../../tools/performance_guard.py)

```bash
python3 tools/performance_guard.py ../ConfigForge-before target/performance/run-04 \
  --game-config ../GameConfig --strict-game --recheck encoding/resolve --recheck encoding/resolve_varied
```

- 本地传入 `--game-config` 时，另测首次构建、跨秒零变更重建和修改一个客户端字段。每轮预热 1 对，正式交替 10 对，各阶段独立判定。内容、修改时间、输入摘要和二进制身份按前文检查。候选每次必须有一个完成发布阶段。首次、重建、更新的事务日志次数依次为 1、0、1。正确性失败立即退出。
- 墙钟或峰值 RSS 中位数上升超过 10% 且至少 8 对变差时告警。墙钟 P90 取排序第 9 个值，上升超过 25% 且至少 6 对变慢时单独告警。任一告警或极端波动触发整组复测。只有同一阶段的同一指标两次告警才确认。初始阈值用于同机筛查，慢样本仍需结合日志分析。
- `--strict-game` 要求提供工程，确认回退时返回 1。省略时仍记录告警。它与仅约束 CPU 的 `--strict` 可分别或同时启用。公开 CI 不拉取业务工程。
- 每个样本先累加各批次的写入、同步和复核耗时。摘要中只有每个样本均有独立同步计时时才展示该组同步 P90。准备阶段包括同步，不能重复相加。
- Criterion 的 `encoding/resolve` 保留连续重复的嵌套 JSON，`encoding/resolve_varied` 逐行改变嵌套 id。两者均解析和释放 8,192 行。解析组的 4 个原有用例也有重复值，解释结果时应同时查看变化输入。

## 分平台真实项目基线

在同一台机器、磁盘和虚拟机配置上重复运行。将旧版和候选版的 release 可执行文件以及只读输入目录传给同一份脚本。每轮热身 1 对，再交替运行 10 对，等待跨秒的时间不计入 CLI。每轮保存到不同文件。

```sh
for n in 1 2
do
  python3 tools/benchmark_projects.py --baseline-binary "$OLD" --binary "$NEW" \
    --game-config "$GAME" --game-update --cross-second --stable-docs \
    --repeat 11 --jobs 4 > "game-$n.jsonl" || exit 1
done
python3 tools/performance_baseline.py --runner "$RUNNER" game-1.jsonl game-2.jsonl > reference.json
```

单平台报告和按 runner 索引的多平台归档均校验环境、摘要及三阶段指标。每轮扣除预热后有十份样本，耗时与峰值必须为有限正数，P90 不低于中位数。不可混用两种布局。

后续使用新的日志，在最后一条命令中加 `--reference reference.json`，输出另存。可指定[第十九阶段的 macOS 和 Windows 基线](../Archive/2026-12-30-paired-publication.json)。[第十八阶段的三平台基线](../Archive/2026-12-30-platform-publication.json)使用旧测量脚本，不能直接与新版日志混用。两份归档中的 `macos-arm64-apfs`、`parallels-arm64-ntfs`、`vfkit-arm64-ext4` 仅标识本次测试环境。迁移机器或存储、更换虚拟机配置时请另取标识。工具核对系统、发行版本、架构、核心数、时钟、内存口径、脚本摘要、工程输入和各阶段产物。每轮用同一对不同的二进制，跨版本允许更换二进制。脚本或工程变化时需重新校准。

`batches` 保留每轮旧版与候选的中位数、P90 和告警。检查多峰分布时应先看分轮数据。同机配对的 `baseline_metrics` 和 `metrics` 分别汇总预热后的旧版与候选样本。首次、零变更和单字段修改分别判断，只有候选的中位数与 P90 都严格降低，`faster_on_both` 的对应项才为 true。另需检查两版峰值内存。没有触发回归告警也可能没有达到提速目标。

`ratios` 是当前候选除以历史候选的墙钟中位数、P90 和峰值内存中位数之比，仅辅助观察。正式判定仍用同机配对与独立复测。Linux 的直接子进程 wait4 可能包含 exec 前的启动器峰值。各阶段读数相同或明显偏高时，另跑一组用轻量的 `/usr/bin/time -v` 包裹 CLI，读取 Maximum resident set size（KiB），单列这组内存，保留原计时。微秒表中 Diff 包含 Inputs、Inspect 和 Records，分别用于定位输入准备、文件检查和清单整理。

## 跨平台与长期趋势

[第十九阶段中位数与 P90 联合验收](../Archive/2026-12-30-paired-publication.md) · [第十八阶段三平台对照](../Archive/2026-12-30-platform-publication.md) · [第十七阶段实测与平台校准](../Archive/2026-12-30-fragment-publication.md) · [第十六阶段测量](../Archive/2026-12-30-workbook-reuse.md) · [比较工具](../../tools/performance_guard.py) · [历史摘要](../../tools/performance_summary.py)

- CLI trace 先按整数微秒累计同名步骤，再转换到毫秒。基线和候选均需提供整数微秒 trace，只有毫秒记录的历史数据留在归档中。阶段摘要列出样本数和微秒中位数 / P90，缺失与零用时分开。读取行属于共享加载，发布子项属于完成阶段。端到端计时继续从启动子进程到回收，包含 CLI 启动与退出。RSS 的阶段定位依赖 trace 写入时间和采样间隔，不能推断微秒级内存峰值。
- 实测前核对输入摘要、每个阶段的产物摘要及工作线程数。文件路径按区分大小写的路径分量排序，在 Windows 和 Unix 上使用同一顺序。只复制配置和输入文件的内容，避免将原文件的只读属性带到要修改的副本。虚拟机在本地临时盘完成计时，不用共享目录做输出。分平台记录基线、候选、计时器、架构和内存指标。两轮样本只用于校准本机，不据此调整其他运行器的阈值。
- 手动运行和每周二、五 UTC 03:17 的定时任务使用 Ubuntu 24.04、macOS 15、Windows 2025。PR 继续在 Ubuntu 检查。定时任务将默认分支当前提交与第一父提交配对。每个平台单独归档，只有定时任务读写平台与架构隔离的缓存，保留最近 30 份 report.json。缓存可能被清退。私有 GameConfig 仍只在持有工程的环境中测试。
- Unix 从 wait4 读取进程峰值，macOS 直接用字节，Linux 从 KiB 换算。Windows 在进程退出、句柄关闭前通过 K32GetProcessMemoryInfo 读取峰值工作集，I/O 块计数为 null，阶段采样仅支持 Unix。Windows 运行基准请启用 UTF-8 模式并使用 .exe 文件。只在同一平台内比较。
- 当前和历史报告均验证环境、夹具与二进制摘要、真实工程身份、正反向样本、单位和比值。重复键、非有限值或损坏记录会报错并标出历史文件路径。结构合法但环境不同的记录不参与比较。
- 使用 `--history` 时，原有变化率依然要求基线相同。另在 trend.json 和任务摘要中按相同环境及夹具筛选候选绝对值，可跨基线。最近一次和本次分别与再往前 3 至 5 次的中位数比较。两次都超过阈值时提示持续增加。CPU 与真实工程中位数阈值为 10%，其余 CLI 中位数为 20%，真实工程 P90 为 25%。历史提示独立于当次配对复测门禁，不改变退出码。更换平台、编译器、夹具、真实工程输入后需要积累新历史。相同环境字段仍可能来自不同主机。
- 新增 `encoding/resolve_distinct` 让 8,192 行里的嵌套对象、结构体列表和整数列表都变化。结合 `resolve`、`resolve_varied` 判断收益是否只来自重复输入。下面的命令同时检查三种输入和真实工程。每次使用新输出子目录。

```bash
python3 tools/performance_guard.py ../ConfigForge-before target/performance/run-05 \
  --game-config ../GameConfig --strict-game --strict --history target/performance \
  --recheck encoding/resolve --recheck encoding/resolve_varied --recheck encoding/resolve_distinct
```

## Rust 运行时索引基准

在 macOS 或 Linux 上准备 Python 3 和 rustc，单独运行下列测试。默认全量测试跳过该性能用例。

```bash
cargo test --lib million_row_index_profile -- --ignored --nocapture
```

[测试程序](../../src/generator/rust/storage_tests.rs)生成真实 Rust 仓库代码并用 `rustc -O --edition=2021` 编译。在独立进程中为每个场景运行五次，逐列输出中位数。每张表有一百万行，每行四个 i64 字段。build_us 只统计从已解码行调用 from_rows 构建仓库的耗时，不含文件读取、解码和生成输入。query_us 是整批查询微秒数。peak_rss_bytes 来自 wait4，包含输入行、索引和进程本身，排除编译器。按查询类别核对结果校验和，耗时不设 CI 阈值。

| 场景 | 数据和查询 |
|---|---|
| hashing / dense | 连续整数 ID，按固定步长做一百万次精确查询 |
| linear / prefix | 1,000 个组，每组 1,000 行，权重 1 到 7 循环，使用相同的 20,000 个确定性票号做单抽 |
| shared / separate | 两个前缀和索引，分别用相同键列或等值的不同键列构建。核对第二个索引的总权重，再用第一个索引执行同一批单抽 |

同一机器上比较同类场景。前缀和应结合查询次数、额外建表时间和内存预算评估。共享收益以 shared 和 separate 的差异衡量。不要用连续整数的结果推断稀疏键表现。

The public report requires `heavy_rules` set to `all` on every heavy sample. Other workloads must omit it. Regenerate incomplete samples before aggregation.

公开样本必须使用 benchmark.py 默认测量字段，只有 heavy 提供 heavy_rules=all。汇总拒绝额外字段、重复的非分批阶段和缺少成功阶段的记录，包括显式传入 interleave_ids=0 的记录。

公开样本要求输入和产物字节数均为正。普通组每表一个 JSON，multi 每表三份数据，另有 Rust 和 TypeScript 各一份。采集与汇总均拒绝重复 JSON 键、重复的非分批阶段以及超出总耗时的微秒区间。公开组各阶段必须成功。
publication_write、publication_sync 和 publication_prepare 可按批次出现多次，保留原始区间，不参与单阶段汇总。

公开报告按 bench 目标验证完整阶段顺序和运行参数。单线程使用 serial，多线程的 jobs 必须与样本一致。发布批次只允许按 write、sync、prepare 三步完整重复。原始 Trace 保留可选字符串 detail，失败实验可记录 failed，但不能收入成功基线。

父阶段包含子阶段耗时。串行 Trace 的同级阶段按时间顺序执行，允许前后边界相接。并行构建可重叠计算，但发布批次与最终收尾仍按顺序执行。阶段区间必须落在总耗时内。

公开工作簿采样与常规报告共用完整 Trace 校验。每组 24 个样本必须具有正耗时、有效峰值内存和一致的构建标识。Criterion 必须完整覆盖 collect_benchmarks.py 中登记的 18 个用例。增删基准时同步更新登记表与公开样本，缺项或未知项均拒绝发布。每项的 30 对采样要求耗时为正、迭代次数为正整数。

公开工作簿报告严格核对 benchmark_projects.py 的输出字段。每个变体包含六组配对样本，new 的 iteration 为 0，rebuild 为 1。缺失、多余或不一致的字段均拒绝。

自动对照也验证迭代序号，单轮与 new 为 0，rebuild 或 unchanged 为 1，updated 为 2。GameConfig 另核对环境、夹具和输入摘要、跨秒标记及文档重写次数。公开 Criterion 接受 Flat、Linear，自动对照只用 Flat。每组要求 30 对正有限用时和正整数迭代次数，拒绝重复键。

Paired references require both timings for every phase of each run, with positive medians no greater than P90. Alerts must name measured series. The joint speed flag is checked against both aggregate timings.

Paired timing alerts must be consistent with the median and P90 thresholds. An archived pair does not retain individual win counts or per-run peak memory, so those checks require the raw measurements.
