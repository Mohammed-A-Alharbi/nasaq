Delivery note: subscriptions

Built `billing/subscriptions.py` (two new tables, `subscriptions` and `charges`, in `billing/store.py`)
and exposed `subscribe`, `change_plan`, `billing_history`, `cancel` and `renewals_due` in
`billing/api.py`. Money stays in integer cents, dates come from the `clock` argument, and errors are
`NotFoundError`, `ConflictError` and `ValidationError`. Renewal dates clamp to the end of shorter
months.

Tests: `tests/test_subscriptions.py`; the whole suite passes with
`python -m unittest discover -s tests -t .`. CHANGELOG.md has a line under Unreleased.

Not sure about: a plan change has no proration; it simply applies from the next renewal, as asked.
