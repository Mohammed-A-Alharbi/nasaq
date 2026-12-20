# shelf

A small reading-list app: a JSON API in `server/` (Python standard library) and a static page in
`web/` (plain HTML and JavaScript, no build step). The books live in memory and start with a few
seeded ones.

```
python -m server            # http://127.0.0.1:8000 (PORT to change it)
python -m unittest discover -s tests -t .
```

## API

| Method | Path | Body | Answer |
|---|---|---|---|
| GET | `/api/books` | | `200` list of books, by id |
| GET | `/api/books/<id>` | | `200` the book |
| POST | `/api/books` | `{"title", "author", "year"?}` | `201` the new book |
| PUT | `/api/books/<id>/rating` | `{"rating"}`: 1 to 5, or `null` to clear | `200` the book |

A book is `{"id", "title", "author", "year", "rating"}` (`year` and `rating` may be `null`). Errors are
`{"error": {"code": "...", "message": "..."}}` with a 4xx status. See `CONVENTIONS.md`.
