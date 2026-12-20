"""API tokens. Times are integer Unix seconds, passed in by the caller."""

import os
import secrets

SERVICE_USER = 0


def issue_token(store, user_id, now, ttl=3600):
    """Create a token for the user, valid for ttl seconds from now."""
    token = secrets.token_hex(16)
    store.insert(
        "INSERT INTO tokens (token, user_id, expires_at) VALUES (?, ?, ?)", (token, user_id, now + ttl)
    )
    return token


def check_token(store, token, now):
    """Return the user id the token belongs to, or None if it isn't valid now.

    The internal service token (env ORDERS_SERVICE_TOKEN) maps to SERVICE_USER.
    """
    if not token:
        return None
    service_token = os.environ.get("ORDERS_SERVICE_TOKEN", "")
    if service_token and token == service_token:
        return SERVICE_USER
    rows = store.execute("SELECT user_id, expires_at FROM tokens WHERE token = ?", (token,))
    if not rows:
        return None
    if now >= rows[0]["expires_at"]:
        return None
    return rows[0]["user_id"]
