# Copyright (c) 2026 ConfigForge contributors
# SPDX-License-Identifier: Apache-2.0
"""Run standalone and generated JSON probes with an existing config-forge and SDK asrun."""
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
    (work / "Original").mkdir()
    shutil.copyfile(table, work / "Original/items.json")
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
        bad = work / f"Invalid{i}"
        bad.mkdir()
        shutil.copyfile(work / f"bad{i}.json", bad / "items.json")
    data = json.loads(text)
    data["rows"][0]["name"] = "铁矿石🪨"
    escaped = json.dumps(data, sort_keys=True).encode()
    (work / "Escaped").mkdir()
    (work / "Escaped/items.json").write_bytes(escaped)
    for i, content in enumerate((
        escaped + b"x", escaped[:-1], b'{"rows": [], "rows": []}',
        escaped.replace(b"\\ud83e", b"\\udc00"), escaped.replace(b"\\ud83e", b"\xff"),
        b'{"unused":' + b"[" * 65 + b"]" * 65 + b',"rows":[]}',
    ), start=6):
        bad = work / f"Invalid{i}"
        bad.mkdir()
        (bad / "items.json").write_bytes(content)
    # Invalid12 intentionally does not exist.
    stream_cases(work)
    for name in ("Sdk.as", "Probe.as", "Queries.as", "Standalone.as"):
        shutil.copyfile(FIXTURE / name, work / name)
    execute(asrun, work, "Standalone.as")
    project = work / "ConfigForge.toml"
    project.write_text(project.read_text(encoding="utf-8").replace("[[tables.indexes]]", """[[tables.indexes]]
name = "by_name"
fields = ["name"]
[[tables.indexes]]"""), encoding="utf-8")
    subprocess.run([cli, "--project", "ConfigForge.toml", "--target", "sdk"],
                   cwd=work, check=True)
    shutil.copyfile(FIXTURE / "Generated.as", work / "Generated.as")
    execute(asrun, work, "Generated.as")
    project_cases(cli, asrun, work)


def stream_cases(work):
    # Cross a 64 KiB boundary inside UTF-8, an escape, a literal and a number.
    # "meta" follows "rows", so envelope errors occur after index construction.
    payload = bytearray(b'{"rows":[{"id":"2001","price":"7","name":"')

    def split(token):
        payload.extend(b"x" * (65535 - len(payload) % 65536))
        payload.extend(token)

    split("铁".encode())
    split(b"\\u77ff")
    payload.extend(b'","flag":')
    payload.extend(b" " * (65535 - len(payload) % 65536) + b"true")
    payload.extend(b',"value":')
    payload.extend(b" " * (65535 - len(payload) % 65536) + b"1.25e-2},")
    payload.extend(b'{"id":"2002","price":"8","name":"second"}]')
    valid = payload + b',"meta":{"name":"items"}}'
    json.loads(valid)
    for folder, content in (
        ("Stream", valid),
        ("BadTail", valid + b"!"),
        ("BadMeta", payload + b',"meta":{"name":"other"}}'),
        ("BadRows", payload + b',"rows":[],"meta":{"name":"items"}}'),
        ("BadLast", payload[:-2] + b',"id":"3"}],"meta":{"name":"items"}}'),
        ("Empty", b'{"meta":{"name":"items"},"rows":[]}'),
    ):
        (work / folder).mkdir()
        (work / folder / "items.json").write_bytes(content)


def project_cases(cli, asrun, root):
    # Only replace target declarations. Retain the real schema, sources and client tags.
    for name, test, inputs in [
        ("standard_project", "Standard.as", ["meta", "data", "Content"]),
        ("integer_widths", "Widths.as", ["widths.csv"]),
    ]:
        source = FIXTURE.parent / name
        work = root / name
        work.mkdir()
        for path in inputs:
            copy = shutil.copytree if (source / path).is_dir() else shutil.copyfile
            copy(source / path, work / path)
        config = (source / "ConfigForge.toml").read_text(encoding="utf-8")
        config = config.split("[[targets]]", 1)[0] + """[[targets]]
name = "client"
tags = ["client"]
[[targets.exports]]
type = "json"
output = "Json"
[[targets.exports]]
type = "angelscript_unreal"
output = "Sdk"
file_name = "Tables"
[targets.exports.angelscript_unreal]
profile = "sdk"
"""
        if name == "integer_widths":
            config = config.replace("[[targets]]", """[[tables.indexes]]
name = "by_limits"
fields = ["wide", "large"]
unique = true
[[tables.indexes]]
name = "by_extra"
fields = ["extra"]
[[targets]]""")
            config += 'type_name_prefix = "Demo"\n'
        (work / "ConfigForge.toml").write_text(config, encoding="utf-8")
        subprocess.run([cli, "--project", "ConfigForge.toml", "--target", "client"],
                       cwd=work, check=True)
        if name == "integer_widths":
            mutate(work, "Overflow", "widths", ("rows", 0, "numbers", 0), str(2**64))
            mutate(work, "Absent", "widths", ("rows", 0, "extra"), None)
            mutate(work, "Absent", "widths", ("rows", 0, "numbers"), [])
        else:
            mutate(work, "Moved", "items", ("rows", 0, "rarity_id"), "3")
            for target in ("InvalidEnum", "InvalidObject"):
                mutate(work, target, "items", ("rows", 0, "price"), "77")
            mutate(work, "InvalidEnum", "quests", ("rows", 0, "quest_type"), "typo")
            mutate(work, "InvalidObject", "game_rules", ("grid_size", "x"), 1.5)
        shutil.copyfile(FIXTURE / test, work / test)
        execute(asrun, work, test)


def mutate(work, target, name, keys, value):
    if not (work / target).exists():
        shutil.copytree(work / "Json", work / target)
    path = work / target / (name + ".json")
    data = json.loads(path.read_text(encoding="utf-8"))
    node = data
    for key in keys[:-1]:
        node = node[key]
    node[keys[-1]] = value
    path.write_text(json.dumps(data), encoding="utf-8")


def execute(asrun, work, script):
    result = subprocess.run([asrun, script], cwd=work, check=False,
                            capture_output=True, text=True, timeout=20)
    if result.returncode or "PASS:" not in result.stdout:
        raise RuntimeError(f"{script} exited {result.returncode}: {result.stdout}{result.stderr}")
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
