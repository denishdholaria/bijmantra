ALTER TABLE accession_passports
    ADD COLUMN IF NOT EXISTS genus text CHECK (char_length(genus) BETWEEN 1 AND 100),
    ADD COLUMN IF NOT EXISTS species text CHECK (char_length(species) BETWEEN 1 AND 100),
    ADD COLUMN IF NOT EXISTS country_of_origin_code text
        CHECK (country_of_origin_code COLLATE "C" ~ '^[A-Z]{3}$'),
    ADD COLUMN IF NOT EXISTS external_reference_source text COLLATE "C"
        CHECK (external_reference_source ~ '^[a-z0-9][a-z0-9._-]{0,127}$'),
    ADD COLUMN IF NOT EXISTS external_reference_id text COLLATE "C"
        CHECK (char_length(external_reference_id) BETWEEN 1 AND 256
            AND btrim(external_reference_id) = external_reference_id
            AND external_reference_id !~ '[[:cntrl:]]');

DO $$ BEGIN
    IF NOT EXISTS (SELECT FROM pg_constraint WHERE conrelid = 'accession_passports'::regclass
                   AND conname = 'passport_reference_has_both_fields') THEN
        ALTER TABLE accession_passports ADD CONSTRAINT passport_reference_has_both_fields
            CHECK ((external_reference_source IS NULL) = (external_reference_id IS NULL));
    END IF;
END $$;

CREATE UNIQUE INDEX IF NOT EXISTS accession_passport_external_reference_key
    ON accession_passports (tenant_id, external_reference_source, external_reference_id)
    WHERE external_reference_source IS NOT NULL;
