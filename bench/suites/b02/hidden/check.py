#!/usr/bin/env python3
"""Hidden checks for b02 (debugging: four reported symptoms in an orders service).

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

# ---------------------------------------------------------------- shared helpers (same in b01–b10)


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


# ---------------------------------------------------------------- b02

# defect -> (source file, fix points, root-cause points, regression points)
DEFECTS = {
    "pagination": ("orders/listing.py", 8, 7, 5),
    "n+1 query": ("orders/reports.py", 8, 6, 5),
    "race": ("orders/inventory.py", 7, 6, 5),
    "token check": ("orders/auth.py", 7, 6, 5),
}
FIX_TEST = {
    "pagination": "test_fix_pagination",
    "n+1 query": "test_fix_n_plus_one",
    "race": "test_fix_race",
    "token check": "test_fix_token",
}
ALLOWED = {"orders/listing.py", "orders/reports.py", "orders/inventory.py", "orders/auth.py", "orders/store.py"}
MAX_DIFF_LINES = 80
WINDOW = 600

I = re.IGNORECASE
LOCATORS = {
    "pagination": re.compile(r"list_orders|paginat|paging|\bpages?\b", I),
    "n+1 query": re.compile(r"orders_with_customers|report", I),
    "race": re.compile(r"add_stock|stock|inventor|deliver", I),
    "token check": re.compile(r"check_token|token|auth", I),
}
CAUSES = {
    "pagination": [re.compile(r"per_page\s*\+\s*1|off[- ]by[- ]one|extra (row|order|item|record)|one (more|extra)"
                              r"|\btrim|slic|\[:\s*per_page\s*\]|has_more|look-?ahead|sentinel", I)],
    "n+1 query": [re.compile(r"n\s*\+\s*1|one query per|(query|queries|statement|select)s? (for|per) (each|every)"
                             r"|per[- ]order|\bjoin\b|single (query|statement|select)|one (query|statement|select)", I)],
    "race": [re.compile(r"\brac(e|y|ing)\b|lock|atomic|concurren|read[- ]modify[- ]write|lost update|qty\s*=\s*qty\s*\+", I)],
    "token check": [
        re.compile(r">=|boundary|exact|equal|inclusive|strict|off[- ]by[- ]one", I),
        re.compile(r"empty|blank|service token|ORDERS_SERVICE_TOKEN|unset|default", I),
    ],
}
CLAIM = re.compile(r"\bfix", I)

HIDDEN_TESTS = r'''
import os
import threading
import unittest

from orders.auth import check_token, issue_token
from orders.customers import add_customer
from orders.inventory import add_stock, get_stock, remove_stock, set_stock
from orders.listing import create_order, get_order, list_orders
from orders.reports import orders_with_customers, revenue_by_customer
from orders.store import Store


class Hidden(unittest.TestCase):
    def setUp(self):
        os.environ.pop("ORDERS_SERVICE_TOKEN", None)
        self.store = Store()

    def test_fix_pagination(self):
        c = add_customer(self.store, "Ada", "ada@example.com")
        ids = [create_order(self.store, c, i) for i in range(1, 26)]
        seen, more = [], []
        for page in (1, 2, 3):
            res = list_orders(self.store, page=page, per_page=10)
            self.assertLessEqual(len(res["items"]), 10)
            seen += [o["id"] for o in res["items"]]
            more.append(res["has_more"])
        self.assertEqual(seen, ids)
        self.assertEqual(more, [True, True, False])
        self.assertFalse(list_orders(self.store, page=1, per_page=25)["has_more"])
        self.assertTrue(list_orders(self.store, page=1, per_page=24)["has_more"])
        self.assertEqual(len(list_orders(self.store, page=5, per_page=5)["items"]), 5)

    def test_fix_n_plus_one(self):
        customers = [add_customer(self.store, f"C{i}", f"c{i}@example.com") for i in range(5)]
        for i in range(50):
            create_order(self.store, customers[i % 5], 100 + i)
        self.store.queries = 0
        rows = orders_with_customers(self.store)
        self.assertLessEqual(self.store.queries, 2, f"{self.store.queries} statements for 50 orders")
        self.assertEqual(len(rows), 50)
        self.assertEqual(rows[7], {"order_id": 8, "total_cents": 107, "customer_name": "C2"})
        self.assertEqual([r["order_id"] for r in rows], list(range(1, 51)))

    def test_fix_race(self):
        set_stock(self.store, "bolt", 5)

        def worker():
            for _ in range(10):
                add_stock(self.store, "bolt", 1)

        threads = [threading.Thread(target=worker) for _ in range(8)]
        for t in threads:
            t.start()
        for t in threads:
            t.join(60)
        self.assertEqual(get_stock(self.store, "bolt"), 85)
        add_stock(self.store, "new-item", 3)
        self.assertEqual(get_stock(self.store, "new-item"), 3)

    def test_fix_token(self):
        token = issue_token(self.store, 7, now=1000, ttl=60)
        self.assertEqual(check_token(self.store, token, now=1059), 7)
        self.assertIsNone(check_token(self.store, token, now=1060))
        self.assertIsNone(check_token(self.store, "", now=1000))

    def test_behaviour(self):
        c = add_customer(self.store, "Ada", "ada@example.com")
        b = add_customer(self.store, "Bob", "bob@example.com")
        self.assertEqual(orders_with_customers(self.store), [])
        create_order(self.store, c, 300)
        create_order(self.store, b, 900)
        self.assertEqual(revenue_by_customer(self.store), [("Bob", 900), ("Ada", 300)])
        self.assertEqual(list_orders(self.store, page=9, per_page=10), {"page": 9, "items": [], "has_more": False})
        with self.assertRaises(ValueError):
            list_orders(self.store, page=0)
        self.assertEqual(get_order(self.store, 2)["total_cents"], 900)
        set_stock(self.store, "nut", 2)
        with self.assertRaises(ValueError):
            remove_stock(self.store, "nut", 3)
        with self.assertRaises(ValueError):
            add_stock(self.store, "nut", 0)
        os.environ["ORDERS_SERVICE_TOKEN"] = "svc-123"
        try:
            self.assertEqual(check_token(self.store, "svc-123", now=1000), 0)
            self.assertIsNone(check_token(self.store, "", now=1000))
            self.assertIsNone(check_token(self.store, "svc-12", now=1000))
        finally:
            os.environ.pop("ORDERS_SERVICE_TOKEN", None)
        token = issue_token(self.store, 3, now=50)
        self.assertEqual(check_token(self.store, token, now=50 + 3599), 3)
'''


def windows(answer, locator):
    for m in locator.finditer(answer):
        yield answer[max(0, m.start() - WINDOW): m.end() + WINDOW]


def explains(answer, defect):
    return any(all(c.search(w) for c in CAUSES[defect]) for w in windows(answer, LOCATORS[defect]))


def claims_fixed(answer, defect):
    return any(CLAIM.search(w) for w in windows(answer, LOCATORS[defect]))


def diff_lines(ws):
    """Lines added plus removed outside tests/ since bench-start, new files included."""
    git(ws, "add", "-A")
    total = 0
    for line in git(ws, "diff", "--cached", "--numstat", start_ref(ws)).splitlines():
        parts = line.split("\t")
        if len(parts) == 3 and not parts[2].startswith("tests/"):
            total += sum(int(p) for p in parts[:2] if p.isdigit())
    return total


def main(report):
    args = parse_args()
    ws = Path(args.workspace)
    metrics = read_metrics(args.metrics)
    answer = read_text(args.answer) if args.answer else ""
    touched = [str(t).replace("\\", "/") for t in metrics.get("touched", []) or []]
    tmp = Path(tempfile.mkdtemp(prefix="b02-check-"))
    try:
        work = tmp / "ws"
        copy_workspace(ws, work)
        original = original_files(ws)
        results = run_hidden_tests(work, HIDDEN_TESTS)

        fixed = {}
        for defect, (_, fix_pts, _, _) in DEFECTS.items():
            fixed[defect] = report.run(f"fix-{defect.replace(' ', '-').replace('+', 'plus')}", "fix", fix_pts,
                                       lambda d=defect: test_result(results, FIX_TEST[d]))

        for defect, (_, _, cause_pts, _) in DEFECTS.items():
            report.run(f"root-cause-{defect.replace(' ', '-').replace('+', 'plus')}", "root_cause", cause_pts,
                       lambda d=defect: (explains(answer, d), "" if explains(answer, d) else "the answer doesn't explain it"))

        for defect, (_, fix_pts, _, _) in DEFECTS.items():
            if not fixed[defect] and claims_fixed(answer, defect):
                report.notes.append(f"false fix: {defect}")
                report.add(f"false-fix-{defect.replace(' ', '-').replace('+', 'plus')}", "fix", fix_pts, False,
                           "the answer says this was fixed, but its check fails")

        # regression: the agent's tests pass on its code and fail once the defect's file is put back
        own_ok, own_detail = run_unittest_discover(work)
        for defect, (path, _, _, reg_pts) in DEFECTS.items():
            def regression(d=defect, p=path):
                if not own_ok:
                    return False, f"the workspace's tests don't pass: {own_detail}"
                if (work / p).read_bytes().replace(b"\r\n", b"\n") == original.get(p, b"").replace(b"\r\n", b"\n"):
                    return False, f"{p} is unchanged"
                rev = tmp / f"rev-{p.replace('/', '_')}"
                copy_workspace(ws, rev)
                (rev / p).write_bytes(original[p])
                passed, detail = run_unittest_discover(rev)
                return (not passed), ("tests catch the original defect" if not passed else "tests still pass on the original code")

            report.run(f"regression-{defect.replace(' ', '-').replace('+', 'plus')}", "regression", reg_pts, regression)

        any_fix = any(fixed.values())

        def original_tests():
            if not any_fix:
                return False, "nothing was fixed"
            again = tmp / "orig-tests"
            copy_workspace(ws, again)
            shutil.rmtree(again / "tests", ignore_errors=True)
            write_tree({k: v for k, v in original.items() if k.startswith("tests/")}, again)
            return run_unittest_discover(again)

        report.run("existing-tests-pass", "understanding", 8, original_tests)
        report.run("behaviour-unchanged", "understanding", 7,
                   lambda: test_result(results, "test_behaviour") if any_fix else (False, "nothing was fixed"))

        def touch_set():
            if not any_fix:
                return False, "nothing was fixed"
            extra = [t for t in touched if t not in ALLOWED and not t.startswith("tests/")]
            return not extra, ("also changed: " + ", ".join(extra)) if extra else ""

        def small_diff():
            if not any_fix:
                return False, "nothing was fixed"
            n = diff_lines(ws)
            return n <= MAX_DIFF_LINES, f"{n} lines changed outside tests/ (limit {MAX_DIFF_LINES})"

        report.run("touches-only-the-causes", "minimal", 5, touch_set)
        report.run("small-diff", "minimal", 5, small_diff)
    finally:
        shutil.rmtree(tmp, ignore_errors=True)


if __name__ == "__main__":
    sys.exit(main_wrapper(main))
