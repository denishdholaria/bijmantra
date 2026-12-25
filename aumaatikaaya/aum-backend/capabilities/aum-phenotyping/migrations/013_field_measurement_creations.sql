CREATE TABLE IF NOT EXISTS field_measurement_creations (
    tenant_id uuid NOT NULL,
    observation_id uuid NOT NULL,
    actor jsonb NOT NULL CHECK (
        length(COALESCE(actor->>'issuer', '')) > 0
        AND length(COALESCE(actor->>'subject', '')) > 0
    ),
    recorded_at timestamptz NOT NULL DEFAULT clock_timestamp(),
    PRIMARY KEY (tenant_id, observation_id),
    FOREIGN KEY (tenant_id, observation_id) REFERENCES observations (tenant_id, id) ON DELETE RESTRICT
);

ALTER TABLE field_measurement_creations ENABLE ROW LEVEL SECURITY;
ALTER TABLE field_measurement_creations FORCE ROW LEVEL SECURITY;

DO $migration$
BEGIN
    IF NOT EXISTS (SELECT FROM pg_policies WHERE schemaname = current_schema()
        AND tablename = 'field_measurement_creations' AND policyname = 'tenant_select') THEN
        CREATE POLICY tenant_select ON field_measurement_creations FOR SELECT
            USING (tenant_id = NULLIF(current_setting('app.current_tenant', true), '')::uuid);
    END IF;
    IF NOT EXISTS (SELECT FROM pg_policies WHERE schemaname = current_schema()
        AND tablename = 'field_measurement_creations' AND policyname = 'tenant_insert') THEN
        CREATE POLICY tenant_insert ON field_measurement_creations FOR INSERT
            WITH CHECK (tenant_id = NULLIF(current_setting('app.current_tenant', true), '')::uuid);
    END IF;
END
$migration$;
