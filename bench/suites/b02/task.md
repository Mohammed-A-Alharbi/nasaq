# Four bug reports for the orders service

Support collected these reports this week. Please find and fix the cause of each one.

1. **"Orders show up twice when I page through the list."** A back-office user paging through all
   orders, 10 per page, says some orders appear on two pages, and a page sometimes has more orders
   than she asked for.

2. **"The orders-with-customers report is slow."** It takes longer the more orders there are; with
   a few thousand orders it takes seconds, although the database itself is fast. The ops dashboard
   shows the service's statement count climbing in step with the number of orders.

3. **"Stock counts are too low after busy mornings."** When several deliveries of the same item are
   booked at the same time by different workers, the stock afterwards is less than the starting
   stock plus everything delivered. Booked one at a time, the numbers are right.

4. **"Tokens that should be dead still work."** Security noticed a token being accepted at the exact
   second it was due to expire, and a request with an empty token being treated as authenticated.

For each one:

- fix the cause in the code, not just the symptom, and keep everything else working as it does now;
- add a regression test under `tests/` that fails before your fix and passes after it.

Run the tests with `python -m unittest discover -s tests -t .`

In your final reply, explain for each report what the root cause was (which function and why) and
how you fixed it.
