"""Build a clean Go consumer from the examples and optional Runtime ZIP."""
import argparse
import json
import os
from pathlib import Path
import shutil
import subprocess
import tempfile


def check(cli, project, runtime, race=False):
    here = Path(__file__).resolve().parent
    env = dict(os.environ, GOWORK="off", GOPROXY="off", GOTOOLCHAIN="local")
    version = subprocess.check_output([cli, "--version"], text=True).split()[-1]
    manifest = here.parent / "examples.json"
    if manifest.exists() and json.loads(manifest.read_text())["version"] != version:
        raise ValueError("CLI and examples versions differ")
    source = here / "runtime/go"
    if runtime:
        info = json.loads((runtime / "runtime.json").read_text())
        if (info.get("package") != "runtime" or info["version"] != version or info["runtimeReaderContract"] != "1.0"
                or set(info["languages"]["go"]) != {"json", "bin", "messagepack"}):
            raise ValueError("Incompatible Runtime ZIP")
        source = runtime / "runtime/go"
    for file in ("go.mod", "reader.go", "messagepack.go"):
        if not (source / file).is_file():
            raise ValueError(f"Missing Go Runtime file {file}")
    with tempfile.TemporaryDirectory() as tmp:
        root = Path(tmp)
        env["GOMODCACHE"] = str(root / "empty-cache")
        for name in ("Content", "data", "meta", "i18n"):
            shutil.copytree(project / name, root / name)
        shutil.copyfile(project / "ConfigForge.toml", root / "ConfigForge.toml")
        shutil.copyfile(here / "go_check.go", root / "go_check.go")
        shutil.copytree(source, root / "forge")
        module = "github.com/watsonsong/ConfigForge/runtime/go"
        (root / "go.mod").write_text(
            f"module sample\n\ngo 1.26.0\nrequire {module} v0.0.0\nreplace {module} => ./forge\n")
        def run(*args):
            subprocess.run(args, cwd=root, env=env, check=True, timeout=180)
        run(cli, "--project", "ConfigForge.toml", "--target", "client", "--target", "server")
        run("go", "vet", "-mod=readonly", "./out/client_code/go", "./out/server_code/go")
        run("go", "build", "-mod=readonly", *(["-race"] if race else []), "-o", "check.exe", "go_check.go")
        run(root / "check.exe")
        code = root / "out/client_code/go/config_gen.go"
        before = code.read_bytes()
        materials = root / "data/materials.csv"
        materials.write_bytes(materials.read_bytes().replace(b"2001,Iron Ore,2,5,", b"2001,Iron Ore,2,6,"))
        run(cli, "--project", "ConfigForge.toml", "--target", "client", "--target", "server")
        if before != code.read_bytes():
            raise ValueError("Data-only edit changed Go code")
        run(root / "check.exe", "updated")


if __name__ == "__main__":
    parser = argparse.ArgumentParser()
    parser.add_argument("cli", type=Path)
    parser.add_argument("--runtime", type=Path)
    parser.add_argument("--race", action="store_true")
    args = parser.parse_args()
    check(args.cli.resolve(), Path(__file__).resolve().parents[1] / "standard", args.runtime, args.race)
