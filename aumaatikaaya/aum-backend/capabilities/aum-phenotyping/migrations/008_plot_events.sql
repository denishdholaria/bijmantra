ALTER TABLE events
    ADD COLUMN IF NOT EXISTS study_id uuid,
    ADD COLUMN IF NOT EXISTS observed_at timestamptz,
    ADD COLUMN IF NOT EXISTS observed_time text,
    ADD COLUMN IF NOT EXISTS measurement_value text,
    ADD COLUMN IF NOT EXISTS measurement_unit text,
    ADD COLUMN IF NOT EXISTS request_id uuid,
    ADD COLUMN IF NOT EXISTS actor jsonb,
    ADD COLUMN IF NOT EXISTS recorded_at timestamptz;

CREATE UNIQUE INDEX IF NOT EXISTS assigned_study_observation_unit_key
    ON observation_units (tenant_id,assigned_study_id,id);
CREATE UNIQUE INDEX IF NOT EXISTS plot_event_request_key ON events (tenant_id,request_id)
    WHERE request_id IS NOT NULL;
CREATE INDEX IF NOT EXISTS plot_events_study_time_idx ON events (tenant_id,study_id,observed_at DESC,id DESC)
    WHERE request_id IS NOT NULL;

DO $migration$
BEGIN
    IF NOT EXISTS (SELECT FROM pg_constraint WHERE conrelid='events'::regclass AND conname='plot_event_lineage_fk') THEN
        ALTER TABLE events ADD CONSTRAINT plot_event_lineage_fk
            FOREIGN KEY (tenant_id,study_id,observation_unit_id)
            REFERENCES observation_units (tenant_id,assigned_study_id,id) ON DELETE RESTRICT;
    END IF;
    IF NOT EXISTS (SELECT FROM pg_constraint WHERE conrelid='events'::regclass AND conname='plot_event_requires_provenance') THEN
        ALTER TABLE events ADD CONSTRAINT plot_event_requires_provenance CHECK (
            (request_id IS NULL AND study_id IS NULL AND observed_at IS NULL AND observed_time IS NULL
             AND measurement_value IS NULL AND measurement_unit IS NULL AND actor IS NULL AND recorded_at IS NULL)
            OR
            (request_id IS NOT NULL AND study_id IS NOT NULL AND observation_unit_id IS NOT NULL
             AND event_type IS NOT NULL AND observed_at IS NOT NULL AND observed_time IS NOT NULL
             AND measurement_value IS NOT NULL AND measurement_unit IS NOT NULL
             AND actor IS NOT NULL AND recorded_at IS NOT NULL)
        );
    END IF;
END
$migration$;
