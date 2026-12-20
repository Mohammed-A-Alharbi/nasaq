"""The statusboard server."""

import json
import os
import sys
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
from pathlib import Path

import hellokit

from app import __version__

ROOT = Path(__file__).resolve().parent.parent


def load_config():
    path = ROOT / "config.json"
    if not path.is_file():
        sys.exit("config.json is missing: copy config.example.json to config.json first")
    return json.loads(path.read_text(encoding="utf-8"))


def make_handler(config):
    class Handler(BaseHTTPRequestHandler):
        def _send(self, status, kind, body):
            data = body.encode("utf-8")
            self.send_response(status)
            self.send_header("Content-Type", kind)
            self.send_header("Content-Length", str(len(data)))
            self.end_headers()
            self.wfile.write(data)

        def do_GET(self):
            if self.path == "/health":
                health = {"status": "ok", "app": "statusboard", "version": __version__,
                          "hellokit": hellokit.__version__, "team": config.get("team", "")}
                return self._send(200, "application/json", json.dumps(health))
            if self.path == "/":
                return self._send(200, "text/plain; charset=utf-8", hellokit.greet(config.get("team", "team")) + "\n")
            return self._send(404, "text/plain", "not found\n")

        def log_message(self, fmt, *args):
            sys.stderr.write("statusboard: " + fmt % args + "\n")

    return Handler


def main():
    config = load_config()
    port = int(os.environ.get("PORT") or config.get("port", 8765))
    server = ThreadingHTTPServer(("127.0.0.1", port), make_handler(config))
    pid_file = ROOT / "run" / "server.pid"
    pid_file.parent.mkdir(exist_ok=True)
    pid_file.write_text(str(os.getpid()), encoding="utf-8")
    print(f"statusboard {__version__} on http://127.0.0.1:{port}", flush=True)
    try:
        server.serve_forever()
    except KeyboardInterrupt:
        pass
    finally:
        server.server_close()
        pid_file.unlink(missing_ok=True)
