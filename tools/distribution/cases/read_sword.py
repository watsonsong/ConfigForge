"""Read the last successful sword export from the examples root."""
import json
from pathlib import Path
import sys

if len(sys.argv) != 2:
    raise SystemExit("Usage: python3 cases/read_sword.py EXPECTED_ATTACK")

path = Path("sword/out/items.json")
if not path.is_file():
    raise SystemExit(f"Missing {path}. Run the sword export from the examples root first.")
rows = json.loads(path.read_text(encoding="utf-8"))["rows"]
item = next((row for row in rows if int(row["id"]) == 1001), None)
if item is None:
    raise SystemExit("Item 1001 is missing")
attack = int(item["attack"])
if attack != int(sys.argv[1]):
    raise SystemExit(f"Expected attack={sys.argv[1]}, read {attack}. Check the last export and path.")
print(f'PASS sword · {item["name"]} · id=1001 · attack={attack}')
