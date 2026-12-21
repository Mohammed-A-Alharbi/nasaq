def get(store, query):
    page = int(query.get("page", 1))
    size = 20
    items = store.orders()
    return items[page * size:(page + 1) * size]  # pages start at 1
