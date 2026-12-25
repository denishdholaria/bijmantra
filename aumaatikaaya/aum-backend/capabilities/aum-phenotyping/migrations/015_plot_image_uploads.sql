CREATE TABLE IF NOT EXISTS plot_image_uploads (
    tenant_id uuid NOT NULL,
    id uuid NOT NULL,
    request_id uuid NOT NULL,
    study_id uuid NOT NULL,
    observation_unit_id uuid NOT NULL,
    capture_source text NOT NULL CHECK (char_length(btrim(capture_source)) BETWEEN 1 AND 160),
    content_type text NOT NULL CHECK (content_type = 'image/png'),
    byte_length integer NOT NULL CHECK (byte_length BETWEEN 1 AND 2097152),
    width integer NOT NULL CHECK (width BETWEEN 1 AND 2048),
    height integer NOT NULL CHECK (height BETWEEN 1 AND 2048),
    sha256 text NOT NULL CHECK (sha256 ~ '^[0-9a-f]{64}$'),
    actor_issuer text NOT NULL CHECK (btrim(actor_issuer) <> ''),
    actor_subject text NOT NULL CHECK (btrim(actor_subject) <> ''),
    reserved_at timestamptz NOT NULL DEFAULT clock_timestamp(),
    PRIMARY KEY (tenant_id, id),
    UNIQUE (tenant_id, request_id),
    FOREIGN KEY (tenant_id, study_id, observation_unit_id)
        REFERENCES observation_units (tenant_id, assigned_study_id, id) ON DELETE RESTRICT
);

CREATE INDEX IF NOT EXISTS plot_image_uploads_by_plot
    ON plot_image_uploads (tenant_id, study_id, observation_unit_id, id DESC);

CREATE TABLE IF NOT EXISTS plot_image_completions (
    tenant_id uuid NOT NULL,
    image_id uuid NOT NULL,
    uploaded_at timestamptz NOT NULL DEFAULT clock_timestamp(),
    PRIMARY KEY (tenant_id, image_id),
    FOREIGN KEY (tenant_id, image_id) REFERENCES plot_image_uploads (tenant_id, id)
);

CREATE TABLE IF NOT EXISTS plot_image_content_reads (
    tenant_id uuid NOT NULL,
    id uuid NOT NULL,
    image_id uuid NOT NULL,
    actor_issuer text NOT NULL CHECK (btrim(actor_issuer) <> ''),
    actor_subject text NOT NULL CHECK (btrim(actor_subject) <> ''),
    recorded_at timestamptz NOT NULL DEFAULT clock_timestamp(),
    PRIMARY KEY (tenant_id, id),
    FOREIGN KEY (tenant_id, image_id) REFERENCES plot_image_completions (tenant_id, image_id)
);

DO $migration$
DECLARE
    relation text;
BEGIN
    FOREACH relation IN ARRAY ARRAY['plot_image_uploads', 'plot_image_completions', 'plot_image_content_reads']
    LOOP
        EXECUTE format('ALTER TABLE %I ENABLE ROW LEVEL SECURITY', relation);
        EXECUTE format('ALTER TABLE %I FORCE ROW LEVEL SECURITY', relation);
        IF NOT EXISTS (SELECT FROM pg_policies WHERE schemaname = current_schema()
                       AND tablename = relation AND policyname = 'tenant_isolation') THEN
            EXECUTE format(
                'CREATE POLICY tenant_isolation ON %I USING
                    (tenant_id = NULLIF(current_setting(''app.current_tenant'', true), '''')::uuid)
                 WITH CHECK (tenant_id = NULLIF(current_setting(''app.current_tenant'', true), '''')::uuid)',
                relation
            );
        END IF;
    END LOOP;
END
$migration$;
