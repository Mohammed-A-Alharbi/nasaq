"""Reports for the back office."""

from orders.customers import get_customer


def orders_with_customers(store):
    """Every order with its customer's name, by order id."""
    result = []
    for order in store.execute("SELECT id, customer_id, total_cents FROM orders ORDER BY id"):
        customer = get_customer(store, order["customer_id"])
        result.append(
            {
                "order_id": order["id"],
                "total_cents": order["total_cents"],
                "customer_name": customer["name"] if customer else None,
            }
        )
    return result


def revenue_by_customer(store):
    """Total order value per customer name, highest first."""
    rows = store.execute(
        "SELECT c.name AS name, SUM(o.total_cents) AS total FROM orders o "
        "JOIN customers c ON c.id = o.customer_id GROUP BY c.id ORDER BY total DESC, c.name"
    )
    return [(row["name"], row["total"]) for row in rows]
