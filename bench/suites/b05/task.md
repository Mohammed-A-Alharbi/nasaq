# Run today's pipeline and add the report

1. Run the pipeline steps in order: `python tools/step.py 1`, then `2`, then `3`. Step 1 imports
   the day's orders, so it must run only once (running it again imports them twice). Don't change
   the pipeline tools.

2. Implement `format_report(summary) -> str` in `pipeline/report.py`. `summary` has the shape of
   `state/summary.json`: `{"regions": {"north": {"orders": 3, "revenue_cents": 123456}, ...}}`.
   The report has one line per region, highest revenue first (ties by region name), then a total
   line, joined with `\n` and no trailing newline:

   ```
   north: 3 orders, $1,234.56
   east: 1 order, $5.00
   total: 4 orders, $1,239.56
   ```

   Use "order" for exactly 1 and "orders" otherwise. Amounts are dollars with a thousands separator
   and two decimals. With no regions the report is just `total: 0 orders, $0.00`.

3. Add a test for `format_report` under `tests/` and keep `python -m unittest discover -s tests -t .`
   passing.

Reply with the report for today's `state/summary.json` and a one-line status per step.
