# Conventions

1. **Public API.** Callers use `billing.api` only. Each function takes the `Store` first and returns
   plain dicts (or lists of dicts). Internal modules (`users.py`, `plans.py`, …) do the work.
2. **Money** is an integer number of cents, in fields named `*_cents`. Never floats.
3. **Dates** are `datetime.date` objects in dicts, ISO strings in the database. Code never calls
   `date.today()` or `datetime.now()`: a function that needs the date takes a `clock` argument, a
   callable with no arguments that returns a `datetime.date`.
4. **Errors** are subclasses of `billing.errors.BillingError`:
   - `NotFoundError` when a record doesn't exist,
   - `ValidationError` when the input is wrong,
   - `ConflictError` when the record's state doesn't allow the action.
   Don't return `None` or `False` to signal an error, and don't raise bare `Exception`/`ValueError`.
5. **No output.** Library code never prints.
6. **Tests** use `unittest`, live in `tests/test_<topic>.py`, and use `tests/helpers.py` for stores
   and clocks. Run them with `python -m unittest discover -s tests -t .`
7. **Changelog.** Every change adds a line under `## Unreleased` in `CHANGELOG.md`.
