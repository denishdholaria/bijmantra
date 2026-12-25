ALTER TABLE samples
    ADD COLUMN IF NOT EXISTS observation_unit_id uuid,
    ADD COLUMN IF NOT EXISTS sample_type text,
    ADD COLUMN IF NOT EXISTS registered_by jsonb,
    ADD COLUMN IF NOT EXISTS registered_at timestamptz;

DO $migration$
BEGIN
    IF NOT EXISTS (SELECT FROM pg_constraint WHERE conrelid='samples'::regclass AND conname='samples_plot_requires_accession') THEN
        ALTER TABLE samples ADD CONSTRAINT samples_plot_requires_accession
            CHECK (observation_unit_id IS NULL OR germplasm_id IS NOT NULL);
    END IF;
    IF to_regclass('observation_units') IS NOT NULL AND NOT EXISTS (
        SELECT FROM pg_constraint WHERE conrelid='samples'::regclass AND conname='samples_tenant_plot_accession_fk'
    ) THEN
        ALTER TABLE samples ADD CONSTRAINT samples_tenant_plot_accession_fk
            FOREIGN KEY (tenant_id, observation_unit_id, germplasm_id)
            REFERENCES observation_units (tenant_id, id, accession_id) ON DELETE RESTRICT;
    END IF;
END
$migration$;
