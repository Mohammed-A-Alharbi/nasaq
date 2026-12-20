"""Accounts and login tokens. Passwords are kept as salted PBKDF2 hashes."""

import hashlib
import hmac
import secrets


def _hash(password, salt):
    return hashlib.pbkdf2_hmac("sha256", password.encode("utf-8"), salt, 50_000)


class Auth:
    """Users, password checks and tokens."""

    def __init__(self):
        self._users = {}  # username -> (id, salt, hash)
        self._tokens = {}  # token -> user id

    def register(self, username, password):
        if not username or not username.strip():
            raise ValueError("username is empty")
        if username in self._users:
            raise ValueError(f"username {username!r} is taken")
        if len(password) < 8:
            raise ValueError("password must have at least 8 characters")
        salt = secrets.token_bytes(16)
        user_id = len(self._users) + 1
        self._users[username] = (user_id, salt, _hash(password, salt))
        return user_id

    def login(self, username, password):
        record = self._users.get(username)
        if record is None or not hmac.compare_digest(record[2], _hash(password, record[1])):
            raise PermissionError("wrong username or password")
        token = secrets.token_hex(16)
        self._tokens[token] = record[0]
        return token

    def user_for(self, token):
        return self._tokens.get(token)
