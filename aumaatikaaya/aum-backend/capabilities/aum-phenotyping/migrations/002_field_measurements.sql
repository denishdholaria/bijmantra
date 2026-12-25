ALTER TABLE observation_units ADD COLUMN IF NOT EXISTS accession_id uuid;
ALTER TABLE observations ADD COLUMN IF NOT EXISTS trait_name text;
ALTER TABLE observation_units ADD COLUMN IF NOT EXISTS assigned_study_id uuid
    GENERATED ALWAYS AS (CASE WHEN accession_id IS NOT NULL THEN study_id END) STORED;
ALTER TABLE observations ADD COLUMN IF NOT EXISTS measured_accession_id uuid
    GENERATED ALWAYS AS (CASE WHEN trait_name IS NOT NULL THEN accession_id END) STORED;

CREATE UNIQUE INDEX IF NOT EXISTS observation_units_tenant_id_id_key ON observation_units (tenant_id, id);
CREATE UNIQUE INDEX IF NOT EXISTS observation_units_tenant_id_accession_key ON observation_units (tenant_id, id, accession_id);
CREATE UNIQUE INDEX IF NOT EXISTS observation_units_assigned_plot_key
    ON observation_units (tenant_id, study_id, lower(name)) WHERE accession_id IS NOT NULL;
CREATE INDEX IF NOT EXISTS observation_units_tenant_study_idx ON observation_units (tenant_id, study_id, id);
CREATE INDEX IF NOT EXISTS observations_tenant_unit_idx ON observations (tenant_id, observation_unit_id, id);

DO $migration$
BEGIN
    IF NOT EXISTS (SELECT FROM pg_constraint WHERE conrelid = 'observation_units'::regclass AND conname = 'observation_units_tenant_accession_fk') THEN
        ALTER TABLE observation_units ADD CONSTRAINT observation_units_tenant_accession_fk
            FOREIGN KEY (tenant_id, accession_id) REFERENCES accessions (tenant_id, id) ON DELETE RESTRICT;
    END IF;
    IF NOT EXISTS (SELECT FROM pg_constraint WHERE conrelid = 'observation_units'::regclass AND conname = 'observation_units_assigned_study') THEN
        ALTER TABLE observation_units ADD CONSTRAINT observation_units_assigned_study CHECK (accession_id IS NULL OR study_id IS NOT NULL);
    END IF;
    IF NOT EXISTS (SELECT FROM pg_constraint WHERE conrelid = 'observation_units'::regclass AND conname = 'observation_units_tenant_assigned_study_fk') THEN
        ALTER TABLE observation_units ADD CONSTRAINT observation_units_tenant_assigned_study_fk
            FOREIGN KEY (tenant_id, assigned_study_id) REFERENCES studies (tenant_id, id) ON DELETE RESTRICT;
    END IF;
    IF NOT EXISTS (SELECT FROM pg_constraint WHERE conrelid = 'observations'::regclass AND conname = 'observations_tenant_unit_fk') THEN
        ALTER TABLE observations ADD CONSTRAINT observations_tenant_unit_fk
            FOREIGN KEY (tenant_id, observation_unit_id) REFERENCES observation_units (tenant_id, id) ON DELETE RESTRICT NOT VALID;
    END IF;
    IF NOT EXISTS (SELECT FROM pg_constraint WHERE conrelid = 'observations'::regclass AND conname = 'observations_measured_plot_accession_fk') THEN
        ALTER TABLE observations ADD CONSTRAINT observations_measured_plot_accession_fk
            FOREIGN KEY (tenant_id, observation_unit_id, measured_accession_id)
            REFERENCES observation_units (tenant_id, id, accession_id) ON DELETE RESTRICT;
    END IF;
    IF NOT EXISTS (SELECT FROM pg_constraint WHERE conrelid = 'observations'::regclass AND conname = 'observations_measurement_fields') THEN
        ALTER TABLE observations ADD CONSTRAINT observations_measurement_fields
            CHECK (trait_name IS NULL OR (observation_unit_id IS NOT NULL AND accession_id IS NOT NULL AND value IS NOT NULL AND unit IS NOT NULL));
    END IF;
END
$migration$;
