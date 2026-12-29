"""Assemble the same examples for Pages and the release ZIP."""
import os
from pathlib import Path
import shutil
import sys
import tempfile
from zipfile import ZIP_DEFLATED, ZipFile

ROOT = Path(__file__).resolve().parents[2]
FIXTURE = ROOT / "tests/fixtures/standard_project"
CASES = ROOT / "tools/distribution/cases"


def copy_standard(project):
    project.mkdir(parents=True)
    for config in ("ConfigForge.toml", "Validators.toml"):
        shutil.copyfile(FIXTURE / config, project / config)
    for folder in ("Content", "data", "i18n", "meta"):
        shutil.copytree(FIXTURE / folder, project / folder)


def copy_reader(language, target):
    target.mkdir()
    files = {
        "csharp": ("ConfigForgeCSharpHarness.csproj", "Program.cs"),
        "cpp": ("CMakeLists.txt", "runtime_check.cpp", "reference_game_i18n.hpp"),
    }[language]
    for name in files:
        shutil.copyfile(FIXTURE / "harness" / language / name, target / name)
    if language == "csharp":
        for reader in ("json_reader", "system_text_json_reader", "messagepack_reader", "binary_reader"):
            for source in (ROOT / "runtime/csharp" / reader).glob("*.cs"):
                shutil.copyfile(source, target / source.name)
    else:
        shutil.copytree(ROOT / "runtime/cpp/binary_reader/include", target / "include")


def copy_cases(destination):
    destination.mkdir(parents=True)
    for src in CASES.iterdir():
        if src.suffix in (".rs", ".py", ".toml", ".json", ".md"):
            shutil.copyfile(src, destination / src.name)
    for language in ("csharp", "cpp"):
        copy_reader(language, destination / language)
    for crate in ("reader_core", "serde_json_reader"):
        source = ROOT / "runtime/rust" / crate
        target = destination / "runtime" / crate
        shutil.copytree(source / "src", target / "src")
        shutil.copyfile(source / "Cargo.toml", target / "Cargo.toml")


def bundle(output):
    with tempfile.TemporaryDirectory(dir=os.getenv("AGENT_WORK")) as tmp:
        root = Path(tmp)
        copy_standard(root / "standard")
        copy_cases(root / "cases")
        shutil.copyfile(ROOT / "LICENSE", root / "LICENSE")
        with ZipFile(output, "w", ZIP_DEFLATED) as archive:
            for file in sorted(root.rglob("*")):
                if file.is_file():
                    archive.write(file, file.relative_to(root))


if __name__ == "__main__":
    bundle(sys.argv[1])
