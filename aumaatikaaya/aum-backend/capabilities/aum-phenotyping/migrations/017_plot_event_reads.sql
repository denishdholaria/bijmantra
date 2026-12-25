CREATE TABLE IF NOT EXISTS plot_event_reads (
    tenant_id uuid NOT NULL,
    id uuid NOT NULL,
    actor_issuer text NOT NULL CHECK (btrim(actor_issuer) <> ''),
    actor_subject text NOT NULL CHECK (btrim(actor_subject) <> ''),
    source text NOT NULL,
    event_ids uuid[] NOT NULL CHECK (array_position(event_ids, NULL) IS NULL),
    recorded_at timestamptz NOT NULL DEFAULT clock_timestamp(),
    PRIMARY KEY (tenant_id, id),
    CHECK (CASE source
        WHEN 'native_list' THEN cardinality(event_ids) BETWEEN 1 AND 200
        WHEN 'brapi_list' THEN cardinality(event_ids) BETWEEN 1 AND 1000
        ELSE false
    END)
);

ALTER TABLE plot_event_reads ENABLE ROW LEVEL SECURITY;
ALTER TABLE plot_event_reads FORCE ROW LEVEL SECURITY;
DO $migration$
BEGIN
    IF NOT EXISTS (SELECT FROM pg_policies WHERE schemaname = current_schema()
                   AND tablename = 'plot_event_reads' AND policyname = 'tenant_isolation') THEN
        CREATE POLICY tenant_isolation ON plot_event_reads
            USING (tenant_id = NULLIF(current_setting('app.current_tenant', true), '')::uuid)
            WITH CHECK (tenant_id = NULLIF(current_setting('app.current_tenant', true), '')::uuid);
    END IF;
END
$migration$;
