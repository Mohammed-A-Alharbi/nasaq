"""The public API of the billing app. Every function returns plain dicts or lists of dicts."""

from billing import plans, subscriptions, users


def create_user(store, email, clock):
    """Register a user. Raises ValidationError or ConflictError."""
    return users.create_user(store, email, clock)


def get_user(store, user_id):
    """Return one user. Raises NotFoundError."""
    return users.get_user(store, user_id)


def list_plans():
    """Return the plan catalog, cheapest first."""
    return [
        {"id": plan.id, "name": plan.name, "monthly_price_cents": plan.monthly_price_cents}
        for plan in plans.all_plans()
    ]


def subscribe(store, user_id, plan_id, clock):
    """Start a subscription and charge the first month. Raises NotFoundError or ConflictError."""
    return subscriptions.subscribe(store, user_id, plan_id, clock)


def change_plan(store, subscription_id, plan_id):
    """Switch plans from the next renewal. Raises NotFoundError, ConflictError or ValidationError."""
    return subscriptions.change_plan(store, subscription_id, plan_id)


def billing_history(store, user_id):
    """Every charge made to the user, oldest first. Raises NotFoundError."""
    return subscriptions.billing_history(store, user_id)


def cancel(store, subscription_id, clock):
    """Cancel a subscription; its charges stay. Raises NotFoundError or ConflictError."""
    return subscriptions.cancel(store, subscription_id, clock)


def renewals_due(store, clock, days_ahead=3):
    """Active subscriptions renewing in the next days_ahead days. Raises ValidationError."""
    return subscriptions.renewals_due(store, clock, days_ahead)
