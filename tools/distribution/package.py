# Copyright (c) 2026 ConfigForge contributors
# SPDX-License-Identifier: Apache-2.0
"""Build and smoke-test a native distribution from the repository root."""

import argparse
import os
from pathlib import Path
import re
import shlex
import shutil
import subprocess
import tempfile
import tomllib


def archive(directory, destination, fmt):
    filename = shutil.make_archive(
        str(destination / directory.name), fmt, directory.parent, directory.name
    )
    extracted = directory.parent / "unpacked"
    shutil.unpack_archive(filename, extracted)
    return extracted / directory.name


def check_commands(binary, document, cwd, *, queries=False):
    for line in document.read_text(encoding="utf-8").splitlines():
        if line.startswith("config-forge "):
            args = shlex.split(line)[1:]
            if (args[0] in ("schema", "validators")) != queries:
                continue
            subprocess.run([binary, *args], cwd=cwd, check=True,
                           stdout=subprocess.DEVNULL)


def check_schemas(binary, root):
    for kind in ("project", "meta", "validator", "yaml-project", "yaml-meta"):
        path = root / "schemas" / f"configforge-{kind}.schema.json"
        expected = subprocess.check_output([binary, "schema", kind], cwd=root)
        if path.read_bytes() != expected:
            raise RuntimeError(f"{path.name} differs from config-forge schema {kind}")

    config = tomllib.loads((root / ".taplo.toml").read_text(encoding="utf-8"))
    project_schema = Path("schemas/configforge-project.schema.json")
    inputs = set((root / "standard").glob("*.toml"))
    inputs.update((root / "standard/meta").glob("*.toml"))
    for rule in config["rule"]:
        path = Path(rule["schema"]["path"])
        if path != project_schema:
            raise ValueError(f"Expected a relative Taplo project schema path, got {path}")
        for pattern in rule["include"]:
            inputs.difference_update(root.glob(pattern))
    if inputs:
        raise ValueError(f"Missing Taplo schema mapping for {sorted(inputs)}")


def examples(work, destination, version, binary, guide):
    root = work / f"config-forge-{version}-examples"
    project = root / "standard"
    project.mkdir(parents=True)
    shutil.copy("tools/distribution/README.md", root)
    shutil.copy("LICENSE", root)
    fixture = Path("tests/fixtures/standard_project")
    for config in ("ConfigForge.toml", "Validators.toml"):
        shutil.copy(fixture / config, project)
    shutil.copytree("schemas", root / "schemas")
    shutil.copy("tools/distribution/.taplo.toml", root)
    for folder in ("Content", "data", "i18n", "meta"):
        shutil.copytree(fixture / folder, project / folder)

    unpacked = archive(root, destination, "zip")
    check_schemas(binary, unpacked)
    check_commands(binary, unpacked / "README.md", unpacked)
    check_commands(binary, guide, unpacked / "standard")
    if (unpacked / "standard/out").exists():
        raise RuntimeError("Example smoke test unexpectedly wrote outputs")


def package(args, work):
    version = os.environ["CONFIG_FORGE_VERSION"]
    if not re.fullmatch(r"[0-9A-Za-z][0-9A-Za-z.+-]*", version):
        raise ValueError("Invalid distribution version")
    name = f"config-forge-{version}-{args.platform}"
    root = work / name
    root.mkdir()
    for path in (args.binary, "LICENSE", "README.md", "README.zh-CN.md"):
        shutil.copy(path, root)
    shutil.copytree("skills/config-forge", root / "skills/config-forge")
    unpacked = archive(root, args.output, "zip" if args.binary.suffix == ".exe" else "gztar")
    binary = unpacked / args.binary.name
    actual = subprocess.check_output([binary, "--version"], cwd=unpacked, text=True)
    if actual.strip() != f"config-forge {version}":
        raise RuntimeError(f"Unexpected binary version: {actual}")
    guide = unpacked / "skills/config-forge/SKILL.md"
    for link in re.findall(r'\]\(([^)]+)\)', guide.read_text(encoding="utf-8")):
        if not (guide.parent / link).is_file():
            raise FileNotFoundError(link)
    check_commands(binary, guide, unpacked, queries=True)
    if args.examples:
        examples(work, args.output, version, binary, guide)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("binary", type=Path)
    parser.add_argument("platform")
    parser.add_argument("--examples", action="store_true")
    parser.add_argument("--output", type=Path, default=Path("target/distribution"))
    with tempfile.TemporaryDirectory() as temp:
        package(parser.parse_args(), Path(temp))
