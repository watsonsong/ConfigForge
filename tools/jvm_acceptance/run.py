"""Compile Java and Kotlin with only the selected reader on the classpath."""
import argparse
import os
from pathlib import Path
import shutil
import subprocess
import tempfile

HERE = Path(__file__).resolve().parent
ROOT = HERE.parents[1]
FIXTURE = ROOT / "tests/fixtures/standard_project"
FORMATS = {"bin": ("binary", "Binary"), "json": ("json", "Json"),
           "messagepack": ("messagepack", "MessagePack")}


def measure(root, fmt, args):
    module, adapter = FORMATS[fmt]
    work = root / fmt
    work.mkdir(exist_ok=True)

    def run(*cmd, **kwargs):
        return subprocess.run(cmd, cwd=work, check=True, **kwargs)

    for file in ("Measure.java", "Client.kt"):
        source = (HERE / file).read_text(encoding="utf8")
        (work / file).write_text(source.replace("FORMAT", adapter), encoding="utf8")
    readers = ROOT / "runtime/java" / (module + "_reader") / "src"
    sources = sorted(readers.rglob("*.java"))
    run("javac", "--release", "11", "-encoding", "UTF-8", "-classpath", ".",
        "-d", "classes", "code/ReferenceGameConfig.java", "Measure.java", *sources)
    run(shutil.which("kotlinc"), "-jvm-target", "11", "-classpath", "classes",
        "-include-runtime", "-d", "client.jar", "Client.kt")
    for language, main, cp in [("java", "Measure", "classes"),
                               ("kotlin", "ClientKt", os.pathsep.join(("classes", "client.jar")))]:
        result = run("java", "-Xms128m", "-Xmx1g", "-XX:+UseSerialGC", "-cp", cp, main,
                     str(args.extra), str(args.samples), stdout=subprocess.PIPE,
                     text=True)
        print(language, fmt, len(sources), result.stdout.strip(), sep=",", flush=True)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--cli", type=Path, default=ROOT / "target/debug/config-forge")
    parser.add_argument("--extra", type=int, default=100000)
    parser.add_argument("--samples", type=int, default=11)
    args = parser.parse_args()
    if args.extra < 1 or args.samples < 1:
        parser.error("--extra and --samples must be positive")
    if not shutil.which("kotlinc"):
        parser.error("kotlinc is required")
    with tempfile.TemporaryDirectory(dir=os.getenv("AGENT_WORK")) as tmp:
        root = Path(tmp)
        for name in ("meta", "data", "Content"):
            shutil.copytree(FIXTURE / name, root / name)
        with (root / "data/materials.csv").open("a", encoding="utf8") as rows:
            for i in range(args.extra):
                rows.write(f"{1000000+i},Material {i},3,{i%99+1},999\n")
        config = (FIXTURE / "ConfigForge.toml").read_text(encoding="utf8").split("[[targets]]")[0]
        for fmt in FORMATS:
            config += f'''
[[targets]]
name = "{fmt}"
tags = ["client"]
[[targets.exports]]
type = "{fmt}"
output = "{fmt}/data"
[[targets.exports]]
type = "java"
output = "{fmt}/code"
file_name = "ReferenceGameConfig"
[targets.exports.java]
package = "referencegame.config"
emit_runtime_adapters = true
runtime_adapter_formats = ["{fmt}"]
'''
        (root / "ConfigForge.toml").write_text(config, encoding="utf8")
        subprocess.run([args.cli.resolve(), "--project", "ConfigForge.toml", "--all-targets",
                        "--serial"], cwd=root, check=True, stdout=subprocess.DEVNULL)
        print("language,format,reader_files,eager_ms_p50,eager_ms_p90,first_ms_p50,"
              "first_ms_p90,lookup_ns_p50,lookup_ns_p90,retained_bytes", flush=True)
        for fmt in FORMATS:
            measure(root, fmt, args)


if __name__ == "__main__":
    main()
