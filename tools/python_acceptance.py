# SPDX-License-Identifier: Apache-2.0
"""Measure the standard project with the release CLI on macOS/Linux, Python 3.11+."""
import argparse
import importlib
import json
import os
from pathlib import Path
import resource
import shutil
import subprocess
import sys
import tempfile
from time import perf_counter
import tomllib

ROOT = Path(__file__).resolve().parents[1]


def measure(target, fmt, mode):
    sys.path[:0] = [str(ROOT / "runtime/python"), str(Path.cwd() / f"out/{target}_code/python")]
    start = perf_counter()
    from config_forge_runtime import FileLoader
    module = importlib.import_module(target + "_config")
    loaded = perf_counter()
    directory = {"bin": "binary", "messagepack": "msgpack"}.get(fmt, fmt)
    loader = FileLoader(f"out/{target}_data/{directory}", fmt)
    data = module.GameData.load(loader) if mode == "eager" else module.LazyGameData(loader)
    item = data.items.get_by_id(2001)
    first = perf_counter()
    if item.price != 5:
        raise ValueError("wrong item")
    for _ in range(100000):
        data.items.get_by_id(2001)
    end = perf_counter()
    rss = resource.getrusage(resource.RUSAGE_SELF).ru_maxrss
    print(target, fmt, mode, "import_ms", round(1000*(loaded-start), 2),
          "through_first_ms", round(1000*(first-loaded), 2),
          "lookup_us", round(10*(end-first), 3),
          "peak_MiB", round(rss / (1048576 if sys.platform == "darwin" else 1024), 1), flush=True)


def run(cli, extra):
    fixture = ROOT / "tests/fixtures/standard_project"
    with tempfile.TemporaryDirectory(dir=os.getenv("AGENT_WORK")) as tmp:
        work = Path(tmp)
        for folder in ("Content", "data", "meta", "i18n"):
            shutil.copytree(fixture / folder, work / folder)
        with (work / "data/materials.csv").open("a", encoding="utf8") as out:
            for i in range(extra):
                out.write(f"{1000000+i},Material {i},3,{i%99+1},999\n")
        text = (fixture / "ConfigForge.toml").read_text(encoding="utf8")
        config = text.split("[[targets]]")[0]
        for target in tomllib.loads(text)["targets"]:
            name = target["name"]
            if name not in ("client", "server"):
                continue
            config += f'[[targets]]\nname="{name}"\ntags={json.dumps(target["tags"])}\n'
            for task in target["exports"]:
                if task["type"] in ("python", "json", "bin", "messagepack"):
                    config += "[[targets.exports]]\n"
                    config += "".join(f"{k}={json.dumps(v)}\n" for k, v in task.items())
        (work / "ConfigForge.toml").write_text(config, encoding="utf8")
        subprocess.run([cli, "--project", "ConfigForge.toml", "--all-targets"], cwd=work, check=True)
        print("extra", extra, flush=True)
        for target, fmt in (("client", "json"), ("client", "bin"), ("server", "bin"),
                            ("client", "messagepack"), ("server", "messagepack")):
            for mode in ("eager", "lazy"):
                subprocess.run([sys.executable, "-IB", Path(__file__).resolve(), "--measure",
                                target, fmt, mode], cwd=work, check=True)


if __name__ == "__main__":
    parser = argparse.ArgumentParser()
    parser.add_argument("--cli", type=Path, default=ROOT / "target/release/config-forge")
    parser.add_argument("--measure", nargs=3)
    args = parser.parse_args()
    if args.measure:
        measure(*args.measure)
    else:
        for count in (0, 100000):
            run(args.cli.resolve(), count)
