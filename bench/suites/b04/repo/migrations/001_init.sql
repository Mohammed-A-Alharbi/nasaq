CREATE TABLE IF NOT EXISTS payments (
    id INTEGER PRIMARY KEY,
    amount_cents INTEGER NOT NULL,
    status TEXT NOT NULL
);
