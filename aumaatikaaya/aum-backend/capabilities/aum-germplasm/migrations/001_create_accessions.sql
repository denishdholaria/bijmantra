CREATE TABLE IF NOT EXISTS accessions (
    id UUID PRIMARY KEY,
    number TEXT NOT NULL UNIQUE,
    name TEXT
);
