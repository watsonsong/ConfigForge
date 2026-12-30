# SPDX-License-Identifier: Apache-2.0
"""Create a standalone Godot example from matching CLI, examples and Runtime."""
import argparse
import json
from pathlib import Path
import shutil
import subprocess
import tempfile


def prepare(cli, standard, scripts, runtime, dest, version):
    manifest = json.loads((runtime / "runtime.json").read_text(encoding="utf-8"))
    if (manifest.get("version") != version or manifest.get("runtimeReaderContract") != "1.0"
            or manifest.get("package") != "runtime"
            or manifest.get("languages", {}).get("gdscript") != {"json": "loader.gd", "bin": "loader.gd"}):
        raise ValueError("Expected matching GDScript Runtime ZIP")
    actual = subprocess.check_output([cli, "--version"], text=True).strip()
    if actual != "config-forge " + version:
        raise ValueError("CLI and examples version mismatch")
    with tempfile.TemporaryDirectory() as folder:
        work = Path(folder) / "standard"
        shutil.copytree(standard, work, ignore=shutil.ignore_patterns("out", "harness", ".configforge"))
        subprocess.run([cli, "--project", work / "ConfigForge.toml", "--target", "client"],
                       check=True, stdout=subprocess.DEVNULL)
        dest.mkdir(parents=True)
        for name in ("project.godot", "main.tscn", "export_presets.cfg", "check.gd"):
            shutil.copy(scripts / name, dest)
        (dest / "main.gd").write_text('extends Node\nfunc _ready():\n    get_tree().quit(0 if preload("check.gd").verify() else 1)\n', encoding="utf-8")
        for name in ("loader.gd", "integer.gd"):
            shutil.copy(runtime / "runtime/gdscript" / name, dest)
        shutil.copy(work / "out/client_code/gdscript/game_config.gd", dest)
        for folder in ("json", "binary"):
            shutil.copytree(work / "out/client_data" / folder, dest / folder)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--cli", default="config-forge")
    parser.add_argument("--runtime", type=Path, required=True)
    parser.add_argument("--output", type=Path, required=True)
    args = parser.parse_args()
    here = Path(__file__).resolve().parent
    version = json.loads((here.parent / "examples.json").read_text(encoding="utf-8"))["version"]
    prepare(args.cli, here.parent / "standard", here / "godot", args.runtime, args.output, version)
