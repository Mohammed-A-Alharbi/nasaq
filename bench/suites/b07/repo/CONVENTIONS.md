# Conventions

## Server

- Every route is a function in `server/routes.py` registered with `@route(METHOD, pattern)`. It
  takes `(store, params, body)` (`params` are the pattern's named groups, already ints for ids)
  and returns `(status, data)`. No routing anywhere else.
- Validate request bodies with the helpers in `server/validate.py`; add a helper there rather than
  checking types inline. Validation failures raise `ApiError(400, "invalid_<field>", message)`.
- Unknown ids raise `ApiError(404, "not_found", ...)`. A body that isn't a JSON object is
  `invalid_json`. The app turns `ApiError` into `{"error": {"code", "message"}}`.
- Books go out through `book_json()` in `routes.py`, so every endpoint returns the same shape.
- `server/store.py` holds state; routes never touch its lists directly.

## Web

- `web/api.js` is the only file that talks to the server: one exported function per endpoint,
  each calling `request(method, path, body)`. Nothing else calls `fetch`.
- `web/app.js` renders with `el()` (text nodes only, never `innerHTML` with data) and re-renders
  the list after every change.

## Tests

- `tests/client.py` drives the app in process: `client.get(path)`, `client.post(path, data)`,
  `client.put(path, data)` return `(status, json)`. One test file per area.
