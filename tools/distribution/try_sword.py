"""Run the packaged sword exercise from a checkout without downloading artifacts."""
import argparse
import os
from pathlib import Path
import shutil
import subprocess
import tempfile

from case_bundle import CASES, ROOT, SHARED, SWORD, check_sword, copy_sword
from cases.run import find_tool


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--cli", type=Path, default=ROOT / "target/debug" /
                        ("config-forge.exe" if os.name == "nt" else "config-forge"))
    binary = parser.parse_args().cli.resolve()
    if not binary.is_file():
        parser.error("Run cargo build --locked first or specify --cli PATH")
    lua = find_tool("lua")
    with tempfile.TemporaryDirectory(dir=os.getenv("AGENT_WORK")) as tmp:
        root = Path(tmp)
        copy_sword(root / "sword")
        (root / "cases").mkdir()
        for ext in ("py", "lua"):
            shutil.copyfile(CASES / f"read_sword.{ext}", root / f"cases/read_sword.{ext}")
        print((root / SWORD).read_text(encoding="utf-8"), flush=True)
        subprocess.run([binary, "--project", SWORD, *SHARED[SWORD]], cwd=root, check=True)
        check_sword(root, binary, lua)
        print("PASS Iron Sword 1001 · 15 → 150 (CF_VALIDATION_RANGE_VIOLATION) → 16 → 15")
        print("Verified JSON" + (" + generated Lua get_by_id(1001)" if lua else " (Lua not installed)"))


if __name__ == "__main__":
    main()
