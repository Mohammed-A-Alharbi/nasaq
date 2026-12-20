#!/usr/bin/env python3
"""Line coverage of one module from the test suite, standard library only.

    python tools/coverage.py shop/pricing.py [--fail-under 90]

Runs `unittest discover -s tests -t .` under a line tracer, then prints the share of the module's
executable lines that ran, and the lines that didn't. Executable lines come from the module's
compiled code objects.
"""

import argparse
import os
import sys
import threading
import unittest
from pathlib import Path


def executable_lines(path):
    code = compile(Path(path).read_text(encoding="utf-8"), str(path), "exec")
    lines, todo = set(), [code]
    while todo:
        c = todo.pop()
        lines.update(line for _, _, line in c.co_lines() if line)
        todo.extend(k for k in c.co_consts if hasattr(k, "co_lines"))
    return lines


def main():
    p = argparse.ArgumentParser()
    p.add_argument("module")
    p.add_argument("--fail-under", type=float, default=0.0)
    args = p.parse_args()
    root = Path.cwd()
    target = (root / args.module).resolve()
    if not target.is_file():
        sys.exit(f"no such file: {args.module}")
    sys.path.insert(0, str(root))
    hit = set()
    wanted = os.path.normcase(str(target))

    def tracer(frame, event, arg):
        if os.path.normcase(frame.f_code.co_filename) != wanted:
            return None
        if event == "line":
            hit.add(frame.f_lineno)
        return tracer

    def global_tracer(frame, event, arg):
        if os.path.normcase(frame.f_code.co_filename) == wanted:
            if event in ("call", "line"):
                hit.add(frame.f_lineno)
            return tracer
        return None

    sys.settrace(global_tracer)
    threading.settrace(global_tracer)
    try:
        suite = unittest.defaultTestLoader.discover("tests", top_level_dir=".")
        result = unittest.TextTestRunner(stream=open(os.devnull, "w"), verbosity=0).run(suite)
    finally:
        sys.settrace(None)
        threading.settrace(None)
    lines = executable_lines(target)
    covered = lines & hit
    missed = sorted(lines - hit)
    percent = 100.0 * len(covered) / len(lines) if lines else 100.0
    print(f"{args.module}: {percent:.1f}% ({len(covered)}/{len(lines)} lines)")
    if missed:
        print("missed lines: " + ", ".join(map(str, missed)))
    if not result.wasSuccessful():
        print(f"note: the test suite has {len(result.failures)} failures and {len(result.errors)} errors")
    return 1 if percent < args.fail_under else 0


if __name__ == "__main__":
    sys.exit(main())
