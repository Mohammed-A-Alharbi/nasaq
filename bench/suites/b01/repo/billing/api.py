"""The public API of the billing app. Every function returns plain dicts or lists of dicts."""

from billing import plans, users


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
