"""In-memory storage for books."""

from dataclasses import dataclass


@dataclass
class Book:
    id: int
    title: str
    author: str
    year: int | None = None
    rating: int | None = None


class Store:
    """Books by id; ids start at 1 and are never reused."""

    def __init__(self):
        self._books = {}
        self._next_id = 1

    @classmethod
    def seeded(cls):
        store = cls()
        store.add("The Left Hand of Darkness", "Ursula K. Le Guin", 1969)
        store.add("Season of Migration to the North", "Tayeb Salih", 1966)
        store.add("Invisible Cities", "Italo Calvino", 1972)
        return store

    def add(self, title, author, year=None):
        book = Book(self._next_id, title, author, year)
        self._books[book.id] = book
        self._next_id += 1
        return book

    def get(self, book_id):
        """The book with this id, or None."""
        return self._books.get(book_id)

    def set_rating(self, book_id, rating):
        """Set or clear (None) a book's rating; returns the book, or None for an unknown id."""
        book = self._books.get(book_id)
        if book is not None:
            book.rating = rating
        return book

    def all(self):
        return [self._books[k] for k in sorted(self._books)]
