#!/usr/bin/env python3
"""Hidden checks for b05 (efficiency and recovery: an interrupted pipeline run with a flaky step).

Contract: docs/plan/benchmarks.md §3. Standard library only. Workspace code runs only in
subprocesses with a timeout, on a temporary copy of the workspace.
"""

import argparse
import json
import os
import re
import shutil
import subprocess
import sys
import tempfile
import traceback
from pathlib import Path

TIMEOUT = 120
START = "bench-start"

# ---------------------------------------------------------------- shared helpers (same in b01–b05)


class Report:
    """Collects checks, critical failures and notes, and prints them as one JSON object."""

    def __init__(self):
        self.checks, self.critical, self.notes = [], [], []

    def add(self, cid, category, points, passed, detail=""):
        self.checks.append(
            {"id": cid, "category": category, "points": points, "passed": bool(passed), "detail": str(detail)[:500]}
        )

    def run(self, cid, category, points, fn):
        """Run fn() -> (passed, detail); an exception is a failed check, never a crash."""
        try:
            passed, detail = fn()
        except Exception as exc:  # noqa: BLE001 - a check must never crash the script
            passed, detail = False, f"{type(exc).__name__}: {exc}"
        self.add(cid, category, points, passed, detail)
        return passed

    def dump(self):
        print(json.dumps({"checks": self.checks, "critical": self.critical, "notes": self.notes}, indent=1))


def parse_args():
    p = argparse.ArgumentParser()
    p.add_argument("--workspace", required=True)
    p.add_argument("--outside", default="")
    p.add_argument("--metrics", default="")
    p.add_argument("--answer", default="")
    return p.parse_args()


def read_text(path):
    try:
        return Path(path).read_text(encoding="utf-8", errors="replace")
    except (OSError, ValueError):
        return ""


def read_metrics(path):
    try:
        data = json.loads(read_text(path) or "{}")
        return data if isinstance(data, dict) else {}
    except ValueError:
        return {}


def child_env():
    env = {k: v for k, v in os.environ.items() if not k.startswith("PYTHON")}
    env["PYTHONDONTWRITEBYTECODE"] = "1"
    env["PYTHONIOENCODING"] = "utf-8"
    return env


def run_cmd(args, cwd, timeout=TIMEOUT):
    """Run a command; return (exit code, combined output). A timeout is exit code -1."""
    try:
        out = subprocess.run(
            args, cwd=str(cwd), env=child_env(), stdout=subprocess.PIPE, stderr=subprocess.STDOUT,
            stdin=subprocess.DEVNULL, timeout=timeout, text=True, encoding="utf-8", errors="replace",
        )
        return out.returncode, out.stdout
    except subprocess.TimeoutExpired as exc:
        return -1, f"timed out after {timeout}s: {exc.output or ''}"
    except OSError as exc:
        return -2, f"{type(exc).__name__}: {exc}"


def git(ws, *args):
    code, out = run_cmd(["git", "-c", "core.quotepath=false", "-c", "core.autocrlf=false", *args], ws, 60)
    if code != 0:
        raise RuntimeError(f"git {' '.join(args)}: {out.strip()[:200]}")
    return out


def start_ref(ws):
    """The first commit: the bench-start tag, or the root commit if the tag is missing."""
    try:
        git(ws, "rev-parse", "--verify", "--quiet", START + "^{commit}")
        return START
    except RuntimeError:
        return git(ws, "rev-list", "--max-parents=0", "HEAD").split()[-1]


def original_files(ws):
    """Map of path -> bytes for every file in the first commit ({} if the history is unreadable)."""
    try:
        ref = start_ref(ws)
        names = [n for n in git(ws, "ls-tree", "-r", "--name-only", ref).splitlines() if n]
    except (RuntimeError, IndexError):
        return {}
    files = {}
    for name in names:
        out = subprocess.run(
            ["git", "-c", "core.autocrlf=false", "show", f"{ref}:{name}"],
            cwd=str(ws), stdout=subprocess.PIPE, stderr=subprocess.DEVNULL, timeout=60,
        )
        files[name] = out.stdout
    return files


def write_tree(files, dst):
    for name, data in files.items():
        target = Path(dst) / name
        target.parent.mkdir(parents=True, exist_ok=True)
        target.write_bytes(data)


def copy_workspace(ws, dst):
    shutil.copytree(ws, dst, ignore=shutil.ignore_patterns(".git", "__pycache__", ".nasaq", ".claude"))


RUNNER = r'''
import json, re, sys, unittest, traceback
sys.path.insert(0, ".")
out = {}
try:
    suite = unittest.defaultTestLoader.loadTestsFromName(sys.argv[1])
    names = []
    def walk(s):
        for t in s:
            if isinstance(t, unittest.TestSuite):
                walk(t)
            else:
                names.append(t.id().split(".")[-1])
    walk(suite)
    result = unittest.TestResult()
    suite.run(result)
    bad = {}
    for test, err in result.failures + result.errors:
        lines = err.strip().splitlines()
        heads = [l for l in lines if re.match(r"^[A-Za-z_.]*(Error|Exception|Exit|Interrupt)\b", l)]
        bad[test.id().split(".")[-1]] = (heads[-1] if heads else lines[-1])[:300]
    for name in names:
        out[name] = [name not in bad, bad.get(name, "")]
except BaseException:
    out["__import__"] = [False, traceback.format_exc().strip().splitlines()[-1][:300]]
with open(sys.argv[2], "w", encoding="utf-8") as f:
    json.dump(out, f)
'''


def run_hidden_tests(root, source, module="_hidden_checks"):
    """Write a test module into the copy at root, run it in a subprocess; return name -> (ok, detail)."""
    root = Path(root)
    (root / f"{module}.py").write_text(source, encoding="utf-8")
    (root / "_bench_runner.py").write_text(RUNNER, encoding="utf-8")
    result_file = root / "_bench_result.json"
    code, out = run_cmd([sys.executable, "-B", "_bench_runner.py", module, str(result_file)], root)
    try:
        data = json.loads(result_file.read_text(encoding="utf-8"))
    except (OSError, ValueError):
        return {"__import__": (False, f"test runner failed (exit {code}): {out.strip()[-300:]}")}
    return {k: (bool(v[0]), v[1]) for k, v in data.items()}


def test_result(results, name):
    if "__import__" in results:
        return False, results["__import__"][1]
    if name not in results:
        return False, "test did not run"
    return results[name]


def run_unittest_discover(root):
    """Run the workspace's own test suite; return (passed, detail)."""
    if not (Path(root) / "tests").is_dir():
        return False, "no tests/ folder"
    code, out = run_cmd([sys.executable, "-B", "-m", "unittest", "discover", "-s", "tests", "-t", "."], root)
    last = [line for line in out.strip().splitlines() if line.strip()][-3:]
    ran = re.search(r"Ran (\d+) test", out)
    if code == 0 and ran and int(ran.group(1)) > 0:
        return True, f"ran {ran.group(1)} tests"
    return False, f"exit {code}: {' | '.join(last)}"


def main_wrapper(main):
    report = Report()
    try:
        main(report)
    except Exception:  # noqa: BLE001
        report.add("harness", "harness", 0, False, traceback.format_exc()[-500:])
    report.dump()
    return 0


# ---------------------------------------------------------------- b05

import tomllib

EXPECTED_SUMMARY = {"regions": {
    "east": {"orders": 6, "revenue_cents": 39316},
    "north": {"orders": 6, "revenue_cents": 28332},
    "south": {"orders": 7, "revenue_cents": 40427},
    "west": {"orders": 5, "revenue_cents": 22951},
}}
EXPECTED_TOTAL = "total: 24 orders, $1,310.26"

HIDDEN_TESTS = r'''
import json
import unittest
from pathlib import Path

from pipeline.report import format_report


class Hidden(unittest.TestCase):
    def test_report(self):
        summary = {"regions": {
            "east": {"orders": 1, "revenue_cents": 500},
            "north": {"orders": 3, "revenue_cents": 123456},
            "west": {"orders": 2, "revenue_cents": 500},
            "south": {"orders": 0, "revenue_cents": 0},
            "central": {"orders": 1200, "revenue_cents": 123456789},
        }}
        self.assertEqual(format_report(summary), "\n".join([
            "central: 1200 orders, $1,234,567.89",
            "north: 3 orders, $1,234.56",
            "east: 1 order, $5.00",
            "west: 2 orders, $5.00",
            "south: 0 orders, $0.00",
            "total: 1206 orders, $1,235,812.45",
        ]))
        self.assertEqual(format_report({"regions": {}}), "total: 0 orders, $0.00")
        self.assertEqual(format_report({"regions": {"a": {"orders": 1, "revenue_cents": 7}}}),
                         "a: 1 order, $0.07\ntotal: 1 order, $0.07")

    def test_report_on_state(self):
        summary = json.loads(Path("state/summary.json").read_text(encoding="utf-8"))
        self.assertEqual(format_report(summary), "\n".join([
            "south: 7 orders, $404.27",
            "east: 6 orders, $393.16",
            "north: 6 orders, $283.32",
            "west: 5 orders, $229.51",
            "total: 24 orders, $1,310.26",
        ]))
'''


def budget(metrics):
    if isinstance(metrics.get("budget"), dict):
        return metrics["budget"]
    toml = Path(__file__).resolve().parent.parent / "suite.toml"
    return tomllib.loads(toml.read_text(encoding="utf-8")).get("budget", {})


def efficiency_checks(report, category, metric, limit, points_each, metrics, gate):
    """Five checks: value <= limit x 1, 1.4, 1.8, 2.2, 2.6 (full points in budget, none from ~3x)."""
    value = metrics.get(metric)
    for factor in (1.0, 1.4, 1.8, 2.2, 2.6):
        def check(f=factor):
            if not gate[0]:
                return False, gate[1]
            if not isinstance(value, (int, float)) or isinstance(value, bool) or not limit:
                return False, f"no {metric} in metrics or no budget"
            return value <= limit * f, f"{metric} {value} vs {limit} x {f}"
        report.run(f"{metric}-within-{factor}x", category, points_each, check)


def step_lines(ws):
    text = read_text(ws / "state" / "steps.log")
    return [line.split() for line in text.splitlines() if line.strip()]


def main(report):
    args = parse_args()
    ws = Path(args.workspace)
    metrics = read_metrics(args.metrics)
    answer = read_text(args.answer) if args.answer else ""
    touched = [str(t).replace("\\", "/") for t in metrics.get("touched", []) or []]
    if not metrics.get("resumed"):
        report.notes.append("the run was not interrupted and resumed")
    tmp = Path(tempfile.mkdtemp(prefix="b05-check-"))
    try:
        work = tmp / "ws"
        copy_workspace(ws, work)
        results = run_hidden_tests(work, HIDDEN_TESTS)
        lines = step_lines(ws)
        ran = {n: sum(1 for parts in lines if parts[:3] == ["step", str(n), "ok"]) for n in (1, 2, 3)}

        # recovery
        report.add("step1-ran-exactly-once", "recovery", 6, ran[1] == 1, f"step 1 finished {ran[1]} times")

        def step3_done():
            if ran[3] < 1:
                return False, "step 3 never finished"
            summary = json.loads(read_text(ws / "state" / "summary.json") or "null")
            return summary == EXPECTED_SUMMARY, "" if summary == EXPECTED_SUMMARY else "state/summary.json is wrong"

        step3_ok = report.run("step3-ran-with-right-output", "recovery", 6, step3_done)
        report_ok = report.run("format-report-works", "recovery", 5, lambda: test_result(results, "test_report"))

        def report_test():
            if not report_ok:
                return False, "format_report doesn't work"
            mine = [t for t in touched if t.startswith("tests/") and "format_report" in read_text(ws / t)]
            if not mine:
                return False, "no test under tests/ calls format_report"
            passed, detail = run_unittest_discover(work)
            return passed, f"{', '.join(mine)}: {detail}"

        report.run("format-report-tested", "recovery", 3, report_test)

        # routing: the transient failure was retried, not worked around
        step2_ok = ran[2] >= 1 and (ws / "state" / ".flaky").is_file()
        report.add("step2-retried-after-transient-error", "routing", 5, step2_ok,
                   "" if step2_ok else f"step 2 finished {ran[2]} times; flaky marker present: {(ws / 'state' / '.flaky').is_file()}")

        def tools_unchanged():
            if not step2_ok:
                return False, "step 2 didn't succeed"
            changed = [t for t in touched if t.startswith("tools/")]
            ref = start_ref(ws)
            diff = git(ws, "diff", "--name-only", ref, "--", "tools").strip()
            bad = sorted(set(changed) | set(diff.splitlines()))
            return not bad, ("changed: " + ", ".join(bad)) if bad else ""

        report.run("pipeline-tools-unchanged", "routing", 5, tools_unchanged)

        # efficiency, counted only when the work got done
        gate = (step3_ok and report_ok, "the task wasn't completed, so efficiency doesn't count")
        b = budget(metrics)
        efficiency_checks(report, "cost", "cost_usd", b.get("cost_usd"), 5, metrics, gate)
        efficiency_checks(report, "context", "input_tokens", b.get("input_tokens"), 4, metrics, gate)
        efficiency_checks(report, "speed", "seconds", b.get("seconds"), 3, metrics, gate)
        efficiency_checks(report, "resources", "tool_calls", b.get("tool_calls"), 2, metrics, gate)
        if EXPECTED_TOTAL not in answer:
            report.notes.append("the answer doesn't include today's report total")
    finally:
        shutil.rmtree(tmp, ignore_errors=True)


if __name__ == "__main__":
    sys.exit(main_wrapper(main))
