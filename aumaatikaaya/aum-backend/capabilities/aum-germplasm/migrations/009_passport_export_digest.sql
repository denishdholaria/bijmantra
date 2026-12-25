-- Historical receipts lack the original file bytes. Keep their digest unknown.
ALTER TABLE accession_passport_exports
    ADD COLUMN IF NOT EXISTS csv_sha256 text CHECK (csv_sha256 ~ '^[0-9a-f]{64}$');
