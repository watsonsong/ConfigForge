"""Assemble the same examples for Pages and the release ZIP."""
import json
import os
from pathlib import Path
import re
import shutil
import subprocess
import sys
import tempfile
from zipfile import ZIP_DEFLATED, ZipFile

from sword import copy_sword
from cases.consumer import READERS, copy_csharp

ROOT = Path(__file__).resolve().parents[2]
FIXTURE = ROOT / "tests/fixtures/standard_project"
CASES = ROOT / "tools/distribution/cases"


def copy_standard(project):
    project.mkdir(parents=True)
    for config in ("ConfigForge.toml", "Validators.toml"):
        shutil.copyfile(FIXTURE / config, project / config)
    for folder in ("Content", "data", "i18n", "meta"):
        shutil.copytree(FIXTURE / folder, project / folder)


def copy_reader(language, target, sources=ROOT / "runtime"):
    target.mkdir()
    for name in READERS[language]["files"]:
        shutil.copyfile(FIXTURE / "harness" / language / name, target / name)
    if language == "csharp":
        copy_csharp(sources / "csharp", target)
    elif language == "java":
        for reader in ("json", "messagepack", "binary"):
            package = Path("configforge/runtime") / reader
            src = sources / "java" / (reader + "_reader") / "src" / package
            (target / package).mkdir(parents=True)
            for source in src.glob("*.java"):
                shutil.copyfile(source, target / package / source.name)
    elif language == "typescript":
        runtime = sources / "typescript"
        shutil.copyfile(runtime / "reader_core/src/runtime_reader.ts", target / "runtime_reader_core.ts")
        for reader in ("binary", "json", "messagepack", "node_fs"):
            folder = "loaders/node-fs" if reader == "node_fs" else reader + "_reader"
            shutil.copyfile(runtime / folder / "src/runtime_loader.ts", target / f"runtime_loader_{reader}.ts")
    elif language == "cpp":
        shutil.copytree(sources / "cpp/binary_reader/include", target / "include")


def copy_cases(destination, sources=ROOT / "runtime"):
    destination.mkdir(parents=True)
    for src in CASES.iterdir():
        if src.suffix in (".rs", ".py", ".lua", ".toml", ".json", ".md"):
            shutil.copyfile(src, destination / src.name)
    coverage = destination / "coverage"
    coverage.mkdir()
    shutil.copyfile(FIXTURE.parent / "pool_counts.toml", destination / "pool_counts.toml")
    for file in ("ConfigForge.toml", "pools.csv", "entries.csv"):
        shutil.copyfile(FIXTURE.parent / "pool_counts" / file, coverage / file)
    for language in READERS:
        copy_reader(language, destination / language, sources)
    for crate in ("reader_core", "serde_json_reader"):
        source = sources / "rust" / crate
        target = destination / "runtime" / crate
        shutil.copytree(source / "src", target / "src")
        shutil.copyfile(source / "Cargo.toml", target / "Cargo.toml")


# Fixed argument vectors only. Documentation is checked against these, never executed.
SWORD = "sword/ConfigForge.cfs"
SHARED = {
    SWORD: ["--target", "client"],
    "standard/ConfigForge.toml": ["--target", "client", "--dry-run"],
}
FULL_ONLY = {
    "yaml/ConfigForge.yaml": ["--all-targets", "--dry-run"],
    "editor/ConfigForge.cfs": ["--all-targets", "--dry-run"],
}


def prepare_examples(root):
    copy_sword(root / "sword")
    copy_standard(root / "standard")
    copy_cases(root / "cases")
    shutil.copyfile(CASES / "go_check.go", root / "cases/go_check.go")
    shutil.copytree(ROOT / "runtime/go", root / "cases/runtime/go",
                    ignore=shutil.ignore_patterns("*_test.go"))
    example = root / "cases/godot"
    example.mkdir()
    for name in ("project.godot", "main.tscn", "export_presets.cfg", "check.gd"):
        shutil.copyfile(FIXTURE.parent / "godot" / name, example / name)


def projects(full):
    return {**SHARED, **FULL_ONLY} if full else SHARED


def example_manifest(version, full):
    return {"version": version, "package": "examples" if full else "game-systems",
                "cwd": ".", "projects": list(projects(full)),
                "readers": ["cases/read_sword.py", "cases/read_sword.lua", "cases/run.py", "cases/go_example.py"]}


def write_manifest(root, version, full=False):
    manifest = example_manifest(version, full)
    (root / "examples.json").write_text(json.dumps(manifest, indent=2) + "\n", encoding="utf-8")


def read_manifest(root, version, full):
    def unique(pairs):
        if len(dict(pairs)) != len(pairs):
            raise ValueError("Duplicate examples.json key")
        return dict(pairs)

    manifest = json.loads((root / "examples.json").read_text(encoding="utf-8"), object_pairs_hook=unique)
    if manifest != example_manifest(version, full):
        raise ValueError("Unexpected examples.json package, version, cwd, projects or readers")
    for reader in manifest["readers"]:
        if not (root / reader).is_file():
            raise ValueError(f"Missing packaged reader: {reader}")
    return manifest


def check_examples(root, binary, version, full=False, *, lua=None):
    manifest = read_manifest(root, version, full)
    actual = subprocess.check_output([binary, "--version"], cwd=root, text=True).strip()
    if actual != f"config-forge {version}":
        raise ValueError(f"Expected CLI and examples {version}, found {actual} and {manifest['version']}")
    guide = (ROOT / "docs/Manual/README.md").read_text(encoding="utf-8").splitlines()
    entries = projects(full)
    commands = {entry: ["--project", entry, *args] for entry, args in entries.items()}
    for args in commands.values():
        if " ".join(["config-forge", *args]) not in guide:
            raise ValueError(f"Quick Start command missing for {args}")
        subprocess.run([binary, *args], cwd=root, check=True, stdout=subprocess.DEVNULL)

    check_sword(root, binary, lua)
    print(f"PASS {manifest['package']} {version} - sword 15 -> invalid 150 -> 16 -> 15")


def check_sword(root, binary, lua=None):
    guide = (ROOT / "docs/Manual/README.md").read_text(encoding="utf-8").splitlines()
    csv = root / "sword/items.csv"
    original = csv.read_bytes()
    build = [binary, "--project", SWORD, *SHARED[SWORD]]

    def read(attack, success=True):
        for file in ("init.lua", "items.lua"):
            if not (root / "sword/out/game" / file).is_file():
                raise ValueError(f"Missing generated sword module: {file}")
        if lua:
            result = subprocess.run([lua, "cases/read_sword.lua", str(attack)], cwd=root, capture_output=True)
            if success:
                if result.returncode or result.stdout.split() != [b"Iron", b"Sword", str(attack).encode()]:
                    raise ValueError((result.stdout, result.stderr))
            elif not result.returncode or b"Expected attack" not in result.stderr:
                raise ValueError("Lua must detect stale sword data")
        command = ["cases/read_sword.py", str(attack)]
        if "python3 " + " ".join(command) not in guide:
            raise ValueError("Missing sword reader command")
        result = subprocess.run([sys.executable, *command], cwd=root, capture_output=True)
        if success:
            if result.returncode or b"PASS sword" not in result.stdout:
                raise ValueError(result.stderr)
        elif result.returncode == 0 or b"Expected attack" not in result.stderr:
            raise ValueError("The reader must detect stale sword data")

    read(15)
    read(16, success=False)
    try:
        csv.write_bytes(original.replace(b",15", b",150"))
        bad = subprocess.run(build, cwd=root, capture_output=True)
        if bad.returncode != 1 or b"CF_VALIDATION_RANGE_VIOLATION" not in bad.stderr:
            raise ValueError(f"Expected invalid attack to fail: {bad.stderr}")
        csv.write_bytes(original.replace(b",15", b",16"))
        subprocess.run(build, cwd=root, check=True, stdout=subprocess.DEVNULL)
        read(16)
        # Follow the quick start's optional column exercise in a disposable copy.
        cfs = root / SWORD
        schema = cfs.read_bytes()
        try:
            csv.write_bytes(original.replace(b"attack", b"attack,price").replace(b",15", b",15,80"))
            cfs.write_bytes(schema.replace(b"primary unique", b"price: u32;\n    primary unique"))
            subprocess.run(build, cwd=root, check=True, stdout=subprocess.DEVNULL)
            row = json.loads((root / "sword/out/items.json").read_bytes())["rows"][0]
            if row.get("price") != "80":
                raise ValueError("Sword column exercise did not export price")
            if lua:
                subprocess.run([lua, "cases/read_sword.lua", "15", "80"], cwd=root, check=True)
        finally:
            cfs.write_bytes(schema)
    finally:
        csv.write_bytes(original)
    subprocess.run(build, cwd=root, check=True, stdout=subprocess.DEVNULL)
    read(15)


def bundle(output):
    with tempfile.TemporaryDirectory(dir=os.getenv("AGENT_WORK")) as tmp:
        root = Path(tmp)
        prepare_examples(root)
        version = os.getenv("DOCS_VERSION") or os.getenv("CONFIG_FORGE_VERSION")
        if not version:
            cargo = (ROOT / "Cargo.toml").read_text(encoding="utf-8")
            version = re.search(r'^version = "([^"]+)"', cargo, re.M)[1]
        write_manifest(root, version)
        shutil.copyfile(ROOT / "LICENSE", root / "LICENSE")
        with ZipFile(output, "w", ZIP_DEFLATED) as archive:
            for file in sorted(root.rglob("*")):
                if file.is_file():
                    archive.write(file, file.relative_to(root))


if __name__ == "__main__":
    bundle(sys.argv[1])
