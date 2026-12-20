"""The API's routes. Register each with @route; see CONVENTIONS.md."""

import re

from server import validate
from server.errors import ApiError

ROUTES = []


def route(method, pattern):
    """Register a handler for METHOD and a path pattern (named groups ending in _id become ints)."""

    def register(fn):
        ROUTES.append((method, re.compile(pattern + r"\Z"), fn))
        return fn

    return register


def book_json(book):
    return {"id": book.id, "title": book.title, "author": book.author, "year": book.year, "rating": book.rating}


def find_book(store, book_id):
    book = store.get(book_id)
    if book is None:
        raise ApiError(404, "not_found", f"no book {book_id}")
    return book


@route("GET", r"/api/books")
def list_books(store, params, body):
    return 200, [book_json(b) for b in store.all()]


@route("GET", r"/api/books/(?P<book_id>\d+)")
def get_book(store, params, body):
    return 200, book_json(find_book(store, params["book_id"]))


@route("POST", r"/api/books")
def add_book(store, params, body):
    data = validate.json_object(body)
    title = validate.required_text(data, "title")
    author = validate.required_text(data, "author")
    year = validate.optional_int(data, "year", 0, 2100)
    return 201, book_json(store.add(title, author, year))


@route("PUT", r"/api/books/(?P<book_id>\d+)/rating")
def rate_book(store, params, body):
    book = find_book(store, params["book_id"])
    data = validate.json_object(body)
    rating = validate.nullable_int(data, "rating", 1, 5)
    return 200, book_json(store.set_rating(book.id, rating))
