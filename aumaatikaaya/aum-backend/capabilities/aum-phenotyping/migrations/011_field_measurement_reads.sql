CREATE TABLE IF NOT EXISTS field_measurement_reads (
    tenant_id uuid NOT NULL,
    id uuid NOT NULL,
    study_id uuid NOT NULL,
    plot_id uuid NOT NULL,
    actor_issuer text NOT NULL,
    actor_subject text NOT NULL,
    revisions jsonb NOT NULL CHECK (
        jsonb_typeof(revisions) = 'array' AND jsonb_array_length(revisions) BETWEEN 1 AND 200
    ),
    recorded_at timestamptz NOT NULL DEFAULT clock_timestamp(),
    PRIMARY KEY (tenant_id, id)
);

CREATE INDEX IF NOT EXISTS field_measurement_reads_study_time_idx
    ON field_measurement_reads (tenant_id, study_id, recorded_at DESC, id DESC);

ALTER TABLE field_measurement_reads ENABLE ROW LEVEL SECURITY;
ALTER TABLE field_measurement_reads FORCE ROW LEVEL SECURITY;

DO $migration$
BEGIN
    IF NOT EXISTS (SELECT FROM pg_policies WHERE schemaname = current_schema()
        AND tablename = 'field_measurement_reads' AND policyname = 'tenant_select') THEN
        CREATE POLICY tenant_select ON field_measurement_reads FOR SELECT
            USING (tenant_id = NULLIF(current_setting('app.current_tenant', true), '')::uuid);
    END IF;
    IF NOT EXISTS (SELECT FROM pg_policies WHERE schemaname = current_schema()
        AND tablename = 'field_measurement_reads' AND policyname = 'tenant_insert') THEN
        CREATE POLICY tenant_insert ON field_measurement_reads FOR INSERT
            WITH CHECK (tenant_id = NULLIF(current_setting('app.current_tenant', true), '')::uuid);
    END IF;
END
$migration$;
