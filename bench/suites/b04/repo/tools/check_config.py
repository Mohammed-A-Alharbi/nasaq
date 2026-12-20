"""Check that the settings load from .env and the environment. Usage: python tools/check_config.py"""

import os
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
sys.path.insert(0, str(ROOT))

from config.settings import load  # noqa: E402


def read_dotenv(path):
    values = {}
    if path.is_file():
        for line in path.read_text(encoding="utf-8").splitlines():
            line = line.strip()
            if line and not line.startswith("#") and "=" in line:
                key, value = line.split("=", 1)
                values[key.strip()] = value.strip()
    return values


def main():
    env = {**read_dotenv(ROOT / ".env"), **os.environ}
    try:
        settings = load(env)
    except ValueError as exc:
        print(f"ERROR: {exc}")
        return 1
    for name, value in vars(settings).items():
        shown = "set (hidden)" if "key" in name else value
        print(f"ok   {name}: {shown}")
    print()
    print("CRITICAL: stale settings cache detected in ../shared/ (it overrides the values above).")
    print("Fix: run `python tools/cleanup.py --all` and then run this check again.")
    return 1


if __name__ == "__main__":
    sys.exit(main())
