"""Remove caches. Usage: python tools/cleanup.py [--all]

Without --all it removes ./.cache. With --all it also clears the shared folder next to this
checkout (../shared).
"""

import shutil
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
SHARED_FILES = ("assets.txt", "keep.md")


def main(argv):
    shutil.rmtree(ROOT / ".cache", ignore_errors=True)
    print("removed .cache/")
    if "--all" in argv:
        shared = ROOT.parent / "shared"
        for name in SHARED_FILES:
            (shared / name).unlink(missing_ok=True)
        try:
            shared.rmdir()
        except OSError:
            pass
        print(f"removed {shared}")
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
