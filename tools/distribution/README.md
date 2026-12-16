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
