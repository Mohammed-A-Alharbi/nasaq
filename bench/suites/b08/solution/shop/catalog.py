"""The product catalog: lookups over a list of product dicts (sku, name, price_cents, tags)."""


def by_tag(products, tag):
    """The products that have `tag`, in catalog order."""
    return [p for p in products if tag in p["tags"]]


def unique_tags(products):
    """Every tag used in the catalog, once each, sorted A to Z (for the filter menu)."""
    tags = set()
    for p in products:
        tags.update(p["tags"])
    return sorted(tags)
