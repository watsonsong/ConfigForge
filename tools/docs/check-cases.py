"""Run the downloadable projects with the same CLI as the manual."""
import os
from pathlib import Path
import subprocess
import sys
import tempfile
from zipfile import ZipFile

root = Path(__file__).resolve().parents[2]
binary = root / "target/debug" / ("config-forge.exe" if os.name == "nt" else "config-forge")
with tempfile.TemporaryDirectory(dir=os.environ.get("AGENT_WORK")) as work:
    with ZipFile(root / "target/public-docs/pages/game-systems.zip") as archive:
        archive.extractall(work)
    for name in ("csharp", "cpp", "inventory", "targets", "leveling", "loot", "quests"):
        subprocess.run([sys.executable, "cases/run.py", name, "--output", "demo-" + name,
                        "--cli", binary], cwd=work, check=True,
                       env=dict(os.environ, CARGO_TARGET_DIR=str(Path(work) / "target")))
