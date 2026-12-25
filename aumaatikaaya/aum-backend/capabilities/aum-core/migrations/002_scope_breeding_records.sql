DO $migration$
DECLARE
    relation text;
    has_unowned_rows boolean;
BEGIN
    FOREACH relation IN ARRAY ARRAY['programs', 'studies', 'trials']
    LOOP
        EXECUTE format('ALTER TABLE %I ADD COLUMN IF NOT EXISTS tenant_id uuid', relation);
        EXECUTE format('SELECT EXISTS (SELECT 1 FROM %I WHERE tenant_id IS NULL)', relation) INTO has_unowned_rows;
        IF has_unowned_rows THEN
            RAISE EXCEPTION '% contains records without an organization. Assign tenant_id explicitly before applying this migration.', relation;
        END IF;
        EXECUTE format('ALTER TABLE %I ALTER COLUMN tenant_id SET NOT NULL', relation);
        EXECUTE format('CREATE UNIQUE INDEX IF NOT EXISTS %I ON %I (tenant_id, id)', relation || '_tenant_id_id_key', relation);
        EXECUTE format('ALTER TABLE %I ENABLE ROW LEVEL SECURITY', relation);
        EXECUTE format('ALTER TABLE %I FORCE ROW LEVEL SECURITY', relation);
        IF NOT EXISTS (
            SELECT FROM pg_policies
            WHERE schemaname = current_schema() AND tablename = relation AND policyname = 'tenant_isolation'
        ) THEN
            EXECUTE format(
                'CREATE POLICY tenant_isolation ON %I USING (tenant_id = NULLIF(current_setting(''app.current_tenant'', true), '''')::uuid)',
                relation
            );
        END IF;
    END LOOP;

    IF NOT EXISTS (SELECT FROM pg_constraint WHERE conrelid = 'studies'::regclass AND conname = 'studies_tenant_program_fk') THEN
        ALTER TABLE studies ADD CONSTRAINT studies_tenant_program_fk
            FOREIGN KEY (tenant_id, program_id) REFERENCES programs (tenant_id, id) ON DELETE RESTRICT;
    END IF;
    ALTER TABLE studies DROP CONSTRAINT IF EXISTS studies_program_fk;

    IF NOT EXISTS (SELECT FROM pg_constraint WHERE conrelid = 'trials'::regclass AND conname = 'trials_tenant_study_fk') THEN
        ALTER TABLE trials ADD CONSTRAINT trials_tenant_study_fk
            FOREIGN KEY (tenant_id, study_id) REFERENCES studies (tenant_id, id) ON DELETE RESTRICT;
    END IF;
END
$migration$;

CREATE INDEX IF NOT EXISTS studies_tenant_program_idx ON studies (tenant_id, program_id);
CREATE INDEX IF NOT EXISTS trials_tenant_study_idx ON trials (tenant_id, study_id);
