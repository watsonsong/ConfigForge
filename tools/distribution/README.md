# ConfigForge standard example

Use the platform package with the same version or development commit. Put its
extracted directory on PATH. From the directory containing this README run

```sh
config-forge --project standard/ConfigForge.toml --target client --dry-run
```

Remove `--dry-run` to generate files under `standard/out/`. The project contains
Meta definitions, data, localization files and sample assets. No Rust checkout
is required.

将同版本平台包解压，把可执行文件所在目录加入 PATH。在本说明所在目录运行上面的命令。
去掉 `--dry-run` 可将产物写入 `standard/out/`。示例无需源码仓库。

## Validator showcase / 校验器示例

Open the extracted folder containing this README in a Taplo-enabled editor.
The bundled `.taplo.toml` uses the local `schemas/` directory. Run the showcase
to validate event schedules, rank rewards, talent prerequisites and prize pools.

在支持 Taplo 的编辑器中打开本说明所在目录，即可使用随包的离线 Schema。
以下命令校验全部内置规则的示例。去掉 `--dry-run` 后打开
`standard/out/showcase/reports/validation.html` 查看报告。

```sh
config-forge --project standard/Validators.toml --target showcase --dry-run
```

## Index walkthrough / 索引示例

```sh
config-forge --project standard/ConfigForge.toml --target schema_docs --dry-run
```

Remove `--dry-run` to write Markdown and HTML table pages. Compare
`standard/out/schema_docs/loot_pools.md` and
`standard/out/schema_docs_html/loot_pools.html`. Both show the weighted
pool, reward group exclusion and level interval. The matching platform
package contains `Documentation/Design/html/index.html` with offline labs 7–14.

去掉 `--dry-run` 后对照上述两份掉落表文档。查看 by_family 的互斥组和
by_eligible 的区间端点，再打开同版本平台包中的离线教程第 7～14 课。
示例包只需安装同版本 CLI。Cookbook 中的 Cargo 测试命令在源码仓库运行。
