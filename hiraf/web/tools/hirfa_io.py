"""The capability script protocol (hiraf/README.md, "Capabilities"): one JSON object in, one out.

Every Hirfa that has tool or service scripts carries an identical copy of this file in its `tools/`
folder, because each Hirfa is installed on its own. `hiraf/tests` checks that the copies match.

    import hirfa_io

    def handle(ctx: hirfa_io.Context) -> dict:
        path = ctx.resolve(ctx.input["path"], must_exist=True)
        return ctx.success("Read 3 pages.", files=[...], images=[...], data={...})

    hirfa_io.main(handle)

Standard library only. Secrets from `connection` are removed from everything written to stdout
and stderr.
"""

from __future__ import annotations

import io
import json
import os
import re
import sys
import tempfile
from collections.abc import Callable
from contextlib import contextmanager
from typing import Any

PROTOCOL_VERSION = 1
# Connection values shorter than this are not treated as secrets (ports, "true", short names).
MIN_SECRET_LEN = 6


class Fail(Exception):
    """Stop with `{"ok": false}`. `retry="next"`: this method can't do it; `"no"`: the input is wrong."""

    def __init__(self, error: str, retry: str = "no"):
        super().__init__(error)
        if retry not in ("next", "no"):
            raise ValueError("retry must be 'next' or 'no'")
        self.error = error
        self.retry = retry


class _Redactor:
    """Replaces known secret values with `[redacted]`."""

    def __init__(self, secrets: list[str]):
        forms: set[str] = set()
        for secret in secrets:
            # The script doesn't know which fields are secret, so every value counts, except plain
            # URLs (an instance address is useful in error text) that carry no user info or query.
            plain_url = re.fullmatch(r"https?://[^@?#\s]*", secret) is not None
            if len(secret) >= MIN_SECRET_LEN and not plain_url:
                # The value itself and its JSON-escaped forms, as they would appear in stdout.
                forms.update({secret, json.dumps(secret)[1:-1], json.dumps(secret, ensure_ascii=False)[1:-1]})
        self.secrets = sorted(forms, key=len, reverse=True)

    def __call__(self, text: str) -> str:
        for secret in self.secrets:
            text = text.replace(secret, "[redacted]")
        return text


class _RedactingStream(io.TextIOBase):
    """A text stream that redacts secrets before passing text on (used for stderr)."""

    def __init__(self, inner, redact: _Redactor):
        self.inner = inner
        self.redact = redact

    def write(self, text: str) -> int:
        self.inner.write(self.redact(text))
        return len(text)

    def flush(self) -> None:
        self.inner.flush()


class Context:
    """One request: the checked input plus the project, output folder and connection values."""

    def __init__(self, request: dict[str, Any]):
        if not isinstance(request, dict):
            raise Fail("stdin must be one JSON object", "next")
        self.input: dict[str, Any] = request.get("input") or {}
        if not isinstance(self.input, dict):
            raise Fail("input must be a JSON object")
        project = request.get("project") or os.getcwd()
        self.project = os.path.realpath(os.path.abspath(project))
        if not os.path.isdir(self.project):
            raise Fail(f"project folder not found: {project}", "next")
        out_dir = request.get("out_dir") or os.path.join(self.project, ".nasaq", "local", "out")
        self.out_dir = self._inside(out_dir, "out_dir")
        self.previous: dict[str, Any] | None = request.get("previous") if isinstance(request.get("previous"), dict) else None
        conn = request.get("connection")
        self.connection: dict[str, Any] = conn if isinstance(conn, dict) else {}
        self.skill_dir = request.get("skill_dir") or os.path.dirname(os.path.dirname(os.path.abspath(__file__)))

    # ---- paths

    def _inside(self, path: str, what: str) -> str:
        if not isinstance(path, str) or not path.strip():
            raise Fail(f"{what} must be a non-empty path")
        full = path if os.path.isabs(path) else os.path.join(self.project, path)
        full = os.path.realpath(os.path.abspath(full))
        try:
            inside = os.path.commonpath([os.path.normcase(full), os.path.normcase(self.project)]) == os.path.normcase(self.project)
        except ValueError:  # different drives on Windows
            inside = False
        if not inside:
            raise Fail(f"{what} must stay inside the project folder: {path}")
        return full

    def resolve(self, path: str, must_exist: bool = False, what: str = "path") -> str:
        """An absolute path inside the project; relative paths are relative to the project."""
        full = self._inside(path, what)
        if must_exist and not os.path.exists(full):
            raise Fail(f"{what} not found: {path}")
        return full

    def output(self, path: str | None, default_name: str, extensions: tuple[str, ...] = ()) -> str:
        """Where to write: the named path (refusing to replace a file unless `overwrite`), or a new
        file in `out_dir` named after `default_name` (never replacing an earlier output)."""
        if path:
            full = self.resolve(path, what="path")
            if extensions and not full.lower().endswith(extensions):
                raise Fail(f"path must end in {' or '.join(extensions)}: {path}")
            if os.path.isdir(full):
                raise Fail(f"path is a folder: {path}")
            if os.path.exists(full) and not self.input.get("overwrite"):
                raise Fail(f"{self.rel(full)} already exists; set overwrite: true to replace it")
            return full
        os.makedirs(self.out_dir, exist_ok=True)
        stem, ext = os.path.splitext(default_name)
        candidate = os.path.join(self.out_dir, default_name)
        n = 2
        while os.path.exists(candidate):
            candidate = os.path.join(self.out_dir, f"{stem}-{n}{ext}")
            n += 1
        return candidate

    def rel(self, full: str) -> str:
        """The project-relative path with forward slashes, as the protocol returns it."""
        return os.path.relpath(full, self.project).replace(os.sep, "/")

    # ---- results

    def success(self, text: str, files: list[str] | None = None, images: list[str] | None = None,
                data: dict[str, Any] | None = None, done: bool = False) -> dict[str, Any]:
        """A success object; `files` and `images` may be absolute and are made project-relative."""
        return {
            "ok": True,
            "text": text,
            "files": [self.rel(f) if os.path.isabs(f) else f for f in (files or [])],
            "images": [self.rel(f) if os.path.isabs(f) else f for f in (images or [])],
            "data": data or {},
            "done": bool(done),
        }


@contextmanager
def atomic_path(target: str):
    """Yield a temporary path next to `target`; on success it replaces `target` in one rename."""
    folder = os.path.dirname(os.path.abspath(target))
    os.makedirs(folder, exist_ok=True)
    stem, ext = os.path.splitext(os.path.basename(target))
    fd, tmp = tempfile.mkstemp(prefix=f".{stem}.", suffix=f".tmp{ext}", dir=folder)
    os.close(fd)
    try:
        yield tmp
        os.replace(tmp, target)
    finally:
        if os.path.exists(tmp):
            os.remove(tmp)


def write_atomic(target: str, data: bytes | str) -> None:
    """Write bytes or UTF-8 text (LF kept as is) to `target` atomically."""
    raw = data.encode("utf-8") if isinstance(data, str) else data
    with atomic_path(target) as tmp:
        with open(tmp, "wb") as handle:
            handle.write(raw)


def find_browser() -> str | None:
    """A Chromium-based browser that runs headless: Edge or Chrome on Windows; chromium,
    google-chrome or microsoft-edge on Linux. `NASAQ_BROWSER` (a path or command) overrides."""
    import shutil

    override = os.environ.get("NASAQ_BROWSER")
    if override:
        return override if os.path.isfile(override) else shutil.which(override)
    if os.name == "nt":
        roots = [os.environ.get(k) for k in ("ProgramFiles", "ProgramFiles(x86)", "LOCALAPPDATA")]
        for root in filter(None, roots):
            for rel in (r"Microsoft\Edge\Application\msedge.exe", r"Google\Chrome\Application\chrome.exe",
                        r"Chromium\Application\chrome.exe"):
                candidate = os.path.join(root, rel)
                if os.path.isfile(candidate):
                    return candidate
    for name in ("chromium", "chromium-browser", "google-chrome", "google-chrome-stable", "microsoft-edge",
                 "microsoft-edge-stable", "msedge", "chrome"):
        found = shutil.which(name)
        if found:
            return found
    return None


def run_browser(browser: str, args: list[str], target: str, timeout: int = 90) -> None:
    """Run a throwaway headless browser (its own empty profile) and wait until it has written
    `target`. Raises Fail(retry="next") when the browser can't do it."""
    import shutil
    import subprocess

    profile = tempfile.mkdtemp(prefix="nasaq-browser-")
    command = [browser, "--headless", "--disable-gpu", "--no-first-run", "--no-default-browser-check",
               "--disable-extensions", "--disable-sync", "--mute-audio", f"--user-data-dir={profile}", *args]
    try:
        proc = subprocess.run(command, stdin=subprocess.DEVNULL, capture_output=True, timeout=timeout)
    except (OSError, subprocess.SubprocessError) as exc:
        raise Fail(f"the browser did not run: {type(exc).__name__}: {exc}", "next") from None
    finally:
        shutil.rmtree(profile, ignore_errors=True)
    if not os.path.isfile(target) or os.path.getsize(target) == 0:
        detail = proc.stderr.decode("utf-8", "replace").strip().splitlines()[-1:] or [f"exit {proc.returncode}"]
        raise Fail(f"the browser wrote nothing ({detail[0][:300]})", "next")


def log(message: str) -> None:
    """A log line for NASAQ's run log (stderr; secrets are redacted)."""
    print(message, file=sys.stderr)


def main(handler: Callable[[Context], dict[str, Any]]) -> None:
    """Read the request from stdin, run `handler`, print exactly one JSON object, exit 0."""
    sys.stdout.reconfigure(encoding="utf-8")
    sys.stderr.reconfigure(encoding="utf-8")
    real_stdout = sys.stdout
    redact = _Redactor([])
    try:
        raw = sys.stdin.buffer.read().decode("utf-8-sig")
        try:
            request = json.loads(raw)
        except json.JSONDecodeError as exc:
            raise Fail(f"stdin is not JSON: {exc.msg}", "next") from None
        if isinstance(request, dict) and isinstance(request.get("connection"), dict):
            redact = _Redactor([str(v) for v in request["connection"].values() if v is not None])
        sys.stderr = _RedactingStream(sys.stderr, redact)
        # Libraries that print to stdout must not break the one-object rule.
        sys.stdout = sys.stderr
        result = handler(Context(request))
    except Fail as exc:
        result = {"ok": False, "error": exc.error, "retry": exc.retry}
    except Exception as exc:  # a bug or an unexpected library error: another method may still work
        result = {"ok": False, "error": f"{type(exc).__name__}: {exc}", "retry": "next"}
    sys.stdout = real_stdout
    real_stdout.write(redact(json.dumps(result, ensure_ascii=False)) + "\n")
    real_stdout.flush()
