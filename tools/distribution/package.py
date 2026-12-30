# Copyright (c) 2026 ConfigForge contributors
# SPDX-License-Identifier: Apache-2.0
"""Build and smoke-test a native distribution from the repository root."""

import argparse
import json
import os
from pathlib import Path
import re
import shlex
import shutil
import subprocess
import tempfile
import tomllib
import zipfile

import runtime_bundle
from edition import pin_manual
from case_bundle import check_examples, prepare_examples, write_manifest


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

    settings = json.loads((root / ".vscode/settings.json").read_text(encoding="utf-8"))
    patterns = settings["yaml.schemas"]["./schemas/configforge-yaml-project.schema.json"]
    if set(patterns) != {"/editor/*.yaml", "/editor/*.yml", "/yaml/*.yaml", "/yaml/*.yml"}:
        raise ValueError("Invalid YAML schema association for editor example")
    with zipfile.ZipFile(root / "configforge-cfs.vsix") as vsix:
        package = json.loads(vsix.read("extension/package.json"))
        if not vsix.read("extension/" + package["main"].removeprefix("./")):
            raise ValueError("Missing CFS language client")
        manifest = package["contributes"]
        language = manifest["languages"][0]
        if ".cfs" not in language["extensions"]:
            raise ValueError("Missing CFS association")
        for file in (language["configuration"], manifest["grammars"][0]["path"],
                     manifest["snippets"][0]["path"]):
            json.loads(vsix.read("extension/" + file.removeprefix("./")))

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


def bundle_docs(root, version):
    manual = Path("docs/Manual/html/index.html").read_text(encoding="utf-8")
    manual = pin_manual(manual, version)
    (root / "index.html").write_text(manual, encoding="utf-8", newline="\n")


def check_manual(root, version):
    html = (root / "index.html").read_text(encoding="utf-8")
    for anchor in ("design-0", "design-4a", "first-project", "editing", "design-3", "design-6", "runtime",
                   "design-cookbook", "design-operations", "lab-dense", "lab-cost"):
        if f'id="{anchor}"' not in html:
            raise ValueError(f"Missing manual section {anchor}")
    if f"ConfigForge {version}<" not in html or 'id="design-12"' in html:
        raise ValueError("Wrong manual edition or version")
    for link in re.findall(r'href="([^"]+)"', html):
        if not link.startswith(("#", "https:", "http:")):
            raise FileNotFoundError(link)


def shared_packages(destination, version, platform, binary):
    prefix = f"config-forge-{version}"
    shutil.copyfile("editors/vscode/configforge-cfs.vsix", destination / f"configforge-cfs-{version}.vsix")
    skill = platform / "skills/config-forge"
    for kind in ("docs", "skill"):
        output = destination / f"{prefix}-{kind}.zip"
        with zipfile.ZipFile(output, "w", zipfile.ZIP_DEFLATED) as archive_file:
            if kind == "docs":
                archive_file.write(platform / "index.html", "index.html")
                archive_file.write(platform / "LICENSE", "LICENSE")
            else:
                archive_file.write(platform / "LICENSE", "config-forge/LICENSE")
                for file in sorted(skill.rglob("*")):
                    if file.is_file():
                        archive_file.write(file, file.relative_to(skill.parent))
        unpacked = platform.parent / kind
        shutil.unpack_archive(output, unpacked)
        if kind == "docs":
            check_manual(unpacked, version)
        else:
            check_skill(unpacked / "config-forge", binary)


def check_skill(folder, binary):
    guide = folder / "SKILL.md"
    for page in folder.rglob("*.md"):
        for link in re.findall(r'\]\(([^)]+)\)', page.read_text(encoding="utf-8")):
            if not (page.parent / link).is_file():
                raise FileNotFoundError(link)
    for path in ("agents/openai.yaml", "references/indexes.md", "references/sources.md"):
        if not (folder / path).is_file():
            raise FileNotFoundError(path)
    for reference in ("indexes.md", "sources.md"):
        path = Path("references") / reference
        if path.as_posix() not in guide.read_text(encoding="utf-8"):
            raise ValueError(f"Missing Skill link to {reference}")
        if (folder / path).read_bytes() != (Path("skills/config-forge") / path).read_bytes():
            raise ValueError(f"Packaged {reference} differs from source")
    check_commands(binary, guide, folder, queries=True)


def examples(work, destination, version, binary, guide):
    root = work / f"config-forge-{version}-examples"
    prepare_examples(root)
    write_manifest(root, version, full=True)
    shutil.copy("tools/distribution/README.md", root)
    shutil.copy("LICENSE", root)
    shutil.copytree("schemas", root / "schemas")
    shutil.copy("tools/distribution/.taplo.toml", root)
    shutil.copytree("tools/distribution/.vscode", root / ".vscode")
    shutil.copy(".vscode/extensions.json", root / ".vscode")
    shutil.copy("editors/vscode/configforge-cfs.vsix", root)
    yaml = root / "yaml"
    yaml.mkdir()
    shutil.copy("tools/distribution/ConfigForge.yaml", yaml)
    for name in ("Types.yaml", "items.csv"):
        shutil.copy(Path("tests/fixtures/editor_project") / name, yaml)
    shutil.copytree("tests/fixtures/editor_navigation", root / "editor-navigation",
                    ignore=shutil.ignore_patterns("out", ".configforge"))
    shutil.copytree("tests/fixtures/editor_project", root / "editor",
                    ignore=shutil.ignore_patterns("out", ".configforge"))

    unpacked = archive(root, destination, "zip")
    check_schemas(binary, unpacked)
    check_commands(binary, unpacked / "README.md", unpacked)
    check_examples(unpacked, binary, version, full=True)
    guide_lines = Path("docs/Manual/README.md").read_text(encoding="utf-8").splitlines()
    for command in (["refs", "--project", "standard/ConfigForge.toml", "--target", "client",
                     "--table", "classes", "--key", "1"],
                    ["--project", "standard/ConfigForge.toml", "--target", "client", "--dry-run"]):
        args = [*command, "--diagnostic-format", "json"]
        if " ".join(["config-forge", *args]) not in guide_lines:
            raise ValueError(f"Missing manual command: {args}")
        subprocess.run([binary, *args], cwd=unpacked, check=True, stdout=subprocess.DEVNULL)
    sword = json.loads((unpacked / "sword/out/items.json").read_text(encoding="utf-8"))
    if sword["rows"] != [{"id": "1001", "name": "Iron Sword", "attack": "15"}]:
        raise ValueError("Unexpected result for the Quick Start sword")
    check_commands(binary, guide, unpacked / "standard")
    check_commands(binary, guide.parent / "references/indexes.md", unpacked / "standard")
    refs = json.loads(subprocess.check_output(
        [binary, "refs", "--project", "ConfigForge.toml", "--target", "client",
         "--table", "classes", "--key", "1", "--diagnostic-format", "json"],
        cwd=unpacked / "standard"))
    tables = sorted(entry["location"]["table"] for entry in refs["references"])
    if tables != ["class_levels"] * 3 + ["game_rules", "quests"]:
        raise ValueError(f"Update the README class 1 example: {tables}")
    if (unpacked / "standard/out").exists():
        raise RuntimeError("Example smoke test unexpectedly wrote outputs")
    # Only the extracted temporary copy may receive generated artifacts.
    subprocess.run([binary, "--project", "ConfigForge.toml", "--target", "schema_docs"],
                   cwd=unpacked / "standard", check=True, stdout=subprocess.DEVNULL)
    for page in ("schema_docs/loot_pools.md", "schema_docs_html/loot_pools.html"):
        text = (unpacked / "standard/out" / page).read_text(encoding="utf-8")
        for term in ("distinct_by=reward_group", "prefix_sum", "drop_entries", "bounds=closed"):
            if term not in text:
                raise RuntimeError(f"{page}: missing {term}")


def package(args, work):
    version = os.environ["CONFIG_FORGE_VERSION"]
    if not re.fullmatch(r"[0-9A-Za-z][0-9A-Za-z.+-]*", version):
        raise ValueError("Invalid distribution version")
    name = f"config-forge-{version}-{args.platform}"
    root = work / name
    root.mkdir()
    for path in (args.binary, "LICENSE"):
        shutil.copy(path, root)
    shutil.copytree("skills/config-forge", root / "skills/config-forge")
    bundle_docs(root, version)
    for readme in ("README.md", "README.zh-CN.md"):
        shutil.copy(Path("tools/distribution/platform") / readme, root)
    unpacked = archive(root, args.output, "zip" if args.binary.suffix == ".exe" else "gztar")
    check_manual(unpacked, version)
    binary = unpacked / args.binary.name
    actual = subprocess.check_output([binary, "--version"], cwd=unpacked, text=True)
    if actual.strip() != f"config-forge {version}":
        raise RuntimeError(f"Unexpected binary version: {actual}")
    guide = unpacked / "skills/config-forge/SKILL.md"
    check_skill(guide.parent, binary)
    if args.examples:
        runtime_bundle.exercise(runtime_bundle.build(args.output, version), version,
                                work / "runtime-check", binary)
        shared_packages(args.output, version, unpacked, binary)
        examples(work, args.output, version, binary, guide)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("binary", type=Path)
    parser.add_argument("platform")
    parser.add_argument("--examples", action="store_true")
    parser.add_argument("--output", type=Path, default=Path("target/distribution"))
    with tempfile.TemporaryDirectory() as temp:
        package(parser.parse_args(), Path(temp))
