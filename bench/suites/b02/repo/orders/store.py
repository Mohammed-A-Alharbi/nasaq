"""SQLite storage shared by the service's worker threads.

Every statement goes through Store.execute or Store.insert, which serialise access to the
connection and count statements in `Store.queries` (the service exports it as a metric).
"""

import sqlite3
import threading

SCHEMA = """
CREATE TABLE IF NOT EXISTS customers (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    name TEXT NOT NULL,
    email TEXT NOT NULL
);
CREATE TABLE IF NOT EXISTS orders (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    customer_id INTEGER NOT NULL REFERENCES customers (id),
    total_cents INTEGER NOT NULL,
    status TEXT NOT NULL DEFAULT 'new'
);
CREATE TABLE IF NOT EXISTS stock (
    item TEXT PRIMARY KEY,
    qty INTEGER NOT NULL
);
CREATE TABLE IF NOT EXISTS tokens (
    token TEXT PRIMARY KEY,
    user_id INTEGER NOT NULL,
    expires_at INTEGER NOT NULL
);
"""


class Store:
    """One SQLite database used from several threads."""

    def __init__(self, path=":memory:"):
        self._conn = sqlite3.connect(path, check_same_thread=False, isolation_level=None)
        self._conn.row_factory = sqlite3.Row
        self._conn.executescript(SCHEMA)
        self._lock = threading.Lock()
        self.queries = 0

    def execute(self, sql, params=()):
        """Run one statement and return all its rows."""
        with self._lock:
            self.queries += 1
            return self._conn.execute(sql, params).fetchall()

    def insert(self, sql, params=()):
        """Run one INSERT and return the new row id."""
        with self._lock:
            self.queries += 1
            return self._conn.execute(sql, params).lastrowid
