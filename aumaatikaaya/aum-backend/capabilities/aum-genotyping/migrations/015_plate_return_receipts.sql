CREATE TABLE IF NOT EXISTS plate_return_receipts (
    tenant_id uuid NOT NULL,
    plate_id uuid NOT NULL,
    manifest_id uuid NOT NULL,
    source_sha256 text NOT NULL CHECK (source_sha256 ~ '^[0-9a-f]{64}$'),
    report jsonb NOT NULL CHECK (
        CASE WHEN jsonb_typeof(report->'rows') = 'array'
            THEN jsonb_array_length(report->'rows') BETWEEN 1 AND 96
                 AND report->'matched' IS NOT DISTINCT FROM to_jsonb(jsonb_array_length(report->'rows'))
            ELSE false END
    ),
    actor jsonb NOT NULL,
    recorded_at timestamptz NOT NULL DEFAULT clock_timestamp(),
    PRIMARY KEY (tenant_id, plate_id, manifest_id, source_sha256),
    FOREIGN KEY (tenant_id, plate_id, manifest_id)
        REFERENCES plate_submission_manifests (tenant_id, plate_id, id) ON DELETE RESTRICT
);

CREATE INDEX IF NOT EXISTS plate_return_receipts_recent
    ON plate_return_receipts (tenant_id, plate_id, manifest_id, recorded_at DESC, source_sha256 DESC);

ALTER TABLE plate_return_receipts ENABLE ROW LEVEL SECURITY;
ALTER TABLE plate_return_receipts FORCE ROW LEVEL SECURITY;

DO $migration$
BEGIN
    IF NOT EXISTS (
        SELECT FROM pg_policy WHERE polrelid = 'plate_return_receipts'::regclass
          AND polname = 'plate_return_read'
    ) THEN
        CREATE POLICY plate_return_read ON plate_return_receipts FOR SELECT
            USING (tenant_id = NULLIF(current_setting('app.current_tenant', true), '')::uuid);
        CREATE POLICY plate_return_append ON plate_return_receipts FOR INSERT
            WITH CHECK (tenant_id = NULLIF(current_setting('app.current_tenant', true), '')::uuid);
    END IF;
END
$migration$;
