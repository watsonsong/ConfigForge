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
if __package__:
    from .consumer import READERS, check_runtime, install
else:
    from consumer import READERS, check_runtime, install
CASES = json.loads((HERE / "scenarios.json").read_text(encoding="utf-8"))
PACKAGED = (HERE.parent / "standard").is_dir()
STANDARD = HERE.parent / "standard" if PACKAGED else HERE.parents[2] / "tests/fixtures/standard_project"
RUNTIME = HERE / "runtime" if PACKAGED else HERE.parents[2] / "runtime/rust"


def find_tool(tool):
    candidates = ("lua5.4", "lua5.3", "lua5.5", "lua") if tool == "lua" else (tool,)
    return next((path for cmd in candidates if (path := shutil.which(cmd))), None)


def run_reader(name, work, binary, runtime):
    def run(*args, **kwargs):
        subprocess.run(args, cwd=work, check=True, **kwargs)

    run(binary, "--project", "ConfigForge.toml", "--target", "client")
    project = work / "reader"
    if runtime:
        harness = HERE / name if PACKAGED else STANDARD / "harness" / name
        install(name, runtime, harness, READERS[name]["files"], project)
    elif PACKAGED:
        shutil.copytree(HERE / name, project)
    else:
        import sys
        sys.path.insert(0, str(HERE.parent))
        from case_bundle import copy_reader
        copy_reader(name, project)

    data = work.resolve() / "out/client_data"
    env = dict(os.environ, DATA_DIR=str(data / "json"), MSGPACK_DATA_DIR=str(data / "msgpack"),
               BIN_DATA_DIR=str(data / "binary"),
               I18N_MO=str(work.resolve() / "i18n/zh_CN/reference_game_config.mo"))
    code = work / "out/client_code" / name
    if name == "typescript":
        shutil.copyfile(code / "reference_game_config.ts", project / "generated.ts")
        run("node", "reader/prepare.cjs", "reader")
        run(find_tool("tsc"), "--project", "reader/tsconfig.json")
        run("node", "reader/dist/runtime_check.js", env=env)
    elif name == "lua":
        env["LUA_CONFIG_ROOT"] = str(work.resolve() / "out/client_lua")
        run(find_tool("lua"), "reader/runtime_check.lua", env=env)
    elif name == "java":
        package = project / "referencegame/config"
        package.mkdir(parents=True)
        shutil.copyfile(code / "ReferenceGameConfig.java", package / "ReferenceGameConfig.java")
        (work / "classes").mkdir()
        sources = sorted(str(src.relative_to(work)) for src in project.rglob("*.java"))
        run("javac", "-encoding", "UTF-8", "-d", "classes", *sources)
        run("java", "-cp", "classes", "RuntimeCheck", env=env)
    elif name == "csharp":
        shutil.copyfile(code / "reference_game_config.cs", project / "ReferenceGameConfig.cs")
        run("dotnet", "run", "--project", "reader", env=env)
    elif name == "cpp":
        run("cmake", "-S", "reader", "-B", "build")
        run("cmake", "--build", "build", "--config", "Release")
        run("ctest", "-C", "Release", "--output-on-failure", "--test-dir", "build",
            env=dict(env, DATA_DIR=str(data / "binary")))
    else:
        raise ValueError(f"Missing reader command for {name}")
    print(f"PASS {name}", flush=True)


def exercise(name, work, binary, runtime=None):
    for folder in ("Content", "data", "meta", "i18n"):
        shutil.copytree(STANDARD / folder, work / folder)
    shutil.copyfile(STANDARD / "ConfigForge.toml", work / "ConfigForge.toml")
    if name == "review":
        from review import review
        return review(work, binary, find_tool("lua"))
    if name in READERS:
        return run_reader(name, work, binary, runtime)
    case = CASES[name]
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
    parser.add_argument("case", choices=[*CASES, "all", "review", *READERS])
    parser.add_argument("--cli", default="config-forge")
    parser.add_argument("--runtime", type=Path, help="Extracted Runtime directory containing runtime.json (csharp or cpp)")
    parser.add_argument("--output", type=Path, help="New directory to keep inputs, diagnostics and generated code and data")
    args = parser.parse_args()
    binary = shutil.which(args.cli)
    if not binary:
        parser.error("Install config-forge or specify --cli PATH")
    runtime = None
    if PACKAGED or args.runtime:
        actual = subprocess.check_output([binary, "--version"], text=True).strip()
    if PACKAGED:
        manifest = HERE.parent / "examples.json"
        if not manifest.is_file():
            parser.error("Missing examples.json. Extract the matching examples ZIP beside cases/")
        try:
            data = json.loads(manifest.read_text(encoding="utf-8"))
        except ValueError:
            parser.error("Invalid examples.json. Extract a fresh examples ZIP.")
        if not isinstance(data, dict) or not data.get("version"):
            parser.error("Missing version in examples.json. Extract a fresh examples ZIP.")
        version = data["version"]
        if actual != f"config-forge {version}":
            parser.error(f"Examples require config-forge {version}, found {actual}. Use --cli PATH")
    if args.runtime:
        try:
            runtime = check_runtime(args.runtime.resolve(), args.case, actual.removeprefix("config-forge "))
        except (ValueError, OSError) as error:
            parser.error(str(error))
        if args.output and runtime in args.output.resolve().parents:
            parser.error("Choose an --output directory outside the Runtime sources.")
    reader = "lua" if args.case == "review" else args.case
    for tool in READERS[reader]["tools"] if reader in READERS else ["cargo"]:
        if not find_tool(tool):
            parser.error(f"Missing {tool} on PATH. See cases/README.md for prerequisites")
    with tempfile.TemporaryDirectory(dir=os.getenv("AGENT_WORK")) as tmp:
        root = args.output or Path(tmp)
        if args.output:
            print(f"Keeping generated projects in {root.resolve()}", flush=True)
            root.mkdir(parents=True, exist_ok=False)
        os.environ.setdefault("CARGO_TARGET_DIR", str(Path(tmp) / "target"))
        for name in CASES if args.case == "all" else [args.case]:
            work = root if name == "review" or name in READERS else root / name
            if work != root:
                work.mkdir()
            exercise(name, work, str(Path(binary).resolve()), runtime)


if __name__ == "__main__":
    main()
