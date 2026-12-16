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


def archive(directory, destination, fmt):
    filename = shutil.make_archive(
        str(destination / directory.name), fmt, directory.parent, directory.name
    )
    extracted = directory.parent / "unpacked"
    shutil.unpack_archive(filename, extracted)
    return extracted / directory.name


def check_commands(binary, document, cwd):
    for line in document.read_text(encoding="utf-8").splitlines():
        if line.startswith("config-forge "):
            subprocess.run([binary, *shlex.split(line)[1:]], cwd=cwd, check=True,
                           stdout=subprocess.DEVNULL)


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
