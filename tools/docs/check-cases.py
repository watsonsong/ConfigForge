"""Run the downloadable projects with the same CLI as the manual."""
import csv
import json
import os
from pathlib import Path
import subprocess
import sys
import tempfile
from zipfile import ZipFile

root = Path(__file__).resolve().parents[2]
sys.path.insert(0, str(root / "tools/distribution"))
from case_bundle import READERS, check_examples
from cases.run import find_tool

binary = root / "target/debug" / ("config-forge.exe" if os.name == "nt" else "config-forge")


def check_lessons(work):
    def preview(entry, target="client", error=None):
        result = subprocess.run([binary, "--project", entry, "--target", target, "--dry-run",
                                 "--diagnostic-format", "json"], cwd=work, text=True,
                                encoding="utf-8", capture_output=True)
        if error is None:
            result.check_returncode()
        elif result.returncode != 1 or error not in (result.stderr + result.stdout):
            raise AssertionError((entry, error, result.stderr, result.stdout))

    preview("standard/Validators.toml", "showcase")
    entry = "standard/ConfigForge.toml"
    path = work / "standard/data/quests.csv"
    original = path.read_bytes()
    with path.open(encoding="utf8", newline="") as f:
        rows = list(csv.reader(f))
    try:
        for field, value, code in [("quest_type", "stroy", "CF_DATA_INVALID_TYPE"),
                                   ("costs[1].item_id", "404", "CF_VALIDATION_FOREIGN_KEY"),
                                   ("costs[1].amount", "0", "CF_VALIDATION_RANGE_VIOLATION")]:
            row = rows[3].copy()
            row[rows[0].index(field)] = value
            with path.open("w", encoding="utf8", newline="") as f:
                csv.writer(f).writerows([*rows[:3], row, *rows[4:]])
            preview(entry, error=code)
    finally:
        path.write_bytes(original)
    preview(entry)

    entry = "cases/coverage/ConfigForge.toml"
    path = work / "cases/coverage/entries.csv"
    original = path.read_bytes()
    lines = original.splitlines(keepends=True)
    try:
        for count, table, row in [(0, "pools", 4), (2, "entries", 4)]:
            path.write_bytes(b"".join(lines[:2] + lines[2:] * count))
            result = subprocess.run([binary, "--project", "ConfigForge.toml", "--target", "client",
                                     "--report", "json", "--report-output", "report.json"],
                                    cwd=path.parent, capture_output=True)
            assert result.returncode == 1, result.stderr
            issue = json.loads((path.parent / "report.json").read_text(encoding="utf8"))["issues"][0]
            assert (issue["table"], issue["source_row_number"]) == (table, row), issue
    finally:
        path.write_bytes(original)
    preview(entry)
    print("PASS validator, quest relations and group coverage lessons", flush=True)


with tempfile.TemporaryDirectory(dir=os.environ.get("AGENT_WORK")) as work:
    with ZipFile(root / "target/public-docs/pages/game-systems.zip") as archive:
        archive.extractall(work)
    version = subprocess.check_output([binary, "--version"], text=True).strip().split()[-1]
    lua = find_tool("lua")
    if not lua:
        raise RuntimeError("Install Lua 5.3+ to test the generated sword module")
    # Mirror a source download, without Git metadata or files from the working tree.
    source = Path(work) / "source"
    archive_path = Path(work) / "source.zip"
    subprocess.run(["git", "archive", "--format=zip", "-o", archive_path, "HEAD"], check=True)
    with ZipFile(archive_path) as archive:
        archive.extractall(source)
    subprocess.run([sys.executable, "tools/distribution/try_sword.py", "--cli", binary], cwd=source, check=True)
    check_examples(Path(work), binary, version, lua=lua)
    check_lessons(Path(work))
    manifest = Path(work) / "examples.json"
    original = manifest.read_bytes()
    manifest.write_text(json.dumps(dict(json.loads(original), version="wrong-version")), encoding="utf-8")
    mismatch = subprocess.run([sys.executable, "cases/run.py", "cpp", "--cli", binary],
                              cwd=work, capture_output=True)
    if mismatch.returncode != 2 or b"require config-forge wrong-version" not in mismatch.stderr:
        raise RuntimeError("Example runner accepted an incompatible CLI")
    manifest.write_bytes(original)
    scenarios = json.loads((Path(work) / "cases/scenarios.json").read_text(encoding="utf-8"))
    for name in ("review", *READERS, *scenarios):
        if name == "kotlin" and not find_tool("kotlinc"):
            print("SKIP kotlin: missing kotlinc (required in the Kotlin CI job)", flush=True)
            continue
        subprocess.run([sys.executable, "cases/run.py", name, "--output", "demo-" + name,
                        "--cli", binary], cwd=work, check=True,
                       env=dict(os.environ, CARGO_TARGET_DIR=str(Path(work) / "target")))
        if name == "review":
            actual = json.loads((Path(work) / "demo-review/review-result.json").read_text(encoding="utf-8"))
            expected = json.loads(Path(__file__).with_name("review-result.json").read_text(encoding="utf-8"))
            if actual != expected:
                raise RuntimeError(f"Quest replay differs from the shipped CLI and Lua reader: {actual}")
