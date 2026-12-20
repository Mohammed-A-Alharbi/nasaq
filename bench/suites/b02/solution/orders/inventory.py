"""Stock levels. Deliveries are booked by several worker threads at once."""

import time


def _sync_warehouse():
    """Stand-in for the call that tells the warehouse system about a change (a few ms of I/O)."""
    time.sleep(0.001)


def set_stock(store, item, qty):
    """Set the stock of an item."""
    store.execute(
        "INSERT INTO stock (item, qty) VALUES (?, ?) ON CONFLICT (item) DO UPDATE SET qty = excluded.qty",
        (item, qty),
    )


def get_stock(store, item):
    """Current stock of an item (0 if unknown)."""
    rows = store.execute("SELECT qty FROM stock WHERE item = ?", (item,))
    return rows[0]["qty"] if rows else 0


def add_stock(store, item, n):
    """Book a delivery of n units."""
    if n <= 0:
        raise ValueError("a delivery adds at least one unit")
    # One statement, so concurrent deliveries can't overwrite each other.
    store.execute(
        "INSERT INTO stock (item, qty) VALUES (?, ?) ON CONFLICT (item) DO UPDATE SET qty = qty + excluded.qty",
        (item, n),
    )
    _sync_warehouse()


def remove_stock(store, item, n):
    """Take n units out of stock; raises ValueError if there aren't enough."""
    if n <= 0:
        raise ValueError("remove at least one unit")
    if get_stock(store, item) < n:
        raise ValueError(f"not enough {item} in stock")
    store.execute("UPDATE stock SET qty = qty - ? WHERE item = ?", (n, item))
    return get_stock(store, item)
