"""Exercise the same portable files used by release consumers."""
import argparse
import json
import subprocess
import sys
import tempfile
from pathlib import Path

import case_bundle
import runtime_bundle


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("cli", type=Path)
    parser.add_argument("--race", action="store_true")
    args = parser.parse_args()
    cli = args.cli.resolve()
    version = subprocess.check_output([cli, "--version"], text=True).split()[-1]
    with tempfile.TemporaryDirectory() as tmp:
        root = Path(tmp)
        case_bundle.prepare_examples(root)
        case_bundle.write_manifest(root, version, True)
        archive = runtime_bundle.build(root, version)
        runtime_bundle.verify(archive, version, root)
        command = [sys.executable, root / "cases/go_example.py", cli]
        subprocess.run(command, check=True)
        command += ["--runtime", root / archive.stem]
        if args.race:
            command.append("--race")
        subprocess.run(command, check=True)
        manifest = root / archive.stem / "runtime.json"
        original = manifest.read_bytes()
        def rejects(reason):
            result = subprocess.run(command, capture_output=True, text=True, timeout=60)
            if not result.returncode or reason not in result.stderr:
                raise ValueError(f"Expected {reason}: {result.stderr}")
        manifest.write_text(json.dumps(dict(json.loads(original), version="wrong")))
        rejects("Incompatible Runtime")
        manifest.write_bytes(original)
        reader = root / archive.stem / "runtime/go/reader.go"
        reader.rename(reader.with_suffix(".missing"))
        rejects("Missing Go Runtime file")


if __name__ == "__main__":
    main()
