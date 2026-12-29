"""Run the downloadable projects with the same CLI as the manual."""
import json
import os
from pathlib import Path
import subprocess
import sys
import tempfile
from zipfile import ZipFile

root = Path(__file__).resolve().parents[2]
sys.path.insert(0, str(root / "tools/distribution"))
from case_bundle import check_examples

binary = root / "target/debug" / ("config-forge.exe" if os.name == "nt" else "config-forge")
with tempfile.TemporaryDirectory(dir=os.environ.get("AGENT_WORK")) as work:
    with ZipFile(root / "target/public-docs/pages/game-systems.zip") as archive:
        archive.extractall(work)
    version = subprocess.check_output([binary, "--version"], text=True).strip().split()[-1]
    check_examples(Path(work), binary, version)
    manifest = Path(work) / "examples.json"
    original = manifest.read_bytes()
    manifest.write_text(json.dumps({"version": "wrong-version"}), encoding="utf-8")
    mismatch = subprocess.run([sys.executable, "cases/run.py", "cpp", "--cli", binary],
                              cwd=work, capture_output=True)
    if mismatch.returncode != 2 or b"require config-forge wrong-version" not in mismatch.stderr:
        raise RuntimeError("Example runner accepted an incompatible CLI")
    manifest.write_bytes(original)
    for name in ("csharp", "cpp", "inventory", "targets", "leveling", "loot", "quests"):
        subprocess.run([sys.executable, "cases/run.py", name, "--output", "demo-" + name,
                        "--cli", binary], cwd=work, check=True,
                       env=dict(os.environ, CARGO_TARGET_DIR=str(Path(work) / "target")))
