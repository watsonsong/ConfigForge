"""ConfigForge Go acceptance on the standard client and server. Python 3.11+."""
import argparse
import json
import os
from pathlib import Path
import shutil
import subprocess
import sys
import time
import tomllib

HERE = Path(__file__).resolve().parent
ROOT = HERE.parents[1]
PROJECT = ROOT / "tests/fixtures/standard_project"
MODULE = "github.com/watsonsong/ConfigForge/runtime/go"


def prepare(cli, work, extra):
    work.mkdir(parents=True)
    for folder in ("Content", "data", "meta", "i18n"):
        shutil.copytree(PROJECT / folder, work / folder)
    with (work / "data/materials.csv").open("a", encoding="utf8") as out:
        for i in range(extra):
            out.write(f"{1000000+i},Material {i},3,{i%99+1},999\n")
    cfg = (PROJECT / "ConfigForge.toml").read_text(encoding="utf8")
    targets = tomllib.loads(cfg)["targets"]
    cfg = cfg.split("[[targets]]")[0]
    for t in targets:
        if t["name"] not in ("client", "server"):
            continue
        cfg += f'[[targets]]\nname="{t["name"]}"\ntags={json.dumps(t["tags"])}\n'
        for task in t["exports"]:
            if task["type"] in ("go", "bin", "json", "messagepack"):
                cfg += f'[[targets.exports]]\ntype="{task["type"]}"\noutput="{task["output"]}"\n'
    (work / "ConfigForge.toml").write_text(cfg, encoding="utf8")
    shutil.copytree(ROOT / "runtime/go", work / "forge")
    (work / "go.mod").write_text(
        f"module sample\n\ngo 1.26.0\nrequire {MODULE} v0.0.0\nreplace {MODULE} => ./forge\n")
    start = time.monotonic()
    subprocess.run([cli, "--project", "ConfigForge.toml", "--all-targets"], cwd=work, check=True)
    print("export seconds", time.monotonic() - start, flush=True)


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("work", type=Path, help="new output directory")
    parser.add_argument("--cli", type=Path, default=ROOT / "target/release/config-forge")
    parser.add_argument("--extra", type=int, default=0)
    parser.add_argument("--samples", type=int, default=15)
    parser.add_argument("--soak", help="Go duration, e.g. 30m")
    args = parser.parse_args()
    if args.extra < 0 or args.samples < 1:
        parser.error("extra must be nonnegative and samples must be positive")
    work = args.work.resolve()
    prepare(args.cli.resolve(), work, args.extra)
    env = dict(os.environ, GOPROXY="off", GOWORK="off", GOTOOLCHAIN="local", GOMAXPROCS="4")
    def run(*cmd, **kwargs):
        subprocess.run(cmd, cwd=work, check=True, env=env, **kwargs)
    run("go", "version")
    source = "soak.go" if args.soak else "measure.go"
    sources = [source]
    if args.soak:
        platform = {"darwin": "darwin", "linux": "linux"}.get(sys.platform, "other")
        sources.extend(["readers.go", f"rss_{platform}.go"])
    for name in sources:
        shutil.copyfile(HERE / name, work / name)
    start = time.monotonic()
    run("go", "build", *(["-race"] if args.soak else []), "-o", "probe", *sources)
    print("compile seconds", time.monotonic() - start, flush=True)
    if args.soak:
        with (work / "soak.csv").open("w") as out:
            run(work / "probe", args.soak, stdout=out)
        return
    failures = []
    with (work / "results.jsonl").open("w") as out:
        for target in ("client", "server"):
            for fmt in ("json", "bin", "messagepack"):
                if target == "server" and fmt == "json":
                    continue
                for mode in ("eager", "lazy"):
                    try:
                        run(work / "probe", target, fmt, mode, str(args.samples),
                            str(args.extra), stdout=out, timeout=300)
                    except subprocess.CalledProcessError:
                        failures.append((target, fmt, mode))
    if failures:
        sys.exit(f"Failed: {failures}")


if __name__ == "__main__":
    main()
