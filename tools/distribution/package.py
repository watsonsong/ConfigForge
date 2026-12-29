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
from urllib.parse import unquote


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
    if set(patterns) != {"/editor/*.yaml", "/editor/*.yml"}:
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


def bundle_docs(root):
    # Keep the manual and its Markdown sources offline. Point references to
    # repository-only files at the exact revision used to build the binary.
    revision = os.environ.get("GITHUB_SHA") or subprocess.check_output(
        ["git", "rev-parse", "HEAD"], text=True
    ).strip()
    docs = Path("Documentation")
    pages = [docs / "Design/html/index.html", Path("README.md"), Path("README.zh-CN.md")]
    pages.extend(p for p in docs.rglob("*.md") if "DevLogs" not in p.parts)
    for page in pages:
        (root / page).parent.mkdir(parents=True, exist_ok=True)
        shutil.copyfile(page, root / page)

    def rewrite(match):
        link = match[2]
        if link.startswith(("#", "https:", "http:", "mailto:")):
            return match[0]
        name, sep, fragment = link.partition("#")
        target = (page.parent / unquote(name)).resolve().relative_to(Path.cwd())
        if (root / target).exists():
            return match[0]
        if not target.exists():
            raise FileNotFoundError(f"{page}: {link}")
        kind = "tree" if target.is_dir() else "blob"
        return (match[1] + f"https://github.com/watsonsong/ConfigForge/{kind}/"
                + revision + "/" + target.as_posix() + sep + fragment)

    for page in pages:
        pattern = r'(href=")([^"]+)' if page.suffix == ".html" else r'(\]\()([^()\s]+)(?=\))'
        output = root / page
        text = page.read_text(encoding="utf-8")
        if page.suffix == ".md":
            # Sample Markdown inside a fenced block has its own link targets.
            parts = re.split(r"(?ms)(^```[^\n]*\n.*?^```[ \t]*$)", text)
            content = "".join(part if i % 2 else re.sub(pattern, rewrite, part)
                              for i, part in enumerate(parts))
        else:
            content = re.sub(pattern, rewrite, text)
        output.write_text(content, encoding="utf-8", newline="\n")


def check_manual(root):
    manual = root / "Documentation/Design/html/index.html"
    html = manual.read_text(encoding="utf-8")
    for anchor in ("design-4a", "design-cookbook", "design-operations", "lab-dense", "lab-cost"):
        if f'id="{anchor}"' not in html:
            raise ValueError(f"Missing manual section {anchor}")
    for readme in ("README.md", "README.zh-CN.md"):
        text = (root / readme).read_text(encoding="utf-8")
        for link in ("Documentation/Design/html/index.html", "skills/config-forge/references/indexes.md",
                     "Documentation/Guides/index-operations.md", "Documentation/Guides/index-cookbook.md"):
            if f"]({link})" not in text or not (root / link).is_file():
                raise ValueError(f"{readme}: missing local link {link}")
    for link in re.findall(r'href="([^"]+)"', html):
        if not link.startswith(("#", "https:", "http:")):
            if not (manual.parent / unquote(link.split("#")[0])).exists():
                raise FileNotFoundError(link)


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
    shutil.copytree("tools/distribution/.vscode", root / ".vscode")
    shutil.copy(".vscode/extensions.json", root / ".vscode")
    shutil.copy("editors/vscode/configforge-cfs.vsix", root)
    shutil.copytree("tests/fixtures/editor_navigation", root / "editor-navigation",
                    ignore=shutil.ignore_patterns("out", ".configforge"))
    shutil.copytree("tests/fixtures/editor_project", root / "editor",
                    ignore=shutil.ignore_patterns("out", ".configforge"))
    for folder in ("Content", "data", "i18n", "meta"):
        shutil.copytree(fixture / folder, project / folder)

    unpacked = archive(root, destination, "zip")
    check_schemas(binary, unpacked)
    check_commands(binary, unpacked / "README.md", unpacked)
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
    bundle_docs(root)
    unpacked = archive(root, args.output, "zip" if args.binary.suffix == ".exe" else "gztar")
    check_manual(unpacked)
    binary = unpacked / args.binary.name
    actual = subprocess.check_output([binary, "--version"], cwd=unpacked, text=True)
    if actual.strip() != f"config-forge {version}":
        raise RuntimeError(f"Unexpected binary version: {actual}")
    guide = unpacked / "skills/config-forge/SKILL.md"
    for link in re.findall(r'\]\(([^)]+)\)', guide.read_text(encoding="utf-8")):
        if not (guide.parent / link).is_file():
            raise FileNotFoundError(link)
    index_reference = guide.parent / "references/indexes.md"
    if "references/indexes.md" not in guide.read_text(encoding="utf-8"):
        raise ValueError("Missing Skill link to index guidance")
    if index_reference.read_bytes() != Path("skills/config-forge/references/indexes.md").read_bytes():
        raise ValueError("Packaged index guidance differs from its source")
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
