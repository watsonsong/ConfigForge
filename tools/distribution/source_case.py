"""Source-tree launcher. This entry point is excluded from example packages."""
from pathlib import Path

from cases.run import main


if __name__ == "__main__":
    main(Path(__file__).resolve().parents[2])
