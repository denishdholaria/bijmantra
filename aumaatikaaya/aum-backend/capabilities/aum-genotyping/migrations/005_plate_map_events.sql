CREATE TABLE IF NOT EXISTS plate_map_events (
    tenant_id uuid NOT NULL,
    plate_id uuid NOT NULL,
    plate_format text NOT NULL DEFAULT 'PLATE_96' CHECK (plate_format = 'PLATE_96'),
    id uuid NOT NULL,
    action text NOT NULL CHECK (action IN ('import', 'export')),
    actor jsonb NOT NULL,
    rows jsonb NOT NULL CHECK (jsonb_typeof(rows) = 'array'),
    recorded_at timestamptz NOT NULL DEFAULT clock_timestamp(),
    PRIMARY KEY (tenant_id, plate_id, action, id),
    FOREIGN KEY (tenant_id, plate_id, plate_format) REFERENCES plates (tenant_id, id, plate_format) ON DELETE RESTRICT
);

ALTER TABLE plate_map_events ENABLE ROW LEVEL SECURITY;
ALTER TABLE plate_map_events FORCE ROW LEVEL SECURITY;

DO $migration$
BEGIN
    IF NOT EXISTS (SELECT FROM pg_policies WHERE schemaname = current_schema() AND tablename = 'plate_map_events' AND policyname = 'tenant_select') THEN
        CREATE POLICY tenant_select ON plate_map_events FOR SELECT
            USING (tenant_id = NULLIF(current_setting('app.current_tenant', true), '')::uuid);
        CREATE POLICY tenant_insert ON plate_map_events FOR INSERT
            WITH CHECK (tenant_id = NULLIF(current_setting('app.current_tenant', true), '')::uuid);
    END IF;
END
$migration$;
