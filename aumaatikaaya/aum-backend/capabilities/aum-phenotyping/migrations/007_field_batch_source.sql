ALTER TABLE field_measurement_batches
    ADD COLUMN IF NOT EXISTS source text NOT NULL DEFAULT 'native'
    CHECK (source IN ('native', 'brapi'));
