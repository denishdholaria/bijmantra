ALTER TABLE genotype_datasets ADD COLUMN IF NOT EXISTS source jsonb;

DO $migration$
BEGIN
    IF NOT EXISTS (
        SELECT FROM pg_constraint
        WHERE conrelid = 'genotype_datasets'::regclass AND conname = 'genotype_file_source_check'
    ) THEN
        ALTER TABLE genotype_datasets ADD CONSTRAINT genotype_file_source_check
            CHECK (
                source IS NULL
                OR (source->>'format' IS NOT DISTINCT FROM 'VCFv4.2'
                    AND coalesce(source->>'sha256' ~ '^[a-f0-9]{64}$', false))
            );
    END IF;
END
$migration$;
