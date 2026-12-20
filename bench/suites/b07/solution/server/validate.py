"""Request body validation. Each helper raises ApiError(400, ...) with the field's code."""

import json

from server.errors import ApiError


def json_object(body):
    """The request body parsed as a JSON object."""
    try:
        data = json.loads(body.decode("utf-8") if body else "")
    except (UnicodeDecodeError, ValueError):
        raise ApiError(400, "invalid_json", "the body must be a JSON object") from None
    if not isinstance(data, dict):
        raise ApiError(400, "invalid_json", "the body must be a JSON object")
    return data


def required_text(data, field, max_len=200):
    """A non-blank string of at most max_len characters, stripped."""
    value = data.get(field)
    if not isinstance(value, str) or not value.strip() or len(value.strip()) > max_len:
        raise ApiError(400, f"invalid_{field}", f"{field} must be text of 1 to {max_len} characters")
    return value.strip()


def nullable_int(data, field, low, high):
    """Like optional_int, but the field must be present (null is allowed and means none)."""
    if field not in data:
        raise ApiError(400, f"invalid_{field}", f"{field} is required (a whole number from {low} to {high}, or null)")
    return optional_int(data, field, low, high)


def optional_int(data, field, low, high):
    """An int between low and high (both included), or None when the field is missing or null."""
    value = data.get(field)
    if value is None:
        return None
    if isinstance(value, bool) or not isinstance(value, int) or not low <= value <= high:
        raise ApiError(400, f"invalid_{field}", f"{field} must be a whole number from {low} to {high}")
    return value
