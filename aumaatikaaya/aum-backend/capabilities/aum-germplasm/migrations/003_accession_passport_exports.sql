CREATE TABLE IF NOT EXISTS accession_passport_exports (
    tenant_id uuid NOT NULL,
    id uuid NOT NULL,
    actor_issuer text NOT NULL CHECK (btrim(actor_issuer) <> ''),
    actor_subject text NOT NULL CHECK (btrim(actor_subject) <> ''),
    accession_ids uuid[] NOT NULL CHECK (cardinality(accession_ids) BETWEEN 1 AND 1000),
    recorded_at timestamptz NOT NULL DEFAULT now(),
    PRIMARY KEY (tenant_id, id)
);

ALTER TABLE accession_passport_exports ENABLE ROW LEVEL SECURITY;
ALTER TABLE accession_passport_exports FORCE ROW LEVEL SECURITY;

DO $$ BEGIN
    IF NOT EXISTS (SELECT FROM pg_policies WHERE schemaname = current_schema()
                   AND tablename = 'accession_passport_exports' AND policyname = 'passport_export_read') THEN
        CREATE POLICY passport_export_read ON accession_passport_exports FOR SELECT
            USING (tenant_id = nullif(current_setting('app.current_tenant', true), '')::uuid);
        CREATE POLICY passport_export_add ON accession_passport_exports FOR INSERT
            WITH CHECK (tenant_id = nullif(current_setting('app.current_tenant', true), '')::uuid);
    END IF;
END $$;
