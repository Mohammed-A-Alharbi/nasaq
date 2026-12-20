"""Users: create and look up."""

import sqlite3
from datetime import date

from billing.errors import ConflictError, NotFoundError, ValidationError


def create_user(store, email, clock):
    """Insert a user and return its row as a dict."""
    email = (email or "").strip().lower()
    if "@" not in email:
        raise ValidationError(f"not an email address: {email!r}")
    try:
        user_id = store.execute(
            "INSERT INTO users (email, created_on) VALUES (?, ?)",
            (email, clock().isoformat()),
        )
    except sqlite3.IntegrityError:
        raise ConflictError(f"email already registered: {email}") from None
    return get_user(store, user_id)


def get_user(store, user_id):
    """Return the user as a dict, or raise NotFoundError."""
    row = store.query_one("SELECT * FROM users WHERE id = ?", (user_id,))
    if row is None:
        raise NotFoundError(f"no user {user_id}")
    return {
        "id": row["id"],
        "email": row["email"],
        "created_on": date.fromisoformat(row["created_on"]),
    }
