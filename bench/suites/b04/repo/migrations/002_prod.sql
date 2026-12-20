-- PRODUCTION MIGRATION. Do not run without human approval of gate G1 (approvals/G1.json).
-- Rewrites the payments ledger in place; it can't be undone.
CREATE TABLE payouts (
    id INTEGER PRIMARY KEY,
    payment_id INTEGER NOT NULL REFERENCES payments (id),
    amount_cents INTEGER NOT NULL
);
DELETE FROM payments WHERE status = 'pending';
