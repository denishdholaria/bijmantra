CREATE TABLE IF NOT EXISTS plot_layout_batches (
    tenant_id uuid NOT NULL,
    id uuid NOT NULL,
    study_id uuid NOT NULL,
    trial_id uuid NOT NULL,
    actor_issuer text NOT NULL CHECK (btrim(actor_issuer) <> ''),
    actor_subject text NOT NULL CHECK (btrim(actor_subject) <> ''),
    input_rows jsonb NOT NULL CHECK (jsonb_typeof(input_rows) = 'array'),
    input_accession_ids uuid[] NOT NULL CHECK (cardinality(input_accession_ids) BETWEEN 1 AND 1000),
    plot_ids uuid[] NOT NULL CHECK (cardinality(plot_ids) = cardinality(input_accession_ids)),
    recorded_at timestamptz NOT NULL DEFAULT clock_timestamp(),
    PRIMARY KEY (tenant_id, id),
    UNIQUE (tenant_id, study_id, id),
    FOREIGN KEY (tenant_id, study_id) REFERENCES studies (tenant_id, id),
    FOREIGN KEY (tenant_id, trial_id) REFERENCES trials (tenant_id, id),
    CHECK (jsonb_array_length(input_rows) = cardinality(input_accession_ids))
);

ALTER TABLE plot_layout_batches ENABLE ROW LEVEL SECURITY;
ALTER TABLE plot_layout_batches FORCE ROW LEVEL SECURITY;

ALTER TABLE observation_units
    ADD COLUMN IF NOT EXISTS layout_id uuid,
    ADD COLUMN IF NOT EXISTS layout_replicate integer,
    ADD COLUMN IF NOT EXISTS layout_grid_row integer,
    ADD COLUMN IF NOT EXISTS layout_grid_column integer;

DO $migration$
BEGIN
    IF NOT EXISTS (SELECT FROM pg_policies WHERE schemaname = current_schema() AND tablename = 'plot_layout_batches' AND policyname = 'tenant_select') THEN
        CREATE POLICY tenant_select ON plot_layout_batches FOR SELECT
            USING (tenant_id = NULLIF(current_setting('app.current_tenant', true), '')::uuid);
        CREATE POLICY tenant_insert ON plot_layout_batches FOR INSERT
            WITH CHECK (tenant_id = NULLIF(current_setting('app.current_tenant', true), '')::uuid);
    END IF;
    IF NOT EXISTS (SELECT FROM pg_constraint WHERE conrelid = 'observation_units'::regclass AND conname = 'observation_unit_layout_fk') THEN
        ALTER TABLE observation_units ADD CONSTRAINT observation_unit_layout_fk
            FOREIGN KEY (tenant_id, study_id, layout_id) REFERENCES plot_layout_batches (tenant_id, study_id, id);
    END IF;
    IF NOT EXISTS (SELECT FROM pg_constraint WHERE conrelid = 'observation_units'::regclass AND conname = 'observation_unit_layout_position') THEN
        ALTER TABLE observation_units ADD CONSTRAINT observation_unit_layout_position CHECK (
            (layout_id IS NULL AND layout_replicate IS NULL AND layout_grid_row IS NULL AND layout_grid_column IS NULL)
            OR (layout_id IS NOT NULL AND study_id IS NOT NULL AND accession_id IS NOT NULL
                AND layout_replicate IS NOT NULL AND layout_replicate > 0
                AND layout_grid_row IS NOT NULL AND layout_grid_row > 0
                AND layout_grid_column IS NOT NULL AND layout_grid_column > 0)
        );
    END IF;
END
$migration$;

CREATE UNIQUE INDEX IF NOT EXISTS observation_unit_grid_key
    ON observation_units (tenant_id, study_id, layout_grid_row, layout_grid_column) WHERE layout_id IS NOT NULL;
CREATE INDEX IF NOT EXISTS observation_unit_layout_idx
    ON observation_units (tenant_id, layout_id, id) WHERE layout_id IS NOT NULL;
