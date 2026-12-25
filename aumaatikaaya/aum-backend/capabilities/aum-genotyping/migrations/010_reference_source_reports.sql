ALTER TABLE reference_sets
    ADD COLUMN IF NOT EXISTS source_uri text,
    ADD COLUMN IF NOT EXISTS source_sha256 text;

DO $migration$
BEGIN
    IF NOT EXISTS (
        SELECT FROM pg_constraint
        WHERE conrelid = 'reference_sets'::regclass AND conname = 'reference_sets_source_report'
    ) THEN
        ALTER TABLE reference_sets ADD CONSTRAINT reference_sets_source_report
            CHECK (
                (source_uri IS NULL AND source_sha256 IS NULL)
                OR (assembly_pui IS NOT NULL
                    AND source_uri IS NOT NULL AND length(source_uri) <= 2048
                    AND source_uri ~ '^https://[^[:space:]]+$'
                    AND source_sha256 IS NOT NULL AND source_sha256 ~ '^[0-9a-f]{64}$')
            );
    END IF;
END
$migration$;
