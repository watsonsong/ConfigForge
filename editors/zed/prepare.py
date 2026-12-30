#!/usr/bin/env python3
# SPDX-License-Identifier: Apache-2.0
"""Assemble a local Zed dev extension without publishing generated parser sources."""
import json
import os
from pathlib import Path
import re
import shutil
import subprocess
import sys

HERE = Path(__file__).resolve().parent
GRAMMAR = HERE.parent / "tree-sitter-cfs"
CLI = GRAMMAR / "node_modules/.bin" / ("tree-sitter.cmd" if os.name == "nt" else "tree-sitter")
OUTPUT = HERE / "target"
CACHE = OUTPUT / "tree-sitter-cache"


def tree(*args, capture=False):
    return subprocess.run(
        [CLI, *args], cwd=GRAMMAR, check=True, text=True,
        env={**os.environ, "XDG_CACHE_HOME": str(CACHE)},
        stdout=subprocess.PIPE if capture else None,
    ).stdout


def snapshot():
    # Zed checks out a Git revision even for a file:// grammar. Keep snapshots
    # outside the source tree and never commit into the developer's checkout.
    repo = OUTPUT / "grammar-repo"
    repo.mkdir(parents=True, exist_ok=True)

    def git(*args):
        return subprocess.check_output(
            ["git", "-C", repo, *args], text=True,
            env={k: v for k, v in os.environ.items() if not k.startswith("GIT_")},
        ).strip()

    git("init", "-q")
    shutil.copytree(GRAMMAR / "src", repo / "src", dirs_exist_ok=True)
    git("add", "-f", "src")
    digest = git("write-tree")
    ref = "refs/tags/cfs-" + digest
    if not git("tag", "--list", "cfs-" + digest):
        rev = git("-c", "user.name=ConfigForge", "-c", "user.email=build@localhost",
                  "commit-tree", digest, "-m", "Generated CFS grammar")
        git("update-ref", ref, rev)
    rev = git("rev-parse", ref)
    git("update-ref", "HEAD", rev)
    return repo.as_uri(), rev


def convert_snippets(source):
    # Zed creates an empty selection for a bare mirror such as $1. Give
    # each occurrence the same default so Tab also works without typing.
    snippets = json.loads(source.replace("${1|true,false|}", "${1:true}"))
    for snippet in snippets.values():
        body = "\n".join(snippet["body"])
        defaults = dict(re.findall(r"\$\{(\d+):([^}]+)\}", body))
        body = re.sub(r"\$([1-9]\d*)", lambda m: "${" + m[1] + ":" + defaults[m[1]] + "}", body)
        snippet["body"] = body.split("\n")
    return json.dumps(snippets, indent=2, ensure_ascii=False) + "\n"


def check_snippets(dest):
    snippets = json.loads((dest / "snippets/cfs.json").read_text())
    samples = []
    for snippet in snippets.values():
        body = "\n".join(snippet["body"])
        assert not re.search(r"\$[1-9]", body), body
        body = re.sub(r"\$\{\d+:([^}]+)\}", r"\1", body)
        if snippet["prefix"] == "collection":
            assert 'csv("items.csv")' in body and "by_id(id)" in body
        prefix = snippet["prefix"]
        if prefix == "export":
            body = "target example {" + body + "}"
        elif prefix in {"source", "xlsx", "index"}:
            body = "collection example {" + body + "}"
        elif body.startswith("@"):
            body = "struct Example { " + body + " value: u32; }"
        elif prefix == "list-field":
            body = "struct Example { " + body + " }"
        samples.append(body)
    sample = OUTPUT / "snippets.cfs"
    sample.write_text("\n".join(samples))
    tree("parse", "-q", sample)


def check(dest):
    check_snippets(dest)
    fixtures = HERE.parents[1] / "tests/fixtures"
    examples = sorted(fixtures.glob("editor*/*.cfs"))
    assert len(examples) >= 2
    tree("parse", "-q", *examples)
    for query in (HERE / "languages/cfs").glob("*.scm"):
        result = tree("query", query, *examples, capture=True)
        assert "capture:" in result, query
        if query.stem == "outline":
            assert "items" in result and "state" in result and "list<Recipient>" in result, result
    for task in json.loads((HERE / "tasks.json").read_text()):
        assert task["command"] == "config-forge"
        assert task["args"][:4] == ["--project", "ConfigForge.cfs", "--target", "client"]


def main():
    if not CLI.exists():
        sys.exit("Run npm ci --prefix editors/tree-sitter-cfs first")
    OUTPUT.mkdir(exist_ok=True)
    tree("generate", "--abi", "14")
    url, revision = snapshot()
    dest = OUTPUT / "dev"
    for directory in ("languages", "src"):
        shutil.copytree(HERE / directory, dest / directory, dirs_exist_ok=True)
    binary = HERE.parents[1] / "target/debug" / ("config-forge.exe" if os.name == "nt" else "config-forge")
    if binary.is_file():
        (dest / "src/local_cli.txt").write_text(str(binary), encoding="utf-8")
    for name in ("Cargo.toml", "Cargo.lock"):
        shutil.copyfile(HERE / name, dest / name)
    (dest / "snippets").mkdir(exist_ok=True)
    snippets = (HERE.parent / "vscode/snippets/cfs.json").read_text()
    (dest / "snippets/cfs.json").write_text(convert_snippets(snippets))
    template = (HERE / "extension.toml.in").read_text()
    (dest / "extension.toml").write_text(template.replace("@REPOSITORY@", url).replace("@REV@", revision))
    if "--check" in sys.argv:
        check(dest)
    print("Zed → Install Dev Extension →", dest)


if __name__ == "__main__":
    main()
