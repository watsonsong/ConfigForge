# Go 后端验证记录

[产品范围](../Design/README.md#go-后端) · [接口与限制](../Implementation/09n-codegen-go-backend.md) · [用户手册](../Manual/runtime-integration.md#go) · [初始计划](../Archive/2026-12-30-go-plan.md)

| 阶段 | 本地结果及复现入口 |
| --- | --- |
| P0–P1 | macOS ARM64 使用 Go 1.26.12、1.27.5。独立模块、仅代码任务和非法包名通过 [Rust 集成测试](../../tests/go_runtime_compliance.rs)。 |
| P2–P5 | client 三格式、server 两格式通过[同一消费者](../../tools/distribution/cases/go_check.go)。覆盖复合查询、片段、列表外键、宽整数、混用目标和价格修改后复用原可执行文件。 |
| P6 | 通过双端业务负载、并发检测及大表回归。见[复现方法](test-ci-matrix.md#go-业务负载与长稳验证)。 |
| P7 | 使用 release CLI、示例和同版独立 Runtime ZIP，在干净目录验证 SHA256SUMS、编译、初始查询与改价后复用原程序。混用目标、Runtime 版本错误与缺件均被拒绝。 |
| P8 | [修复后的 Actions 矩阵](https://github.com/watsonsong/ConfigForge/actions/runs/52755423152)覆盖 Ubuntu 24.04、Windows 和 macOS 26，每个平台均使用 Go 1.26.12 和 1.27.5。首次未获分配执行器的 macOS 任务重试成功。 |

## 2026-12-30 验收边界

工作流以公开基线 997a8da 和 Go 相关变更组成隔离分支。修复后验证提交 f316e34，生成器与 Runtime 和本地 ae41a24 一致。Linux 在完整标准工程中额外生成 10 万条物品，验证全部 10 个目标、格式和加载方式组合。发布版附件在 macOS ARM64 本地演练，未发布正式版本。

[共享负例](../../tests/fixtures/go/reader_test.go)覆盖 JSON 和 MessagePack 的 11 项。CFGB v1 无扩展标记，显式跳过 binary_ext_unsupported。支持边界为同版源码模块、单个包和有限 MessagePack。

## 大表修复

使用旧版 CLI 与 Runtime，增加 10 万条带堆叠片段的材料后，client JSON、client MessagePack 和 server MessagePack 均在 items 报 CF_RT_DECODE。单整数微基准无法复现。修复后按行及列表元素单独计数，命名格式另设结构预算。超过上限仍然拒绝。索引从复制整行改为保存行号，读取分组时才构造返回切片，保留未命中、重复键失败和结果隔离行为。

## 性能与长稳结果

Apple M5 Pro、macOS ARM64、Go 1.27.5、GOMAXPROCS=4。标准工程额外增加 10 万条材料，完整加载包含文件读取、解码和建索引，未清空系统文件缓存。各组合预热后测 21 次。RSS 为独立进程峰值，包含 Go 运行时。

| 目标 | 格式 | 全量加载 P50 / P90（ms） | 峰值 RSS（MiB） |
| --- | --- | ---: | ---: |
| client | bin | 23.28 / 25.86 | 49.00 |
| client | JSON | 165.04 / 176.90 | 176.20 |
| client | MessagePack | 85.11 / 92.55 | 148.19 |
| server | bin | 20.45 / 20.71 | 41.28 |
| server | MessagePack | 75.89 / 100.39 | 134.88 |

另用相同的二进制输入交替运行修复前后版本，四轮各测七次，取各轮中位数的中位数。client 加载从 53.83 降至 24.52 ms，单次累计分配从 195.44 降至 43.67 MiB。server 从 40.95 降至 19.66 ms，累计分配从 140.78 降至 33.34 MiB。该对照独立于上表。

标准工程额外增加 1 万条材料，开启竞争检测运行 30 分钟，完成 10,095 轮。每轮验证全量加载和 16 个并发读者共享的延迟加载，五轮覆盖双端全部支持格式。未报告竞争或校验失败。预热后释放数据并强制 GC，采样时堆占用为 222–243 KiB，剩余 1 个 goroutine。

Go 1.27.5 在 [macOS Intel](https://github.com/watsonsong/ConfigForge/actions/runs/52758282405) 和 [macOS ARM64](https://github.com/watsonsong/ConfigForge/actions/runs/52757579665) 的追加验收均通过，包含竞争检测、模糊测试冒烟和双端 10 万条增量加载。

## 竞争检测版 RSS 复查

Go 1.27.5 darwin/arm64 的竞争检测器使用 LLVM 51bfeff0。每轮创建 16 个短命 goroutine 时，即使移除所有配置访问，执行 6 万轮空任务后当前 RSS 仍达到 323 MiB。复用 16 个读者后为 29 MiB。普通版逐轮创建约 9 MiB。该版本的 [Go 检测入口](https://github.com/llvm/llvm-project/blob/51bfeff0e4b0757ff773da6882f4d538996c9b04/compiler-rt/lib/tsan/go/tsan_go.cpp#L207-L216)为 goroutine 创建检测上下文，[默认注册表](https://github.com/llvm/llvm-project/blob/51bfeff0e4b0757ff773da6882f4d538996c9b04/compiler-rt/lib/sanitizer_common/sanitizer_thread_registry.cpp#L95-L102)保留退出记录。活跃 goroutine 数和 Go 堆无法反映这部分占用。

[长稳驱动](test-ci-matrix.md#go-业务负载与长稳验证)已改为复用读者，按轮等待全部读者完成，结束时关闭并等待退出。标准工程加 1 万条材料复测 30 分钟，完成 10,145 轮，当前 RSS 采样最高 143.20 MiB，结束时 121.12 MiB，GC 后堆 163.30 KiB，剩余 1 个 goroutine。未报告竞争或查询错误。该修复只涉及测试工具，应用持续创建短命 goroutine 时仍可能在竞争检测版观察到同类增长。
