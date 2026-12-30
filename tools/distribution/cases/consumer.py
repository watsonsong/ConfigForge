"""Only the harness comes from examples when integrating a standalone Runtime."""
import json
import shutil
from pathlib import Path

READERS = json.loads(Path(__file__).with_name("readers.json").read_text(encoding="utf-8"))
FORMATS = {lang: spec["formats"] for lang, spec in READERS.items() if "formats" in spec}
CS_MODULES = (*FORMATS["csharp"].values(), "system_text_json_reader")


def check_runtime(root, language, version):
    if language not in FORMATS:
        raise ValueError("--runtime supports csharp or cpp. Omit it to run a bundled example.")
    path = root / "runtime.json"
    if not path.is_file():
        raise ValueError(f"Missing {path}. Point --runtime at the extracted folder containing runtime.json.")
    manifest = json.loads(path.read_text(encoding="utf-8"))
    if not isinstance(manifest, dict) or manifest.get("package") != "runtime":
        raise ValueError("Expected runtime.json from the Runtime ZIP, not an examples package.")
    if manifest.get("version") != version:
        raise ValueError(f"Runtime version {manifest.get('version')} differs from CLI {version}. Download the same build.")
    languages = manifest.get("languages")
    if (manifest.get("runtimeReaderContract") != "1.0" or not isinstance(languages, dict)
            or languages.get(language) != FORMATS[language]):
        raise ValueError(f"Wrong {language} reader contract. Extract the matching Runtime ZIP.")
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
