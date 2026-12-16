# CLI 构建性能基线

在 macOS 或 Linux 上使用 Python 3.9+ 运行 [benchmark.py](../../tools/benchmark.py)。脚本只使用标准库，按场景在临时目录生成确定性的 TOML 与 CSV。每次采样都启动独立 CLI 进程，结束后移除临时工程。先验证场景，再测量正式规模。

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
| medium | 100 × 1,000 | 常规 CSV 导出 |
| large | 200 × 10,000 | 多表调度与内存 |
| wide | 1 × 1,000 | 每行 500 个整数字段 |
| million | 1 × 1,000,000 | 单表序列化与内存 |
| heavy | 100 × 1,000 | 主键、99 个引用同一索引的 FK、每表 10 组 sum |
| errors | 1 × 10,000 | 每行一条 range 错误，检查失败退出、JSON 报告 issue 数和无正式产物 |
| multi | 100 × 1,000 | JSON、bin、MessagePack、Rust、TypeScript |
| unchanged | 100 × 1,000 | 同目录连续构建两次，iteration 0 为首次，1 为无变更 |
| publication | 100 × 1,000 | 依次首次发布、无改动重建、每表修改一个值后重新发布 |

`publication` 的 `phase` 依次为 `new`、`unchanged`、`updated`。比较同一 phase 和 jobs 下 `trace.stages` 中 `finish_artifacts` 的 `duration_ms` 中位数，并对照总耗时。脚本在计时结束后校验无变更文件的摘要和修改时间，检查更新轮每个文件的内容均已改变，并记录按相对路径排序的摘要集合指纹 `artifacts_sha256`，便于对比不同版本。

默认三列整数并导出 JSON。`--smoke` 缩小到最多两表、每表 20 行。large、million 建议在有足够内存的独立机器上单独运行。errors 以独立单元格错误衡量报告成本，避免旧版 sum 造成平方级资源消耗。

每行 JSON 记录 CLI 墙钟秒数、子进程峰值 RSS 字节数、完整 BuildTrace（阶段毫秒数可能重叠）、正式产物数量与总字节数、报告及 stderr 字节数。输入大小包含工程配置与 CSV。产物大小为构建后存量，无变更时仍包含已有文件。input_blocks 和 output_blocks 来自 wait4 的系统 I/O 计数，受缓存和平台支持影响，零值不能证明没有读写。需要物理读写字节时另用平台 I/O profiler。

比较时固定机器、工具链与电源模式，记录 Git revision、脚本版本和硬件信息，核对记录中的二进制 SHA-256、平台与规模。默认每轮依次使用 --serial 和 --jobs 4，另可用 --jobs 4 1 反向复测。生成输入、编译和清理不计时，文件系统缓存未清空。每组先预热，再按场景、jobs、iteration 分别取多次样本中位数，串行耗时除以并行耗时得到加速比。对比两个版本可通过 `--binary` 指定不同构建。单目标的 `run_exporters` 包含 [分支准备和数据处理子阶段](../Design/06-export-cli.md)，`finish_artifacts` 单独记录发布耗时。保留原始 JSONL 供阶段对比，避免将单次测量用作 CI 门槛。
