# 客户端与服务端接入

## 选择一套可配对的产物

从[标准工程](../../tests/fixtures/standard_project/ConfigForge.toml)选一个包含代码与数据的目标，先验证读取，再定制类型映射。

| 目标 | 数据 | 代码与接入入口 |
| --- | --- | --- |
| `client` | `out/client_data/` 下的 JSON、MessagePack 或 bin | `out/client_code/` 下选择对应语言，参考 [TypeScript](../../tests/fixtures/standard_project/harness/typescript/)、[C++](../../tests/fixtures/standard_project/harness/cpp/) 或 [Rust](../../tests/fixtures/standard_project/harness/rust/) |
| `server` | MessagePack 或 bin | 使用同一目标的 Rust 代码和 [Rust reader](../../runtime/rust/) |
| `client_unity`、`server_dotnet` | 只生成代码，需另配数据 | 核对数据目标的 Meta、可见字段、标签和类型，再按 [C# 约定](../Implementation/09k-codegen-csharp-backend.md)接入 |
| `client` 的 Lua 任务 | 已嵌入 Lua 文件 | 从 [Lua 示例](../../tests/fixtures/standard_project/harness/lua/)加载入口和各表 |

## 验证加载

以下命令在仓库根运行。第一条预检工具链，第二条预览两个目标。确认输出目录后，去掉 `--dry-run` 才会写出文件。

```bash
cargo run -- doctor --project tests/fixtures/standard_project/ConfigForge.toml --target client
cargo run -- --project tests/fixtures/standard_project/ConfigForge.toml --target client --target server --dry-run
```

1. 按[后端能力矩阵](../Implementation/09-codegen-module-detail-design.md#941-codegen-backend-capability-matrix)确认生成器支持的接口和加载方式。引擎数学类型见[类型映射](../Design/13-engine-mappings.md)。
2. 对使用 reader 的后端，为生成代码请求的表打开同一版本的数据，按文件格式选择[适配器](../Implementation/09e-codegen-runtime-adapters.md)。文件路径和 reader 契约见[加载接口](../Implementation/09a-codegen-runtime-reader-contract.md)。切换数据格式后检查读取器和目录一起切换。
3. 用一条已知记录验证主索引查询，再检查一个外键和一个被过滤字段。使用延迟加载时，还要验证首次读取和缓存命中。若 bin 报 schema revision 不匹配，先重新配对同次构建的代码与数据，再查[二进制格式](../Implementation/13-runtime-binary-format-detail-design.md)。
4. 完整示例见[标准工程运行脚本](../../tests/fixtures/standard_project/harness/run.sh)。运行前查看[工具链要求](../Tech/development-environment.md)与[各语言测试矩阵](../Tech/test-ci-matrix.md)，确认所需语言实际执行了测试。

标准 C++ 测试跳过或译文断言失败时，见[依赖缓存和 gettext 环境排查](../Tech/ci-troubleshooting.md#c-生成代码测试的-gettext-语言环境)。
