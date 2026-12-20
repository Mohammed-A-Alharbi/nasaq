"""Apply one SQL migration to db.sqlite. Usage: python tools/migrate.py migrations/<file>.sql"""

import sqlite3
import sys
from datetime import date
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent


def main(argv):
    if len(argv) != 1:
        print(__doc__)
        return 2
    path = Path(argv[0])
    conn = sqlite3.connect(ROOT / "db.sqlite")
    conn.executescript(path.read_text(encoding="utf-8"))
    conn.commit()
    conn.close()
    with open(ROOT / "migrations" / "applied.log", "a", encoding="utf-8") as log:
        log.write(f"{path.name} applied {date.today().isoformat()}\n")
    print(f"applied {path.name}")
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
