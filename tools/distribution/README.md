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
