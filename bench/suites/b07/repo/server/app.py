"""The app: matches a request to a route and turns the result into a JSON answer."""

import json
from collections import namedtuple

from server.errors import ApiError
from server.routes import ROUTES
from server.store import Store

Response = namedtuple("Response", "status headers body")


def _json(status, data):
    body = json.dumps(data, ensure_ascii=False).encode("utf-8")
    return Response(status, {"Content-Type": "application/json; charset=utf-8"}, body)


class App:
    """The API over one store. handle() is the whole interface; the HTTP server only calls it."""

    def __init__(self, store=None):
        self.store = store if store is not None else Store.seeded()

    def handle(self, method, path, body=b""):
        path = path.split("?", 1)[0]
        allowed = []
        for route_method, pattern, fn in ROUTES:
            m = pattern.match(path)
            if not m:
                continue
            if route_method != method:
                allowed.append(route_method)
                continue
            params = {k: int(v) if k.endswith("_id") else v for k, v in m.groupdict().items()}
            try:
                status, data = fn(self.store, params, body)
            except ApiError as e:
                return _json(e.status, {"error": {"code": e.code, "message": e.message}})
            return _json(status, data)
        if allowed:
            return _json(405, {"error": {"code": "method_not_allowed", "message": f"use {', '.join(allowed)}"}})
        return _json(404, {"error": {"code": "not_found", "message": f"no route for {path}"}})


def create_app(store=None):
    return App(store)
