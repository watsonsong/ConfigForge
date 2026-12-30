# SPDX-License-Identifier: Apache-2.0
"""Build the portable reader sources and exercise consumers outside the checkout."""
import json
import os
from pathlib import Path
import subprocess
import sys
from zipfile import ZIP_DEFLATED, ZipFile

from cases.consumer import FORMATS
from case_bundle import ROOT, copy_cases, copy_standard, write_manifest

MODULES = {
    **{key: tuple(readers.values()) for key, readers in FORMATS.items()},
    "java": ("json_reader", "messagepack_reader", "binary_reader"),
    "rust": ("serde_json_reader", "serde_msgpack_reader", "binary_reader"),
    "typescript": ("json_reader", "messagepack_reader", "binary_reader"),
}


def contents(version):
    formats = {
        lang: dict(zip(("json", "messagepack", "bin"), readers))
        for lang, readers in MODULES.items()
    }
    formats["go"] = {"json": "reader.go", "bin": "reader.go", "messagepack": "messagepack.go"}
    formats["gdscript"] = {"json": "loader.gd", "bin": "loader.gd"}
    manifest = dict(package="runtime", version=version, runtimeReaderContract="1.0",
                    languages=formats)
    files = {
        "runtime.json": (json.dumps(manifest, indent=2) + "\n").encode(),
        "LICENSE": (ROOT / "LICENSE").read_bytes(),
        "README.md": Path(__file__).with_name("runtime.md").read_bytes(),
    }

    def include(folder, pattern):
        sources = sorted((ROOT / "runtime" / folder).glob(pattern))
        if not sources:
            raise ValueError(f"Missing runtime sources: {folder}/{pattern}")
        for source in sources:
            files[source.relative_to(ROOT).as_posix()] = source.read_bytes()

    for name in ("go.mod", "reader.go", "messagepack.go"):
        include("go", name)
    include("gdscript", "*.gd")
    include("cpp", "CMakeLists.txt")
    include("cpp", "cmake/ConfigForgeRuntimeConfig.cmake.in")
    for module in ("core", *MODULES["cpp"]):
        include("cpp/" + module, "include/**/*.hpp")
    for module in MODULES["cpp"][:2]:
        include("cpp/" + module, "CMakeLists.txt")
    for module in (*MODULES["csharp"], "system_text_json_reader"):
        include("csharp/" + module, "*.cs")
    for module in MODULES["java"]:
        include("java/" + module, "src/**/*.java")
    for module in ("reader_core", *MODULES["rust"]):
        include("rust/" + module, "Cargo.toml")
        include("rust/" + module, "src/**/*.rs")
    include("typescript", "package.json")
    include("typescript", "package-lock.json")
    for module in ("reader_core", *MODULES["typescript"], "loaders/node-fs"):
        for pattern in ("package.json", "tsconfig.json", "tsconfig.build.json", "src/**/*.ts"):
            include("typescript/" + module, pattern)
    return files


def build(destination, version):
    name = f"config-forge-{version}-runtime"
    path = destination / (name + ".zip")
    with ZipFile(path, "w", ZIP_DEFLATED) as archive:
        for relative, data in contents(version).items():
            archive.writestr(f"{name}/{relative}", data)
    return path


def verify(path, version, extract_to=None):
    prefix = f"config-forge-{version}-runtime/"
    with ZipFile(path) as archive:
        files = contents(version)
        if sorted(archive.namelist()) != sorted(prefix + key for key in files):
            raise ValueError("Unexpected runtime archive inventory")
        for key, data in files.items():
            if archive.read(prefix + key) != data:
                raise ValueError(f"Different runtime file: {key}")
        if extract_to:
            archive.extractall(extract_to)


def exercise(path, version, work, binary):
    verify(path, version, work)
    runtime = work / path.stem / "runtime"
    # Only test drivers and input tables come from the checkout.
    copy_standard(work / "standard")
    copy_cases(work / "cases", runtime)
    write_manifest(work, version)
    ts = runtime / "typescript"
    subprocess.run(["npm", "ci", "--include=dev", "--ignore-scripts"], cwd=ts, check=True)
    subprocess.run(["npm", "run", "build"], cwd=ts, check=True)
    env = dict(os.environ, AGENT_WORK=str(work.resolve()),
               PATH=str(ts / "node_modules/.bin") + os.pathsep + os.environ["PATH"])
    for language in MODULES:
        case = "inventory" if language == "rust" else language
        options = ["--runtime", runtime.parent.resolve()] if language in FORMATS else []
        subprocess.run([sys.executable, "cases/run.py", case, "--cli", binary.resolve(), *options],
                       cwd=work, env=env, check=True)
