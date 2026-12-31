"""Only the harness comes from examples when integrating a standalone Runtime."""
import json
import shutil
from pathlib import Path


def load_object(path):
    def unique(pairs):
        if len(dict(pairs)) != len(pairs):
            raise ValueError("Duplicate manifest key")
        return dict(pairs)

    value = json.loads(path.read_text(encoding="utf-8"), object_pairs_hook=unique)
    if not isinstance(value, dict):
        raise ValueError(f"Expected a JSON object in {path}")
    return value


READERS = load_object(Path(__file__).with_name("readers.json"))
FORMATS = {lang: spec["formats"] for lang, spec in READERS.items() if "formats" in spec}
CS_MODULES = (*FORMATS["csharp"].values(), "system_text_json_reader")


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


def projects(full):
    return {**SHARED, **FULL_ONLY} if full else SHARED


def example_manifest(version, full):
    return {"version": version, "package": "examples" if full else "game-systems",
            "cwd": ".", "projects": list(projects(full)),
            "readers": ["cases/read_sword.py", "cases/read_sword.lua", "cases/run.py", "cases/go_example.py", "cases/python_example.py"]}


def read_manifest(root, version=None, full=None):
    manifest = load_object(root / "examples.json")
    if full is None:
        full = manifest.get("package") == "examples"
    if version is None:
        version = manifest.get("version")
    if not isinstance(version, str) or not version.strip():
        raise ValueError("Invalid examples.json version")
    if manifest != example_manifest(version, full):
        raise ValueError("Unexpected examples.json package, version, cwd, projects or readers")
    for reader in manifest["readers"]:
        if not (root / reader).is_file():
            raise ValueError(f"Missing packaged reader: {reader}")
    return manifest


MODULES = {
    **FORMATS,
    "java": {"json": "json_reader", "messagepack": "messagepack_reader", "bin": "binary_reader"},
    "rust": {"json": "serde_json_reader", "messagepack": "serde_msgpack_reader", "bin": "binary_reader"},
    "typescript": {"json": "json_reader", "messagepack": "messagepack_reader", "bin": "binary_reader"},
}


def runtime_manifest(version):
    formats = {lang: dict(readers) for lang, readers in MODULES.items()}
    formats["python"] = dict.fromkeys(("json", "bin", "messagepack"), "config_forge_runtime.py")
    formats["go"] = {"json": "reader.go", "bin": "reader.go", "messagepack": "messagepack.go"}
    formats["gdscript"] = {"json": "loader.gd", "bin": "loader.gd"}
    return dict(package="runtime", version=version, runtimeReaderContract="1.0",
                languages=formats)


def verify_runtime(root, version):
    path = root / "runtime.json"
    if not path.is_file():
        raise ValueError(f"Missing {path}. Point --runtime at the extracted folder containing runtime.json.")
    manifest = load_object(path)
    if manifest.get("package") != "runtime":
        raise ValueError("Expected runtime.json from the Runtime ZIP, not an examples package.")
    if manifest.get("version") != version:
        raise ValueError(f"Runtime version {manifest.get('version')} differs from CLI {version}. Download the same build.")
    if manifest != runtime_manifest(version):
        raise ValueError("Wrong reader mappings or contract in Runtime ZIP")
    return manifest


def check_runtime(root, language, version):
    if language not in FORMATS:
        raise ValueError("--runtime supports csharp or cpp. Omit it to run a bundled example.")
    verify_runtime(root, version)
    folder = root / "runtime" / language
    if language == "csharp":
        missing = [key for key in CS_MODULES if not any((folder / key).glob("*.cs"))]
    else:
        missing = [key for key in ("core", "binary_reader") if not any((folder / key / "include").rglob("*.hpp"))]
        missing += [key for key in ("CMakeLists.txt", "cmake/ConfigForgeRuntimeConfig.cmake.in")
                    if not (folder / key).is_file()]
    if missing:
        raise ValueError(f"Missing {language} sources: {', '.join(missing)}. Extract the complete Runtime ZIP.")
    return folder


def copy_csharp(folder, project):
    for key in CS_MODULES:
        for source in (folder / key).glob("*.cs"):
            shutil.copyfile(source, project / source.name)


def install(language, folder, harness, files, project):
    project.mkdir()
    for file in files:
        shutil.copyfile(harness / file, project / file)
    if language == "csharp":
        copy_csharp(folder, project)
    else:
        shutil.copytree(folder, project / "runtime/cpp")
