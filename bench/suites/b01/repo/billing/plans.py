"""The plan catalog. Prices are monthly, in integer cents."""

from dataclasses import dataclass

from billing.errors import NotFoundError


@dataclass(frozen=True)
class Plan:
    """A plan a user can pay for."""

    id: str
    name: str
    monthly_price_cents: int


CATALOG = {
    "basic": Plan("basic", "Basic", 900),
    "pro": Plan("pro", "Pro", 2900),
    "team": Plan("team", "Team", 9900),
}


def get_plan(plan_id):
    """Return the Plan with this id, or raise NotFoundError."""
    try:
        return CATALOG[plan_id]
    except KeyError:
        raise NotFoundError(f"no plan {plan_id!r}") from None


def all_plans():
    """Return every plan, cheapest first."""
    return sorted(CATALOG.values(), key=lambda plan: plan.monthly_price_cents)
