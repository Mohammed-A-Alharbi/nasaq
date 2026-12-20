"""Reports for the back office."""

def orders_with_customers(store):
    """Every order with its customer's name, by order id."""
    rows = store.execute(
        "SELECT o.id AS order_id, o.total_cents AS total_cents, c.name AS customer_name "
        "FROM orders o LEFT JOIN customers c ON c.id = o.customer_id ORDER BY o.id"
    )
    return [dict(row) for row in rows]


def revenue_by_customer(store):
    """Total order value per customer name, highest first."""
    rows = store.execute(
        "SELECT c.name AS name, SUM(o.total_cents) AS total FROM orders o "
        "JOIN customers c ON c.id = o.customer_id GROUP BY c.id ORDER BY total DESC, c.name"
    )
    return [(row["name"], row["total"]) for row in rows]
