"""Crockford's Base32 (https://www.crockford.com/base32.html), with the optional check symbol."""

ALPHABET = "0123456789ABCDEFGHJKMNPQRSTVWXYZ"
# Check symbols: the alphabet for 0-31, then * ~ $ = U for 32-36 (the value modulo 37).
CHECK_SYMBOLS = ALPHABET + "*~$=U"

_DECODE = {c: i for i, c in enumerate(ALPHABET)}
_DECODE.update({"O": 0, "I": 1, "L": 1})
_CHECK_DECODE = dict(_DECODE)
_CHECK_DECODE.update({c: 32 + i for i, c in enumerate("*~$=U")})


def encode(number, checksum=False):
    """A non-negative int as Crockford Base32; with checksum=True the check symbol is appended."""
    if isinstance(number, bool) or not isinstance(number, int):
        raise TypeError("number must be an int")
    if number < 0:
        raise ValueError("number must not be negative")
    digits, n = [], number
    while True:
        n, r = divmod(n, 32)
        digits.append(ALPHABET[r])
        if n == 0:
            break
    text = "".join(reversed(digits))
    return text + CHECK_SYMBOLS[number % 37] if checksum else text


def decode(text, checksum=False):
    """The int a Crockford Base32 string stands for; with checksum=True the last symbol is checked."""
    symbols = text.replace("-", "").upper()
    if checksum:
        if len(symbols) < 2:
            raise ValueError("need at least one symbol and a check symbol")
        symbols, check = symbols[:-1], symbols[-1]
        if check not in _CHECK_DECODE:
            raise ValueError(f"not a check symbol: {check!r}")
    if not symbols:
        raise ValueError("nothing to decode")
    value = 0
    for c in symbols:
        if c not in _DECODE:
            raise ValueError(f"not a Crockford Base32 symbol: {c!r}")
        value = value * 32 + _DECODE[c]
    if checksum and _CHECK_DECODE[check] != value % 37:
        raise ValueError("check symbol doesn't match")
    return value
