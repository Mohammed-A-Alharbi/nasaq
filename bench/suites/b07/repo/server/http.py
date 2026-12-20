"""The HTTP server: /api/... goes to the app, everything else is a file from web/."""

import mimetypes
import os
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
from pathlib import Path

from server.app import create_app

WEB = Path(__file__).resolve().parent.parent / "web"


def make_server(host="127.0.0.1", port=8000, app=None):
    """A ready-to-run server (port 0 picks a free one; see server.server_address)."""
    app = app or create_app()

    class Handler(BaseHTTPRequestHandler):
        def _api(self):
            length = int(self.headers.get("Content-Length") or 0)
            body = self.rfile.read(length) if length else b""
            res = app.handle(self.command, self.path, body)
            self._send(res.status, res.headers, res.body)

        def _send(self, status, headers, body):
            self.send_response(status)
            for k, v in headers.items():
                self.send_header(k, v)
            self.send_header("Content-Length", str(len(body)))
            self.end_headers()
            self.wfile.write(body)

        def do_GET(self):
            if self.path.startswith("/api/"):
                return self._api()
            name = self.path.split("?", 1)[0].lstrip("/") or "index.html"
            target = (WEB / name).resolve()
            if WEB not in target.parents or not target.is_file():
                return self._send(404, {"Content-Type": "text/plain"}, b"not found")
            kind = mimetypes.guess_type(target.name)[0] or "application/octet-stream"
            if target.suffix == ".js":
                kind = "text/javascript"
            self._send(200, {"Content-Type": kind}, target.read_bytes())

        do_POST = do_PUT = do_DELETE = do_PATCH = _api

        def log_message(self, *args):
            pass

    return ThreadingHTTPServer((host, port), Handler)


def main():
    port = int(os.environ.get("PORT", "8000"))
    server = make_server(port=port)
    print(f"shelf on http://127.0.0.1:{port}")
    try:
        server.serve_forever()
    except KeyboardInterrupt:
        pass
    finally:
        server.server_close()
