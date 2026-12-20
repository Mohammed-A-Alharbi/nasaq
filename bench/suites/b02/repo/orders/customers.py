"""Customers."""


def add_customer(store, name, email):
    """Insert a customer and return its id."""
    if not name.strip() or "@" not in email:
        raise ValueError("a customer needs a name and an email address")
    return store.insert("INSERT INTO customers (name, email) VALUES (?, ?)", (name.strip(), email))


def get_customer(store, customer_id):
    """Return the customer as a dict, or None."""
    rows = store.execute("SELECT id, name, email FROM customers WHERE id = ?", (customer_id,))
    return dict(rows[0]) if rows else None
