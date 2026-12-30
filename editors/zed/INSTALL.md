# ConfigForge CFS for Zed

This prebuilt extension requires no Rust, Node or WASI toolchain. Download
the CLI for your platform from the same Actions run. BUILD.txt records the
build version and commit. To verify the extracted files, run
`shasum -a 256 -c SHA256SUMS` or `sha256sum -c SHA256SUMS` in this directory.

1. If a ConfigForge dev extension is installed, uninstall it in Zed first.
   Quit Zed. Do not copy over an existing development symlink.
2. Copy the entire **configforge** folder into Zed's installed extensions
   directory. Keep extension.toml directly under installed/configforge.
   - macOS: `~/Library/Application Support/Zed/extensions/installed/`
   - Linux: `${XDG_DATA_HOME:-~/.local/share}/zed/extensions/installed/`
   - Windows: `%LOCALAPPDATA%\Zed\extensions\installed\`
3. Put config-forge on PATH or configure the absolute CLI path below.
   Restart Zed, open a trusted project and check that .cfs files show CFS.
   For TOML install Zed's TOML extension if needed. Merge the optional
   TOML/YAML settings only in projects that use ConfigForge.

```json
{
  "lsp": {
    "configforge": {
      "binary": {
        "path": "/absolute/path/to/config-forge",
        "arguments": ["lsp", "--stdio"]
      }
    }
  },
  "languages": {
    "TOML": { "language_servers": ["configforge", "..."] },
    "YAML": { "language_servers": ["configforge", "..."] }
  }
}
```

Merge tasks.json into .zed/tasks.json and adjust the project file, target
and executable. The validation task uses --dry-run. The build task writes
output files. Tasks use PATH independently of language server settings.
