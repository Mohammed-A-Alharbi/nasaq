"""Crockford's Base32 (https://www.crockford.com/base32.html), with the optional check symbol."""


def encode(number, checksum=False):
    """A non-negative int as Crockford Base32; with checksum=True the check symbol is appended."""
    raise NotImplementedError("crockford.encode")


def decode(text, checksum=False):
    """The int a Crockford Base32 string stands for; with checksum=True the last symbol is checked."""
    raise NotImplementedError("crockford.decode")
