CREATE TABLE IF NOT EXISTS field_measurement_exports (
    tenant_id uuid NOT NULL,
    id uuid NOT NULL,
    study_id uuid NOT NULL,
    actor jsonb NOT NULL,
    rows jsonb NOT NULL CHECK (jsonb_typeof(rows) = 'array' AND jsonb_array_length(rows) > 0),
    csv_sha256 text NOT NULL CHECK (csv_sha256 ~ '^[0-9a-f]{64}$'),
    recorded_at timestamptz NOT NULL DEFAULT clock_timestamp(),
    PRIMARY KEY (tenant_id, id),
    FOREIGN KEY (tenant_id, study_id) REFERENCES studies (tenant_id, id) ON DELETE RESTRICT
);

CREATE INDEX IF NOT EXISTS field_measurement_exports_study_time_idx
    ON field_measurement_exports (tenant_id, study_id, recorded_at DESC, id DESC);

ALTER TABLE field_measurement_exports ENABLE ROW LEVEL SECURITY;
ALTER TABLE field_measurement_exports FORCE ROW LEVEL SECURITY;

DO $migration$
BEGIN
    IF NOT EXISTS (SELECT FROM pg_policies WHERE schemaname = current_schema()
        AND tablename = 'field_measurement_exports' AND policyname = 'tenant_select') THEN
        CREATE POLICY tenant_select ON field_measurement_exports FOR SELECT
            USING (tenant_id = NULLIF(current_setting('app.current_tenant', true), '')::uuid);
    END IF;
    IF NOT EXISTS (SELECT FROM pg_policies WHERE schemaname = current_schema()
        AND tablename = 'field_measurement_exports' AND policyname = 'tenant_insert') THEN
        CREATE POLICY tenant_insert ON field_measurement_exports FOR INSERT
            WITH CHECK (tenant_id = NULLIF(current_setting('app.current_tenant', true), '')::uuid);
    END IF;
END
$migration$;
