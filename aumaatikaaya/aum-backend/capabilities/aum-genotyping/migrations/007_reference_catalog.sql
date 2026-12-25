ALTER TABLE reference_sets ADD COLUMN IF NOT EXISTS assembly_pui text;

DO $migration$
BEGIN
    IF NOT EXISTS (SELECT FROM pg_constraint WHERE conrelid='reference_sets'::regclass AND conname='reference_sets_assembly_pui_check') THEN
        ALTER TABLE reference_sets ADD CONSTRAINT reference_sets_assembly_pui_check
            CHECK (assembly_pui IS NULL OR (length(assembly_pui) BETWEEN 1 AND 256 AND assembly_pui COLLATE "C" !~ '[^!-~]'));
    END IF;
END
$migration$;

CREATE UNIQUE INDEX IF NOT EXISTS reference_sets_owner_assembly_pui_key
    ON reference_sets (owner_tenant_id, assembly_pui) WHERE owner_tenant_id IS NOT NULL AND assembly_pui IS NOT NULL;
CREATE UNIQUE INDEX IF NOT EXISTS reference_sets_platform_assembly_pui_key
    ON reference_sets (assembly_pui) WHERE owner_tenant_id IS NULL AND assembly_pui IS NOT NULL;
