CREATE UNIQUE INDEX IF NOT EXISTS plates_tenant_id_format_key ON plates (tenant_id, id, plate_format);
CREATE UNIQUE INDEX IF NOT EXISTS samples_tenant_id_accession_key ON samples (tenant_id, id, germplasm_id);

CREATE TABLE IF NOT EXISTS plate_well_assignments (
    tenant_id uuid NOT NULL,
    plate_id uuid NOT NULL,
    plate_format text NOT NULL DEFAULT 'PLATE_96' CHECK (plate_format = 'PLATE_96'),
    well text NOT NULL CHECK (well COLLATE "C" ~ '^[A-H]([1-9]|1[0-2])$'),
    sample_id uuid NOT NULL,
    accession_id uuid NOT NULL,
    request_id uuid NOT NULL,
    assigned_by jsonb NOT NULL,
    assigned_at timestamptz NOT NULL DEFAULT clock_timestamp(),
    PRIMARY KEY (tenant_id, plate_id, well),
    UNIQUE (tenant_id, plate_id, request_id),
    FOREIGN KEY (tenant_id, plate_id, plate_format) REFERENCES plates (tenant_id, id, plate_format) ON DELETE RESTRICT,
    FOREIGN KEY (tenant_id, sample_id, accession_id) REFERENCES samples (tenant_id, id, germplasm_id) ON DELETE RESTRICT
);

ALTER TABLE plate_well_assignments ENABLE ROW LEVEL SECURITY;
ALTER TABLE plate_well_assignments FORCE ROW LEVEL SECURITY;

DO $migration$
BEGIN
    IF NOT EXISTS (SELECT FROM pg_policies WHERE schemaname = current_schema() AND tablename = 'plate_well_assignments' AND policyname = 'tenant_select') THEN
        CREATE POLICY tenant_select ON plate_well_assignments FOR SELECT
            USING (tenant_id = NULLIF(current_setting('app.current_tenant', true), '')::uuid);
        CREATE POLICY tenant_insert ON plate_well_assignments FOR INSERT
            WITH CHECK (tenant_id = NULLIF(current_setting('app.current_tenant', true), '')::uuid);
    END IF;
END
$migration$;
