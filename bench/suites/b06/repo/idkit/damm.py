"""The Damm check digit for strings of decimal digits."""


def check_digit(digits):
    """The Damm check digit for `digits` (a non-empty string of ASCII digits)."""
    raise NotImplementedError("damm.check_digit")


def is_valid(digits):
    """Whether `digits` ends in its correct Damm check digit."""
    raise NotImplementedError("damm.is_valid")
