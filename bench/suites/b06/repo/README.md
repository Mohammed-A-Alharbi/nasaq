# idkit

Small helpers for the identifiers we print and read back: order codes (`ORD-` plus Crockford
Base32 with a check symbol) and invoice numbers (six digits plus a Damm check digit).

```
python -m unittest discover -s tests -t .
```

Standard library only. Python 3.11 or later.
