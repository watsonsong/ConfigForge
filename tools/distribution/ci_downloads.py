"""List the artifacts actually available for one development build."""
import json
import os
import sys

from release import matrix


def summary(sha, result, artifacts):
    version = "dev-" + sha[:12]
    prefix = "config-forge-" + version + "-"
    expected = [row["suffix"] for row in matrix("")["include"]] + ["examples", "runtime", "docs", "skill", "vsix"]
    present = {a["name"] for a in artifacts if not a["expired"] and a["size_in_bytes"] > 0}
    complete = result == "success" and all(prefix + key in present for key in expected)
    status = "Ready / 可试用" if complete else "Incomplete / 构建不完整，请从源码试用"
    lines = [f"## ConfigForge {version} · {status}", "",
             "Use one successful run only. Sign in and unpack both layers. 同次成功构建中选择平台和 examples，解开两层归档。",
             "For integration also get runtime. 接入游戏时另取 runtime。", "",
             "| Artifact | At build time / 构建时 |", "| --- | --- |"]
    for key in expected:
        name = prefix + key
        state = "Available / 已上传" if name in present else "Missing / 缺失"
        lines.append(f"| `{name}` | {state} |")
    zed = f"configforge-zed-{version}.zip"
    state = "Available / 已上传" if zed in present else "Missing / 缺失"
    lines += [f"| `{zed}` | {state} |", "",
              "Zed is a separate ZIP. Zed 插件单独解压，按 README.md 安装。"]
    lines += ["", "If incomplete or expired, download the [source ZIP](https://github.com/watsonsong/ConfigForge/archive/"
              + sha + ".zip). 附件缺失或过期时，解压源码并在仓库根目录运行。", "",
              "```sh", "cargo build --locked", "python3 tools/distribution/try_sword.py", "```"]
    return "\n".join(lines)


if __name__ == "__main__":
    print(summary(os.environ["GITHUB_SHA"], os.environ["BUILD_RESULT"], json.load(sys.stdin)["artifacts"]))
