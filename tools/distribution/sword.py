"""Extract the two files from the published quick start."""
from pathlib import Path
import re


def copy_sword(folder):
    guide = Path(__file__).resolve().parents[2] / "docs/Manual/README.md"
    source = guide.read_text(encoding="utf-8")
    folder.mkdir(parents=True)
    for name in ("items.csv", "ConfigForge.cfs"):
        marker = "**sword/" + name + "**"
        block = source.split(marker)[1].strip()
        code = re.match(r"```\w+\n(.*?)\n```", block, re.DOTALL)
        (folder / name).write_text(code[1] + "\n", encoding="utf-8")
