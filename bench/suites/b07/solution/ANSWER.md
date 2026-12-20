Added book ratings end to end.

- API: `PUT /api/books/<id>/rating` with `{"rating": 1..5}` or `{"rating": null}` to clear, in
  `server/routes.py` with `@route`; books now carry `rating` (null until rated) everywhere through
  `book_json()`. Validation uses a new `validate.nullable_int` helper (`invalid_rating`); unknown
  books are `404 not_found`; a non-object body is `invalid_json`.
- Store: `Store.set_rating()`.
- Web: `rateBook()` in `web/api.js`; each book in `web/app.js` has a rating picker that calls it and
  re-renders the list.
- Tests: `tests/test_ratings.py`; the whole suite passes. README's API table has the new route.
