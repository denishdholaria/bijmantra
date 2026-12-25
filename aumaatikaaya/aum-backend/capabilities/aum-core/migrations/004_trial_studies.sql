ALTER TABLE studies
    ADD COLUMN IF NOT EXISTS trial_id uuid,
    ADD COLUMN IF NOT EXISTS code text,
    ADD COLUMN IF NOT EXISTS description text,
    ADD COLUMN IF NOT EXISTS study_type text,
    ADD COLUMN IF NOT EXISTS location_id uuid,
    ADD COLUMN IF NOT EXISTS season_id uuid,
    ADD COLUMN IF NOT EXISTS layout_refs text[] NOT NULL DEFAULT '{}';

CREATE UNIQUE INDEX IF NOT EXISTS studies_tenant_code_key
    ON studies (tenant_id, lower(code)) WHERE code IS NOT NULL;
CREATE INDEX IF NOT EXISTS studies_tenant_trial_idx ON studies (tenant_id, trial_id);

DO $migration$
BEGIN
    IF NOT EXISTS (SELECT FROM pg_constraint WHERE conrelid = 'studies'::regclass AND conname = 'studies_tenant_trial_fk') THEN
        ALTER TABLE studies ADD CONSTRAINT studies_tenant_trial_fk
            FOREIGN KEY (tenant_id, trial_id) REFERENCES trials (tenant_id, id) ON DELETE RESTRICT;
    END IF;
    IF NOT EXISTS (SELECT FROM pg_constraint WHERE conrelid = 'studies'::regclass AND conname = 'studies_location_fk') THEN
        ALTER TABLE studies ADD CONSTRAINT studies_location_fk FOREIGN KEY (location_id) REFERENCES locations (id) ON DELETE RESTRICT;
    END IF;
    IF NOT EXISTS (SELECT FROM pg_constraint WHERE conrelid = 'studies'::regclass AND conname = 'studies_season_fk') THEN
        ALTER TABLE studies ADD CONSTRAINT studies_season_fk FOREIGN KEY (season_id) REFERENCES seasons (id) ON DELETE RESTRICT;
    END IF;
END
$migration$;
