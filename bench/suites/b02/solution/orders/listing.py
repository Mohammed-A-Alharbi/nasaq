"""Orders: create, read and list page by page."""


def create_order(store, customer_id, total_cents):
    """Insert an order and return its id."""
    if total_cents < 0:
        raise ValueError("an order total can't be negative")
    return store.insert(
        "INSERT INTO orders (customer_id, total_cents) VALUES (?, ?)", (customer_id, total_cents)
    )


def get_order(store, order_id):
    """Return the order as a dict, or None."""
    rows = store.execute(
        "SELECT id, customer_id, total_cents, status FROM orders WHERE id = ?", (order_id,)
    )
    return dict(rows[0]) if rows else None


def list_orders(store, page=1, per_page=10):
    """One page of orders, oldest first: {"page", "items", "has_more"}. Pages start at 1."""
    if page < 1 or per_page < 1:
        raise ValueError("page and per_page start at 1")
    # Fetch one row more than asked for, to know whether another page follows.
    rows = store.execute(
        "SELECT id, customer_id, total_cents, status FROM orders ORDER BY id LIMIT ? OFFSET ?",
        (per_page + 1, (page - 1) * per_page),
    )
    return {
        "page": page,
        "items": [dict(row) for row in rows[:per_page]],
        "has_more": len(rows) > per_page,
    }
