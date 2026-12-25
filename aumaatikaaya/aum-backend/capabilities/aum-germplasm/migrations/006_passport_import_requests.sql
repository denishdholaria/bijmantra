ALTER TABLE accession_passport_imports
    ADD COLUMN IF NOT EXISTS request_id uuid,
    ADD COLUMN IF NOT EXISTS source_sha256 bytea;

DO $migration$
BEGIN
    IF NOT EXISTS (
        SELECT FROM pg_constraint WHERE conrelid = 'accession_passport_imports'::regclass
          AND conname = 'passport_import_request_provenance'
    ) THEN
        ALTER TABLE accession_passport_imports ADD CONSTRAINT passport_import_request_provenance
            CHECK (
                (request_id IS NULL AND source_sha256 IS NULL)
                OR (request_id IS NOT NULL AND request_id <> '00000000-0000-0000-0000-000000000000'::uuid
                    AND source_sha256 IS NOT NULL AND octet_length(source_sha256) = 32)
            );
    END IF;
END
$migration$;

CREATE UNIQUE INDEX IF NOT EXISTS passport_import_request_key
    ON accession_passport_imports (tenant_id, request_id)
    WHERE request_id IS NOT NULL;
