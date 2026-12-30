# 09n. Go 后端

[产品范围](../Design/README.md#go-后端) · [排期和验收](../Tech/go-plan.md) · [新增语言步骤](09h-codegen-generator-api-and-tests.md) · [Reader 1.0](09a-codegen-runtime-reader-contract.md)

[生成器](../../src/generator/go.rs)复用目标投影、CodeModel 和每表 revision。[Runtime](../../runtime/go/) 采用单个纯 Go 模块，文件 loader 负责打开数据，生成的字段解析函数使用共享 Value 游标。与早期方案相比，三种格式共用一个包，切换数据格式无需调整 import。

## 从导出到读取

在已有表声明的项目中增加以下目标。代码、数据与 Runtime 分目录放置。Go 包名使用已有的 `module_name`，Go 模块导入路径由独立的 Runtime 模块声明。

```toml
[[targets]]
name = "go_server"
tags = ["server"]

[[targets.exports]]
type = "go"
output = "app/gamecfg"
module_name = "gamecfg"
file_name = "config_gen"

[[targets.exports]]
type = "json"
output = "app/data/json"

[[targets.exports]]
type = "bin"
output = "app/data/binary"

[[targets.exports]]
type = "messagepack"
output = "app/data/msgpack"
```

生成 `app/gamecfg/config_gen.go`。示例以 `app` 为主模块根目录，`gamecfg` 是生成包，`forge` 是 Runtime 包。下列函数假设调用方已经导入这两个包和标准库 `io/fs`。更换格式时替换 Format 及数据目录。

```go
func itemPrice(root fs.FS, id int64) (int64, bool, error) {
    data, err := gamecfg.Load(forge.Files{Root: root, Format: "json"})
    if err != nil {
        return 0, false, err
    }
    item, ok := data.Items().ByID(id)
    if !ok {
        return 0, false, nil
    }
    return item.Price(), true, nil
}
```

调用方传入指向某一格式目录的文件系统。示例验证读到价格 0、主键不存在和文件损坏三个分支互不混淆。全量加载失败返回空实例和错误，调用方仅在成功后替换当前实例。

## 实现与限制

- CLI 的 `go` 任务只读取 Meta，默认生成 gamecfg 包的 config_gen.go。导出目录由 output 决定，模块声明由调用方维护。Go 代码由 ArtifactSink 写入。访问器使用导出名，ID 采用大写。引擎映射、翻译回调和自定义命名不在首版范围。
- [Loader](../../runtime/go/reader.go) 的 Open 接收逻辑表名，返回文件字节、格式和错误。自定义 loader 需要支持并发打开。Files 适配 fs.FS，支持 os.DirFS 和 embed.FS。单文件上限 128 MiB，集合和列表合计最多 1,048,576 个元素，命名格式另有 4,194,304 个结构标记和 64 层深度限制。JSON 计算容器起始符、冒号、逗号，MessagePack 计算解包的节点。字段名与结构标记不占用行和列表元素的预算。全部读取后解码，预留原始数据和索引内存。
- JSON 使用 UseNumber，MessagePack 支持[导出器](../../src/generator/messagepack/mod.rs)使用的 map、array、字符串及 float64 子集。集合检查 meta.name 和 rows，单例读取顶层对象。bin 按 [CFGB v1](13-runtime-binary-format-detail-design.md) 校验头、布局、可选位图和尾部。命名格式不提供相同的布局保证。
- 通过 errors.As 提取 *forge.Error 并检查 Code、Kind() 和 Path。业务查询未命中时检查 bool。默认关联方法名为表名加 linked_field，支持指向唯一索引的普通、复合和列表引用。未实现反向缓存和分派型关联。
- 生成代码和模块采用 Reader 1.0，示例在使用外置模块前核对发行版和契约。直接接入由调用方固定同版模块。生成文件不修改 go.mod。

## 类型与访问

| Meta | Go 映射与约束 |
| --- | --- |
| int、int32、uint32 | int64、int32、uint32。bin 走 ZigZag 与 varuint，保留自然 int 的安全整数限制及各自取值范围。 |
| uint、int64、uint64 | uint64、int64、uint64。现有 bin 对这三类写带长度的十进制文本。按符号和位宽解析，不经过 float64 或平台 int。列表、键和关联沿用同一规则。 |
| float、bool、string、text、asset | 有限 float64、bool、UTF-8 string。按契约处理布尔文本，text 保留原文，asset 保留导出引用。 |
| enum、向量、颜色 | 有名类型及带类型前缀的常量，按声明顺序校验枚举。向量、颜色按 Meta 的分量和数值类型生成值结构。 |
| struct、fragment、list、optional | 生成私有字段和只读访问器。可选访问返回 `(T, bool)`，分清缺失、零值和空列表。切片返回副本或只读遍历接口，嵌套值同样不得泄露可写底层存储。 |

集合保留主键、唯一键、复合键和分组精确查询。复合键使用可比较的具名 struct，不拼接字符串。重复唯一键导致加载失败。表只保存一份行数据，唯一索引保存行号，分组索引保存行号序列。查询按行号取值，分组返回独立切片，避免调用方改写索引。分组结果顺序由表的记录顺序决定，按 `preserve_source_order` 提供顺序访问，避免依赖 map 迭代。支持单值、复合及列表正向外键，保留列表顺序。过滤掉的目标不得出现在公开签名中。

高级索引沿用[功能矩阵](../Design/04a-index.md#跨语言索引能力矩阵)的 TypeScript 列。`ordered` 只提供精确查找，`order_by` 和 `weighted` 只提供分组。跳过 interval、inverted、带非空 where 的整个索引和依赖隐藏列的二级索引。隐藏主键时报错。例如标准工程可以生成 `by_rarity`，但不能把 `by_common_price` 生成为没有过滤条件的全量价格查询。

## 并发与生命周期

- `Load` 构建全部表和索引后返回只读实例，不保留 loader。基础关联在查询时使用目标索引，解析行时不递归打开外键目标，避免循环引用导致等待。
- `NewLazy` 只保留 loader，`Items() (*ItemsTable, error)` 等访问器按表加载。`PreloadAll` 按模型顺序执行，首次错误即返回，已成功的表保持有效。关联查询需要另一张表时通过同一访问器进入。
- 同表首次并发请求共享一次进行中的加载。锁内登记本轮结果和完成信号，锁外执行 I/O 和建索引。成功后发布只读表，失败只通知本轮等待者并允许下一次重试。避免用一次性初始化永久缓存首次失败。不同表可并发，约定自定义 loader 支持并发 Open，每次返回独立 cursor。用可控屏障和计数器验证，不依赖 sleep。
- 首版不提供进程内热替换协议、反向关联缓存或全局单例。每个实例绑定同一批数据，按需加载期间保持该目录内容不变，避免把不同批次的表混到一个实例。
