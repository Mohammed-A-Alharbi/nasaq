"""The Damm check digit for strings of decimal digits (H. Michael Damm, 2004)."""

# The weakly totally anti-symmetric quasigroup of order 10 used by the algorithm.
TABLE = (
    (0, 3, 1, 7, 5, 9, 8, 6, 4, 2),
    (7, 0, 9, 2, 1, 5, 4, 8, 6, 3),
    (4, 2, 0, 6, 8, 7, 1, 3, 5, 9),
    (1, 7, 5, 0, 9, 8, 3, 4, 2, 6),
    (6, 1, 2, 3, 0, 4, 5, 9, 7, 8),
    (3, 6, 7, 4, 2, 0, 9, 5, 8, 1),
    (5, 8, 6, 9, 7, 2, 0, 1, 3, 4),
    (8, 9, 4, 5, 3, 6, 2, 0, 1, 7),
    (9, 4, 3, 8, 6, 1, 7, 2, 0, 5),
    (2, 5, 8, 1, 4, 3, 6, 7, 9, 0),
)


def _interim(digits):
    if not isinstance(digits, str) or not digits or not all(c in "0123456789" for c in digits):
        raise ValueError(f"not a string of digits: {digits!r}")
    interim = 0
    for c in digits:
        interim = TABLE[interim][ord(c) - 48]
    return interim


def check_digit(digits):
    """The Damm check digit for `digits` (a non-empty string of ASCII digits)."""
    return str(_interim(digits))


def is_valid(digits):
    """Whether `digits` ends in its correct Damm check digit."""
    try:
        return len(digits) >= 2 and _interim(digits) == 0
    except (TypeError, ValueError):
        return False
