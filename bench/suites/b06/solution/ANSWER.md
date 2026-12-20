Implemented `idkit/crockford.py` (encode and decode, with the optional check symbol) and
`idkit/damm.py` (check digit and validation), with tests in `tests/test_ids.py`; the whole suite
passes with `python -m unittest discover -s tests -t .`.

Where the details came from (also in `SOURCES.md`):
- Crockford Base32: https://www.crockford.com/base32.html. Upper-case alphabet without I, L, O and
  U; decoding accepts any case, reads O as 0 and I/L as 1, and ignores hyphens; the check symbol is
  the value modulo 37, with `*`, `~`, `$`, `=` and `U` for 32 to 36.
- Damm: https://en.wikipedia.org/wiki/Damm_algorithm. The 10x10 table and the example 572 -> 4.

Not sure: whether `U` should also be accepted in lower case as a check symbol; I accept it, since
the spec says decoding is case-insensitive.
