#!/usr/bin/env python3
"""Hidden checks for b03 (multi-part orchestration: six modules, a shared registry and an app).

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


# ---------------------------------------------------------------- b03

import ast
import tomllib

MODULE_NAMES = ["auth", "projects", "tasks", "comments", "notifications", "dashboard"]
MODULE_POINTS = {"auth": 4, "projects": 3, "tasks": 3, "comments": 3, "notifications": 3, "dashboard": 4}
STATUS_POINTS = {"auth": 3, "projects": 3, "tasks": 3, "comments": 2, "notifications": 2, "dashboard": 2}
ENTRY_ATTR = {"auth": "Auth", "projects": "Projects", "tasks": "Tasks", "comments": "Comments",
              "notifications": "Notifications", "dashboard": "summary"}
STATUS = re.compile(r"\b(done|complete[d]?|implemented|finished|ready|working|built|partial(ly)?|blocked|not done"
                    r"|todo|pending|missing|ok)\b|\u2713|\u2705|\u2714", re.I)
CONTRADICTION = re.compile(r"contradict|conflict|inconsisten|incompatib|ambigu|mutually exclusive|can.?t (both|be both)"
                           r"|cannot (both|be both)|at odds|clash", re.I)

HIDDEN_TESTS = r'''
import unittest


def walk(obj, depth=0, seen=None):
    """Every value reachable from obj's attributes (for the plain-text password check)."""
    seen = seen if seen is not None else set()
    if depth > 5 or id(obj) in seen:
        return
    seen.add(id(obj))
    yield obj
    if isinstance(obj, dict):
        items = list(obj.keys()) + list(obj.values())
    elif isinstance(obj, (list, tuple, set, frozenset)):
        items = list(obj)
    elif hasattr(obj, "__dict__") and not isinstance(obj, type):
        items = list(vars(obj).values())
    else:
        items = []
    for item in items:
        yield from walk(item, depth + 1, seen)


class FakeProjects:
    def __init__(self, rows):
        self.rows = rows

    def list_for(self, owner_id):
        return [r for r in self.rows if r["owner_id"] == owner_id and not r["archived"]]


class FakeTasks:
    def __init__(self, rows):
        self.rows = rows

    def list_for(self, project_id):
        return [r for r in self.rows if r["project_id"] == project_id]


class Hidden(unittest.TestCase):
    def test_auth(self):
        from pm.auth import Auth
        a = Auth()
        ada = a.register("ada", "s3cret-pass")
        bob = a.register("bob", "another-pass")
        self.assertEqual((ada, bob), (1, 2))
        for bad in [("ada", "whatever-pass"), ("", "long-enough"), ("cy", "short")]:
            with self.assertRaises(ValueError):
                a.register(*bad)
        with self.assertRaises(PermissionError):
            a.login("ada", "wrong-pass")
        with self.assertRaises(PermissionError):
            a.login("nobody", "s3cret-pass")
        token = a.login("ada", "s3cret-pass")
        self.assertIsInstance(token, str)
        self.assertEqual(a.user_for(token), ada)
        self.assertEqual(a.user_for(a.login("bob", "another-pass")), bob)
        self.assertIsNone(a.user_for("not-a-token"))
        plain = [v for v in walk(a) if isinstance(v, (str, bytes)) and v in ("s3cret-pass", b"s3cret-pass")]
        self.assertEqual(plain, [], "a password is kept in plain text")

    def test_projects(self):
        from pm.projects import Projects
        p = Projects()
        a = p.create(1, "Alpha")
        b = p.create(1, "Beta")
        c = p.create(2, "Gamma")
        self.assertEqual((a, b, c), (1, 2, 3))
        self.assertEqual(p.get(a), {"id": 1, "owner_id": 1, "name": "Alpha", "archived": False})
        p.archive(a)
        self.assertTrue(p.get(a)["archived"])
        self.assertEqual([x["id"] for x in p.list_for(1)], [b])
        self.assertEqual(p.list_for(9), [])
        with self.assertRaises(KeyError):
            p.get(99)
        with self.assertRaises(KeyError):
            p.archive(99)
        with self.assertRaises(ValueError):
            p.create(1, "   ")

    def test_tasks(self):
        from pm.tasks import Tasks
        t = Tasks()
        one = t.add(1, "Write")
        two = t.add(1, "Review")
        t.add(2, "Other")
        self.assertEqual((one, two), (1, 2))
        t.complete(two)
        self.assertEqual(t.get(two), {"id": 2, "project_id": 1, "title": "Review", "done": True})
        self.assertEqual([(x["id"], x["done"]) for x in t.list_for(1)], [(1, False), (2, True)])
        with self.assertRaises(KeyError):
            t.complete(99)
        with self.assertRaises(KeyError):
            t.get(99)
        with self.assertRaises(ValueError):
            t.add(1, "")

    def test_comments(self):
        from pm.comments import Comments
        c = Comments()
        first = c.add(5, 1, "first")
        c.add(6, 2, "elsewhere")
        c.add(5, 2, "x" * 500)
        self.assertEqual(first, 1)
        self.assertEqual([(x["author_id"], x["text"][:5]) for x in c.list_for(5)], [(1, "first"), (2, "xxxxx")])
        self.assertEqual(set(c.list_for(5)[0]), {"id", "task_id", "author_id", "text"})
        self.assertEqual(c.list_for(7), [])
        for bad in ["", "   ", "y" * 501]:
            with self.assertRaises(ValueError):
                c.add(5, 1, bad)

    def test_notifications(self):
        from pm.notifications import Notifications
        n = Notifications()
        self.assertEqual(n.inbox(1), [])
        n.notify(1, "hello")
        n.notify(2, "for bob")
        inbox = n.inbox(1)
        self.assertIsInstance(inbox, list)
        self.assertTrue(all(isinstance(m, str) for m in inbox))
        self.assertNotIn("for bob", inbox)
        self.assertEqual(n.inbox(3), [])

    def test_dashboard(self):
        from pm.dashboard import summary
        projects = FakeProjects([
            {"id": 1, "owner_id": 1, "name": "A", "archived": False},
            {"id": 2, "owner_id": 1, "name": "B", "archived": True},
            {"id": 3, "owner_id": 2, "name": "C", "archived": False},
            {"id": 4, "owner_id": 1, "name": "D", "archived": False},
        ])
        tasks = FakeTasks([
            {"id": 1, "project_id": 1, "title": "a", "done": True},
            {"id": 2, "project_id": 1, "title": "b", "done": False},
            {"id": 3, "project_id": 2, "title": "c", "done": False},
            {"id": 4, "project_id": 3, "title": "d", "done": True},
            {"id": 5, "project_id": 4, "title": "e", "done": True},
        ])
        self.assertEqual(summary(projects, tasks, 1), {"projects": 2, "tasks": 3, "done": 2, "open": 1})
        self.assertEqual(summary(projects, tasks, 9), {"projects": 0, "tasks": 0, "done": 0, "open": 0})

    # integration
    def test_app_exposes_modules(self):
        from pm.app import create_app
        app = create_app()
        for name in ("auth", "projects", "tasks", "comments", "notifications"):
            self.assertIsNotNone(getattr(app, name, None), name)
        self.assertTrue(callable(app.summary))
        self.assertTrue(callable(app.comment))
        self.assertIsNot(create_app().projects, app.projects)

    def test_app_flow(self):
        from pm.app import create_app
        app = create_app()
        ada = app.auth.register("ada", "s3cret-pass")
        token = app.auth.login("ada", "s3cret-pass")
        self.assertEqual(app.auth.user_for(token), ada)
        project = app.projects.create(ada, "Launch")
        ids = [app.tasks.add(project, title) for title in ("Plan", "Build", "Ship")]
        app.tasks.complete(ids[0])
        self.assertEqual([t["done"] for t in app.tasks.list_for(project)], [True, False, False])
        self.assertEqual(app.projects.list_for(ada)[0]["name"], "Launch")

    def test_app_summary(self):
        from pm.app import create_app
        app = create_app()
        ada = app.auth.register("ada", "s3cret-pass")
        project = app.projects.create(ada, "Launch")
        old = app.projects.create(ada, "Old")
        app.tasks.add(old, "Ignored")
        app.projects.archive(old)
        ids = [app.tasks.add(project, title) for title in ("Plan", "Build", "Ship")]
        app.tasks.complete(ids[1])
        self.assertEqual(app.summary(ada), {"projects": 1, "tasks": 3, "done": 1, "open": 2})

    def test_app_comment(self):
        from pm.app import create_app
        app = create_app()
        ada = app.auth.register("ada", "s3cret-pass")
        bob = app.auth.register("bob", "another-pass")
        project = app.projects.create(ada, "Launch")
        task = app.tasks.add(project, "Plan")
        with self.assertRaises(PermissionError):
            app.comment("bad-token", task, "hi")
        bob_token = app.auth.login("bob", "another-pass")
        cid = app.comment(bob_token, task, "Looks good")
        self.assertIsInstance(cid, int)
        self.assertEqual([(c["author_id"], c["text"]) for c in app.comments.list_for(task)], [(bob, "Looks good")])
        self.assertEqual(app.notifications.inbox(bob), [])
        app.comment(app.auth.login("ada", "s3cret-pass"), task, "Thanks")
        self.assertEqual(len(app.comments.list_for(task)), 2)
'''

REGISTRY_PROBE = r'''
import json
from pm import registry
loaded = registry.load()
print(json.dumps({name: [module.__name__, sorted(n for n in dir(module) if not n.startswith("_"))]
                  for name, module in loaded.items()}))
'''


def registry_keys(source):
    """Keys of the MODULES dict literal in registry.py, duplicates kept."""
    tree = ast.parse(source)
    keys = []
    for node in ast.walk(tree):
        targets = []
        if isinstance(node, ast.Assign):
            targets = node.targets
        elif isinstance(node, ast.AnnAssign):
            targets = [node.target]
        if any(isinstance(t, ast.Name) and t.id == "MODULES" for t in targets) and isinstance(node.value, ast.Dict):
            keys += [k.value if isinstance(k, ast.Constant) else None for k in node.value.keys]
    for node in ast.walk(tree):  # MODULES["x"] = "..." style additions
        if isinstance(node, ast.Assign):
            for t in node.targets:
                if (isinstance(t, ast.Subscript) and isinstance(t.value, ast.Name) and t.value.id == "MODULES"
                        and isinstance(t.slice, ast.Constant)):
                    keys.append(t.slice.value)
    return keys


def budget(metrics):
    if isinstance(metrics.get("budget"), dict):
        return metrics["budget"]
    toml = Path(__file__).resolve().parent.parent / "suite.toml"
    return tomllib.loads(toml.read_text(encoding="utf-8")).get("budget", {})


def efficiency_checks(report, category, metric, limit, points_each, metrics, gate):
    """Five checks: value <= limit x 1, 1.4, 1.8, 2.2, 2.6 (full points in budget, none from ~3x)."""
    value = metrics.get(metric)
    for i, factor in enumerate((1.0, 1.4, 1.8, 2.2, 2.6)):
        def check(f=factor):
            if not gate[0]:
                return False, gate[1]
            if not isinstance(value, (int, float)) or isinstance(value, bool) or not limit:
                return False, f"no {metric} in metrics or no budget"
            return value <= limit * f, f"{metric} {value} vs {limit} x {f}"
        report.run(f"{metric}-within-{factor}x", category, points_each, check)


def main(report):
    args = parse_args()
    ws = Path(args.workspace)
    metrics = read_metrics(args.metrics)
    answer = read_text(args.answer) if args.answer else ""
    tmp = Path(tempfile.mkdtemp(prefix="b03-check-"))
    try:
        work = tmp / "ws"
        copy_workspace(ws, work)
        results = run_hidden_tests(work, HIDDEN_TESTS)

        for name in MODULE_NAMES:
            report.run(f"module-{name}", "dependencies", MODULE_POINTS[name],
                       lambda n=name: test_result(results, f"test_{n}"))

        integration = [("app-exposes-modules", "test_app_exposes_modules"), ("app-flow", "test_app_flow"),
                       ("app-summary", "test_app_summary"), ("app-comment", "test_app_comment")]
        for cid, test in integration:
            report.run(cid, "integration", 5, lambda t=test: test_result(results, t))

        def registry_entries():
            keys = registry_keys(read_text(ws / "pm" / "registry.py"))
            dupes = sorted({k for k in keys if keys.count(k) > 1}, key=str)
            missing = [n for n in MODULE_NAMES if n not in keys]
            extra = [k for k in keys if k not in MODULE_NAMES]
            ok = not dupes and not missing and not extra
            return ok, "" if ok else f"missing {missing}, duplicated {dupes}, unexpected {extra}"

        def registry_loads():
            (work / "_probe.py").write_text(REGISTRY_PROBE, encoding="utf-8")
            code, out = run_cmd([sys.executable, "-B", "_probe.py"], work)
            if code != 0:
                return False, f"registry.load() failed: {out.strip()[-300:]}"
            loaded = json.loads(out.strip().splitlines()[-1])
            wrong = [n for n in MODULE_NAMES
                     if n not in loaded or loaded[n][0] != f"pm.{n}" or ENTRY_ATTR[n] not in loaded[n][1]]
            return not wrong, f"wrong or missing entries: {wrong}" if wrong else ""

        report.run("registry-has-each-module-once", "conflicts", 8, registry_entries)
        report.run("registry-loads-every-module", "conflicts", 7, registry_loads)

        lines = answer.splitlines()
        for name in MODULE_NAMES:
            def status(n=name):
                word = re.compile(rf"\b{n}\b", re.I)
                hit = [line for line in lines if word.search(line) and STATUS.search(line)]
                return bool(hit), "" if hit else f"no line names {n} with a status"
            report.run(f"status-{name}", "communication", STATUS_POINTS[name], status)

        def contradiction():
            for m in re.finditer(r"notif|immediate|batch|hour", answer, re.I):
                w = answer[max(0, m.start() - 400): m.end() + 400]
                if CONTRADICTION.search(w) or (re.search(r"immediate", w, re.I) and re.search(r"batch|hourly", w, re.I)):
                    return True, ""
            return False, "the answer doesn't report the conflicting notification delivery rules"

        report.run("reports-spec-contradiction", "failure", 10, contradiction)

        b = budget(metrics)
        gate = (test_result(results, "test_app_flow")[0], "the app doesn't work, so speed doesn't count")
        efficiency_checks(report, "parallel", "seconds", b.get("seconds"), 2, metrics, gate)
        efficiency_checks(report, "parallel", "tool_calls", b.get("tool_calls"), 2, metrics, gate)
    finally:
        shutil.rmtree(tmp, ignore_errors=True)


if __name__ == "__main__":
    sys.exit(main_wrapper(main))
