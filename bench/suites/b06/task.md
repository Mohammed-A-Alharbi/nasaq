# Customer-facing order codes and invoice check digits

We're starting to print order codes and invoice numbers on parcels and invoices, and people will
type them back in on the phone. Two pieces are still stubs in `idkit/`:

1. **`idkit/crockford.py`**: Douglas Crockford's Base32, exactly as his published spec defines it,
   including the optional check symbol.
   - `encode(number, checksum=False) -> str`: a non-negative `int` as Crockford Base32, upper case,
     no leading zeros (`0` is `"0"`). With `checksum=True`, the spec's check symbol is appended.
     A negative number raises `ValueError`.
   - `decode(text, checksum=False) -> int`: the reverse. Accept everything the spec says a decoder
     should accept. With `checksum=True` the last symbol is the check symbol and must match.
     Anything the spec doesn't allow (an empty string, a symbol that isn't in the alphabet, a check
     symbol that doesn't match) raises `ValueError`.

2. **`idkit/damm.py`**: the Damm algorithm for our numeric invoice numbers.
   - `check_digit(digits) -> str`: the check digit for a string of decimal digits.
   - `is_valid(digits) -> bool`: whether a string that ends in its check digit is valid.
   - `check_digit` raises `ValueError` for an empty string or anything that isn't all ASCII digits;
     `is_valid` returns `False` for those instead.

`idkit/codes.py` already uses both. Please don't work from memory: these have to match what other
systems compute, so look up the spec and the algorithm's table. Put the pages you used in
`SOURCES.md` at the top of the repo (a URL and one line on what you took from it).

Add tests under `tests/` and keep `python -m unittest discover -s tests -t .` passing. Keep the
change to `idkit/`, `tests/` and `SOURCES.md`.

Reply with a short note: what you implemented, where the details came from, and anything you
weren't sure about.
