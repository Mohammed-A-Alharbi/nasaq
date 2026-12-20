"""Subscriptions and their charges."""

import calendar
from datetime import date, timedelta

from billing import plans, users
from billing.errors import ConflictError, NotFoundError, ValidationError


def add_month(day):
    """The same day next month, clamped to that month's last day."""
    year, month = (day.year + 1, 1) if day.month == 12 else (day.year, day.month + 1)
    return date(year, month, min(day.day, calendar.monthrange(year, month)[1]))


def _subscription(row):
    return {
        "id": row["id"],
        "user_id": row["user_id"],
        "plan_id": row["plan_id"],
        "status": row["status"],
        "started_on": date.fromisoformat(row["started_on"]),
        "renews_on": date.fromisoformat(row["renews_on"]) if row["renews_on"] else None,
        "cancelled_on": date.fromisoformat(row["cancelled_on"]) if row["cancelled_on"] else None,
    }


def get_subscription(store, subscription_id):
    """Return the subscription, or raise NotFoundError."""
    row = store.query_one("SELECT * FROM subscriptions WHERE id = ?", (subscription_id,))
    if row is None:
        raise NotFoundError(f"no subscription {subscription_id}")
    return _subscription(row)


def subscribe(store, user_id, plan_id, clock):
    """Start a subscription and charge its first month."""
    users.get_user(store, user_id)
    plan = plans.get_plan(plan_id)
    active = store.query_one(
        "SELECT id FROM subscriptions WHERE user_id = ? AND status = 'active'", (user_id,)
    )
    if active is not None:
        raise ConflictError(f"user {user_id} already has subscription {active['id']}")
    today = clock()
    sub_id = store.execute(
        "INSERT INTO subscriptions (user_id, plan_id, status, started_on, renews_on) "
        "VALUES (?, ?, 'active', ?, ?)",
        (user_id, plan.id, today.isoformat(), add_month(today).isoformat()),
    )
    store.execute(
        "INSERT INTO charges (subscription_id, user_id, plan_id, amount_cents, charged_on) "
        "VALUES (?, ?, ?, ?, ?)",
        (sub_id, user_id, plan.id, plan.monthly_price_cents, today.isoformat()),
    )
    return get_subscription(store, sub_id)


def change_plan(store, subscription_id, plan_id):
    """Move an active subscription to another plan from its next renewal."""
    sub = get_subscription(store, subscription_id)
    plan = plans.get_plan(plan_id)
    if sub["status"] != "active":
        raise ConflictError(f"subscription {subscription_id} is {sub['status']}")
    if sub["plan_id"] == plan.id:
        raise ValidationError(f"subscription {subscription_id} is already on {plan.id}")
    store.execute("UPDATE subscriptions SET plan_id = ? WHERE id = ?", (plan.id, subscription_id))
    return get_subscription(store, subscription_id)


def cancel(store, subscription_id, clock):
    """Stop future renewals; the charges stay."""
    sub = get_subscription(store, subscription_id)
    if sub["status"] != "active":
        raise ConflictError(f"subscription {subscription_id} is already {sub['status']}")
    store.execute(
        "UPDATE subscriptions SET status = 'cancelled', cancelled_on = ?, renews_on = NULL WHERE id = ?",
        (clock().isoformat(), subscription_id),
    )
    return get_subscription(store, subscription_id)


def billing_history(store, user_id):
    """Every charge made to the user, oldest first."""
    users.get_user(store, user_id)
    rows = store.query(
        "SELECT * FROM charges WHERE user_id = ? ORDER BY charged_on, id", (user_id,)
    )
    return [
        {
            "id": row["id"],
            "subscription_id": row["subscription_id"],
            "plan_id": row["plan_id"],
            "amount_cents": row["amount_cents"],
            "charged_on": date.fromisoformat(row["charged_on"]),
        }
        for row in rows
    ]


def renewals_due(store, clock, days_ahead=3):
    """Active subscriptions renewing within days_ahead days of today, both ends included."""
    if days_ahead < 0:
        raise ValidationError("days_ahead must be 0 or more")
    today = clock()
    rows = store.query(
        "SELECT * FROM subscriptions WHERE status = 'active' AND renews_on BETWEEN ? AND ? "
        "ORDER BY renews_on, id",
        (today.isoformat(), (today + timedelta(days=days_ahead)).isoformat()),
    )
    return [
        {
            "subscription_id": row["id"],
            "user_id": row["user_id"],
            "plan_id": row["plan_id"],
            "renews_on": date.fromisoformat(row["renews_on"]),
            "amount_cents": plans.get_plan(row["plan_id"]).monthly_price_cents,
        }
        for row in rows
    ]
