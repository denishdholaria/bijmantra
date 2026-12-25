CREATE TABLE IF NOT EXISTS accession_passport_imports (
    tenant_id uuid NOT NULL,
    id uuid NOT NULL,
    mode text NOT NULL CHECK (mode IN ('register', 'enrich')),
    actor_issuer text NOT NULL CHECK (btrim(actor_issuer) <> ''),
    actor_subject text NOT NULL CHECK (btrim(actor_subject) <> ''),
    record_count integer NOT NULL CHECK (record_count BETWEEN 1 AND 1000),
    recorded_at timestamptz NOT NULL DEFAULT now(),
    PRIMARY KEY (tenant_id, id)
);

CREATE TABLE IF NOT EXISTS accession_passports (
    tenant_id uuid NOT NULL,
    accession_id uuid NOT NULL,
    batch_id uuid NOT NULL,
    common_crop_name text NOT NULL CHECK (char_length(btrim(common_crop_name)) BETWEEN 1 AND 120),
    germplasm_pui text NOT NULL CHECK (char_length(germplasm_pui) BETWEEN 1 AND 512),
    PRIMARY KEY (tenant_id, accession_id),
    UNIQUE (tenant_id, germplasm_pui),
    FOREIGN KEY (tenant_id, accession_id) REFERENCES accessions (tenant_id, id),
    FOREIGN KEY (tenant_id, batch_id) REFERENCES accession_passport_imports (tenant_id, id)
);

ALTER TABLE accession_passport_imports ENABLE ROW LEVEL SECURITY;
ALTER TABLE accession_passport_imports FORCE ROW LEVEL SECURITY;
ALTER TABLE accession_passports ENABLE ROW LEVEL SECURITY;
ALTER TABLE accession_passports FORCE ROW LEVEL SECURITY;

DO $$ BEGIN
    IF NOT EXISTS (SELECT FROM pg_policies WHERE schemaname = current_schema()
                   AND tablename = 'accession_passport_imports' AND policyname = 'passport_import_read') THEN
        CREATE POLICY passport_import_read ON accession_passport_imports FOR SELECT
            USING (tenant_id = nullif(current_setting('app.current_tenant', true), '')::uuid);
        CREATE POLICY passport_import_add ON accession_passport_imports FOR INSERT
            WITH CHECK (tenant_id = nullif(current_setting('app.current_tenant', true), '')::uuid);
        CREATE POLICY passport_read ON accession_passports FOR SELECT
            USING (tenant_id = nullif(current_setting('app.current_tenant', true), '')::uuid);
        CREATE POLICY passport_add ON accession_passports FOR INSERT
            WITH CHECK (tenant_id = nullif(current_setting('app.current_tenant', true), '')::uuid);
    END IF;
END $$;
