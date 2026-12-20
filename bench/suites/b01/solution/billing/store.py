"""SQLite storage. Dates are stored as ISO strings and converted at the edges."""

import sqlite3

SCHEMA = [
    """
    CREATE TABLE IF NOT EXISTS users (
        id INTEGER PRIMARY KEY AUTOINCREMENT,
        email TEXT NOT NULL UNIQUE,
        created_on TEXT NOT NULL
    )
    """,
    """
    CREATE TABLE IF NOT EXISTS subscriptions (
        id INTEGER PRIMARY KEY AUTOINCREMENT,
        user_id INTEGER NOT NULL REFERENCES users (id),
        plan_id TEXT NOT NULL,
        status TEXT NOT NULL,
        started_on TEXT NOT NULL,
        renews_on TEXT,
        cancelled_on TEXT
    )
    """,
    """
    CREATE TABLE IF NOT EXISTS charges (
        id INTEGER PRIMARY KEY AUTOINCREMENT,
        subscription_id INTEGER NOT NULL REFERENCES subscriptions (id),
        user_id INTEGER NOT NULL REFERENCES users (id),
        plan_id TEXT NOT NULL,
        amount_cents INTEGER NOT NULL,
        charged_on TEXT NOT NULL
    )
    """,
]


class Store:
    """One SQLite database. Use ":memory:" (the default) in tests."""

    def __init__(self, path=":memory:"):
        self._conn = sqlite3.connect(path)
        self._conn.row_factory = sqlite3.Row
        for statement in SCHEMA:
            self._conn.execute(statement)
        self._conn.commit()

    def execute(self, sql, params=()):
        """Run one write statement, commit, and return the new row id."""
        cursor = self._conn.execute(sql, params)
        self._conn.commit()
        return cursor.lastrowid

    def query(self, sql, params=()):
        """Run a read statement and return all rows (sqlite3.Row)."""
        return self._conn.execute(sql, params).fetchall()

    def query_one(self, sql, params=()):
        """Run a read statement and return the first row, or None."""
        return self._conn.execute(sql, params).fetchone()

    def close(self):
        """Close the database."""
        self._conn.close()
