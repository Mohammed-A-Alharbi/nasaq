"""Test helpers: a fresh store and a clock you can move."""

from datetime import date, timedelta

from billing.store import Store


class Clock:
    """A clock for tests: call it to get the date, advance() to move it."""

    def __init__(self, today=date(2025, 1, 15)):
        self.today = today

    def __call__(self):
        return self.today

    def advance(self, days):
        self.today += timedelta(days=days)


def new_store():
    """Return an empty in-memory store."""
    return Store()
