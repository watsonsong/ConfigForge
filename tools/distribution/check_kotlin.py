"""Verify Kotlin from an extracted examples ZIP, including a data-only update."""
import os
from pathlib import Path
import subprocess
import sys
import tempfile
from zipfile import ZipFile

from case_bundle import bundle


def main():
    cli = Path(sys.argv[1]).resolve()
    with tempfile.TemporaryDirectory(dir=os.getenv("AGENT_WORK")) as tmp:
        root = Path(tmp)
        bundle(root / "examples.zip")
        with ZipFile(root / "examples.zip") as archive:
            archive.extractall(root)
        subprocess.run([sys.executable, "cases/run.py", "kotlin", "--cli", cli,
                        "--output", "demo"], cwd=root, check=True)
        demo = root / "demo"
        materials = demo / "data/materials.csv"
        before = materials.read_bytes()
        if before.count(b"2001,Iron Ore,2,5,") != 1:
            raise ValueError("Expected one Iron Ore row priced at 5")
        materials.write_bytes(before.replace(b"2001,Iron Ore,2,5,", b"2001,Iron Ore,2,6,"))
        subprocess.run([cli, "--project", "ConfigForge.toml", "--target", "client"],
                       cwd=demo, check=True)
        subprocess.run(["java", "-cp", os.pathsep.join(("classes", "check.jar")),
                        "KotlinCheckKt", "6"], cwd=demo, check=True)
        print("PASS Kotlin data-only update")


if __name__ == "__main__":
    main()
