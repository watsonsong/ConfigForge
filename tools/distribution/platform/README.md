# ConfigForge

Add this folder to PATH and run `config-forge --version`. On macOS/Linux use `./config-forge --version` to check the local file directly. Open [index.html](index.html) for the offline manual and interactive lessons. Choose English in the header for the English guide.

Get matching downloads from [Releases](https://github.com/watsonsong/ConfigForge/releases) or the same [CI run](https://github.com/watsonsong/ConfigForge/actions/workflows/ci.yml). Install the VSIX in VS Code. The optional Skill is already in `skills/config-forge/`. Copy the entire folder to your agent's skills directory.

Extract the examples ZIP separately. From its README directory run `config-forge --project standard/ConfigForge.toml --target client --dry-run`. No files are exported until you remove `--dry-run`.

For game integration, download `config-forge-<version>-runtime.zip` from the same CI run or release. Match the version in `runtime.json` to the CLI and follow the included README for your language and format. The examples run independently.
