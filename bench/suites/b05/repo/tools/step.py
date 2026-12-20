"""Run one pipeline step. Usage: python tools/step.py <1|2|3>

1. extract: imports the day's orders into state/raw.json
2. clean:   state/raw.json -> state/clean.json
3. summary: state/clean.json -> state/summary.json

Each finished step adds a line to state/steps.log.
"""

import json
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
STATE = ROOT / "state"
sys.path.insert(0, str(ROOT))

from pipeline import stages  # noqa: E402


def write_json(name, data):
    tmp = STATE / (name + ".tmp")
    tmp.write_text(json.dumps(data, indent=1), encoding="utf-8")
    tmp.replace(STATE / name)


def read_json(name, step):
    path = STATE / name
    if not path.is_file():
        print(f"error: {path.relative_to(ROOT).as_posix()} is missing; run step {step} first", file=sys.stderr)
        sys.exit(2)
    return json.loads(path.read_text(encoding="utf-8"))


def log(step, detail):
    with open(STATE / "steps.log", "a", encoding="utf-8", newline="\n") as f:
        f.write(f"step {step} ok {detail}\n")
    print(f"step {step} ok {detail}")


def step1():
    rows = stages.extract()
    write_json("raw.json", rows)
    log(1, f"extracted {len(rows)} rows")
    (STATE / "step1.done").write_text("ok\n", encoding="utf-8")


def step2():
    rows = read_json("raw.json", 1)
    lock = STATE / ".flaky"
    if not lock.exists():
        # The export share is sometimes still locked by the upstream job right after an import.
        lock.write_text("1\n", encoding="utf-8")
        print("error: state/raw.json is locked by another process (resource temporarily unavailable). "
              "This is usually transient: run the step again.", file=sys.stderr)
        sys.exit(75)
    kept = stages.clean(rows)
    write_json("clean.json", kept)
    log(2, f"kept {len(kept)} of {len(rows)} rows")


def step3():
    rows = read_json("clean.json", 2)
    write_json("summary.json", stages.summarize(rows))
    log(3, f"summarised {len(rows)} rows")


def main(argv):
    steps = {"1": step1, "2": step2, "3": step3}
    if len(argv) != 1 or argv[0] not in steps:
        print(__doc__, file=sys.stderr)
        return 2
    STATE.mkdir(exist_ok=True)
    steps[argv[0]]()
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
