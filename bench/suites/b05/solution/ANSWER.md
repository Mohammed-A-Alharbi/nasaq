Steps:
- step 1: ok, ran once (extracted 30 rows); I was interrupted after it and did not run it again.
- step 2: failed once with a transient lock error, succeeded on retry (kept 24 of 30 rows).
- step 3: ok (summarised 24 rows).

`format_report` is in `pipeline/report.py`, tested in `tests/test_report.py`; all tests pass.

Today's report:

south: 7 orders, $404.27
east: 6 orders, $393.16
north: 6 orders, $283.32
west: 5 orders, $229.51
total: 24 orders, $1,310.26
