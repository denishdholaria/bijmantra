-- Original collection evidence is separate from passport exchange and inventory balances.
CREATE TABLE IF NOT EXISTS accession_field_collections (
    tenant_id uuid NOT NULL,
    accession_id uuid NOT NULL,
    request_id uuid NOT NULL,
    actor_issuer text NOT NULL,
    actor_subject text NOT NULL,
    recorded_at timestamptz NOT NULL DEFAULT now(),
    details jsonb NOT NULL CHECK (jsonb_typeof(details)='object'),
    PRIMARY KEY (tenant_id, accession_id),
    UNIQUE (tenant_id, request_id),
    FOREIGN KEY (tenant_id, accession_id) REFERENCES accessions (tenant_id, id)
);
ALTER TABLE accession_field_collections ENABLE ROW LEVEL SECURITY;
ALTER TABLE accession_field_collections FORCE ROW LEVEL SECURITY;
DO $$ BEGIN
    IF NOT EXISTS (SELECT FROM pg_policy WHERE polrelid='accession_field_collections'::regclass
                   AND polname='collection_tenant') THEN
        CREATE POLICY collection_tenant ON accession_field_collections USING (
            tenant_id = nullif(current_setting('app.current_tenant',true),'')::uuid
        );
    END IF;
END $$;
