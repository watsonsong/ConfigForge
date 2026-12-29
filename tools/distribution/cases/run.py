"""Run one ConfigForge example on a new, isolated copy of the standard game."""
import argparse
import csv
import json
import os
from pathlib import Path
import shutil
import subprocess
import tempfile

HERE = Path(__file__).resolve().parent
CASES = json.loads((HERE / "scenarios.json").read_text(encoding="utf-8"))
PACKAGED = (HERE.parent / "standard").is_dir()
STANDARD = HERE.parent / "standard" if PACKAGED else HERE.parents[2] / "tests/fixtures/standard_project"
RUNTIME = HERE / "runtime" if PACKAGED else HERE.parents[2] / "runtime/rust"


def exercise(name, work, binary):
    case = CASES[name]
    for folder in ("Content", "data", "meta", "i18n"):
        shutil.copytree(STANDARD / folder, work / folder)
    shutil.copyfile(STANDARD / "ConfigForge.toml", work / "ConfigForge.toml")
    for src, dst in [("Play.toml", "Play.toml"), ("PlayCargo.toml", "Cargo.toml"),
                     ("main.rs", "main.rs"), (name + ".rs", "example.rs")]:
        shutil.copyfile(HERE / src, work / dst)
    for crate in ("reader_core", "serde_json_reader"):
        dest = work / "runtime" / crate
        shutil.copytree(RUNTIME / crate / "src", dest / "src")
        shutil.copyfile(RUNTIME / crate / "Cargo.toml", dest / "Cargo.toml")

    path = work / "data" / (case["file"] + ".csv")
    original = path.read_bytes()
    with path.open(encoding="utf-8", newline="") as f:
        rows = list(csv.reader(f))
    column = rows[0].index(case["field"])
    row = rows[case["row"] - 1]
    before = row[column]
    row[column] = case["bad"]
    command = [binary, "--project", "Play.toml"]
    dual = name == "targets"
    try:
        with path.open("w", encoding="utf-8", newline="") as f:
            csv.writer(f).writerows(rows)
        if dual:
            subprocess.run(command + ["--target", "play_client", "--dry-run"], cwd=work, check=True, stdout=subprocess.DEVNULL)
            print("play_client: reference valid", flush=True)
        target = "play_server" if dual else "play_client"
        bad = subprocess.run(command + ["--target", target, "--dry-run", "--diagnostic-format", "json"],
                             cwd=work, capture_output=True, encoding="utf-8")
        if bad.returncode != 1:
            raise RuntimeError(f"Expected validation error, got {bad.returncode}: {bad.stderr}")
        diagnostics = json.loads(bad.stderr)["diagnostics"]
        if not any(d["code"] == case["error"] for d in diagnostics):
            raise RuntimeError(bad.stderr)
        (work / "failure.json").write_text(bad.stderr, encoding="utf-8")
        print(f"{path.name}:{case['row']} {case['field']} {before} -> {case['bad']}: {case['error']}", flush=True)
    finally:
        path.write_bytes(original)

    targets = ["--target", "play_client"]
    if dual:
        targets += ["--target", "play_server"]
    subprocess.run(command + targets, cwd=work, check=True)
    subprocess.run(["cargo", "run", "--quiet"] + (["--features", "dual"] if dual else []),
                   cwd=work, check=True)
    print(f"PASS {name}", flush=True)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("case", choices=[*CASES, "all"])
    parser.add_argument("--cli", default="config-forge")
    parser.add_argument("--output", type=Path, help="New directory to keep inputs, diagnostics and generated Rust/JSON")
    args = parser.parse_args()
    binary = shutil.which(args.cli)
    if not binary or not shutil.which("cargo"):
        parser.error("Install config-forge and Rust 1.85+ with Cargo, or specify --cli PATH")
    with tempfile.TemporaryDirectory(dir=os.getenv("AGENT_WORK")) as tmp:
        root = args.output or Path(tmp)
        if args.output:
            print(f"Keeping generated projects in {root.resolve()}", flush=True)
            root.mkdir(parents=True, exist_ok=False)
        os.environ.setdefault("CARGO_TARGET_DIR", str(Path(tmp) / "target"))
        for name in CASES if args.case == "all" else [args.case]:
            work = root / name
            work.mkdir()
            exercise(name, work, str(Path(binary).resolve()))


if __name__ == "__main__":
    main()
