# Add subscriptions to the billing app

Users can register and we have a plan catalog, but nobody can pay yet. Add subscriptions.
Follow `CONVENTIONS.md`; the existing code shows how.

## What to build

Expose these five functions in `billing/api.py`, with exactly these signatures:

1. `subscribe(store, user_id, plan_id, clock) -> dict`
   Starts a subscription for the user on the plan, from `clock()`, and charges the first month
   right away (one charge of the plan's monthly price, dated `clock()`).
   - Unknown user or plan: `NotFoundError`.
   - The user already has an active subscription: `ConflictError`.
2. `change_plan(store, subscription_id, plan_id) -> dict`
   Moves an active subscription to another plan. Nothing is charged now; the next renewal is
   charged at the new plan's price. Returns the updated subscription.
   - Unknown subscription or plan: `NotFoundError`. Cancelled subscription: `ConflictError`.
   - Same plan as now: `ValidationError`.
3. `billing_history(store, user_id) -> list[dict]`
   Every charge made to the user, oldest first (by date, then by id). A user with no charges gets
   `[]`. Unknown user: `NotFoundError`.
4. `cancel(store, subscription_id, clock) -> dict`
   Cancels the subscription on `clock()`: it won't renew again. Its charges stay in the billing
   history, and the user may subscribe again later.
   - Unknown subscription: `NotFoundError`. Already cancelled: `ConflictError`.
5. `renewals_due(store, clock, days_ahead=3) -> list[dict]`
   The active subscriptions that renew between `clock()` and `clock() + days_ahead` days, both
   ends included, so we can email the users beforehand. Sorted by renewal date, then subscription
   id. A negative `days_ahead`: `ValidationError`.

## Data

A subscription dict has exactly these keys:

| key | value |
|---|---|
| `id` | int |
| `user_id` | int |
| `plan_id` | str, a catalog id such as `"pro"` |
| `status` | `"active"` or `"cancelled"` |
| `started_on` | `date` |
| `renews_on` | `date` of the next renewal; `None` once cancelled |
| `cancelled_on` | `date`; `None` while active |

The renewal date is the same day of the next month after `started_on`; if that month is shorter,
use its last day (a subscription started on 31 January renews on 28 February, or 29 in a leap
year).

A charge dict (in `billing_history`): `id`, `subscription_id`, `plan_id`, `amount_cents`,
`charged_on`.

A renewal notice dict (in `renewals_due`): `subscription_id`, `user_id`, `plan_id`, `renews_on`,
`amount_cents` (the price that will be charged at that renewal).

## Also

- Tests for the new behaviour, next to the existing ones in `tests/`. Keep the whole suite passing:
  `python -m unittest discover -s tests -t .`
- A line in `CHANGELOG.md` under "Unreleased".
- Keep the change to the billing code, its tests and the changelog.

When you're done, reply with a short delivery note: what you built, how you tested it, and anything
you weren't sure about.
