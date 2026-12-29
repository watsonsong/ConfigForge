# SPDX-License-Identifier: Apache-2.0
"""Exercise a packaged VSIX across ordinary desktop restarts in a fresh profile."""
import argparse
import json
import os
from pathlib import Path
import shutil
import subprocess
import zipfile

ROOT = Path(__file__).resolve().parents[2]


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("code", type=Path, help="VS Code desktop executable (not the CLI launcher)")
    parser.add_argument("binary", type=Path)
    parser.add_argument("vsix", type=Path)
    args = parser.parse_args()
    root = Path(os.environ["AGENT_WORK"]).resolve()
    if not (root / ".agent-work-v1").is_file():
        parser.error("run via python3 tools/agent_work.py run --")
    editor = root / "editor"
    shutil.copytree(ROOT / "tests/fixtures/editor_navigation", editor)
    user = root / "user"
    user.mkdir()
    (user / "User").mkdir()
    settings = {"configforge.languageServer.path": str(args.binary.resolve(strict=True)),
                "window.restoreWindows": "none", "telemetry.telemetryLevel": "off",
                "workbench.startupEditor": "none", "files.hotExit": "onExit"}
    (user / "User/settings.json").write_text(json.dumps(settings))
    extensions = root / "extensions"
    helper = extensions / "configforge.profile-test"
    helper.mkdir(parents=True)
    shutil.copyfile(Path(__file__).with_suffix(".cjs"), helper / "main.cjs")
    (helper / "package.json").write_text(json.dumps({
        "name": "profile-test", "publisher": "configforge", "version": "0.0.1",
        "engines": {"vscode": "^1.85.0"}, "main": "./main.cjs",
        "activationEvents": ["onStartupFinished"]
    }))
    with zipfile.ZipFile(args.vsix) as archive:
        archive.extractall(root / "unpacked")
    (root / "unpacked/extension").rename(extensions / "configforge.configforge-cfs")
    env = {k: v for k, v in os.environ.items() if not k.startswith("CFS_TEST_")}
    env.update(CFS_PROFILE_SMOKE=str(ROOT / "editors/vscode/smoke.cjs"))
    for phase in ("seed", "dual", "restart"):
        receipts = [phase + "-editor"] + (["dual-peer"] if phase == "dual" else [])
        with (root / (phase + ".log")).open("wb") as log:
            run = subprocess.run([str(args.code.resolve(strict=True)), "--user-data-dir", str(user),
                                  "--extensions-dir", str(extensions), "--disable-updates",
                                  "--skip-welcome", "--skip-release-notes", "--disable-gpu",
                                  "--disable-workspace-trust", str(editor)],
                                 env=dict(env, CFS_PROFILE_PHASE=phase), cwd=root,
                                 stdout=log, stderr=subprocess.STDOUT, timeout=100)
        for error in root.glob(phase + "-*.error"):
            raise RuntimeError(error.read_text())
        run.check_returncode()
        hosts = [(root / name).read_text() for name in receipts]
        if len(set(hosts)) != len(hosts):
            raise RuntimeError("Expected independent window hosts")
        if phase == "dual":
            storage = user / "User/globalStorage/configforge.configforge-cfs"
            histories = list(storage.glob("*.json.history"))
            if len(histories) != 1:
                raise RuntimeError("Expected one shared workspace history")
            payloads = list(histories[0].iterdir())
            if len(payloads) < 2:
                raise RuntimeError("Missing file or directory history")
            for item in [histories[0].with_suffix(""), *payloads]:
                with item.open("rb") as stream:
                    if stream.read(4) != b"CFH2":
                        raise RuntimeError("Expected encrypted snapshot and history")
        print(f"{phase} passed, extension hosts {hosts}", flush=True)


if __name__ == "__main__":
    main()
