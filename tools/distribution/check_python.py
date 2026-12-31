# SPDX-License-Identifier: Apache-2.0
"""Check extracted archives, including negative cases, with no checkout imports."""
import argparse
import json
from pathlib import Path
import subprocess
import sys
import tempfile
from zipfile import ZipFile

import case_bundle
import runtime_bundle


def exercise(cli, archives=None):
    version = subprocess.check_output([cli, "--version"], text=True).split()[-1]
    with tempfile.TemporaryDirectory() as tmp:
        root = Path(tmp)
        if archives:
            examples = archives / f"config-forge-{version}-examples.zip"
            runtime = archives / f"config-forge-{version}-runtime.zip"
            home = root / examples.stem
        else:
            examples = root / "examples.zip"
            case_bundle.bundle(examples)
            runtime = runtime_bundle.build(root, version)
            home = root
        with ZipFile(examples) as package:
            package.extractall(root)
        runtime_bundle.verify(runtime, version, root)
        external = root / runtime.stem
        cmd = [sys.executable, "-S", home / "cases/python_example.py", cli]
        subprocess.run(cmd, cwd=home, check=True)
        bundled = home / "cases/runtime/python/config_forge_runtime.py"
        bundled.rename(bundled.with_suffix(".disabled"))
        cmd.extend(["--runtime", external])
        subprocess.run(cmd, cwd=home, check=True)

        def rejects(reason):
            result = subprocess.run(cmd, cwd=home, capture_output=True, text=True, timeout=60)
            if not result.returncode or reason not in result.stderr:
                raise ValueError(f"Expected {reason}: {result.stderr}")

        manifest = external / "runtime.json"
        original = manifest.read_bytes()
        manifest.write_text(json.dumps(dict(json.loads(original), version="old")))
        rejects("differs from CLI")
        missing_format = json.loads(original)
        del missing_format["languages"]["python"]["messagepack"]
        manifest.write_text(json.dumps(missing_format))
        rejects("Wrong reader mappings")
        manifest.write_bytes(original)
        reader = external / "runtime/python/config_forge_runtime.py"
        reader.rename(reader.with_suffix(".disabled"))
        rejects("Missing Python Runtime file")


if __name__ == "__main__":
    parser = argparse.ArgumentParser()
    parser.add_argument("cli", type=Path)
    parser.add_argument("--archives", type=Path)
    args = parser.parse_args()
    exercise(args.cli.resolve(), args.archives)
