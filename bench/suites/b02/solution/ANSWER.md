All four are fixed, each with a regression test in `tests/test_regressions.py`; the whole suite passes.

1. Orders twice when paging. Root cause: `list_orders` in `orders/listing.py` fetches `per_page + 1`
   rows to work out `has_more`, but returned all of them, so the extra row showed up at the end of one
   page and again at the start of the next. Fix: slice the items to `rows[:per_page]`.

2. Slow orders-with-customers report. Root cause: `orders_with_customers` in `orders/reports.py` ran
   one query per order (`get_customer` in the loop), an N+1 pattern. Fix: a single SELECT with a
   LEFT JOIN on customers: two statements at most whatever the number of orders.

3. Stock too low after concurrent deliveries. Root cause: `add_stock` in `orders/inventory.py` did a
   read-modify-write (read the stock, sync the warehouse, write current + n), so two threads raced
   and one update was lost. Fix: one atomic statement, `qty = qty + excluded.qty`, before the sync.

4. Tokens that should be dead. Root cause: `check_token` in `orders/auth.py` compared `now > expires_at`,
   so a token was still accepted exactly at its expiry second (now `>=`); and it compared the token to
   `ORDERS_SERVICE_TOKEN` with a default of `""`, so an empty token matched the unset service token.
   Fix: reject empty tokens and only match the service token when it is set.
