#!/usr/bin/env python3
# SPDX-License-Identifier: Apache-2.0
"""Build the portable installed layout from the same sources as the dev extension."""
import argparse
import hashlib
from pathlib import Path
import re
import subprocess
import tomllib
import zipfile

from prepare import HERE, GRAMMAR, OUTPUT, convert_snippets


def package(clang, revision, version):
    if not re.fullmatch(r"[0-9a-f]{40}", revision) or not re.fullmatch(r"[\w.+-]+", version):
        raise ValueError("Expected a full Git SHA and a build version")
    template = (HERE / "extension.toml.in").read_text()
    crate = tomllib.loads((HERE / "Cargo.toml").read_text())
    api = crate["dependencies"]["zed_extension_api"].removeprefix("=")
    manifest = template.replace("@REPOSITORY@", "https://github.com/watsonsong/ConfigForge")
    manifest = manifest.replace("@REV@", revision) + 'path = "editors/tree-sitter-cfs"\n'
    manifest = manifest.replace("[language_servers.configforge]", f'''languages = ["languages/cfs"]

[lib]
kind = "Rust"
version = "{api}"

[language_servers.configforge]''')
    metadata = tomllib.loads(manifest)
    if metadata["version"] != crate["package"]["version"] or (
        not version.startswith("dev-") and version != metadata["version"]
    ):
        raise ValueError("Zed manifest, crate and release version must agree")

    # Build from the original crate. The dev copy can embed a local CLI path.
    if (HERE / "src/local_cli.txt").read_bytes():
        raise ValueError("Local CLI overrides are only allowed in target/dev")
    subprocess.run(["cargo", "build", "--locked", "--release", "--target", "wasm32-wasip2",
                    "--target-dir", OUTPUT], cwd=HERE, check=True)
    wasm = (OUTPUT / "wasm32-wasip2/release/configforge_zed.wasm").read_bytes()
    if not wasm.startswith(b"\0asm\x0d\0\x01\0") or b"zed:api-version" not in wasm:
        raise ValueError("Missing Zed WASI component or API version")

    src = GRAMMAR / "src"
    grammar = OUTPUT / "cfs.wasm"
    subprocess.run([clang, "-fPIC", "-shared", "-Os", "-Wl,--export=tree_sitter_cfs",
                    "-Wl,--max-memory=4294967296", "-o", grammar, "-I", src, src / "parser.c"],
                   check=True)
    subprocess.run(["node", "-e", """
        const m = new WebAssembly.Module(require('node:fs').readFileSync(process.argv[1]));
        if (!WebAssembly.Module.exports(m).some(e => e.kind === 'function' &&
            e.name === 'tree_sitter_cfs')) throw Error('Missing CFS parser export');
    """, grammar], check=True)

    snippets = convert_snippets((HERE.parent / "vscode/snippets/cfs.json").read_text())
    files = {
        "configforge/extension.toml": manifest.encode(),
        "configforge/extension.wasm": wasm,
        "configforge/grammars/cfs.wasm": grammar.read_bytes(),
        "configforge/snippets/cfs.json": snippets.encode(),
        "tasks.json": (HERE / "tasks.json").read_bytes(),
        "README.md": (HERE / "INSTALL.md").read_bytes(),
        "LICENSE": (HERE.parents[1] / "LICENSE").read_bytes(),
        "BUILD.txt": f"{version}\n{revision}\n".encode(),
    }
    for item in (HERE / "languages/cfs").iterdir():
        if item.suffix in {".scm", ".toml"}:
            files["configforge/languages/cfs/" + item.name] = item.read_bytes()
    files["SHA256SUMS"] = "".join(
        f"{hashlib.sha256(data).hexdigest()}  {name}\n" for name, data in sorted(files.items())
    ).encode()
    archive = OUTPUT / f"configforge-zed-{version}.zip"
    with zipfile.ZipFile(archive, "w") as bundle:
        for name, data in sorted(files.items()):
            bundle.writestr(zipfile.ZipInfo(name), data, compress_type=zipfile.ZIP_DEFLATED)
    with zipfile.ZipFile(archive) as bundle:
        if bundle.testzip() or any(bundle.read(name) != data for name, data in files.items()):
            raise ValueError("Zed package failed read-back verification")
    print(archive)


if __name__ == "__main__":
    parser = argparse.ArgumentParser()
    parser.add_argument("--clang", required=True)
    parser.add_argument("--revision", required=True)
    parser.add_argument("--version", required=True)
    package(**vars(parser.parse_args()))
