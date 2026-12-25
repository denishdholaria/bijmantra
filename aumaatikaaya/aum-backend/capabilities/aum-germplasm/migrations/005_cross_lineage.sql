ALTER TABLE planned_crosses
    ADD COLUMN IF NOT EXISTS method text,
    ADD COLUMN IF NOT EXISTS creation_request_id uuid,
    ADD COLUMN IF NOT EXISTS created_by jsonb,
    ADD COLUMN IF NOT EXISTS created_at timestamptz;
CREATE UNIQUE INDEX IF NOT EXISTS planned_crosses_tenant_id_id_key ON planned_crosses (tenant_id,id);
CREATE UNIQUE INDEX IF NOT EXISTS planned_crosses_tenant_request_key ON planned_crosses (tenant_id,creation_request_id);
CREATE UNIQUE INDEX IF NOT EXISTS crosses_tenant_id_id_key ON crosses (tenant_id,id);
CREATE UNIQUE INDEX IF NOT EXISTS pedigree_tenant_id_offspring_key ON pedigree (tenant_id,id,germplasm_id);

DO $migration$
BEGIN
    IF NOT EXISTS (SELECT FROM pg_constraint WHERE conrelid='planned_crosses'::regclass AND conname='planned_cross_lineage_complete') THEN
        ALTER TABLE planned_crosses ADD CONSTRAINT planned_cross_lineage_complete CHECK (
            (method IS NULL AND creation_request_id IS NULL AND created_by IS NULL AND created_at IS NULL)
            OR
            (method IS NOT NULL AND method='BIPARENTAL' AND creation_request_id IS NOT NULL
             AND created_by IS NOT NULL AND created_at IS NOT NULL AND crossing_project_id IS NOT NULL
             AND parent1_id IS NOT NULL AND parent2_id IS NOT NULL AND parent1_id<>parent2_id)
        );
    END IF;
END
$migration$;

CREATE TABLE IF NOT EXISTS cross_executions (
    tenant_id uuid NOT NULL,
    plan_id uuid NOT NULL,
    cross_id uuid NOT NULL,
    offspring_id uuid NOT NULL,
    pedigree_id uuid NOT NULL,
    request_id uuid NOT NULL,
    actor jsonb NOT NULL,
    executed_at timestamptz NOT NULL DEFAULT clock_timestamp(),
    PRIMARY KEY (tenant_id,plan_id),
    UNIQUE (tenant_id,cross_id),
    UNIQUE (tenant_id,offspring_id),
    UNIQUE (tenant_id,pedigree_id),
    UNIQUE (tenant_id,request_id),
    FOREIGN KEY (tenant_id,plan_id) REFERENCES planned_crosses (tenant_id,id),
    FOREIGN KEY (tenant_id,cross_id) REFERENCES crosses (tenant_id,id),
    FOREIGN KEY (tenant_id,offspring_id) REFERENCES accessions (tenant_id,id),
    FOREIGN KEY (tenant_id,pedigree_id,offspring_id) REFERENCES pedigree (tenant_id,id,germplasm_id)
);

CREATE TABLE IF NOT EXISTS pedigree_parentage_revisions (
    tenant_id uuid NOT NULL,
    plan_id uuid NOT NULL,
    revision integer NOT NULL CHECK (revision > 0),
    request_id uuid NOT NULL,
    previous_parent1_id uuid NOT NULL,
    previous_parent2_id uuid NOT NULL,
    parent1_id uuid NOT NULL,
    parent2_id uuid NOT NULL CHECK (parent1_id <> parent2_id),
    actor jsonb NOT NULL,
    reason text NOT NULL CHECK (char_length(btrim(reason)) BETWEEN 1 AND 500),
    changed_at timestamptz NOT NULL DEFAULT clock_timestamp(),
    PRIMARY KEY (tenant_id,plan_id,revision),
    UNIQUE (tenant_id,plan_id,request_id),
    FOREIGN KEY (tenant_id,plan_id) REFERENCES cross_executions (tenant_id,plan_id),
    FOREIGN KEY (tenant_id,previous_parent1_id) REFERENCES accessions (tenant_id,id),
    FOREIGN KEY (tenant_id,previous_parent2_id) REFERENCES accessions (tenant_id,id),
    FOREIGN KEY (tenant_id,parent1_id) REFERENCES accessions (tenant_id,id),
    FOREIGN KEY (tenant_id,parent2_id) REFERENCES accessions (tenant_id,id)
);

DO $migration$
DECLARE
    relation text;
BEGIN
    FOREACH relation IN ARRAY ARRAY['cross_executions','pedigree_parentage_revisions'] LOOP
        EXECUTE format('ALTER TABLE %I ENABLE ROW LEVEL SECURITY', relation);
        EXECUTE format('ALTER TABLE %I FORCE ROW LEVEL SECURITY', relation);
        IF NOT EXISTS (SELECT FROM pg_policies WHERE schemaname=current_schema() AND tablename=relation AND policyname='tenant_select') THEN
            EXECUTE format('CREATE POLICY tenant_select ON %I FOR SELECT USING (tenant_id=NULLIF(current_setting(''app.current_tenant'',true),'''')::uuid)', relation);
            EXECUTE format('CREATE POLICY tenant_insert ON %I FOR INSERT WITH CHECK (tenant_id=NULLIF(current_setting(''app.current_tenant'',true),'''')::uuid)', relation);
        END IF;
    END LOOP;
END
$migration$;
