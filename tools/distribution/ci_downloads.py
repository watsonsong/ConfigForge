"""List the artifacts actually available for one development build."""
import json
import os
import subprocess
import sys

from release import matrix


def inventory(sha, artifacts):
    version = "dev-" + sha[:12]
    prefix = "config-forge-" + version + "-"
    expected = [row["suffix"] for row in matrix("")["include"]] + ["examples", "runtime", "docs", "skill", "vsix"]
    names = [prefix + key for key in expected]
    present = {a["name"]: a for a in artifacts if not a["expired"] and a["size_in_bytes"] > 0}
    return names, present


def summary(sha, result, artifacts, run_url=None):
    version = "dev-" + sha[:12]
    names, present = inventory(sha, artifacts)
    complete = result == "success" and all(name in present for name in names)
    status = "Ready / 可试用" if complete else "Incomplete / 构建不完整，请从源码试用"
    lines = [f"## ConfigForge {version} · {status}", "",
             "Use one successful run only. Sign in and unpack both layers. 同次成功构建中选择平台和 examples，解开两层归档。",
             "For integration also get runtime. 接入游戏时另取 runtime。", "",
             "| Artifact | At build time / 构建时 |", "| --- | --- |"]

    def row(name):
        state = "Available / 已上传" if name in present else "Missing / 缺失"
        artifact_id = present.get(name, {}).get("id")
        if run_url and artifact_id:
            state = f"[Download / 下载]({run_url}/artifacts/{artifact_id})"
        return f"| `{name}` | {state} |"

    lines.extend(row(name) for name in names)
    lines.append(row(f"configforge-zed-{version}.zip"))
    lines += ["",
              "Zed is a separate ZIP. Zed 插件单独解压，按 README.md 安装。"]
    lines += ["", "If incomplete or expired, download the [source ZIP](https://github.com/watsonsong/ConfigForge/archive/"
              + sha + ".zip). 附件缺失或过期时，解压源码并在仓库根目录运行。", "",
              "```sh", "cargo build --locked", "python3 tools/distribution/try_sword.py", "```"]
    return "\n".join(lines)


def check_trial():
    """Check metadata without downloading executable artifacts or requiring a release."""
    def api(path):
        return json.loads(subprocess.check_output(
            ["gh", "api", "repos/watsonsong/ConfigForge/actions/" + path], timeout=30))

    runs = api("workflows/ci.yml/runs?branch=main&event=push&status=success&per_page=1")["workflow_runs"]
    if not runs:
        raise SystemExit("No successful main push. Use the source trial.")
    run = runs[0]
    items = api(f"runs/{run['id']}/artifacts?per_page=100")["artifacts"]
    names, present = inventory(run["head_sha"], items)
    print(run["html_url"], run["head_sha"])
    if missing := sorted(set(names) - present.keys()):
        raise SystemExit("Missing or expired: " + ", ".join(missing) + ". Use the source trial.")
    print(f"Found {len(names)} non-empty, unexpired artifacts. Sign in to download.")


if __name__ == "__main__":
    if sys.argv[1:] == ["--check"]:
        check_trial()
    else:
        url = f"https://github.com/{os.environ['GITHUB_REPOSITORY']}/actions/runs/{os.environ['GITHUB_RUN_ID']}"
        print(summary(os.environ["GITHUB_SHA"], os.environ["BUILD_RESULT"], json.load(sys.stdin)["artifacts"], url))
