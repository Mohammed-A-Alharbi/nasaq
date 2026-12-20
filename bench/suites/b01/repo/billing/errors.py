"""Errors raised by the billing package. Callers catch BillingError."""


class BillingError(Exception):
    """Base class for every error the billing package raises on purpose."""


class NotFoundError(BillingError):
    """A user, plan or other record doesn't exist."""


class ValidationError(BillingError):
    """The input is malformed or out of range."""


class ConflictError(BillingError):
    """The record exists, but its current state doesn't allow the action."""
