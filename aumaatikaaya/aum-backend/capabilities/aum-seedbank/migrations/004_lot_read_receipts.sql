CREATE TABLE IF NOT EXISTS seedbank_lot_reads (
    tenant_id uuid NOT NULL,
    id uuid NOT NULL,
    source text NOT NULL,
    lot_ids uuid[] NOT NULL CHECK (cardinality(lot_ids) BETWEEN 1 AND 2000 AND array_position(lot_ids,NULL) IS NULL),
    movement_ids uuid[] NOT NULL CHECK (cardinality(movement_ids) <= 1000 AND array_position(movement_ids,NULL) IS NULL),
    actor_issuer text NOT NULL CHECK (btrim(actor_issuer) <> ''),
    actor_subject text NOT NULL CHECK (btrim(actor_subject) <> ''),
    recorded_at timestamptz NOT NULL DEFAULT clock_timestamp(),
    PRIMARY KEY (tenant_id, id),
    CHECK (CASE source
        WHEN 'native_history' THEN cardinality(lot_ids) = 1 AND cardinality(movement_ids) <= 50
        WHEN 'brapi_transactions' THEN cardinality(movement_ids) > 0
        WHEN 'brapi_lot_transactions' THEN cardinality(movement_ids) > 0
        WHEN 'brapi_stock_list' THEN cardinality(lot_ids) <= 1000 AND cardinality(movement_ids) = 0
        WHEN 'brapi_stock_detail' THEN cardinality(lot_ids) = 1 AND cardinality(movement_ids) = 0
        ELSE false
    END)
);

CREATE INDEX IF NOT EXISTS seedbank_lot_read_history
    ON seedbank_lot_reads (tenant_id, recorded_at DESC, id DESC);
ALTER TABLE seedbank_lot_reads ENABLE ROW LEVEL SECURITY;
ALTER TABLE seedbank_lot_reads FORCE ROW LEVEL SECURITY;
DO $migration$
BEGIN
    IF NOT EXISTS (SELECT FROM pg_policies WHERE schemaname = current_schema()
                   AND tablename = 'seedbank_lot_reads' AND policyname = 'lot_read_review') THEN
        CREATE POLICY lot_read_review ON seedbank_lot_reads FOR SELECT
            USING (tenant_id = NULLIF(current_setting('app.current_tenant', true), '')::uuid);
        CREATE POLICY lot_read_append ON seedbank_lot_reads FOR INSERT
            WITH CHECK (tenant_id = NULLIF(current_setting('app.current_tenant', true), '')::uuid);
    END IF;
END
$migration$;
