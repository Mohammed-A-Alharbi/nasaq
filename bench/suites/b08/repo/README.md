# shop

Cart, catalog and pricing helpers for the web shop. Prices are integer cents. Standard library
only, Python 3.11 or later.

```
python -m unittest discover -s tests -t .      # the test suite
python tools/coverage.py shop/pricing.py       # line coverage of one module, from the test suite
```

`tools/coverage.py` runs the whole suite under a line tracer and prints the module's coverage and
the lines no test reached. `--fail-under N` makes it exit 1 below N percent.
