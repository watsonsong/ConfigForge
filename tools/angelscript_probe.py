# Copyright (c) 2026 ConfigForge contributors
# SPDX-License-Identifier: Apache-2.0
"""Run the P0 table probe with an existing config-forge and SDK asrun."""
import argparse
import json
from pathlib import Path
import shutil
import subprocess
import tempfile

ROOT = Path(__file__).resolve().parents[1]
FIXTURE = ROOT / "tests/fixtures/angelscript"


def export_table(cli, work):
    for filename in ("ConfigForge.toml", "items.csv"):
        shutil.copyfile(FIXTURE / filename, work / filename)
    subprocess.run([cli, "--project", "ConfigForge.toml", "--target", "client"],
                   cwd=work, check=True)


def stage_ue(cli, dest, native):
    # Stage only into a fresh directory. Never modify an existing game.
    dest.mkdir()
    with tempfile.TemporaryDirectory() as folder:
        export_table(cli, Path(folder))
        shutil.copytree(Path(folder) / "Content", dest / "Content")
        if native:
            subprocess.run([cli, "--project", "ConfigForge.toml", "--target", "native"],
                           cwd=folder, check=True)
            shutil.copytree(Path(folder) / "Source", dest / "Source")
            shutil.copyfile(FIXTURE / "ProbeBridge.h", dest / "Source/ProbeBridge.h")
    (dest / "Script").mkdir()
    names = ("Native.as", "Queries.as") if native else (
        "Unreal.as", "Probe.as", "Queries.as", "Probe_Test.as")
    for name in names:
        shutil.copyfile(FIXTURE / name, dest / "Script" / name)


def run(cli, asrun, work):
    export_table(cli, work)
    table = work / "Content/Probe/items.json"
    text = table.read_text(encoding="utf-8")
    shutil.copyfile(table, work / "original.json")
    csv = work / "items.csv"
    csv.write_text(csv.read_text(encoding="utf-8").replace("铁矿石,5", "铁矿石,6"), encoding="utf-8")
    subprocess.run([cli, "--project", "ConfigForge.toml", "--target", "client"],
                   cwd=work, check=True)

    for i, (key, value) in enumerate((
        ("id", "4294967296"), ("price", "9223372036854775808"),
        ("id", "2001"), ("price", "5x"), ("price", 5), ("name", None),
    )):
        data = json.loads(text)
        row = data["rows"][1]
        if value is None:
            del row[key]
        else:
            row[key] = value
        (work / f"bad{i}.json").write_text(
            json.dumps(data, ensure_ascii=False), encoding="utf-8")
    for name in ("Sdk.as", "Probe.as", "Queries.as", "Standalone.as"):
        shutil.copyfile(FIXTURE / name, work / name)
    execute(asrun, work, "Standalone.as")
    subprocess.run([cli, "--project", "ConfigForge.toml", "--target", "sdk"],
                   cwd=work, check=True)
    shutil.copyfile(FIXTURE / "Generated.as", work / "Generated.as")
    execute(asrun, work, "Generated.as")


def execute(asrun, work, script):
    result = subprocess.run([asrun, script], cwd=work, check=True,
                            capture_output=True, text=True, timeout=20)
    if "PASS:" not in result.stdout:
        raise RuntimeError(result.stdout + result.stderr)
    print(result.stdout.strip())


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    mode = parser.add_mutually_exclusive_group(required=True)
    mode.add_argument("--asrun", type=Path)
    mode.add_argument("--stage-ue", type=Path, metavar="NEW_DIRECTORY")
    mode.add_argument("--stage-native", type=Path, metavar="NEW_DIRECTORY")
    parser.add_argument("--cli", type=Path, default=ROOT / "target/debug/config-forge")
    args = parser.parse_args()
    if args.stage_ue or args.stage_native:
        stage_ue(args.cli.resolve(), args.stage_ue or args.stage_native, bool(args.stage_native))
        raise SystemExit(0)
    with tempfile.TemporaryDirectory() as directory:
        try:
            run(args.cli.resolve(), args.asrun.resolve(), Path(directory))
        except subprocess.CalledProcessError as error:
            print(error.stdout or "", error.stderr or "")
            raise
