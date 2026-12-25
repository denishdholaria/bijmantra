CREATE TABLE IF NOT EXISTS field_traits (
    id uuid PRIMARY KEY,
    tenant_id uuid NOT NULL,
    name text NOT NULL CHECK (length(btrim(name)) BETWEEN 1 AND 128),
    unit text NOT NULL CHECK (length(btrim(unit)) BETWEEN 1 AND 32),
    UNIQUE (tenant_id, id, name, unit)
);
CREATE UNIQUE INDEX IF NOT EXISTS field_traits_tenant_name_key ON field_traits (tenant_id, lower(name));
CREATE UNIQUE INDEX IF NOT EXISTS observations_tenant_id_id_key ON observations (tenant_id, id);
ALTER TABLE observations
    ADD COLUMN IF NOT EXISTS field_trait_id uuid,
    ADD COLUMN IF NOT EXISTS revision int NOT NULL DEFAULT 0;

CREATE TABLE IF NOT EXISTS field_measurement_corrections (
    tenant_id uuid NOT NULL,
    observation_id uuid NOT NULL,
    revision int NOT NULL CHECK (revision > 0),
    request_id uuid NOT NULL,
    actor jsonb NOT NULL,
    reason text NOT NULL CHECK (length(btrim(reason)) BETWEEN 1 AND 1000),
    before_snapshot jsonb NOT NULL,
    after_snapshot jsonb NOT NULL,
    changed_at timestamptz NOT NULL DEFAULT clock_timestamp(),
    PRIMARY KEY (tenant_id, observation_id, revision),
    UNIQUE (tenant_id, observation_id, request_id),
    FOREIGN KEY (tenant_id, observation_id) REFERENCES observations (tenant_id, id) ON DELETE RESTRICT
);

ALTER TABLE field_traits ENABLE ROW LEVEL SECURITY;
ALTER TABLE field_traits FORCE ROW LEVEL SECURITY;
ALTER TABLE field_measurement_corrections ENABLE ROW LEVEL SECURITY;
ALTER TABLE field_measurement_corrections FORCE ROW LEVEL SECURITY;

DO $migration$
BEGIN
    IF NOT EXISTS (SELECT FROM pg_constraint WHERE conrelid = 'observations'::regclass AND conname = 'observations_field_trait_fk') THEN
        ALTER TABLE observations ADD CONSTRAINT observations_field_trait_fk
            FOREIGN KEY (tenant_id, field_trait_id, trait_name, unit)
            REFERENCES field_traits (tenant_id, id, name, unit) ON DELETE RESTRICT;
    END IF;
    IF NOT EXISTS (SELECT FROM pg_constraint WHERE conrelid = 'observations'::regclass AND conname = 'observations_field_trait_label') THEN
        ALTER TABLE observations ADD CONSTRAINT observations_field_trait_label
            CHECK (field_trait_id IS NULL OR (trait_name IS NOT NULL AND unit IS NOT NULL));
    END IF;
    IF NOT EXISTS (SELECT FROM pg_policies WHERE schemaname = current_schema() AND tablename = 'field_traits' AND policyname = 'tenant_isolation') THEN
        CREATE POLICY tenant_isolation ON field_traits
            USING (tenant_id = NULLIF(current_setting('app.current_tenant', true), '')::uuid);
    END IF;
    IF NOT EXISTS (SELECT FROM pg_policies WHERE schemaname = current_schema() AND tablename = 'field_measurement_corrections' AND policyname = 'tenant_isolation') THEN
        CREATE POLICY tenant_isolation ON field_measurement_corrections FOR SELECT
            USING (tenant_id = NULLIF(current_setting('app.current_tenant', true), '')::uuid);
        CREATE POLICY tenant_insert ON field_measurement_corrections FOR INSERT
            WITH CHECK (tenant_id = NULLIF(current_setting('app.current_tenant', true), '')::uuid);
    END IF;
END
$migration$;
