ALTER TABLE scales ADD COLUMN IF NOT EXISTS unit text
    CHECK (unit IS NULL OR length(btrim(unit)) BETWEEN 1 AND 32);

ALTER TABLE variables
    ADD COLUMN IF NOT EXISTS tenant_id uuid,
    ADD COLUMN IF NOT EXISTS method_id uuid REFERENCES methods (id),
    ADD COLUMN IF NOT EXISTS scale_id uuid REFERENCES scales (id),
    ADD COLUMN IF NOT EXISTS profile_trait_id uuid GENERATED ALWAYS AS
        (CASE WHEN tenant_id IS NOT NULL THEN trait_id END) STORED REFERENCES traits (id),
    ADD COLUMN IF NOT EXISTS external_reference jsonb,
    ADD COLUMN IF NOT EXISTS actor_issuer text,
    ADD COLUMN IF NOT EXISTS actor_subject text,
    ADD COLUMN IF NOT EXISTS recorded_at timestamptz;

CREATE UNIQUE INDEX IF NOT EXISTS variables_tenant_id_key ON variables (tenant_id, id);
CREATE UNIQUE INDEX IF NOT EXISTS standard_variable_definition_key
    ON variables (tenant_id, trait_id, method_id, scale_id) WHERE tenant_id IS NOT NULL;
CREATE UNIQUE INDEX IF NOT EXISTS field_traits_tenant_id_key ON field_traits (tenant_id, id);

CREATE TABLE IF NOT EXISTS field_trait_variables (
    tenant_id uuid NOT NULL,
    field_trait_id uuid NOT NULL,
    variable_id uuid NOT NULL,
    actor_issuer text NOT NULL CHECK (btrim(actor_issuer) <> ''),
    actor_subject text NOT NULL CHECK (btrim(actor_subject) <> ''),
    recorded_at timestamptz NOT NULL DEFAULT clock_timestamp(),
    PRIMARY KEY (tenant_id, field_trait_id),
    UNIQUE (tenant_id, field_trait_id, variable_id),
    FOREIGN KEY (tenant_id, field_trait_id) REFERENCES field_traits (tenant_id, id),
    FOREIGN KEY (tenant_id, variable_id) REFERENCES variables (tenant_id, id)
);

ALTER TABLE variables ENABLE ROW LEVEL SECURITY;
ALTER TABLE variables FORCE ROW LEVEL SECURITY;
ALTER TABLE field_trait_variables ENABLE ROW LEVEL SECURITY;
ALTER TABLE field_trait_variables FORCE ROW LEVEL SECURITY;

DO $migration$
BEGIN
    IF NOT EXISTS (SELECT FROM pg_constraint WHERE conrelid='variables'::regclass AND conname='standard_variable_complete') THEN
        ALTER TABLE variables ADD CONSTRAINT standard_variable_complete CHECK (tenant_id IS NULL OR (
            trait_id IS NOT NULL AND method_id IS NOT NULL AND scale_id IS NOT NULL
            AND actor_issuer IS NOT NULL AND btrim(actor_issuer) <> ''
            AND actor_subject IS NOT NULL AND btrim(actor_subject) <> '' AND recorded_at IS NOT NULL
        ));
    END IF;
    IF NOT EXISTS (SELECT FROM pg_constraint WHERE conrelid='observations'::regclass AND conname='observation_standard_variable_fk') THEN
        ALTER TABLE observations ADD CONSTRAINT observation_standard_variable_fk
            FOREIGN KEY (tenant_id, field_trait_id, variable_id)
            REFERENCES field_trait_variables (tenant_id, field_trait_id, variable_id) NOT VALID;
    END IF;
    IF NOT EXISTS (SELECT FROM pg_policies WHERE schemaname=current_schema() AND tablename='variables' AND policyname='variable_read') THEN
        CREATE POLICY variable_read ON variables FOR SELECT
            USING (tenant_id IS NULL OR tenant_id=NULLIF(current_setting('app.current_tenant',true),'')::uuid);
        CREATE POLICY variable_append ON variables FOR INSERT
            WITH CHECK (tenant_id IS NULL OR tenant_id=NULLIF(current_setting('app.current_tenant',true),'')::uuid);
    END IF;
    IF NOT EXISTS (SELECT FROM pg_policies WHERE schemaname=current_schema() AND tablename='field_trait_variables' AND policyname='field_variable_read') THEN
        CREATE POLICY field_variable_read ON field_trait_variables FOR SELECT
            USING (tenant_id=NULLIF(current_setting('app.current_tenant',true),'')::uuid);
        CREATE POLICY field_variable_append ON field_trait_variables FOR INSERT
            WITH CHECK (tenant_id=NULLIF(current_setting('app.current_tenant',true),'')::uuid);
    END IF;
END
$migration$;
