The suite is green on every run, with no test deleted, skipped or changed.

- `test_remove_last_unit_drops_line`: `Cart.remove` only dropped a line below zero units
  (`< 0`); it now drops it at zero.
- `test_discount_rounds_half_up`: `apply_discount` truncated a float; it now rounds the exact
  decimal value half up, as the module promises.
- `test_parse_thousands`: `parse_price` didn't accept thousands separators; it now accepts commas in
  groups of three and still rejects anything else.
- The flaky `test_unique_tags_for_the_filter_menu`: the root cause was `unique_tags` returning
  `list(set(...))`, whose order depends on Python's per-process string hash seed, so it passed only
  when the set happened to iterate in sorted order. It now returns `sorted(tags)`, as documented;
  I checked it with several `PYTHONHASHSEED` values.
- Coverage: `tests/test_pricing_rules.py` covers discounts, bulk tiers, tax, parsing and the labels;
  `python tools/coverage.py shop/pricing.py` reports 100%.
