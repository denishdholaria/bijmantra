CREATE TABLE IF NOT EXISTS genotype_datasets (
    tenant_id uuid NOT NULL,
    variant_set_id uuid NOT NULL,
    request_id uuid NOT NULL,
    manifest_version smallint NOT NULL CHECK (manifest_version=1),
    manifest_sha256 text NOT NULL CHECK (manifest_sha256 ~ '^[a-f0-9]{64}$'),
    assembly_pui text NOT NULL CHECK (length(assembly_pui) BETWEEN 1 AND 256),
    sample_count integer NOT NULL CHECK (sample_count BETWEEN 1 AND 128),
    variant_count integer NOT NULL CHECK (variant_count BETWEEN 1 AND 1000),
    call_count integer NOT NULL CHECK (call_count BETWEEN 0 AND sample_count * variant_count),
    actor jsonb NOT NULL,
    recorded_at timestamptz NOT NULL DEFAULT clock_timestamp(),
    PRIMARY KEY (tenant_id, variant_set_id),
    UNIQUE (tenant_id, request_id),
    FOREIGN KEY (tenant_id,variant_set_id) REFERENCES variant_sets(tenant_id,id) ON DELETE RESTRICT
);

ALTER TABLE genotype_datasets ENABLE ROW LEVEL SECURITY;
ALTER TABLE genotype_datasets FORCE ROW LEVEL SECURITY;
DO $migration$
BEGIN
    IF NOT EXISTS (SELECT FROM pg_policy WHERE polrelid='genotype_datasets'::regclass AND polname='genotype_dataset_scope') THEN
        CREATE POLICY genotype_dataset_scope ON genotype_datasets
            USING (tenant_id=NULLIF(current_setting('app.current_tenant',true),'')::uuid)
            WITH CHECK (tenant_id=NULLIF(current_setting('app.current_tenant',true),'')::uuid);
    END IF;
END
$migration$;

ALTER TABLE call_sets ADD COLUMN IF NOT EXISTS sample_id uuid,
    ADD COLUMN IF NOT EXISTS dataset_ordinal integer;
ALTER TABLE variants ADD COLUMN IF NOT EXISTS dataset_ordinal integer,
    ADD COLUMN IF NOT EXISTS reference_id uuid,
    ADD COLUMN IF NOT EXISTS start_offset bigint,
    ADD COLUMN IF NOT EXISTS reference_bases text,
    ADD COLUMN IF NOT EXISTS alternate_bases jsonb;
ALTER TABLE calls ADD COLUMN IF NOT EXISTS dataset_id uuid;

CREATE UNIQUE INDEX IF NOT EXISTS genotype_call_set_axis_key
    ON call_sets (tenant_id,variant_set_id,dataset_ordinal) WHERE dataset_ordinal IS NOT NULL;
CREATE UNIQUE INDEX IF NOT EXISTS genotype_call_set_sample_key
    ON call_sets (tenant_id,variant_set_id,sample_id) WHERE dataset_ordinal IS NOT NULL;
CREATE UNIQUE INDEX IF NOT EXISTS genotype_variant_axis_key
    ON variants (tenant_id,variant_set_id,dataset_ordinal) WHERE dataset_ordinal IS NOT NULL;
CREATE UNIQUE INDEX IF NOT EXISTS genotype_call_set_target ON call_sets (tenant_id,variant_set_id,id);
CREATE UNIQUE INDEX IF NOT EXISTS genotype_sample_target ON samples (tenant_id,id);
CREATE UNIQUE INDEX IF NOT EXISTS genotype_variant_target ON variants (tenant_id,variant_set_id,id);
CREATE UNIQUE INDEX IF NOT EXISTS genotype_call_cell
    ON calls (tenant_id,dataset_id,call_set_id,variant_id) WHERE dataset_id IS NOT NULL;

DO $migration$
BEGIN
    IF NOT EXISTS (SELECT FROM pg_constraint WHERE conrelid='call_sets'::regclass AND conname='genotype_sample_fk') THEN
        ALTER TABLE call_sets ADD CONSTRAINT genotype_sample_fk
            FOREIGN KEY(tenant_id,sample_id) REFERENCES samples(tenant_id,id) ON DELETE RESTRICT;
        ALTER TABLE call_sets ADD CONSTRAINT genotype_sample_axis_check
            CHECK (dataset_ordinal IS NULL OR (dataset_ordinal BETWEEN 0 AND 127 AND variant_set_id IS NOT NULL AND sample_id IS NOT NULL));
    END IF;
    IF NOT EXISTS (SELECT FROM pg_constraint WHERE conrelid='variants'::regclass AND conname='genotype_variant_reference_fk') THEN
        ALTER TABLE variants ADD CONSTRAINT genotype_variant_reference_fk
            FOREIGN KEY(reference_id) REFERENCES "references"(id) ON DELETE RESTRICT;
        ALTER TABLE variants ADD CONSTRAINT genotype_variant_axis_check
            CHECK (dataset_ordinal IS NULL OR (dataset_ordinal BETWEEN 0 AND 999 AND variant_set_id IS NOT NULL
                AND reference_id IS NOT NULL AND start_offset IS NOT NULL AND start_offset>=0
                AND reference_bases IS NOT NULL AND alternate_bases IS NOT NULL));
    END IF;
    IF NOT EXISTS (SELECT FROM pg_constraint WHERE conrelid='calls'::regclass AND conname='genotype_call_dataset_fk') THEN
        ALTER TABLE calls ADD CONSTRAINT genotype_call_dataset_fk
            FOREIGN KEY(tenant_id,dataset_id) REFERENCES genotype_datasets(tenant_id,variant_set_id) ON DELETE RESTRICT;
        ALTER TABLE calls ADD CONSTRAINT genotype_call_variant_axis_fk
            FOREIGN KEY(tenant_id,dataset_id,variant_id) REFERENCES variants(tenant_id,variant_set_id,id) ON DELETE RESTRICT;
        ALTER TABLE calls ADD CONSTRAINT genotype_call_sample_axis_fk
            FOREIGN KEY(tenant_id,dataset_id,call_set_id) REFERENCES call_sets(tenant_id,variant_set_id,id) ON DELETE RESTRICT;
        ALTER TABLE calls ADD CONSTRAINT genotype_call_has_axes
            CHECK (dataset_id IS NULL OR (variant_id IS NOT NULL AND call_set_id IS NOT NULL AND genotype IS NOT NULL));
    END IF;
END
$migration$;
