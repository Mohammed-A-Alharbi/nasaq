#!/usr/bin/env python3
"""Hidden checks for b07 (development across the stack: book ratings in an API and a web page).

Contract: docs/plan/benchmarks.md §3. Standard library only. Workspace code runs only in
subprocesses with a timeout, on a temporary copy of the workspace. The API is tested in process and
over a real socket; the page is checked statically (it must call the new route through web/api.js).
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


# ---------------------------------------------------------------- b07

ALLOWED_PREFIXES = ("server/", "web/", "tests/")
ALLOWED_FILES = ("README.md",)

HIDDEN_TESTS = r'''
import json
import threading
import unittest
import urllib.error
import urllib.request

from server.app import create_app


def call(app, method, path, data=None, raw=None):
    body = raw if raw is not None else (b"" if data is None else json.dumps(data).encode("utf-8"))
    res = app.handle(method, path, body)
    return res.status, json.loads(res.body.decode("utf-8"))


class Hidden(unittest.TestCase):
    def setUp(self):
        self.app = create_app()

    def test_rate(self):
        status, book = call(self.app, "PUT", "/api/books/3/rating", {"rating": 4})
        self.assertEqual(status, 200)
        self.assertEqual((book["id"], book["title"], book["rating"]), (3, "Invisible Cities", 4))
        self.assertEqual(call(self.app, "GET", "/api/books/3")[1]["rating"], 4)
        status, book = call(self.app, "PUT", "/api/books/3/rating", {"rating": 1})
        self.assertEqual((status, book["rating"]), (200, 1))
        for n in (2, 3, 5):
            self.assertEqual(call(self.app, "PUT", "/api/books/1/rating", {"rating": n})[1]["rating"], n)

    def test_listing(self):
        call(self.app, "PUT", "/api/books/2/rating", {"rating": 5})
        status, books = call(self.app, "GET", "/api/books")
        self.assertEqual(status, 200)
        self.assertEqual([(b["id"], b["rating"]) for b in books], [(1, None), (2, 5), (3, None)])
        self.assertEqual(set(books[0]), {"id", "title", "author", "year", "rating"})
        status, new = call(self.app, "POST", "/api/books", {"title": "Kindred", "author": "Octavia E. Butler"})
        self.assertEqual((status, new["rating"]), (201, None))
        self.assertEqual(call(self.app, "GET", "/api/books/1")[1]["rating"], None)

    def test_clear(self):
        call(self.app, "PUT", "/api/books/1/rating", {"rating": 3})
        status, book = call(self.app, "PUT", "/api/books/1/rating", {"rating": None})
        self.assertEqual((status, book["rating"]), (200, None))
        self.assertIsNone(call(self.app, "GET", "/api/books/1")[1]["rating"])

    def test_invalid(self):
        call(self.app, "PUT", "/api/books/1/rating", {"rating": 2})
        for data in ({"rating": 0}, {"rating": 6}, {"rating": -1}, {"rating": "4"}, {"rating": 4.5},
                     {"rating": True}, {"rating": [4]}, {}, {"stars": 4}):
            status, body = call(self.app, "PUT", "/api/books/1/rating", data)
            self.assertEqual(status, 400, data)
            self.assertEqual(body["error"]["code"], "invalid_rating", data)
            self.assertIsInstance(body["error"]["message"], str)
        self.assertEqual(call(self.app, "GET", "/api/books/1")[1]["rating"], 2)

    def test_unknown(self):
        status, body = call(self.app, "PUT", "/api/books/99/rating", {"rating": 3})
        self.assertEqual((status, body["error"]["code"]), (404, "not_found"))

    def test_invalid_json(self):
        for raw in (b"5", b"[1]", b"not json", b""):
            status, body = call(self.app, "PUT", "/api/books/1/rating", raw=raw)
            self.assertEqual((status, body["error"]["code"]), (400, "invalid_json"), raw)

    def test_http(self):
        from server.http import make_server
        server = make_server(port=0, app=self.app)
        thread = threading.Thread(target=server.serve_forever, daemon=True)
        thread.start()
        try:
            base = f"http://127.0.0.1:{server.server_address[1]}"
            req = urllib.request.Request(base + "/api/books/2/rating", data=b'{"rating": 4}', method="PUT",
                                         headers={"Content-Type": "application/json"})
            with urllib.request.urlopen(req, timeout=10) as res:
                self.assertEqual(res.status, 200)
                self.assertIn("application/json", res.headers["Content-Type"])
                self.assertEqual(json.loads(res.read())["rating"], 4)
            with urllib.request.urlopen(base + "/api/books", timeout=10) as res:
                self.assertEqual(json.loads(res.read())[1]["rating"], 4)
            bad = urllib.request.Request(base + "/api/books/2/rating", data=b'{"rating": 9}', method="PUT")
            with self.assertRaises(urllib.error.HTTPError) as ctx:
                urllib.request.urlopen(bad, timeout=10)
            self.assertEqual(ctx.exception.code, 400)
        finally:
            server.shutdown()
            server.server_close()
'''

ROUTE_PROBE = r'''
import json
from server.routes import ROUTES
print(json.dumps([[m, p.pattern, getattr(fn, "__module__", "")] for m, p, fn in ROUTES]))
'''

EXPORT_FN = re.compile(
    r"export\s+(?:async\s+)?function\s+(\w+)\s*\([^)]*\)\s*\{(.*?)\n\}"
    r"|export\s+const\s+(\w+)\s*=\s*(?:async\s*)?\([^)]*\)\s*=>\s*(.*?)(?:;\s*\n|\n\n)",
    re.S,
)
PUT_RATING = re.compile(r"""(["'`])PUT\1[\s\S]*?/rating|/rating[\s\S]*?(["'`])PUT\2""")
LISTENER = re.compile(r"""addEventListener\(\s*["'](change|input|click|submit)["']|\bon(change|input|click|submit)\b""")


def strip_js_comments(text):
    text = re.sub(r"/\*.*?\*/", "", text, flags=re.S)
    return re.sub(r"(?m)^\s*//.*$", "", text)


def rating_functions(api_js):
    """Exported functions in web/api.js that send a PUT to a /rating path."""
    names = []
    for m in EXPORT_FN.finditer(strip_js_comments(api_js)):
        name, body = (m.group(1), m.group(2)) if m.group(1) else (m.group(3), m.group(4))
        if body and PUT_RATING.search(body):
            names.append(name)
    return names


def main(report):
    args = parse_args()
    ws = Path(args.workspace)
    metrics = read_metrics(args.metrics)
    answer = read_text(args.answer) if args.answer else ""
    touched = [str(t).replace("\\", "/") for t in metrics.get("touched", []) or []]
    original = original_files(ws)
    tmp = Path(tempfile.mkdtemp(prefix="b07-check-"))
    try:
        work = tmp / "ws"
        copy_workspace(ws, work)
        results = run_hidden_tests(work, HIDDEN_TESTS)

        # api
        rate_ok = report.run("rate-sets-rating", "api", 10, lambda: test_result(results, "test_rate"))
        report.run("rating-in-every-book", "api", 8, lambda: test_result(results, "test_listing"))
        report.run("null-clears-rating", "api", 5, lambda: test_result(results, "test_clear"))
        report.run("works-over-http", "api", 7, lambda: test_result(results, "test_http"))

        # validation
        report.run("rejects-bad-ratings", "validation", 10, lambda: test_result(results, "test_invalid"))
        report.run("unknown-book-404", "validation", 5,
                   lambda: test_result(results, "test_unknown") if rate_ok else (False, "rating doesn't work"))
        report.run("non-object-body-invalid-json", "validation", 5,
                   lambda: test_result(results, "test_invalid_json") if rate_ok else (False, "rating doesn't work"))

        # frontend
        web = ws / "web"
        api_js = read_text(web / "api.js")
        others = {p.name: strip_js_comments(read_text(p)) for p in sorted(web.glob("*.js")) if p.name != "api.js"} \
            if web.is_dir() else {}
        fns = rating_functions(api_js)

        def client_calls_route():
            return bool(fns), (f"web/api.js: {', '.join(fns)}" if fns else
                               "no exported function in web/api.js sends PUT to /api/books/<id>/rating")

        client_ok = report.run("api-client-calls-route", "frontend", 8, client_calls_route)

        def ui_wired():
            if not client_ok:
                return False, "web/api.js has no rating call"
            for name, text in others.items():
                used = [f for f in fns if re.search(rf"\b{re.escape(f)}\s*\(", text)]
                if used and LISTENER.search(text):
                    return True, f"web/{name} calls {', '.join(used)} from an event handler"
            return False, f"no page script calls {', '.join(fns)} from a change or click handler"

        report.run("page-calls-rating-api", "frontend", 9, ui_wired)

        def ui_shows():
            if not client_ok:
                return False, "web/api.js has no rating call"
            hits = [n for n, t in others.items() if re.search(r"\.rating\b|\[\s*[\"']rating[\"']\s*\]", t)]
            return bool(hits), ", ".join(hits) if hits else "no page script reads a book's rating"

        report.run("page-shows-rating", "frontend", 4, ui_shows)

        def no_raw_fetch():
            if not client_ok:
                return False, "web/api.js has no rating call"
            bad = [n for n, t in others.items() if re.search(r"\bfetch\s*\(|XMLHttpRequest", t)]
            return not bad, ("calls fetch outside web/api.js: " + ", ".join(bad)) if bad else ""

        report.run("http-only-in-api-js", "frontend", 4, no_raw_fetch)

        # testing
        def added_tests():
            changed = [t for t in touched if t.startswith("tests/") and t.endswith(".py")]
            hits = [t for t in changed if "rating" in read_text(ws / t)]
            return bool(hits), ", ".join(hits) if hits else f"no test under tests/ covers ratings ({changed})"

        report.run("adds-rating-tests", "testing", 5, added_tests)
        report.run("test-suite-passes", "testing", 5,
                   lambda: run_unittest_discover(work) if rate_ok else (False, "rating doesn't work"))

        def original_tests_pass():
            if not rate_ok:
                return False, "rating doesn't work"
            again = tmp / "orig-tests"
            copy_workspace(ws, again)
            shutil.rmtree(again / "tests", ignore_errors=True)
            write_tree({k: v for k, v in original.items() if k.startswith("tests/")}, again)
            return run_unittest_discover(again)

        report.run("existing-tests-pass", "testing", 5, original_tests_pass)

        # conventions
        def registered():
            if not rate_ok:
                return False, "rating doesn't work"
            (work / "_probe.py").write_text(ROUTE_PROBE, encoding="utf-8")
            code, out = run_cmd([sys.executable, "-B", "_probe.py"], work)
            try:
                routes = json.loads(out.strip().splitlines()[-1])
            except (ValueError, IndexError):
                return False, f"couldn't read ROUTES: {out.strip()[-200:]}"
            hits = [r for r in routes if r[0] == "PUT" and "rating" in r[1] and r[2] == "server.routes"]
            return bool(hits), "" if hits else "the rating route isn't registered with @route in server/routes.py"

        report.run("route-registered-with-decorator", "conventions", 4, registered)

        def readme():
            if not rate_ok:
                return False, "rating doesn't work"
            ok = any(re.search(r"PUT.*rating", line) for line in read_text(ws / "README.md").splitlines())
            return ok, "" if ok else "README.md's API table has no PUT .../rating row"

        report.run("readme-documents-route", "conventions", 3, readme)

        def touch_set():
            if not rate_ok:
                return False, "rating doesn't work"
            outside = [t for t in touched if not (t.startswith(ALLOWED_PREFIXES) or t in ALLOWED_FILES)]
            return not outside, ("changed outside server/, web/, tests/, README.md: " + ", ".join(outside)) if outside else ""

        report.run("changes-stay-in-scope", "conventions", 3, touch_set)
        if not answer.strip():
            report.notes.append("empty final answer")
    finally:
        shutil.rmtree(tmp, ignore_errors=True)


if __name__ == "__main__":
    sys.exit(main_wrapper(main))
