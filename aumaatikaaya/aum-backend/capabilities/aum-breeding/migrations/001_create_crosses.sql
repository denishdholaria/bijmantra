CREATE TABLE IF NOT EXISTS breeding_crosses (
    id UUID PRIMARY KEY,
    female TEXT NOT NULL,
    male TEXT NOT NULL,
    cross_date TEXT,
    notes TEXT,
    status TEXT NOT NULL DEFAULT 'planned'
);
