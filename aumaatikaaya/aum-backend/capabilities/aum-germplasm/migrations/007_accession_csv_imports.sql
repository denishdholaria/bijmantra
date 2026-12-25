CREATE TABLE IF NOT EXISTS accession_csv_imports (
    tenant_id uuid NOT NULL,
    id uuid NOT NULL,
    actor_issuer text NOT NULL,
    actor_subject text NOT NULL,
    accession_ids uuid[] NOT NULL CHECK (cardinality(accession_ids) BETWEEN 1 AND 1000),
    recorded_at timestamptz NOT NULL DEFAULT clock_timestamp(),
    request_id uuid,
    source_sha256 bytea,
    CHECK (
        (request_id IS NULL AND source_sha256 IS NULL)
        OR (request_id IS NOT NULL AND request_id <> '00000000-0000-0000-0000-000000000000'::uuid
            AND source_sha256 IS NOT NULL AND octet_length(source_sha256) = 32)
    ),
    PRIMARY KEY (tenant_id, id)
);

CREATE UNIQUE INDEX IF NOT EXISTS accession_csv_import_request_key
    ON accession_csv_imports (tenant_id, request_id)
    WHERE request_id IS NOT NULL;

ALTER TABLE accession_csv_imports ENABLE ROW LEVEL SECURITY;
ALTER TABLE accession_csv_imports FORCE ROW LEVEL SECURITY;

DO $migration$
BEGIN
    IF NOT EXISTS (
        SELECT FROM pg_policy WHERE polrelid = 'accession_csv_imports'::regclass
            AND polname = 'accession_csv_import_read'
    ) THEN
        CREATE POLICY accession_csv_import_read ON accession_csv_imports FOR SELECT
            USING (tenant_id = NULLIF(current_setting('app.current_tenant', true), '')::uuid);
        CREATE POLICY accession_csv_import_append ON accession_csv_imports FOR INSERT
            WITH CHECK (tenant_id = NULLIF(current_setting('app.current_tenant', true), '')::uuid);
    END IF;
END
$migration$;
