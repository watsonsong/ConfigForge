# SPDX-License-Identifier: Apache-2.0
"""Shared build matrix, release inventory and draft promotion. Python 3.11+."""
import hashlib
import json
import os
from pathlib import Path
import re
import stat
import subprocess
import sys
import tarfile
import tempfile
import tomllib
import zipfile

import runtime_bundle

PLATFORMS = [
    ("linux-x64-gnu", "ubuntu-24.04", "x86_64-unknown-linux-gnu"),
    ("linux-x64-musl", "ubuntu-24.04", "x86_64-unknown-linux-musl"),
    ("macos-arm64", "macos-26", "aarch64-apple-darwin"),
    ("macos-x64", "macos-15-intel", "x86_64-apple-darwin"),
    ("windows-x64", "windows-latest", "x86_64-pc-windows-msvc"),
]


def matrix(version):
    if version:
        cargo = tomllib.loads(Path("Cargo.toml").read_text())["package"]["version"]
        editor = json.loads(Path("editors/vscode/package.json").read_text())["version"]
        if version != cargo or version != editor:
            raise ValueError(f"Tag {version}, Cargo {cargo} and VSIX {editor} must agree")
    return {"include": [dict(suffix=s, os=os_name, target=t)
                        for s, os_name, t in PLATFORMS if version or not s.endswith("musl")]}


def inventory(version):
    prefix = f"config-forge-{version}-"
    files = {prefix + s + (".zip" if s == "windows-x64" else ".tar.gz")
             for s, _, _ in PLATFORMS}
    files.update(prefix + kind + ".zip" for kind in ("examples", "docs", "skill", "runtime"))
    files.add(f"configforge-cfs-{version}.vsix")
    return files


def digest(path):
    with path.open("rb") as stream:
        return hashlib.file_digest(stream, "sha256").hexdigest()


def verify(root, version, *, create=False):
    expected = inventory(version)
    if not create:
        expected.add("SHA256SUMS")
    diff = expected.symmetric_difference(p.name for p in root.iterdir())
    if diff:
        raise ValueError(f"Missing or unexpected release files: {sorted(diff)}")
    vsix = root / f"configforge-cfs-{version}.vsix"
    with zipfile.ZipFile(vsix) as package:
        if json.loads(package.read("extension/package.json"))["version"] != version:
            raise ValueError("VSIX version differs from tag")
    with zipfile.ZipFile(root / f"config-forge-{version}-examples.zip") as examples:
        if examples.read(f"config-forge-{version}-examples/configforge-cfs.vsix") != vsix.read_bytes():
            raise ValueError("Examples contain a different VSIX")
    prefix = f"config-forge-{version}-"
    runtime_bundle.verify(root / (prefix + "runtime.zip"), version)
    with zipfile.ZipFile(root / (prefix + "docs.zip")) as docs:
        manual = docs.read("index.html")
    for platform, _, _ in PLATFORMS:
        name = prefix + platform
        page = name + "/index.html"
        if platform == "windows-x64":
            with zipfile.ZipFile(root / (name + ".zip")) as archive:
                binaries = [f for f in archive.infolist() if f.filename.split("/")[-1] == "config-forge.exe"]
                if (len(binaries) != 1 or binaries[0].filename != name + "/config-forge.exe"
                        or stat.S_IFMT(binaries[0].external_attr >> 16) not in (0, stat.S_IFREG)):
                    raise ValueError(f"Invalid executable layout in {name}")
                bundled = archive.read(page)
        else:
            with tarfile.open(root / (name + ".tar.gz")) as archive:
                binaries = [f for f in archive if f.name.split("/")[-1] == "config-forge"]
                if len(binaries) != 1 or binaries[0].name != name + "/config-forge" or not binaries[0].isfile():
                    raise ValueError(f"Invalid executable layout in {name}")
                bundled = archive.extractfile(page).read()
        if bundled != manual:
            raise ValueError(f"Different user manual in {name}")
    sums = root / "SHA256SUMS"
    data = "".join(f"{digest(root / name)}  {name}\n" for name in sorted(inventory(version)))
    if create:
        sums.write_bytes(data.encode())
    elif sums.read_bytes() != data.encode():
        raise ValueError("Checksum mismatch")
    return digest(sums)


def gh(*args):
    return subprocess.check_output(["gh", *args], text=True).strip()


def release(root, tag, mode):
    if mode not in ("draft", "publish"):
        raise ValueError("Invalid release mode")
    version = tag[1:]
    checksum = verify(root, version)
    sha = subprocess.check_output(["git", "rev-parse", "HEAD"], text=True).strip()
    repo = os.environ["GITHUB_REPOSITORY"]

    def check_tag():
        if gh("api", f"repos/{repo}/commits/{tag}", "--jq", ".sha") != sha:
            raise ValueError("Remote tag changed")

    check_tag()
    # Drafts are visible to the write token. Fail closed on API errors.
    tags = gh("api", "--paginate", f"repos/{repo}/releases", "--jq", ".[].tag_name").splitlines()
    marker = f"ConfigForge {tag} · {sha} · SHA256SUMS "
    if tag not in tags:
        notes = (f"{marker}{checksum}\n\n"
                 "Verify downloads with SHA256SUMS. Extract your platform archive and add "
                 "its directory to PATH. Open index.html for the offline manual.\n\n"
                 "Optional downloads: install the VSIX in VS Code, extract the skill ZIP "
                 "into your agent's skills directory, or open the docs ZIP separately. "
                 "For game integration, extract the matching runtime ZIP and follow its README.md. "
                 "From the examples directory run "
                 "`config-forge --project standard/ConfigForge.toml --target client --dry-run`.")
        gh("release", "create", tag, "--draft", "--verify-tag", "--generate-notes",
           "--notes", notes, "--title", f"ConfigForge {tag}", *map(str, sorted(root.iterdir())))
    info = json.loads(gh("release", "view", tag, "--json", "isDraft,body,assets"))
    if not info["isDraft"] or not info["body"].startswith(marker):
        raise ValueError("Already published or unrelated draft")
    # A rebuild can have different archive timestamps. Promote the original verified bytes.
    if sorted(a["name"] for a in info["assets"]) != sorted(inventory(version) | {"SHA256SUMS"}):
        raise ValueError("Incomplete or unexpected draft assets")
    with tempfile.TemporaryDirectory() as tmp:
        gh("release", "download", tag, "--dir", tmp)
        original = verify(Path(tmp), version)
        if not info["body"].startswith(marker + original):
            raise ValueError("Draft content differs from its original checksum")
    check_tag()
    if mode == "publish":
        gh("release", "edit", tag, "--draft=false", "--verify-tag")


if __name__ == "__main__":
    command = sys.argv[1]
    if command == "matrix":
        print(json.dumps(matrix(os.environ.get("VERSION"))))
    else:
        tag = os.environ["TAG"]
        if not re.fullmatch(r"v(?:0|[1-9]\d*)(?:\.(?:0|[1-9]\d*)){2}", tag):
            raise ValueError("Expected stable vX.Y.Z")
        if command == "verify":
            verify(Path(sys.argv[2]), tag[1:], create=True)
        elif command == "release":
            release(Path(sys.argv[2]), tag, os.environ["MODE"])
        else:
            raise ValueError(command)
