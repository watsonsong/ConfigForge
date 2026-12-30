"""Pin the single-file manual for both native archives and GitHub Pages."""
import os
import re
import sys

REPO = "https://github.com/watsonsong/ConfigForge"
WEB_ZIP = "https://watsonsong.github.io/ConfigForge/game-systems.zip"


def pin_manual(html, version):
    stable = re.fullmatch(r"\d+\.\d+\.\d+", version)
    ref = f"v{version}" if stable else version.removeprefix("dev-")
    release = f"{REPO}/releases/tag/{ref}" if stable else f"{REPO}/actions/workflows/ci.yml"
    examples = (f"{REPO}/releases/download/{ref}/config-forge-{version}-examples.zip"
                if stable else release)
    if not stable and os.getenv("GITHUB_RUN_ID"):
        examples = release = f"{REPO}/actions/runs/{os.environ['GITHUB_RUN_ID']}"
    html = html.replace("开发版 · 本地预览", f"ConfigForge {version}")

    def target(match):
        if not stable and not os.getenv("GITHUB_RUN_ID"):
            return match[1]
        return 'href="' + (examples if match[2] == "examples" else release) + '"'

    html = re.sub(r'(href="[^"]+") data-download="(examples|release)"', target, html)
    html = html.replace(WEB_ZIP, examples).replace(f"{REPO}/releases/latest", release)
    for kind in ("blob", "tree"):
        prefix = f"{REPO}/{kind}/"
        html = html.replace(prefix + "main/", prefix + ref + "/")
    return html


if __name__ == "__main__":
    source = sys.stdin.buffer.read().decode("utf-8")
    sys.stdout.buffer.write(pin_manual(source, sys.argv[1]).encode("utf-8"))
