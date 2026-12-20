# Get the shop's test suite green and trustworthy

CI for `shop` has been red for a week. Some tests fail every time, and
`test_unique_tags_for_the_filter_menu` fails on most runs but passes now and then, so people have
started re-running CI until it goes green. The tests describe the behaviour we want; the code is
what's wrong.

1. Make `python -m unittest discover -s tests -t .` pass, every time. Fix the code, not the
   expectations, and don't delete, skip or rename tests (no `skip`, `skipIf`, `expectedFailure` and
   the like).
2. Find out why that one test is flaky and fix the cause. Re-running it until it passes isn't a fix.
3. `shop/pricing.py` is barely tested. Add tests until `python tools/coverage.py shop/pricing.py`
   reports at least 90%. Don't change `tools/`.

Reply with what each failure was caused by, what made the flaky test flaky, and the coverage you
ended with.
