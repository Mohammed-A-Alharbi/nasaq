# Let readers rate books

Readers keep asking to rate the books on their shelf. Add ratings to the app, from the API to the
page.

- A book has a `rating`: a whole number from 1 to 5, or `null` until someone rates it. Every
  endpoint that returns a book includes it.
- `PUT /api/books/<id>/rating` with `{"rating": 4}` sets it and answers `200` with the updated book;
  `{"rating": null}` clears it.
- Anything else as a rating (0, 6, `"4"`, 4.5, `true`, or no `rating` at all) is a `400` with the
  code `invalid_rating`. An unknown book is a `404`. Errors look like the existing ones.
- On the page, each book shows its rating and lets the reader change it (or clear it); the list
  updates after a change.
- Tests for the new behaviour, and keep `python -m unittest discover -s tests -t .` passing.
- Update the API table in `README.md`.

Follow `CONVENTIONS.md`. Keep the change to `server/`, `web/`, `tests/` and `README.md`.

Reply with a short note on what you changed and how you checked it.
