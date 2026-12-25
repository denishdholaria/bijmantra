CREATE TABLE IF NOT EXISTS accession_passport_reads (
    tenant_id uuid NOT NULL,
    id uuid NOT NULL,
    actor_issuer text NOT NULL CHECK (btrim(actor_issuer) <> ''),
    actor_subject text NOT NULL CHECK (btrim(actor_subject) <> ''),
    source text NOT NULL CHECK (source IN ('seed_bank_detail', 'brapi_list', 'brapi_detail')),
    accession_ids uuid[] NOT NULL CHECK (cardinality(accession_ids) BETWEEN 1 AND 1000
        AND array_position(accession_ids, NULL::uuid) IS NULL),
    recorded_at timestamptz NOT NULL DEFAULT clock_timestamp(),
    PRIMARY KEY (tenant_id, id),
    CHECK (source = 'brapi_list' OR cardinality(accession_ids) = 1)
);

ALTER TABLE accession_passport_reads ENABLE ROW LEVEL SECURITY;
ALTER TABLE accession_passport_reads FORCE ROW LEVEL SECURITY;

DO $$ BEGIN
    IF NOT EXISTS (SELECT FROM pg_policies WHERE schemaname = current_schema()
                   AND tablename = 'accession_passport_reads' AND policyname = 'passport_read_review') THEN
        CREATE POLICY passport_read_review ON accession_passport_reads FOR SELECT
            USING (tenant_id = nullif(current_setting('app.current_tenant', true), '')::uuid);
        CREATE POLICY passport_read_add ON accession_passport_reads FOR INSERT
            WITH CHECK (tenant_id = nullif(current_setting('app.current_tenant', true), '')::uuid);
    END IF;
END $$;
