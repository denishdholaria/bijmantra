CREATE TABLE IF NOT EXISTS plate_well_corrections (
    tenant_id uuid NOT NULL,
    plate_id uuid NOT NULL,
    well text NOT NULL,
    revision integer NOT NULL CHECK (revision > 0),
    request_id uuid NOT NULL,
    previous_sample_id uuid NOT NULL,
    previous_accession_id uuid NOT NULL,
    sample_id uuid NOT NULL CHECK (sample_id <> previous_sample_id),
    accession_id uuid NOT NULL,
    reason text NOT NULL CHECK (char_length(btrim(reason)) BETWEEN 1 AND 500),
    assigned_by jsonb NOT NULL,
    assigned_at timestamptz NOT NULL DEFAULT clock_timestamp(),
    PRIMARY KEY (tenant_id, plate_id, well, revision),
    UNIQUE (tenant_id, plate_id, request_id),
    FOREIGN KEY (tenant_id, plate_id, well)
        REFERENCES plate_well_assignments (tenant_id, plate_id, well) ON DELETE RESTRICT,
    FOREIGN KEY (tenant_id, previous_sample_id, previous_accession_id)
        REFERENCES samples (tenant_id, id, germplasm_id) ON DELETE RESTRICT,
    FOREIGN KEY (tenant_id, sample_id, accession_id)
        REFERENCES samples (tenant_id, id, germplasm_id) ON DELETE RESTRICT
);

ALTER TABLE plate_well_corrections ENABLE ROW LEVEL SECURITY;
ALTER TABLE plate_well_corrections FORCE ROW LEVEL SECURITY;

DO $migration$
BEGIN
    IF NOT EXISTS (SELECT FROM pg_policies WHERE schemaname = current_schema() AND tablename = 'plate_well_corrections' AND policyname = 'tenant_select') THEN
        CREATE POLICY tenant_select ON plate_well_corrections FOR SELECT
            USING (tenant_id = NULLIF(current_setting('app.current_tenant', true), '')::uuid);
        CREATE POLICY tenant_insert ON plate_well_corrections FOR INSERT
            WITH CHECK (tenant_id = NULLIF(current_setting('app.current_tenant', true), '')::uuid);
    END IF;
END
$migration$;
