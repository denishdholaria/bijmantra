CREATE TABLE IF NOT EXISTS field_measurement_batches (
    tenant_id uuid NOT NULL,
    id uuid NOT NULL,
    study_id uuid NOT NULL,
    actor jsonb NOT NULL,
    readings jsonb NOT NULL,
    observation_ids uuid[] NOT NULL,
    recorded_at timestamptz NOT NULL DEFAULT clock_timestamp(),
    PRIMARY KEY (tenant_id, id),
    FOREIGN KEY (tenant_id, study_id) REFERENCES studies (tenant_id, id) ON DELETE RESTRICT
);

ALTER TABLE field_measurement_batches ENABLE ROW LEVEL SECURITY;
ALTER TABLE field_measurement_batches FORCE ROW LEVEL SECURITY;

DO $migration$
BEGIN
    IF NOT EXISTS (SELECT FROM pg_policies WHERE schemaname = current_schema() AND tablename = 'field_measurement_batches' AND policyname = 'tenant_select') THEN
        CREATE POLICY tenant_select ON field_measurement_batches FOR SELECT
            USING (tenant_id = NULLIF(current_setting('app.current_tenant', true), '')::uuid);
        CREATE POLICY tenant_insert ON field_measurement_batches FOR INSERT
            WITH CHECK (tenant_id = NULLIF(current_setting('app.current_tenant', true), '')::uuid);
    END IF;
END
$migration$;
