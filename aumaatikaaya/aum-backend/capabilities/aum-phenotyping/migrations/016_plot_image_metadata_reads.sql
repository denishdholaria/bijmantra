CREATE TABLE IF NOT EXISTS plot_image_metadata_reads (
    tenant_id uuid NOT NULL,
    id uuid NOT NULL,
    actor_issuer text NOT NULL CHECK (btrim(actor_issuer) <> ''),
    actor_subject text NOT NULL CHECK (btrim(actor_subject) <> ''),
    source text NOT NULL,
    image_ids uuid[] NOT NULL CHECK (array_position(image_ids, NULL) IS NULL),
    recorded_at timestamptz NOT NULL DEFAULT clock_timestamp(),
    PRIMARY KEY (tenant_id, id),
    CHECK (CASE source
        WHEN 'native_plot' THEN cardinality(image_ids) BETWEEN 1 AND 200
        WHEN 'brapi_list' THEN cardinality(image_ids) BETWEEN 1 AND 1000
        WHEN 'brapi_detail' THEN cardinality(image_ids) = 1
        ELSE false
    END)
);

ALTER TABLE plot_image_metadata_reads ENABLE ROW LEVEL SECURITY;
ALTER TABLE plot_image_metadata_reads FORCE ROW LEVEL SECURITY;
DO $migration$
BEGIN
    IF NOT EXISTS (SELECT FROM pg_policies WHERE schemaname = current_schema()
                   AND tablename = 'plot_image_metadata_reads' AND policyname = 'tenant_isolation') THEN
        CREATE POLICY tenant_isolation ON plot_image_metadata_reads
            USING (tenant_id = NULLIF(current_setting('app.current_tenant', true), '')::uuid)
            WITH CHECK (tenant_id = NULLIF(current_setting('app.current_tenant', true), '')::uuid);
    END IF;
END
$migration$;
