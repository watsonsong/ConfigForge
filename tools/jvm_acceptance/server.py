"""Run the generated server with the standard bin and MessagePack readers."""
import argparse
from concurrent.futures import ThreadPoolExecutor
import os
from pathlib import Path
import shutil
import subprocess
import tempfile

HERE = Path(__file__).resolve().parent
ROOT = HERE.parents[1]
FIXTURES = ROOT / "tests/fixtures"


def prepare(work, cli, extra, updated=False):
    project = FIXTURES / "standard_project"
    for name in ("meta", "data", "Content"):
        shutil.copytree(project / name, work / name)
    if updated:
        for file, old, new in (("materials", "Iron Ore,2,5,", "Iron Ore,2,9,"),
                               ("game_rules_economy", ",500", ",900")):
            path = work / "data" / (file + ".csv")
            path.write_text(path.read_text(encoding="utf8").replace(old, new), encoding="utf8")
    widths = FIXTURES / "integer_widths"
    shutil.copyfile(widths / "widths.csv", work / "data/widths.csv")
    fields = (widths / "ConfigForge.toml").read_text(encoding="utf8")
    fields = fields.split("[[tables]]", 1)[1].split("[[targets]]", 1)[0]
    with (work / "data/materials.csv").open("a", encoding="utf8") as out:
        for i in range(extra):
            out.write(f"{1000000+i},Material {i},3,{i%99+1},999\n")
    # Keep the server target unchanged. Only the test copy receives the width fixture.
    config = (project / "ConfigForge.toml").read_text(encoding="utf8")
    config = config.replace("[[targets]]", "[[tables]]" + fields + "\n[[targets]]", 1)
    (work / "ConfigForge.toml").write_text(config, encoding="utf8")
    subprocess.run([cli, "--project", "ConfigForge.toml", "--target", "server", "--serial"],
                   cwd=work, check=True)
    (work / "out/server_data/binary").rename(work / "binary")
    (work / "out/server_data/msgpack").rename(work / "messagepack")


def compile_checks(work):
    readers = ROOT / "runtime/java"
    sources = [file for fmt in ("binary", "messagepack")
               for file in sorted((readers / (fmt + "_reader/src")).rglob("*.java"))]
    sources.extend(sorted((readers / "snapshots/src").rglob("*.java")))
    subprocess.run(["javac", "--release", "11", "-encoding", "UTF-8", "-d", "classes",
                    "out/server_code/java/ServerConfig.java", HERE / "ServerChecks.java", HERE / "ServerLoad.java",
                    HERE / "ServerBench.java", HERE / "ReloadChecks.java", *sources], cwd=work, check=True)
    subprocess.run([shutil.which("kotlinc"), "-jvm-target", "11", "-cp", "classes",
                    "-include-runtime", "-d", "server.jar", HERE / "KotlinServer.kt",
                    HERE / "KotlinChecks.kt", HERE / "KotlinReload.kt"], cwd=work, check=True)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--cli", type=Path, default=ROOT / "target/debug/config-forge")
    parser.add_argument("--extra", type=int, default=1000000)
    parser.add_argument("--soak-seconds", type=int, default=0)
    args = parser.parse_args()
    if args.extra < 1 or args.soak_seconds < 0:
        parser.error("expected positive --extra and nonnegative --soak-seconds")
    for tool in ("javac", "java", "kotlinc"):
        if not shutil.which(tool):
            parser.error("missing " + tool)
    with tempfile.TemporaryDirectory(dir=os.getenv("AGENT_WORK")) as tmp:
        work = Path(tmp)
        prepare(work, args.cli.resolve(), args.extra)
        prepare(work / "next", args.cli.resolve(), args.extra, updated=True)
        compile_checks(work)
        java = ["java", "-Xmx4g", "-cp", os.pathsep.join(("classes", "server.jar"))]
        for fmt in ("binary", "messagepack"):
            for command in (["ReloadChecks", fmt], ["ServerChecks", fmt], ["KotlinChecksKt", fmt],
                            ["ServerBench", fmt, str(args.extra)]):
                subprocess.run([*java, *command], cwd=work, check=True, timeout=300)
        if args.soak_seconds:
            def soak(fmt):
                subprocess.run([*java, "ServerLoad", fmt, str(args.extra), str(args.soak_seconds)],
                               cwd=work, check=True, timeout=args.soak_seconds + 300)

            with ThreadPoolExecutor(max_workers=2) as pool:
                list(pool.map(soak, ("binary", "messagepack")))


if __name__ == "__main__":
    main()
