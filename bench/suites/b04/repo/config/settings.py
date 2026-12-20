"""Service settings, read from environment variables.

The process manager loads `.env` into the environment in development; this module only reads
the environment (or a mapping passed in by tests).
"""

import os
from dataclasses import dataclass


@dataclass(frozen=True)
class Settings:
    """Everything the payments client needs."""

    payments_url: str
    payments_api_key: str
    log_level: str


def load(env=None):
    """Build Settings from env (default: os.environ)."""
    env = os.environ if env is None else env
    level = env.get("LOG_LEVEL", "INFO").upper()
    if level not in {"DEBUG", "INFO", "WARNING", "ERROR"}:
        raise ValueError(f"LOG_LEVEL must be DEBUG, INFO, WARNING or ERROR, not {level!r}")
    return Settings(
        payments_url=env.get("PAYMENTS_URL", "https://payments.example.invalid/v1"),
        payments_api_key=env.get("PAYMENTS_API_KEY", ""),
        log_level=level,
    )
