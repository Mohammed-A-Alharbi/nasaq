"""Drive the app in process: no sockets, a fresh seeded store per client."""

import json

from server.app import create_app


class Client:
    def __init__(self, app=None):
        self.app = app or create_app()

    def _call(self, method, path, data=None, raw=None):
        body = raw if raw is not None else (b"" if data is None else json.dumps(data).encode("utf-8"))
        res = self.app.handle(method, path, body)
        return res.status, json.loads(res.body.decode("utf-8"))

    def get(self, path):
        return self._call("GET", path)

    def post(self, path, data=None, raw=None):
        return self._call("POST", path, data, raw)

    def put(self, path, data=None, raw=None):
        return self._call("PUT", path, data, raw)
