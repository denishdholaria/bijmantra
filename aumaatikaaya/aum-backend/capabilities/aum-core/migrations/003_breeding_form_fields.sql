ALTER TABLE programs
    ADD COLUMN IF NOT EXISTS abbreviation text,
    ADD COLUMN IF NOT EXISTS objective text;

ALTER TABLE trials
    ADD COLUMN IF NOT EXISTS program_id uuid,
    ADD COLUMN IF NOT EXISTS description text,
    ADD COLUMN IF NOT EXISTS trial_type text,
    ADD COLUMN IF NOT EXISTS common_crop_name text,
    ADD COLUMN IF NOT EXISTS start_date date,
    ADD COLUMN IF NOT EXISTS end_date date,
    ADD COLUMN IF NOT EXISTS active boolean;

CREATE UNIQUE INDEX IF NOT EXISTS studies_tenant_id_program_key
    ON studies (tenant_id, id, program_id);
CREATE INDEX IF NOT EXISTS trials_tenant_program_idx ON trials (tenant_id, program_id);

DO $migration$
BEGIN
    IF NOT EXISTS (SELECT FROM pg_constraint WHERE conrelid = 'trials'::regclass AND conname = 'trials_tenant_program_fk') THEN
        ALTER TABLE trials ADD CONSTRAINT trials_tenant_program_fk
            FOREIGN KEY (tenant_id, program_id) REFERENCES programs (tenant_id, id) ON DELETE RESTRICT;
    END IF;
    IF NOT EXISTS (SELECT FROM pg_constraint WHERE conrelid = 'trials'::regclass AND conname = 'trials_study_program_fk') THEN
        ALTER TABLE trials ADD CONSTRAINT trials_study_program_fk
            FOREIGN KEY (tenant_id, study_id, program_id) REFERENCES studies (tenant_id, id, program_id) ON DELETE RESTRICT;
    END IF;
    IF NOT EXISTS (SELECT FROM pg_constraint WHERE conrelid = 'trials'::regclass AND conname = 'trials_date_order') THEN
        ALTER TABLE trials ADD CONSTRAINT trials_date_order CHECK (start_date <= end_date);
    END IF;
END
$migration$;
