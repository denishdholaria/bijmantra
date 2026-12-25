use async_trait::async_trait;
use aum_contracts::accession_import::{
    AccessionImportActor, AccessionImportAttempt, AccessionImportReceipt,
};
use aum_contracts::passport::{
    PassportActor, PassportExport, PassportFilter, PassportImportAttempt, PassportImportMode,
    PassportInput, PassportReadAudit, PassportReadPage, PassportReceipt,
};
use aum_contracts::{
    Accession, AccessionLifecycleEvent, ContractError, GermplasmCollection,
    GermplasmCollectionStore, GermplasmStore, RegisterAccession, RegisterGermplasmCollection,
    Result,
};
use sqlx::PgPool;
use uuid::Uuid;

pub(crate) mod field_collection;
mod lineage;
pub(crate) mod lot_registration;
mod passports;
mod seed_lot_catalog;
pub(crate) use seed_lot_catalog::{SeedLotCatalogFilter, SeedLotIdentity};

async fn insert_accession(
    connection: &mut sqlx::PgConnection,
    accession: &Accession,
) -> Result<bool> {
    let inserted = sqlx::query(
        "INSERT INTO accessions (id, tenant_id, number, name, lifecycle_status)
         VALUES ($1, $2, $3, $4, 'active') ON CONFLICT (tenant_id, number) DO NOTHING",
    )
    .bind(accession.id)
    .bind(accession.tenant_id)
    .bind(&accession.number)
    .bind(&accession.name)
    .execute(connection)
    .await
    .map_err(|error| ContractError::Internal(error.to_string()))?;
    Ok(inserted.rows_affected() != 0)
}

async fn stage_accession_batch(
    connection: &mut sqlx::PgConnection,
    tenant_id: Uuid,
    inputs: Vec<RegisterAccession>,
) -> Result<Vec<Accession>> {
    let accessions = inputs
        .into_iter()
        .map(|input| crate::new_accession(tenant_id, input))
        .collect::<Result<Vec<_>>>()?;
    let mut insertion_order: Vec<_> = accessions.iter().collect();
    // Acquire uniqueness locks in the same order for overlapping imports.
    insertion_order.sort_unstable_by(|left, right| left.number.cmp(&right.number));
    for accession in insertion_order {
        if !insert_accession(connection, accession).await? {
            return Err(ContractError::Conflict(format!(
                "Accession number {} already exists",
                accession.number
            )));
        }
    }
    Ok(accessions)
}

/// PostgreSQL-backed store.
pub struct PgGermplasmStore {
    pool: PgPool,
}

impl PgGermplasmStore {
    /// Create a new PostgreSQL store with the given connection pool.
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }
    /// Run database migrations for this store.
    pub async fn migrate(&self) -> Result<()> {
        sqlx::raw_sql(r#"CREATE TABLE IF NOT EXISTS accessions (
    id UUID PRIMARY KEY,
    tenant_id UUID NOT NULL,
    number TEXT NOT NULL,
    name TEXT,
    UNIQUE (tenant_id, number)
);
ALTER TABLE accessions ADD COLUMN IF NOT EXISTS tenant_id UUID;
DO $$ BEGIN
  IF EXISTS (SELECT 1 FROM accessions WHERE tenant_id IS NULL) THEN
    RAISE EXCEPTION 'accessions with NULL tenant_id require explicit remediation before migration can continue';
  END IF;
END $$;
ALTER TABLE accessions ALTER COLUMN tenant_id SET NOT NULL;
CREATE INDEX IF NOT EXISTS accessions_tenant_id_idx ON accessions (tenant_id);
ALTER TABLE accessions ENABLE ROW LEVEL SECURITY;
ALTER TABLE accessions FORCE ROW LEVEL SECURITY;
DO $$ BEGIN
  IF NOT EXISTS (SELECT 1 FROM pg_policies WHERE schemaname = current_schema() AND tablename='accessions' AND policyname='tenant_isolation') THEN
    CREATE POLICY tenant_isolation ON accessions
      USING (tenant_id = NULLIF(current_setting('app.current_tenant', true), '')::uuid);
  END IF;
END $$;
-- Accession lifecycle columns
ALTER TABLE accessions ADD COLUMN IF NOT EXISTS lifecycle_status TEXT NOT NULL DEFAULT 'active';
ALTER TABLE accessions ADD COLUMN IF NOT EXISTS retired_at TIMESTAMPTZ;
ALTER TABLE accessions ADD COLUMN IF NOT EXISTS retired_by UUID;
ALTER TABLE accessions ADD COLUMN IF NOT EXISTS retirement_reason TEXT;
ALTER TABLE accessions ADD COLUMN IF NOT EXISTS retirement_note TEXT;
ALTER TABLE accessions ADD COLUMN IF NOT EXISTS superseded_by_accession_id UUID;
CREATE TABLE IF NOT EXISTS accession_lifecycle_events (
    id UUID PRIMARY KEY,
    tenant_id UUID NOT NULL,
    accession_id UUID NOT NULL,
    event_type TEXT NOT NULL,
    reason TEXT,
    note TEXT,
    actor_id UUID,
    occurred_at TIMESTAMPTZ NOT NULL DEFAULT now()
);
ALTER TABLE accession_lifecycle_events ADD COLUMN IF NOT EXISTS tenant_id UUID;
DO $$ BEGIN
  IF EXISTS (SELECT 1 FROM accession_lifecycle_events WHERE tenant_id IS NULL) THEN
    RAISE EXCEPTION 'accession_lifecycle_events contains records without tenant ownership; explicit remediation required';
  END IF;
END $$;
ALTER TABLE accession_lifecycle_events ALTER COLUMN tenant_id SET NOT NULL;
CREATE INDEX IF NOT EXISTS accession_lifecycle_events_tenant_id_idx ON accession_lifecycle_events (tenant_id);
ALTER TABLE accession_lifecycle_events ENABLE ROW LEVEL SECURITY;
ALTER TABLE accession_lifecycle_events FORCE ROW LEVEL SECURITY;
DO $$ BEGIN
  IF NOT EXISTS (SELECT 1 FROM pg_policies WHERE schemaname = current_schema() AND tablename='accession_lifecycle_events' AND policyname='tenant_isolation') THEN
    CREATE POLICY tenant_isolation ON accession_lifecycle_events
      USING (tenant_id = NULLIF(current_setting('app.current_tenant', true), '')::uuid)
      WITH CHECK (tenant_id = NULLIF(current_setting('app.current_tenant', true), '')::uuid);
  END IF;
END $$;
ALTER TABLE accessions DROP CONSTRAINT IF EXISTS accessions_number_key;
DO $$ BEGIN
  IF NOT EXISTS (SELECT 1 FROM pg_constraint c JOIN pg_namespace n ON n.oid = c.connamespace WHERE n.nspname = current_schema() AND c.conname='accessions_tenant_number_key') THEN
    ALTER TABLE accessions ADD CONSTRAINT accessions_tenant_number_key UNIQUE (tenant_id, number);
  END IF;
END $$;
CREATE TABLE IF NOT EXISTS crosses (
    id UUID PRIMARY KEY,
    tenant_id UUID NOT NULL,
    name TEXT,
    parent1_id UUID,
    parent2_id UUID
);
ALTER TABLE crosses ADD COLUMN IF NOT EXISTS tenant_id UUID;
DO $$ BEGIN
  IF EXISTS (SELECT 1 FROM crosses WHERE tenant_id IS NULL) THEN
    RAISE EXCEPTION 'crosses contains records without tenant ownership; explicit remediation required before migration can continue';
  END IF;
END $$;
ALTER TABLE crosses ALTER COLUMN tenant_id SET NOT NULL;
CREATE INDEX IF NOT EXISTS crosses_tenant_id_idx ON crosses (tenant_id);
ALTER TABLE crosses ENABLE ROW LEVEL SECURITY;
ALTER TABLE crosses FORCE ROW LEVEL SECURITY;
DO $$ BEGIN
  IF NOT EXISTS (SELECT 1 FROM pg_policies WHERE schemaname = current_schema() AND tablename='crosses' AND policyname='tenant_isolation') THEN
    CREATE POLICY tenant_isolation ON crosses
      USING (tenant_id = NULLIF(current_setting('app.current_tenant', true), '')::uuid);
  END IF;
END $$;
ALTER TABLE crosses ADD COLUMN IF NOT EXISTS name TEXT;
ALTER TABLE crosses ADD COLUMN IF NOT EXISTS parent1_id UUID;
ALTER TABLE crosses ADD COLUMN IF NOT EXISTS parent2_id UUID;
-- Older germplasm crosses schemas may still contain these legacy columns.
DO $$ BEGIN
  IF EXISTS (
    SELECT 1 FROM information_schema.columns
    WHERE table_schema = current_schema()
      AND table_name = 'crosses'
      AND column_name = 'female'
  ) THEN
    ALTER TABLE crosses ALTER COLUMN female DROP NOT NULL;
  END IF;
  IF EXISTS (
    SELECT 1 FROM information_schema.columns
    WHERE table_schema = current_schema()
      AND table_name = 'crosses'
      AND column_name = 'male'
  ) THEN
    ALTER TABLE crosses ALTER COLUMN male DROP NOT NULL;
  END IF;
  IF EXISTS (
    SELECT 1 FROM information_schema.columns
    WHERE table_schema = current_schema()
      AND table_name = 'crosses'
      AND column_name = 'status'
  ) THEN
    ALTER TABLE crosses ALTER COLUMN status DROP NOT NULL;
  END IF;
END $$;
ALTER TABLE crosses DISABLE ROW LEVEL SECURITY;
UPDATE crosses SET name = COALESCE(name, 'legacy-' || id::text) WHERE name IS NULL;
ALTER TABLE crosses ENABLE ROW LEVEL SECURITY;
ALTER TABLE crosses FORCE ROW LEVEL SECURITY;
CREATE TABLE IF NOT EXISTS pedigree (
    id UUID PRIMARY KEY,
    tenant_id UUID NOT NULL,
    germplasm_id UUID NOT NULL,
    parent1_id UUID,
    parent2_id UUID
);
ALTER TABLE pedigree ADD COLUMN IF NOT EXISTS tenant_id UUID;
DO $$ BEGIN
  IF EXISTS (SELECT 1 FROM pedigree WHERE tenant_id IS NULL) THEN
    RAISE EXCEPTION 'pedigree with NULL tenant_id require explicit remediation before migration can continue';
  END IF;
END $$;
ALTER TABLE pedigree ALTER COLUMN tenant_id SET NOT NULL;
CREATE INDEX IF NOT EXISTS pedigree_tenant_id_idx ON pedigree (tenant_id);
ALTER TABLE pedigree ENABLE ROW LEVEL SECURITY;
ALTER TABLE pedigree FORCE ROW LEVEL SECURITY;
DO $$ BEGIN
  IF NOT EXISTS (SELECT 1 FROM pg_policies WHERE schemaname = current_schema() AND tablename='pedigree' AND policyname='tenant_isolation') THEN
    CREATE POLICY tenant_isolation ON pedigree
      USING (tenant_id = NULLIF(current_setting('app.current_tenant', true), '')::uuid)
      WITH CHECK (tenant_id = NULLIF(current_setting('app.current_tenant', true), '')::uuid);
  END IF;
END $$;
CREATE TABLE IF NOT EXISTS germplasm_attributes (
    id UUID PRIMARY KEY,
    tenant_id UUID NOT NULL,
    name TEXT NOT NULL,
    data_type TEXT
);
ALTER TABLE germplasm_attributes ADD COLUMN IF NOT EXISTS tenant_id UUID;
DO $$ BEGIN
  IF EXISTS (SELECT 1 FROM germplasm_attributes WHERE tenant_id IS NULL) THEN
    RAISE EXCEPTION 'germplasm_attributes with NULL tenant_id require explicit remediation before migration can continue';
  END IF;
END $$;
ALTER TABLE germplasm_attributes ALTER COLUMN tenant_id SET NOT NULL;
CREATE INDEX IF NOT EXISTS germplasm_attributes_tenant_id_idx ON germplasm_attributes (tenant_id);
ALTER TABLE germplasm_attributes ENABLE ROW LEVEL SECURITY;
ALTER TABLE germplasm_attributes FORCE ROW LEVEL SECURITY;
DO $$ BEGIN
  IF NOT EXISTS (SELECT 1 FROM pg_policies WHERE schemaname = current_schema() AND tablename='germplasm_attributes' AND policyname='tenant_isolation') THEN
    CREATE POLICY tenant_isolation ON germplasm_attributes
      USING (tenant_id = NULLIF(current_setting('app.current_tenant', true), '')::uuid)
      WITH CHECK (tenant_id = NULLIF(current_setting('app.current_tenant', true), '')::uuid);
  END IF;
END $$;
CREATE TABLE IF NOT EXISTS germplasm_attribute_values (
    id UUID PRIMARY KEY,
    tenant_id UUID NOT NULL,
    germplasm_id UUID NOT NULL,
    attribute_id UUID NOT NULL,
    value TEXT
);
ALTER TABLE germplasm_attribute_values ADD COLUMN IF NOT EXISTS tenant_id UUID;
DO $$ BEGIN
  IF EXISTS (SELECT 1 FROM germplasm_attribute_values WHERE tenant_id IS NULL) THEN
    RAISE EXCEPTION 'germplasm_attribute_values with NULL tenant_id require explicit remediation before migration can continue';
  END IF;
END $$;
ALTER TABLE germplasm_attribute_values ALTER COLUMN tenant_id SET NOT NULL;
CREATE INDEX IF NOT EXISTS germplasm_attribute_values_tenant_id_idx ON germplasm_attribute_values (tenant_id);
ALTER TABLE germplasm_attribute_values ENABLE ROW LEVEL SECURITY;
ALTER TABLE germplasm_attribute_values FORCE ROW LEVEL SECURITY;
DO $$ BEGIN
  IF NOT EXISTS (SELECT 1 FROM pg_policies WHERE schemaname = current_schema() AND tablename='germplasm_attribute_values' AND policyname='tenant_isolation') THEN
    CREATE POLICY tenant_isolation ON germplasm_attribute_values
      USING (tenant_id = NULLIF(current_setting('app.current_tenant', true), '')::uuid)
      WITH CHECK (tenant_id = NULLIF(current_setting('app.current_tenant', true), '')::uuid);
  END IF;
END $$;
DO $$ BEGIN
  IF NOT EXISTS (SELECT 1 FROM pg_constraint c JOIN pg_namespace n ON n.oid = c.connamespace WHERE n.nspname = current_schema() AND c.conname='accessions_tenant_id_id_key') THEN
    ALTER TABLE accessions ADD CONSTRAINT accessions_tenant_id_id_key UNIQUE (tenant_id, id);
  END IF;
END $$;
DO $$ BEGIN
  IF NOT EXISTS (SELECT 1 FROM pg_constraint c JOIN pg_namespace n ON n.oid = c.connamespace WHERE n.nspname = current_schema() AND c.conname='germplasm_attributes_tenant_id_id_key') THEN
    ALTER TABLE germplasm_attributes ADD CONSTRAINT germplasm_attributes_tenant_id_id_key UNIQUE (tenant_id, id);
  END IF;
END $$;
DO $$ BEGIN
  IF NOT EXISTS (SELECT 1 FROM pg_constraint c JOIN pg_namespace n ON n.oid = c.connamespace WHERE n.nspname = current_schema() AND c.conname='germplasm_attribute_values_tenant_germplasm_fk') THEN
    ALTER TABLE germplasm_attribute_values ADD CONSTRAINT germplasm_attribute_values_tenant_germplasm_fk FOREIGN KEY (tenant_id, germplasm_id) REFERENCES accessions (tenant_id, id) ON DELETE RESTRICT;
  END IF;
END $$;
DO $$ BEGIN
  IF NOT EXISTS (SELECT 1 FROM pg_constraint c JOIN pg_namespace n ON n.oid = c.connamespace WHERE n.nspname = current_schema() AND c.conname='germplasm_attribute_values_tenant_attribute_fk') THEN
    ALTER TABLE germplasm_attribute_values ADD CONSTRAINT germplasm_attribute_values_tenant_attribute_fk FOREIGN KEY (tenant_id, attribute_id) REFERENCES germplasm_attributes (tenant_id, id) ON DELETE RESTRICT;
  END IF;
END $$;
CREATE TABLE IF NOT EXISTS crossing_projects (
    id UUID PRIMARY KEY,
    tenant_id UUID NOT NULL,
    name TEXT NOT NULL,
    program_id UUID
);
ALTER TABLE crossing_projects ADD COLUMN IF NOT EXISTS tenant_id UUID;
DO $$ BEGIN
  IF EXISTS (SELECT 1 FROM crossing_projects WHERE tenant_id IS NULL) THEN
    RAISE EXCEPTION 'crossing_projects with NULL tenant_id require explicit remediation before migration can continue';
  END IF;
END $$;
ALTER TABLE crossing_projects ALTER COLUMN tenant_id SET NOT NULL;
CREATE INDEX IF NOT EXISTS crossing_projects_tenant_id_idx ON crossing_projects (tenant_id);
ALTER TABLE crossing_projects ENABLE ROW LEVEL SECURITY;
ALTER TABLE crossing_projects FORCE ROW LEVEL SECURITY;
DO $$ BEGIN
  IF NOT EXISTS (SELECT 1 FROM pg_policies WHERE schemaname = current_schema() AND tablename='crossing_projects' AND policyname='tenant_isolation') THEN
    CREATE POLICY tenant_isolation ON crossing_projects
      USING (tenant_id = NULLIF(current_setting('app.current_tenant', true), '')::uuid);
  END IF;
END $$;
DO $$ BEGIN
  IF NOT EXISTS (SELECT 1 FROM pg_constraint c JOIN pg_namespace n ON n.oid = c.connamespace WHERE n.nspname = current_schema() AND c.conname='crossing_projects_tenant_id_id_key') THEN
    ALTER TABLE crossing_projects ADD CONSTRAINT crossing_projects_tenant_id_id_key UNIQUE (tenant_id, id);
  END IF;
END $$;
-- Crossing projects may only link to programs in the same organization.
DO $$ BEGIN
  IF EXISTS (
      SELECT 1 FROM information_schema.columns
      WHERE table_schema = current_schema() AND table_name = 'programs' AND column_name = 'tenant_id'
  ) THEN
    IF NOT EXISTS (SELECT FROM pg_constraint WHERE conrelid = 'crossing_projects'::regclass AND conname = 'crossing_projects_tenant_program_fk') THEN
      ALTER TABLE crossing_projects ADD CONSTRAINT crossing_projects_tenant_program_fk
        FOREIGN KEY (tenant_id, program_id) REFERENCES programs (tenant_id, id) ON DELETE RESTRICT;
    END IF;
    ALTER TABLE crossing_projects DROP CONSTRAINT IF EXISTS crossing_projects_program_fk;
  END IF;
END $$;
CREATE TABLE IF NOT EXISTS planned_crosses (
    id UUID PRIMARY KEY,
    tenant_id UUID NOT NULL,
    crossing_project_id UUID,
    parent1_id UUID,
    parent2_id UUID
);
ALTER TABLE planned_crosses ADD COLUMN IF NOT EXISTS tenant_id UUID;
DO $$ BEGIN
  IF EXISTS (SELECT 1 FROM planned_crosses WHERE tenant_id IS NULL) THEN
    RAISE EXCEPTION 'planned_crosses with NULL tenant_id require explicit remediation before migration can continue';
  END IF;
END $$;
ALTER TABLE planned_crosses ALTER COLUMN tenant_id SET NOT NULL;
CREATE INDEX IF NOT EXISTS planned_crosses_tenant_id_idx ON planned_crosses (tenant_id);
ALTER TABLE planned_crosses ENABLE ROW LEVEL SECURITY;
ALTER TABLE planned_crosses FORCE ROW LEVEL SECURITY;
DO $$ BEGIN
  IF NOT EXISTS (SELECT 1 FROM pg_policies WHERE schemaname = current_schema() AND tablename='planned_crosses' AND policyname='tenant_isolation') THEN
    CREATE POLICY tenant_isolation ON planned_crosses
      USING (tenant_id = NULLIF(current_setting('app.current_tenant', true), '')::uuid);
  END IF;
END $$;
DO $$ BEGIN
  IF NOT EXISTS (SELECT 1 FROM pg_constraint c JOIN pg_namespace n ON n.oid = c.connamespace WHERE n.nspname = current_schema() AND c.conname='planned_crosses_tenant_crossing_project_fk') THEN
    ALTER TABLE planned_crosses ADD CONSTRAINT planned_crosses_tenant_crossing_project_fk FOREIGN KEY (tenant_id, crossing_project_id) REFERENCES crossing_projects (tenant_id, id) ON DELETE RESTRICT;
  END IF;
END $$;
CREATE TABLE IF NOT EXISTS seed_lots (
    id UUID PRIMARY KEY,
    tenant_id UUID NOT NULL,
    lot_number TEXT NOT NULL,
    accession_id UUID,
    quantity BIGINT NOT NULL
);
ALTER TABLE seed_lots ADD COLUMN IF NOT EXISTS tenant_id UUID;
DO $$ BEGIN
  IF EXISTS (SELECT 1 FROM seed_lots WHERE tenant_id IS NULL) THEN
    RAISE EXCEPTION 'seed_lots contains records without tenant ownership; explicit remediation required before migration can continue';
  END IF;
END $$;
ALTER TABLE seed_lots ALTER COLUMN tenant_id SET NOT NULL;
CREATE INDEX IF NOT EXISTS seed_lots_tenant_id_idx ON seed_lots (tenant_id);
ALTER TABLE seed_lots ENABLE ROW LEVEL SECURITY;
ALTER TABLE seed_lots FORCE ROW LEVEL SECURITY;
DO $$ BEGIN
  IF NOT EXISTS (SELECT 1 FROM pg_policies WHERE schemaname = current_schema() AND tablename='seed_lots' AND policyname='tenant_isolation') THEN
    CREATE POLICY tenant_isolation ON seed_lots
      USING (tenant_id = NULLIF(current_setting('app.current_tenant', true), '')::uuid);
  END IF;
END $$;
-- Fail-closed legacy integrity checks for same-capability composite foreign keys.
DO $$ BEGIN
  IF EXISTS (SELECT 1 FROM accessions GROUP BY tenant_id, id HAVING COUNT(*) > 1) THEN
    RAISE EXCEPTION 'accessions has duplicate (tenant_id, id) composite keys; remediate before migration';
  END IF;
END $$;
-- SeedLot -> Accession
DO $$ BEGIN
  IF EXISTS (SELECT 1 FROM seed_lots s WHERE s.accession_id IS NOT NULL AND NOT EXISTS (SELECT 1 FROM accessions a WHERE a.tenant_id = s.tenant_id AND a.id = s.accession_id)) THEN
    RAISE EXCEPTION 'seed_lots.accession_id references missing or cross-tenant accessions; remediate affected rows before migration';
  END IF;
END $$;
DO $$ BEGIN
  IF NOT EXISTS (SELECT 1 FROM pg_constraint c JOIN pg_namespace n ON n.oid = c.connamespace WHERE n.nspname = current_schema() AND c.conname='seed_lots_tenant_accession_fk') THEN
    ALTER TABLE seed_lots ADD CONSTRAINT seed_lots_tenant_accession_fk FOREIGN KEY (tenant_id, accession_id) REFERENCES accessions (tenant_id, id) ON DELETE RESTRICT;
  END IF;
END $$;
-- GPCross -> parent Accessions
DO $$ BEGIN
  IF EXISTS (SELECT 1 FROM crosses c WHERE c.parent1_id IS NOT NULL AND NOT EXISTS (SELECT 1 FROM accessions a WHERE a.tenant_id = c.tenant_id AND a.id = c.parent1_id)) THEN
    RAISE EXCEPTION 'crosses.parent1_id references missing or cross-tenant accessions; remediate affected rows before migration';
  END IF;
END $$;
DO $$ BEGIN
  IF EXISTS (SELECT 1 FROM crosses c WHERE c.parent2_id IS NOT NULL AND NOT EXISTS (SELECT 1 FROM accessions a WHERE a.tenant_id = c.tenant_id AND a.id = c.parent2_id)) THEN
    RAISE EXCEPTION 'crosses.parent2_id references missing or cross-tenant accessions; remediate affected rows before migration';
  END IF;
END $$;
DO $$ BEGIN
  IF NOT EXISTS (SELECT 1 FROM pg_constraint c JOIN pg_namespace n ON n.oid = c.connamespace WHERE n.nspname = current_schema() AND c.conname='crosses_tenant_parent1_fk') THEN
    ALTER TABLE crosses ADD CONSTRAINT crosses_tenant_parent1_fk FOREIGN KEY (tenant_id, parent1_id) REFERENCES accessions (tenant_id, id) ON DELETE RESTRICT;
  END IF;
END $$;
DO $$ BEGIN
  IF NOT EXISTS (SELECT 1 FROM pg_constraint c JOIN pg_namespace n ON n.oid = c.connamespace WHERE n.nspname = current_schema() AND c.conname='crosses_tenant_parent2_fk') THEN
    ALTER TABLE crosses ADD CONSTRAINT crosses_tenant_parent2_fk FOREIGN KEY (tenant_id, parent2_id) REFERENCES accessions (tenant_id, id) ON DELETE RESTRICT;
  END IF;
END $$;
-- Pedigree -> focal and parent Accessions
DO $$ BEGIN
  IF EXISTS (SELECT 1 FROM pedigree p WHERE NOT EXISTS (SELECT 1 FROM accessions a WHERE a.tenant_id = p.tenant_id AND a.id = p.germplasm_id)) THEN
    RAISE EXCEPTION 'pedigree.germplasm_id references missing or cross-tenant accessions; remediate affected rows before migration';
  END IF;
END $$;
DO $$ BEGIN
  IF EXISTS (SELECT 1 FROM pedigree p WHERE p.parent1_id IS NOT NULL AND NOT EXISTS (SELECT 1 FROM accessions a WHERE a.tenant_id = p.tenant_id AND a.id = p.parent1_id)) THEN
    RAISE EXCEPTION 'pedigree.parent1_id references missing or cross-tenant accessions; remediate affected rows before migration';
  END IF;
END $$;
DO $$ BEGIN
  IF EXISTS (SELECT 1 FROM pedigree p WHERE p.parent2_id IS NOT NULL AND NOT EXISTS (SELECT 1 FROM accessions a WHERE a.tenant_id = p.tenant_id AND a.id = p.parent2_id)) THEN
    RAISE EXCEPTION 'pedigree.parent2_id references missing or cross-tenant accessions; remediate affected rows before migration';
  END IF;
END $$;
DO $$ BEGIN
  IF NOT EXISTS (SELECT 1 FROM pg_constraint c JOIN pg_namespace n ON n.oid = c.connamespace WHERE n.nspname = current_schema() AND c.conname='pedigree_tenant_germplasm_fk') THEN
    ALTER TABLE pedigree ADD CONSTRAINT pedigree_tenant_germplasm_fk FOREIGN KEY (tenant_id, germplasm_id) REFERENCES accessions (tenant_id, id) ON DELETE RESTRICT;
  END IF;
END $$;
DO $$ BEGIN
  IF NOT EXISTS (SELECT 1 FROM pg_constraint c JOIN pg_namespace n ON n.oid = c.connamespace WHERE n.nspname = current_schema() AND c.conname='pedigree_tenant_parent1_fk') THEN
    ALTER TABLE pedigree ADD CONSTRAINT pedigree_tenant_parent1_fk FOREIGN KEY (tenant_id, parent1_id) REFERENCES accessions (tenant_id, id) ON DELETE RESTRICT;
  END IF;
END $$;
DO $$ BEGIN
  IF NOT EXISTS (SELECT 1 FROM pg_constraint c JOIN pg_namespace n ON n.oid = c.connamespace WHERE n.nspname = current_schema() AND c.conname='pedigree_tenant_parent2_fk') THEN
    ALTER TABLE pedigree ADD CONSTRAINT pedigree_tenant_parent2_fk FOREIGN KEY (tenant_id, parent2_id) REFERENCES accessions (tenant_id, id) ON DELETE RESTRICT;
  END IF;
END $$;
-- PlannedCross -> parent Accessions
DO $$ BEGIN
  IF EXISTS (SELECT 1 FROM planned_crosses pc WHERE pc.parent1_id IS NOT NULL AND NOT EXISTS (SELECT 1 FROM accessions a WHERE a.tenant_id = pc.tenant_id AND a.id = pc.parent1_id)) THEN
    RAISE EXCEPTION 'planned_crosses.parent1_id references missing or cross-tenant accessions; remediate affected rows before migration';
  END IF;
END $$;
DO $$ BEGIN
  IF EXISTS (SELECT 1 FROM planned_crosses pc WHERE pc.parent2_id IS NOT NULL AND NOT EXISTS (SELECT 1 FROM accessions a WHERE a.tenant_id = pc.tenant_id AND a.id = pc.parent2_id)) THEN
    RAISE EXCEPTION 'planned_crosses.parent2_id references missing or cross-tenant accessions; remediate affected rows before migration';
  END IF;
END $$;
DO $$ BEGIN
  IF NOT EXISTS (SELECT 1 FROM pg_constraint c JOIN pg_namespace n ON n.oid = c.connamespace WHERE n.nspname = current_schema() AND c.conname='planned_crosses_tenant_parent1_fk') THEN
    ALTER TABLE planned_crosses ADD CONSTRAINT planned_crosses_tenant_parent1_fk FOREIGN KEY (tenant_id, parent1_id) REFERENCES accessions (tenant_id, id) ON DELETE RESTRICT;
  END IF;
END $$;
DO $$ BEGIN
  IF NOT EXISTS (SELECT 1 FROM pg_constraint c JOIN pg_namespace n ON n.oid = c.connamespace WHERE n.nspname = current_schema() AND c.conname='planned_crosses_tenant_parent2_fk') THEN
    ALTER TABLE planned_crosses ADD CONSTRAINT planned_crosses_tenant_parent2_fk FOREIGN KEY (tenant_id, parent2_id) REFERENCES accessions (tenant_id, id) ON DELETE RESTRICT;
  END IF;
END $$;
-- Referencing-side indexes for deletion dependency lookups.
CREATE INDEX IF NOT EXISTS seed_lots_tenant_accession_idx ON seed_lots (tenant_id, accession_id);
CREATE INDEX IF NOT EXISTS crosses_tenant_parent1_idx ON crosses (tenant_id, parent1_id);
CREATE INDEX IF NOT EXISTS crosses_tenant_parent2_idx ON crosses (tenant_id, parent2_id);
CREATE INDEX IF NOT EXISTS pedigree_tenant_germplasm_idx ON pedigree (tenant_id, germplasm_id);
CREATE INDEX IF NOT EXISTS pedigree_tenant_parent1_idx ON pedigree (tenant_id, parent1_id);
CREATE INDEX IF NOT EXISTS pedigree_tenant_parent2_idx ON pedigree (tenant_id, parent2_id);
CREATE INDEX IF NOT EXISTS planned_crosses_tenant_parent1_idx ON planned_crosses (tenant_id, parent1_id);
CREATE INDEX IF NOT EXISTS planned_crosses_tenant_parent2_idx ON planned_crosses (tenant_id, parent2_id);
-- Germplasm collections (tenant-owned)
CREATE TABLE IF NOT EXISTS germplasm_collections (
    id UUID PRIMARY KEY,
    tenant_id UUID NOT NULL,
    collection_code TEXT NOT NULL,
    name TEXT NOT NULL,
    description TEXT,
    status TEXT NOT NULL DEFAULT 'active'
);
ALTER TABLE germplasm_collections ADD COLUMN IF NOT EXISTS tenant_id UUID;
DO $$ BEGIN
  IF EXISTS (SELECT 1 FROM germplasm_collections WHERE tenant_id IS NULL) THEN
    RAISE EXCEPTION 'germplasm_collections contains records without tenant ownership; explicit remediation required';
  END IF;
END $$;
ALTER TABLE germplasm_collections ALTER COLUMN tenant_id SET NOT NULL;
DO $$ BEGIN
  IF NOT EXISTS (SELECT 1 FROM pg_constraint c JOIN pg_namespace n ON n.oid = c.connamespace WHERE n.nspname = current_schema() AND c.conname = 'germplasm_collections_tenant_id_id_key') THEN
    ALTER TABLE germplasm_collections ADD CONSTRAINT germplasm_collections_tenant_id_id_key UNIQUE (tenant_id, id);
  END IF;
END $$;
CREATE INDEX IF NOT EXISTS germplasm_collections_tenant_id_idx ON germplasm_collections (tenant_id);
ALTER TABLE germplasm_collections ENABLE ROW LEVEL SECURITY;
ALTER TABLE germplasm_collections FORCE ROW LEVEL SECURITY;
DO $$ BEGIN
  IF NOT EXISTS (SELECT 1 FROM pg_policies WHERE schemaname = current_schema() AND tablename='germplasm_collections' AND policyname='tenant_isolation') THEN
    CREATE POLICY tenant_isolation ON germplasm_collections
      USING (tenant_id = NULLIF(current_setting('app.current_tenant', true), '')::uuid)
      WITH CHECK (tenant_id = NULLIF(current_setting('app.current_tenant', true), '')::uuid);
  END IF;
END $$;
CREATE TABLE IF NOT EXISTS germplasm_collection_members (
    collection_id UUID NOT NULL,
    accession_id UUID NOT NULL,
    tenant_id UUID NOT NULL,
    added_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    removed_at TIMESTAMPTZ,
    PRIMARY KEY (collection_id, accession_id)
);
ALTER TABLE germplasm_collection_members ADD COLUMN IF NOT EXISTS tenant_id UUID;
DO $$ BEGIN
  IF EXISTS (SELECT 1 FROM germplasm_collection_members WHERE tenant_id IS NULL) THEN
    RAISE EXCEPTION 'germplasm_collection_members contains records without tenant ownership; explicit remediation required';
  END IF;
END $$;
ALTER TABLE germplasm_collection_members ALTER COLUMN tenant_id SET NOT NULL;
DO $$ BEGIN
  IF NOT EXISTS (SELECT 1 FROM pg_constraint c JOIN pg_namespace n ON n.oid = c.connamespace WHERE n.nspname = current_schema() AND c.conname = 'gcm_collection_fk') THEN
    ALTER TABLE germplasm_collection_members ADD CONSTRAINT gcm_collection_fk FOREIGN KEY (tenant_id, collection_id) REFERENCES germplasm_collections (tenant_id, id) ON DELETE RESTRICT;
  END IF;
  IF NOT EXISTS (SELECT 1 FROM pg_constraint c JOIN pg_namespace n ON n.oid = c.connamespace WHERE n.nspname = current_schema() AND c.conname = 'gcm_accession_fk') THEN
    ALTER TABLE germplasm_collection_members ADD CONSTRAINT gcm_accession_fk FOREIGN KEY (tenant_id, accession_id) REFERENCES accessions (tenant_id, id) ON DELETE RESTRICT;
  END IF;
END $$;
CREATE INDEX IF NOT EXISTS gcm_tenant_id_idx ON germplasm_collection_members (tenant_id);
ALTER TABLE germplasm_collection_members ENABLE ROW LEVEL SECURITY;
ALTER TABLE germplasm_collection_members FORCE ROW LEVEL SECURITY;
DO $$ BEGIN
  IF NOT EXISTS (SELECT 1 FROM pg_policies WHERE schemaname = current_schema() AND tablename='germplasm_collection_members' AND policyname='tenant_isolation') THEN
    CREATE POLICY tenant_isolation ON germplasm_collection_members
      USING (tenant_id = NULLIF(current_setting('app.current_tenant', true), '')::uuid)
      WITH CHECK (tenant_id = NULLIF(current_setting('app.current_tenant', true), '')::uuid);
  END IF;
END $$;
"#
).execute(&self.pool).await.map_err(|e| ContractError::Internal(e.to_string()))?;
        sqlx::raw_sql(include_str!("../migrations/002_accession_passports.sql"))
            .execute(&self.pool)
            .await
            .map_err(|error| ContractError::Internal(error.to_string()))?;
        sqlx::raw_sql(include_str!(
            "../migrations/003_accession_passport_exports.sql"
        ))
        .execute(&self.pool)
        .await
        .map_err(|error| ContractError::Internal(error.to_string()))?;
        sqlx::raw_sql(include_str!(
            "../migrations/004_accession_passport_details.sql"
        ))
        .execute(&self.pool)
        .await
        .map_err(|error| ContractError::Internal(error.to_string()))?;
        sqlx::raw_sql(include_str!("../migrations/005_cross_lineage.sql"))
            .execute(&self.pool)
            .await
            .map_err(|error| ContractError::Internal(error.to_string()))?;
        sqlx::raw_sql(include_str!(
            "../migrations/006_passport_import_requests.sql"
        ))
        .execute(&self.pool)
        .await
        .map_err(|error| ContractError::Internal(error.to_string()))?;
        sqlx::raw_sql(include_str!("../migrations/007_accession_csv_imports.sql"))
            .execute(&self.pool)
            .await
            .map_err(|error| ContractError::Internal(error.to_string()))?;
        sqlx::raw_sql(include_str!(
            "../migrations/008_accession_passport_reads.sql"
        ))
        .execute(&self.pool)
        .await
        .map_err(|error| ContractError::Internal(error.to_string()))?;
        sqlx::raw_sql(include_str!("../migrations/009_passport_export_digest.sql"))
            .execute(&self.pool)
            .await
            .map_err(|error| ContractError::Internal(error.to_string()))?;
        sqlx::raw_sql(include_str!("../migrations/010_seed_lot_tenant_key.sql"))
            .execute(&self.pool)
            .await
            .map_err(|error| ContractError::Internal(error.to_string()))?;
        sqlx::raw_sql(include_str!("../migrations/011_field_collections.sql"))
            .execute(&self.pool)
            .await
            .map_err(|error| ContractError::Internal(error.to_string()))?;
        sqlx::raw_sql(include_str!("../migrations/012_seed_lot_registrations.sql"))
            .execute(&self.pool)
            .await
            .map_err(|error| ContractError::Internal(error.to_string()))?;
        Ok(())
    }
}

#[async_trait]
impl GermplasmStore for PgGermplasmStore {
    async fn register(&self, tenant_id: Uuid, input: RegisterAccession) -> Result<Accession> {
        Ok(self.register_batch(tenant_id, vec![input]).await?.remove(0))
    }

    async fn register_batch(
        &self,
        tenant_id: Uuid,
        inputs: Vec<RegisterAccession>,
    ) -> Result<Vec<Accession>> {
        let mut tx = passports::transaction(&self.pool, tenant_id).await?;
        let accessions = stage_accession_batch(&mut tx, tenant_id, inputs).await?;
        tx.commit()
            .await
            .map_err(|e| ContractError::Internal(e.to_string()))?;
        Ok(accessions)
    }

    async fn import_accession_csv(
        &self,
        tenant_id: Uuid,
        actor: AccessionImportActor,
        rows: Vec<RegisterAccession>,
        attempt: Option<AccessionImportAttempt>,
    ) -> Result<AccessionImportReceipt> {
        let internal = |error: sqlx::Error| ContractError::Internal(error.to_string());
        let mut tx = passports::transaction(&self.pool, tenant_id).await?;
        passports::lock_imports(&mut tx, tenant_id).await?;
        if let Some(attempt) = &attempt {
            let saved: Option<(Uuid, i32, String, String, Vec<u8>)> = sqlx::query_as(
                "SELECT id, cardinality(accession_ids), actor_issuer, actor_subject, source_sha256
                 FROM accession_csv_imports WHERE tenant_id=$1 AND request_id=$2",
            )
            .bind(tenant_id)
            .bind(attempt.request_id)
            .fetch_optional(&mut *tx)
            .await
            .map_err(internal)?;
            if let Some((batch_id, count, issuer, subject, sha256)) = saved {
                if issuer != actor.issuer
                    || subject != actor.subject
                    || sha256 != attempt.source_sha256
                {
                    return Err(crate::accession_import::import_attempt_conflict());
                }
                tx.commit().await.map_err(internal)?;
                return Ok(AccessionImportReceipt {
                    batch_id,
                    imported: count as usize,
                });
            }
        }
        let accessions = stage_accession_batch(&mut tx, tenant_id, rows).await?;
        let accession_ids: Vec<_> = accessions.iter().map(|accession| accession.id).collect();
        let batch_id = Uuid::now_v7();
        sqlx::query(
            "INSERT INTO accession_csv_imports
             (tenant_id,id,actor_issuer,actor_subject,accession_ids,request_id,source_sha256)
             VALUES ($1,$2,$3,$4,$5,$6,$7)",
        )
        .bind(tenant_id)
        .bind(batch_id)
        .bind(actor.issuer)
        .bind(actor.subject)
        .bind(&accession_ids)
        .bind(attempt.as_ref().map(|value| value.request_id))
        .bind(attempt.as_ref().map(|value| value.source_sha256.as_slice()))
        .execute(&mut *tx)
        .await
        .map_err(internal)?;
        tx.commit().await.map_err(internal)?;
        Ok(AccessionImportReceipt {
            batch_id,
            imported: accession_ids.len(),
        })
    }

    async fn import_passports(
        &self,
        tenant_id: Uuid,
        mode: PassportImportMode,
        actor: PassportActor,
        rows: Vec<PassportInput>,
        attempt: Option<PassportImportAttempt>,
    ) -> Result<PassportReceipt> {
        passports::import(&self.pool, tenant_id, mode, actor, rows, attempt).await
    }

    async fn preview_passport_import(
        &self,
        tenant_id: Uuid,
        mode: PassportImportMode,
        actor: PassportActor,
        rows: Vec<PassportInput>,
    ) -> Result<aum_contracts::passport::PassportPreview> {
        passports::preview(&self.pool, tenant_id, mode, actor, rows).await
    }

    async fn read_passport_page(
        &self,
        tenant_id: Uuid,
        filter: PassportFilter,
        limit: usize,
        offset: usize,
        audit: Option<PassportReadAudit>,
    ) -> Result<PassportReadPage> {
        passports::page(&self.pool, tenant_id, filter, limit, offset, audit).await
    }

    async fn export_passports(
        &self,
        tenant_id: Uuid,
        filter: PassportFilter,
        actor: Option<PassportActor>,
    ) -> Result<PassportExport> {
        passports::export(&self.pool, tenant_id, filter, actor).await
    }

    async fn search_accessions(
        &self,
        tenant_id: Uuid,
        search: &str,
        import_batch_id: Option<Uuid>,
        limit: usize,
        offset: usize,
    ) -> Result<(Vec<Accession>, usize)> {
        let mut tx = passports::transaction(&self.pool, tenant_id).await?;
        let (rows, total): (sqlx::types::Json<Vec<Accession>>, i64) = sqlx::query_as(
            "WITH matches AS (
                SELECT id, tenant_id, number, name, lifecycle_status, retired_at::text AS retired_at,
                       retired_by, retirement_reason, retirement_note, superseded_by_accession_id
                FROM accessions a WHERE tenant_id = $1
                AND (strpos(lower(number), lower($2)) > 0 OR strpos(lower(coalesce(name, '')), lower($2)) > 0)
                AND ($3::uuid IS NULL OR EXISTS (
                    SELECT FROM accession_passports p
                    WHERE (p.tenant_id, p.accession_id) = (a.tenant_id, a.id) AND p.batch_id = $3
                ))
             ), page AS (SELECT * FROM matches ORDER BY id LIMIT $4 OFFSET $5)
             SELECT (SELECT coalesce(jsonb_agg(to_jsonb(page) ORDER BY id), '[]'::jsonb) FROM page),
                    (SELECT count(*) FROM matches)",
        )
        .bind(tenant_id)
        .bind(search)
        .bind(import_batch_id)
        .bind(limit as i64)
        .bind(offset as i64)
        .fetch_one(&mut *tx)
        .await
        .map_err(|error| ContractError::Internal(error.to_string()))?;
        tx.commit()
            .await
            .map_err(|error| ContractError::Internal(error.to_string()))?;
        Ok((rows.0, total as usize))
    }
    async fn get(&self, tenant_id: Uuid, id: Uuid) -> Result<Accession> {
        let mut tx = self
            .pool
            .begin()
            .await
            .map_err(|e| ContractError::Internal(e.to_string()))?;
        sqlx::query("SELECT set_config('app.current_tenant', $1, true)")
            .bind(tenant_id.to_string())
            .execute(&mut *tx)
            .await
            .map_err(|e| ContractError::Internal(e.to_string()))?;
        let row: Option<(Uuid, Uuid, String, Option<String>, String, Option<String>, Option<Uuid>, Option<String>, Option<String>, Option<Uuid>)> = sqlx::query_as(
            "SELECT id, tenant_id, number, name, lifecycle_status, retired_at::text, retired_by, retirement_reason, retirement_note, superseded_by_accession_id FROM accessions WHERE id = $1 AND tenant_id = $2",
        )
        .bind(id)
        .bind(tenant_id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(|e| ContractError::Internal(e.to_string()))?;
        tx.commit()
            .await
            .map_err(|e| ContractError::Internal(e.to_string()))?;
        match row {
            Some((
                id,
                tenant_id,
                number,
                name,
                lifecycle_status,
                retired_at,
                retired_by,
                retirement_reason,
                retirement_note,
                superseded_by_accession_id,
            )) => Ok(Accession {
                id,
                tenant_id,
                number,
                name,
                lifecycle_status,
                retired_at,
                retired_by,
                retirement_reason,
                retirement_note,
                superseded_by_accession_id,
            }),
            None => Err(ContractError::NotFound),
        }
    }
    async fn retire_accession(
        &self,
        tenant_id: Uuid,
        id: Uuid,
        reason: Option<String>,
        note: Option<String>,
        superseded_by: Option<Uuid>,
        actor_id: Option<Uuid>,
    ) -> Result<Accession> {
        // validate reason
        let reason = reason.ok_or(ContractError::Invalid("retirement reason required".into()))?;
        let reason = reason.trim().to_string();
        if ![
            "discontinued",
            "superseded",
            "duplicate",
            "incorrect_record",
            "other",
        ]
        .contains(&reason.as_str())
        {
            return Err(ContractError::Invalid("invalid retirement reason".into()));
        }
        let note = note.ok_or(ContractError::Invalid("retirement note required".into()))?;
        if note.trim().is_empty() {
            return Err(ContractError::Invalid("retirement note required".into()));
        }
        if (reason == "superseded" || reason == "duplicate") && superseded_by.is_none() {
            return Err(ContractError::Invalid(
                "replacement accession required".into(),
            ));
        }
        if let Some(sb) = superseded_by {
            if sb == id {
                return Err(ContractError::Invalid(
                    "cannot reference same accession".into(),
                ));
            }
            let mut tx = self
                .pool
                .begin()
                .await
                .map_err(|e| ContractError::Internal(e.to_string()))?;
            sqlx::query("SELECT set_config('app.current_tenant', $1, true)")
                .bind(tenant_id.to_string())
                .execute(&mut *tx)
                .await
                .map_err(|e| ContractError::Internal(e.to_string()))?;
            let exists: (i64,) =
                sqlx::query_as("SELECT COUNT(*) FROM accessions WHERE id=$1 AND tenant_id=$2")
                    .bind(sb)
                    .bind(tenant_id)
                    .fetch_one(&mut *tx)
                    .await
                    .map_err(|e| ContractError::Internal(e.to_string()))?;
            tx.commit()
                .await
                .map_err(|e| ContractError::Internal(e.to_string()))?;
            if exists.0 == 0 {
                return Err(ContractError::Invalid(
                    "replacement accession not found for tenant".into(),
                ));
            }
        }
        let mut tx = self
            .pool
            .begin()
            .await
            .map_err(|e| ContractError::Internal(e.to_string()))?;
        sqlx::query("SELECT set_config('app.current_tenant', $1, true)")
            .bind(tenant_id.to_string())
            .execute(&mut *tx)
            .await
            .map_err(|e| ContractError::Internal(e.to_string()))?;
        let row: Option<(Uuid, String)> = sqlx::query_as(
            "SELECT id, lifecycle_status FROM accessions WHERE id = $1 AND tenant_id = $2",
        )
        .bind(id)
        .bind(tenant_id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(|e| ContractError::Internal(e.to_string()))?;
        if row.is_none() {
            tx.rollback().await.ok();
            return Err(ContractError::NotFound);
        }
        if row.as_ref().unwrap().1 == "retired" {
            tx.rollback().await.ok();
            return Err(ContractError::Conflict("already retired".into()));
        }
        sqlx::query("UPDATE accessions SET lifecycle_status='retired', retired_at=now(), retired_by=$1, retirement_reason=$2, retirement_note=$3, superseded_by_accession_id=$4 WHERE id=$5 AND tenant_id=$6")
            .bind(actor_id).bind(&reason).bind(&note).bind(superseded_by).bind(id).bind(tenant_id)
            .execute(&mut *tx).await.map_err(|e| ContractError::Internal(e.to_string()))?;
        sqlx::query("INSERT INTO accession_lifecycle_events (id, tenant_id, accession_id, event_type, reason, note, actor_id, occurred_at) VALUES ($1,$2,$3,'retired',$4,$5,$6,now())")
            .bind(Uuid::now_v7()).bind(tenant_id).bind(id).bind(&reason).bind(&note).bind(actor_id)
            .execute(&mut *tx).await.map_err(|e| ContractError::Internal(e.to_string()))?;
        tx.commit()
            .await
            .map_err(|e| ContractError::Internal(e.to_string()))?;
        self.get(tenant_id, id).await
    }
    async fn restore_accession(
        &self,
        tenant_id: Uuid,
        id: Uuid,
        reason: Option<String>,
        actor_id: Option<Uuid>,
    ) -> Result<Accession> {
        if reason.as_ref().map(|r| r.trim().is_empty()).unwrap_or(true) {
            return Err(ContractError::Invalid("restoration reason required".into()));
        }
        let mut tx = self
            .pool
            .begin()
            .await
            .map_err(|e| ContractError::Internal(e.to_string()))?;
        sqlx::query("SELECT set_config('app.current_tenant', $1, true)")
            .bind(tenant_id.to_string())
            .execute(&mut *tx)
            .await
            .map_err(|e| ContractError::Internal(e.to_string()))?;
        let row: Option<(Uuid,)> =
            sqlx::query_as("SELECT id FROM accessions WHERE id = $1 AND tenant_id = $2")
                .bind(id)
                .bind(tenant_id)
                .fetch_optional(&mut *tx)
                .await
                .map_err(|e| ContractError::Internal(e.to_string()))?;
        if row.is_none() {
            tx.rollback().await.ok();
            return Err(ContractError::NotFound);
        }
        sqlx::query("UPDATE accessions SET lifecycle_status='active', retired_at=NULL, retired_by=NULL, retirement_reason=NULL, retirement_note=NULL, superseded_by_accession_id=NULL WHERE id=$1 AND tenant_id=$2")
            .bind(id).bind(tenant_id)
            .execute(&mut *tx).await.map_err(|e| ContractError::Internal(e.to_string()))?;
        sqlx::query("INSERT INTO accession_lifecycle_events (id, tenant_id, accession_id, event_type, reason, note, actor_id, occurred_at) VALUES ($1,$2,$3,'restored',$5,NULL,$4,now())")
            .bind(Uuid::now_v7()).bind(tenant_id).bind(id).bind(actor_id).bind(&reason)
            .execute(&mut *tx).await.map_err(|e| ContractError::Internal(e.to_string()))?;
        tx.commit()
            .await
            .map_err(|e| ContractError::Internal(e.to_string()))?;
        self.get(tenant_id, id).await
    }
    async fn list_lifecycle_events(
        &self,
        tenant_id: Uuid,
        accession_id: Uuid,
    ) -> Result<Vec<AccessionLifecycleEvent>> {
        let mut tx = self
            .pool
            .begin()
            .await
            .map_err(|e| ContractError::Internal(e.to_string()))?;
        sqlx::query("SELECT set_config('app.current_tenant', $1, true)")
            .bind(tenant_id.to_string())
            .execute(&mut *tx)
            .await
            .map_err(|e| ContractError::Internal(e.to_string()))?;
        let rows: Vec<(Uuid, Uuid, Uuid, String, Option<String>, Option<String>, Option<Uuid>, String)> = sqlx::query_as(
            "SELECT id, tenant_id, accession_id, event_type, reason, note, actor_id, occurred_at::text FROM accession_lifecycle_events WHERE tenant_id=$1 AND accession_id=$2 ORDER BY occurred_at"
        ).bind(tenant_id).bind(accession_id).fetch_all(&mut *tx).await.map_err(|e| ContractError::Internal(e.to_string()))?;
        tx.commit()
            .await
            .map_err(|e| ContractError::Internal(e.to_string()))?;
        Ok(rows
            .into_iter()
            .map(
                |(id, tenant_id, accession_id, event_type, reason, note, actor_id, occurred_at)| {
                    AccessionLifecycleEvent {
                        id,
                        tenant_id,
                        accession_id,
                        event_type,
                        reason,
                        note,
                        actor_id,
                        occurred_at,
                    }
                },
            )
            .collect())
    }
    async fn list(&self) -> Result<Vec<Accession>> {
        let rows: Vec<(Uuid, Uuid, String, Option<String>, String, Option<String>, Option<Uuid>, Option<String>, Option<String>, Option<Uuid>)> =
            sqlx::query_as("SELECT id, tenant_id, number, name, lifecycle_status, retired_at::text, retired_by, retirement_reason, retirement_note, superseded_by_accession_id FROM accessions")
                .fetch_all(&self.pool)
                .await
                .map_err(|e| ContractError::Internal(e.to_string()))?;
        Ok(rows
            .into_iter()
            .map(
                |(
                    id,
                    tenant_id,
                    number,
                    name,
                    lifecycle_status,
                    retired_at,
                    retired_by,
                    retirement_reason,
                    retirement_note,
                    superseded_by_accession_id,
                )| Accession {
                    id,
                    tenant_id,
                    number,
                    name,
                    lifecycle_status,
                    retired_at,
                    retired_by,
                    retirement_reason,
                    retirement_note,
                    superseded_by_accession_id,
                },
            )
            .collect())
    }

    async fn list_by_tenant(&self, tenant_id: Uuid) -> Result<Vec<Accession>> {
        let mut tx = self
            .pool
            .begin()
            .await
            .map_err(|e| ContractError::Internal(e.to_string()))?;
        sqlx::query("SELECT set_config('app.current_tenant', $1, true)")
            .bind(tenant_id.to_string())
            .execute(&mut *tx)
            .await
            .map_err(|e| ContractError::Internal(e.to_string()))?;
        let rows: Vec<(Uuid, Uuid, String, Option<String>, String, Option<String>, Option<Uuid>, Option<String>, Option<String>, Option<Uuid>)> = sqlx::query_as(
            "SELECT id, tenant_id, number, name, lifecycle_status, retired_at::text, retired_by, retirement_reason, retirement_note, superseded_by_accession_id FROM accessions WHERE tenant_id = $1",
        )
        .bind(tenant_id)
        .fetch_all(&mut *tx)
        .await
        .map_err(|e| ContractError::Internal(e.to_string()))?;
        tx.commit()
            .await
            .map_err(|e| ContractError::Internal(e.to_string()))?;
        Ok(rows
            .into_iter()
            .map(
                |(
                    id,
                    tenant_id,
                    number,
                    name,
                    lifecycle_status,
                    retired_at,
                    retired_by,
                    retirement_reason,
                    retirement_note,
                    superseded_by_accession_id,
                )| Accession {
                    id,
                    tenant_id,
                    number,
                    name,
                    lifecycle_status,
                    retired_at,
                    retired_by,
                    retirement_reason,
                    retirement_note,
                    superseded_by_accession_id,
                },
            )
            .collect())
    }
    async fn list_paginated(
        &self,
        tenant_id: Uuid,
        limit: usize,
        offset: usize,
    ) -> Result<Vec<Accession>> {
        let mut tx = self
            .pool
            .begin()
            .await
            .map_err(|e| ContractError::Internal(e.to_string()))?;
        sqlx::query("SELECT set_config('app.current_tenant', $1, true)")
            .bind(tenant_id.to_string())
            .execute(&mut *tx)
            .await
            .map_err(|e| ContractError::Internal(e.to_string()))?;
        let rows: Vec<(Uuid, Uuid, String, Option<String>, String, Option<String>, Option<Uuid>, Option<String>, Option<String>, Option<Uuid>)> =
            sqlx::query_as("SELECT id, tenant_id, number, name, lifecycle_status, retired_at::text, retired_by, retirement_reason, retirement_note, superseded_by_accession_id FROM accessions WHERE tenant_id = $1 ORDER BY id LIMIT $2 OFFSET $3")
                .bind(tenant_id).bind(limit as i64).bind(offset as i64)
                .fetch_all(&mut *tx)
                .await
                .map_err(|e| ContractError::Internal(e.to_string()))?;
        tx.commit()
            .await
            .map_err(|e| ContractError::Internal(e.to_string()))?;
        Ok(rows
            .into_iter()
            .map(
                |(
                    id,
                    tenant_id,
                    number,
                    name,
                    lifecycle_status,
                    retired_at,
                    retired_by,
                    retirement_reason,
                    retirement_note,
                    superseded_by_accession_id,
                )| Accession {
                    id,
                    tenant_id,
                    number,
                    name,
                    lifecycle_status,
                    retired_at,
                    retired_by,
                    retirement_reason,
                    retirement_note,
                    superseded_by_accession_id,
                },
            )
            .collect())
    }
    async fn count(&self, tenant_id: Uuid) -> Result<usize> {
        let mut tx = self
            .pool
            .begin()
            .await
            .map_err(|e| ContractError::Internal(e.to_string()))?;
        sqlx::query("SELECT set_config('app.current_tenant', $1, true)")
            .bind(tenant_id.to_string())
            .execute(&mut *tx)
            .await
            .map_err(|e| ContractError::Internal(e.to_string()))?;
        let row: (i64,) = sqlx::query_as("SELECT COUNT(*) FROM accessions WHERE tenant_id = $1")
            .bind(tenant_id)
            .fetch_one(&mut *tx)
            .await
            .map_err(|e| ContractError::Internal(e.to_string()))?;
        tx.commit()
            .await
            .map_err(|e| ContractError::Internal(e.to_string()))?;
        Ok(row.0 as usize)
    }
}
/// PostgreSQL-backed store.
pub struct PgGPCrossStore {
    pool: sqlx::PgPool,
}
impl PgGPCrossStore {
    /// Create a new PostgreSQL store with the given connection pool.
    pub fn new(pool: sqlx::PgPool) -> Self {
        Self { pool }
    }
    /// Run database migrations for this store.
    pub async fn migrate(&self) -> crate::Result<()> {
        sqlx::raw_sql(r#"CREATE TABLE IF NOT EXISTS crosses (
    id UUID PRIMARY KEY,
    tenant_id UUID NOT NULL,
    name TEXT,
    parent1_id UUID,
    parent2_id UUID
);
ALTER TABLE crosses ADD COLUMN IF NOT EXISTS tenant_id UUID;
DO $$ BEGIN
  IF EXISTS (SELECT 1 FROM crosses WHERE tenant_id IS NULL) THEN
    RAISE EXCEPTION 'crosses contains records without tenant ownership; explicit remediation required before migration can continue';
  END IF;
END $$;
ALTER TABLE crosses ALTER COLUMN tenant_id SET NOT NULL;
CREATE INDEX IF NOT EXISTS crosses_tenant_id_idx ON crosses (tenant_id);
ALTER TABLE crosses ENABLE ROW LEVEL SECURITY;
ALTER TABLE crosses FORCE ROW LEVEL SECURITY;
DO $$ BEGIN
  IF NOT EXISTS (SELECT 1 FROM pg_policies WHERE schemaname = current_schema() AND tablename='crosses' AND policyname='tenant_isolation') THEN
    CREATE POLICY tenant_isolation ON crosses
      USING (tenant_id = NULLIF(current_setting('app.current_tenant', true), '')::uuid);
  END IF;
END $$;
ALTER TABLE crosses ADD COLUMN IF NOT EXISTS name TEXT;
ALTER TABLE crosses ADD COLUMN IF NOT EXISTS parent1_id UUID;
ALTER TABLE crosses ADD COLUMN IF NOT EXISTS parent2_id UUID;
DO $$ BEGIN
  IF EXISTS (SELECT 1 FROM information_schema.columns WHERE table_schema=current_schema() AND table_name='crosses' AND column_name='female') THEN
    ALTER TABLE crosses ALTER COLUMN female DROP NOT NULL;
  END IF;
  IF EXISTS (SELECT 1 FROM information_schema.columns WHERE table_schema=current_schema() AND table_name='crosses' AND column_name='male') THEN
    ALTER TABLE crosses ALTER COLUMN male DROP NOT NULL;
  END IF;
  IF EXISTS (SELECT 1 FROM information_schema.columns WHERE table_schema=current_schema() AND table_name='crosses' AND column_name='status') THEN
    ALTER TABLE crosses ALTER COLUMN status DROP NOT NULL;
  END IF;
END $$;
ALTER TABLE crosses DISABLE ROW LEVEL SECURITY;
UPDATE crosses SET name = COALESCE(name, 'legacy-' || id::text) WHERE name IS NULL;
ALTER TABLE crosses ENABLE ROW LEVEL SECURITY;
ALTER TABLE crosses FORCE ROW LEVEL SECURITY;"#).execute(&self.pool).await.map_err(|e| crate::ContractError::Internal(e.to_string()))?;
        Ok(())
    }
}
#[async_trait::async_trait]
impl crate::GPCrossStore for PgGPCrossStore {
    async fn register(
        &self,
        tenant_id: uuid::Uuid,
        input: crate::RegisterGPCross,
    ) -> crate::Result<crate::GPCross> {
        if input.name.trim().is_empty() {
            return Err(crate::ContractError::Invalid("name required".into()));
        }
        let id = uuid::Uuid::now_v7();
        let mut tx = self
            .pool
            .begin()
            .await
            .map_err(|e| crate::ContractError::Internal(e.to_string()))?;
        sqlx::query("SELECT set_config('app.current_tenant', $1, true)")
            .bind(tenant_id.to_string())
            .execute(&mut *tx)
            .await
            .map_err(|e| crate::ContractError::Internal(e.to_string()))?;
        // validate parent references belong to same tenant
        for pid in [input.parent1_id, input.parent2_id].into_iter().flatten() {
            let exists: (i64,) =
                sqlx::query_as("SELECT COUNT(*) FROM accessions WHERE id = $1 AND tenant_id = $2")
                    .bind(pid)
                    .bind(tenant_id)
                    .fetch_one(&mut *tx)
                    .await
                    .map_err(|e| crate::ContractError::Internal(e.to_string()))?;
            if exists.0 == 0 {
                tx.rollback().await.ok();
                return Err(crate::ContractError::Invalid(
                    "parent accession not found for tenant".into(),
                ));
            }
        }
        sqlx::query("INSERT INTO crosses (id, tenant_id, name, parent1_id, parent2_id) VALUES ($1, $2, $3, $4, $5)").bind(id).bind(tenant_id).bind(&input.name).bind(input.parent1_id).bind(input.parent2_id).execute(&mut *tx).await.map_err(|e| crate::ContractError::Internal(e.to_string()))?;
        tx.commit()
            .await
            .map_err(|e| crate::ContractError::Internal(e.to_string()))?;
        Ok(crate::GPCross {
            id,
            tenant_id,
            name: input.name,
            parent1_id: input.parent1_id,
            parent2_id: input.parent2_id,
        })
    }
    async fn get(&self, tenant_id: uuid::Uuid, id: uuid::Uuid) -> crate::Result<crate::GPCross> {
        let mut tx = self
            .pool
            .begin()
            .await
            .map_err(|e| crate::ContractError::Internal(e.to_string()))?;
        sqlx::query("SELECT set_config('app.current_tenant', $1, true)")
            .bind(tenant_id.to_string())
            .execute(&mut *tx)
            .await
            .map_err(|e| crate::ContractError::Internal(e.to_string()))?;
        let row: Option<(
            uuid::Uuid,
            uuid::Uuid,
            String,
            Option<uuid::Uuid>,
            Option<uuid::Uuid>,
        )> = sqlx::query_as(
            "SELECT id, tenant_id, name, parent1_id, parent2_id FROM crosses WHERE id = $1",
        )
        .bind(id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(|e| crate::ContractError::Internal(e.to_string()))?;
        tx.commit()
            .await
            .map_err(|e| crate::ContractError::Internal(e.to_string()))?;
        match row {
            Some((id, tenant_id, name, parent1_id, parent2_id)) => Ok(crate::GPCross {
                id,
                tenant_id,
                name,
                parent1_id,
                parent2_id,
            }),
            None => Err(crate::ContractError::NotFound),
        }
    }
    async fn list(&self) -> crate::Result<Vec<crate::GPCross>> {
        let rows: Vec<(
            uuid::Uuid,
            uuid::Uuid,
            String,
            Option<uuid::Uuid>,
            Option<uuid::Uuid>,
        )> = sqlx::query_as("SELECT id, tenant_id, name, parent1_id, parent2_id FROM crosses")
            .fetch_all(&self.pool)
            .await
            .map_err(|e| crate::ContractError::Internal(e.to_string()))?;
        Ok(rows
            .into_iter()
            .map(
                |(id, tenant_id, name, parent1_id, parent2_id)| crate::GPCross {
                    id,
                    tenant_id,
                    name,
                    parent1_id,
                    parent2_id,
                },
            )
            .collect())
    }
    async fn list_paginated(
        &self,
        tenant_id: uuid::Uuid,
        limit: usize,
        offset: usize,
    ) -> crate::Result<Vec<crate::GPCross>> {
        let mut tx = self
            .pool
            .begin()
            .await
            .map_err(|e| crate::ContractError::Internal(e.to_string()))?;
        sqlx::query("SELECT set_config('app.current_tenant', $1, true)")
            .bind(tenant_id.to_string())
            .execute(&mut *tx)
            .await
            .map_err(|e| crate::ContractError::Internal(e.to_string()))?;
        let rows: Vec<(uuid::Uuid, uuid::Uuid, String, Option<uuid::Uuid>, Option<uuid::Uuid>)> = sqlx::query_as("SELECT id, tenant_id, name, parent1_id, parent2_id FROM crosses ORDER BY id LIMIT $1 OFFSET $2").bind(limit as i64).bind(offset as i64).fetch_all(&mut *tx).await.map_err(|e| crate::ContractError::Internal(e.to_string()))?;
        tx.commit()
            .await
            .map_err(|e| crate::ContractError::Internal(e.to_string()))?;
        Ok(rows
            .into_iter()
            .map(
                |(id, tenant_id, name, parent1_id, parent2_id)| crate::GPCross {
                    id,
                    tenant_id,
                    name,
                    parent1_id,
                    parent2_id,
                },
            )
            .collect())
    }
    async fn count(&self, tenant_id: uuid::Uuid) -> crate::Result<usize> {
        let mut tx = self
            .pool
            .begin()
            .await
            .map_err(|e| crate::ContractError::Internal(e.to_string()))?;
        sqlx::query("SELECT set_config('app.current_tenant', $1, true)")
            .bind(tenant_id.to_string())
            .execute(&mut *tx)
            .await
            .map_err(|e| crate::ContractError::Internal(e.to_string()))?;
        let row: (i64,) = sqlx::query_as("SELECT COUNT(*) FROM crosses")
            .fetch_one(&mut *tx)
            .await
            .map_err(|e| crate::ContractError::Internal(e.to_string()))?;
        tx.commit()
            .await
            .map_err(|e| crate::ContractError::Internal(e.to_string()))?;
        Ok(row.0 as usize)
    }
}

/// PostgreSQL-backed store.
pub struct PgPedigreeStore {
    pool: sqlx::PgPool,
}
impl PgPedigreeStore {
    /// Create a new PostgreSQL store with the given connection pool.
    pub fn new(pool: sqlx::PgPool) -> Self {
        Self { pool }
    }
    /// Run database migrations for this store.
    pub async fn migrate(&self) -> crate::Result<()> {
        Ok(())
    }
}
#[async_trait::async_trait]
impl crate::PedigreeStore for PgPedigreeStore {
    async fn register(
        &self,
        tenant_id: uuid::Uuid,
        input: crate::RegisterPedigree,
    ) -> crate::Result<crate::Pedigree> {
        let id = uuid::Uuid::now_v7();
        let mut tx = self
            .pool
            .begin()
            .await
            .map_err(|e| crate::ContractError::Internal(e.to_string()))?;
        sqlx::query("SELECT set_config('app.current_tenant', $1, true)")
            .bind(tenant_id.to_string())
            .execute(&mut *tx)
            .await
            .map_err(|e| crate::ContractError::Internal(e.to_string()))?;
        // Validate focal accession belongs to tenant.
        lineage::lock_graph(&mut tx, tenant_id).await?;
        let managed: bool = sqlx::query_scalar(
            "SELECT EXISTS(SELECT FROM cross_executions WHERE tenant_id=$1 AND offspring_id=$2)",
        )
        .bind(tenant_id)
        .bind(input.germplasm_id)
        .fetch_one(&mut *tx)
        .await
        .map_err(lineage::internal)?;
        if managed {
            return Err(ContractError::Invalid(
                "Use the cross plan to correct this offspring's parentage".into(),
            ));
        }
        let exists: (i64,) = sqlx::query_as("SELECT COUNT(*) FROM accessions WHERE id = $1")
            .bind(input.germplasm_id)
            .fetch_one(&mut *tx)
            .await
            .map_err(|e| crate::ContractError::Internal(e.to_string()))?;
        if exists.0 == 0 {
            tx.rollback().await.ok();
            return Err(crate::ContractError::Invalid(
                "germplasm accession not found for tenant".into(),
            ));
        }
        // Validate optional parent accession references belong to tenant.
        for pid in [input.parent1_id, input.parent2_id].into_iter().flatten() {
            let exists: (i64,) = sqlx::query_as("SELECT COUNT(*) FROM accessions WHERE id = $1")
                .bind(pid)
                .fetch_one(&mut *tx)
                .await
                .map_err(|e| crate::ContractError::Internal(e.to_string()))?;
            if exists.0 == 0 {
                tx.rollback().await.ok();
                return Err(crate::ContractError::Invalid(
                    "parent accession not found for tenant".into(),
                ));
            }
        }
        let parents: Vec<_> = [input.parent1_id, input.parent2_id]
            .into_iter()
            .flatten()
            .collect();
        lineage::ensure_acyclic(&mut tx, tenant_id, input.germplasm_id, &parents).await?;
        sqlx::query(
            "INSERT INTO pedigree (id, tenant_id, germplasm_id, parent1_id, parent2_id) VALUES ($1, $2, $3, $4, $5)",
        )
        .bind(id)
        .bind(tenant_id)
        .bind(input.germplasm_id)
        .bind(input.parent1_id)
        .bind(input.parent2_id)
        .execute(&mut *tx)
        .await
        .map_err(|e| crate::ContractError::Internal(e.to_string()))?;
        tx.commit()
            .await
            .map_err(|e| crate::ContractError::Internal(e.to_string()))?;
        Ok(crate::Pedigree {
            id,
            tenant_id,
            germplasm_id: input.germplasm_id,
            parent1_id: input.parent1_id,
            parent2_id: input.parent2_id,
        })
    }
    async fn get(&self, tenant_id: uuid::Uuid, id: uuid::Uuid) -> crate::Result<crate::Pedigree> {
        let mut tx = self
            .pool
            .begin()
            .await
            .map_err(|e| crate::ContractError::Internal(e.to_string()))?;
        sqlx::query("SELECT set_config('app.current_tenant', $1, true)")
            .bind(tenant_id.to_string())
            .execute(&mut *tx)
            .await
            .map_err(|e| crate::ContractError::Internal(e.to_string()))?;
        let row: Option<(
            uuid::Uuid,
            uuid::Uuid,
            uuid::Uuid,
            Option<uuid::Uuid>,
            Option<uuid::Uuid>,
        )> = sqlx::query_as(
            "SELECT id, tenant_id, germplasm_id, parent1_id, parent2_id FROM pedigree WHERE id = $1",
        )
        .bind(id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(|e| crate::ContractError::Internal(e.to_string()))?;
        tx.commit()
            .await
            .map_err(|e| crate::ContractError::Internal(e.to_string()))?;
        match row {
            Some((id, tenant_id, germplasm_id, parent1_id, parent2_id)) => Ok(crate::Pedigree {
                id,
                tenant_id,
                germplasm_id,
                parent1_id,
                parent2_id,
            }),
            None => Err(crate::ContractError::NotFound),
        }
    }
    async fn list(&self) -> crate::Result<Vec<crate::Pedigree>> {
        let rows: Vec<(
            uuid::Uuid,
            uuid::Uuid,
            uuid::Uuid,
            Option<uuid::Uuid>,
            Option<uuid::Uuid>,
        )> = sqlx::query_as(
            "SELECT id, tenant_id, germplasm_id, parent1_id, parent2_id FROM pedigree",
        )
        .fetch_all(&self.pool)
        .await
        .map_err(|e| crate::ContractError::Internal(e.to_string()))?;
        Ok(rows
            .into_iter()
            .map(
                |(id, tenant_id, germplasm_id, parent1_id, parent2_id)| crate::Pedigree {
                    id,
                    tenant_id,
                    germplasm_id,
                    parent1_id,
                    parent2_id,
                },
            )
            .collect())
    }
    async fn list_paginated(
        &self,
        tenant_id: uuid::Uuid,
        limit: usize,
        offset: usize,
    ) -> crate::Result<Vec<crate::Pedigree>> {
        let mut tx = self
            .pool
            .begin()
            .await
            .map_err(|e| crate::ContractError::Internal(e.to_string()))?;
        sqlx::query("SELECT set_config('app.current_tenant', $1, true)")
            .bind(tenant_id.to_string())
            .execute(&mut *tx)
            .await
            .map_err(|e| crate::ContractError::Internal(e.to_string()))?;
        let rows: Vec<(
            uuid::Uuid,
            uuid::Uuid,
            uuid::Uuid,
            Option<uuid::Uuid>,
            Option<uuid::Uuid>,
        )> = sqlx::query_as(
            "SELECT id, tenant_id, germplasm_id, parent1_id, parent2_id FROM pedigree WHERE tenant_id = $1 ORDER BY id LIMIT $2 OFFSET $3",
        )
        .bind(tenant_id)
        .bind(limit as i64)
        .bind(offset as i64)
        .fetch_all(&mut *tx)
        .await
        .map_err(|e| crate::ContractError::Internal(e.to_string()))?;
        tx.commit()
            .await
            .map_err(|e| crate::ContractError::Internal(e.to_string()))?;
        Ok(rows
            .into_iter()
            .map(
                |(id, tenant_id, germplasm_id, parent1_id, parent2_id)| crate::Pedigree {
                    id,
                    tenant_id,
                    germplasm_id,
                    parent1_id,
                    parent2_id,
                },
            )
            .collect())
    }
    async fn count(&self, tenant_id: uuid::Uuid) -> crate::Result<usize> {
        let mut tx = self
            .pool
            .begin()
            .await
            .map_err(|e| crate::ContractError::Internal(e.to_string()))?;
        sqlx::query("SELECT set_config('app.current_tenant', $1, true)")
            .bind(tenant_id.to_string())
            .execute(&mut *tx)
            .await
            .map_err(|e| crate::ContractError::Internal(e.to_string()))?;
        let row: (i64,) = sqlx::query_as("SELECT COUNT(*) FROM pedigree")
            .fetch_one(&mut *tx)
            .await
            .map_err(|e| crate::ContractError::Internal(e.to_string()))?;
        tx.commit()
            .await
            .map_err(|e| crate::ContractError::Internal(e.to_string()))?;
        Ok(row.0 as usize)
    }
}

/// PostgreSQL-backed store.
/// PostgreSQL-backed store.
pub struct PgGermplasmAttributeStore {
    pool: sqlx::PgPool,
}
impl PgGermplasmAttributeStore {
    /// Create a new PostgreSQL store with the given connection pool.
    pub fn new(pool: sqlx::PgPool) -> Self {
        Self { pool }
    }
    /// Run database migrations for this store.
    pub async fn migrate(&self) -> crate::Result<()> {
        Ok(())
    }
}
#[async_trait::async_trait]
impl crate::GermplasmAttributeStore for PgGermplasmAttributeStore {
    async fn register(
        &self,
        tenant_id: uuid::Uuid,
        input: crate::RegisterGermplasmAttribute,
    ) -> crate::Result<crate::GermplasmAttribute> {
        if input.name.trim().is_empty() {
            return Err(crate::ContractError::Invalid("name required".into()));
        }
        let id = uuid::Uuid::now_v7();
        let mut tx = self
            .pool
            .begin()
            .await
            .map_err(|e| crate::ContractError::Internal(e.to_string()))?;
        sqlx::query("SELECT set_config('app.current_tenant', $1, true)")
            .bind(tenant_id.to_string())
            .execute(&mut *tx)
            .await
            .map_err(|e| crate::ContractError::Internal(e.to_string()))?;
        sqlx::query(
            "INSERT INTO germplasm_attributes (id, tenant_id, name, data_type) VALUES ($1, $2, $3, $4)",
        )
        .bind(id)
        .bind(tenant_id)
        .bind(&input.name)
        .bind(&input.data_type)
        .execute(&mut *tx)
        .await
        .map_err(|e| crate::ContractError::Internal(e.to_string()))?;
        tx.commit()
            .await
            .map_err(|e| crate::ContractError::Internal(e.to_string()))?;
        Ok(crate::GermplasmAttribute {
            id,
            tenant_id,
            name: input.name,
            data_type: input.data_type,
        })
    }
    async fn get(
        &self,
        tenant_id: uuid::Uuid,
        id: uuid::Uuid,
    ) -> crate::Result<crate::GermplasmAttribute> {
        let mut tx = self
            .pool
            .begin()
            .await
            .map_err(|e| crate::ContractError::Internal(e.to_string()))?;
        sqlx::query("SELECT set_config('app.current_tenant', $1, true)")
            .bind(tenant_id.to_string())
            .execute(&mut *tx)
            .await
            .map_err(|e| crate::ContractError::Internal(e.to_string()))?;
        let row: Option<(uuid::Uuid, uuid::Uuid, String, Option<String>)> = sqlx::query_as(
            "SELECT id, tenant_id, name, data_type FROM germplasm_attributes WHERE id = $1",
        )
        .bind(id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(|e| crate::ContractError::Internal(e.to_string()))?;
        tx.commit()
            .await
            .map_err(|e| crate::ContractError::Internal(e.to_string()))?;
        match row {
            Some((id, tenant_id, name, data_type)) => Ok(crate::GermplasmAttribute {
                id,
                tenant_id,
                name,
                data_type,
            }),
            None => Err(crate::ContractError::NotFound),
        }
    }
    async fn list(&self) -> crate::Result<Vec<crate::GermplasmAttribute>> {
        let rows: Vec<(uuid::Uuid, uuid::Uuid, String, Option<String>)> =
            sqlx::query_as("SELECT id, tenant_id, name, data_type FROM germplasm_attributes")
                .fetch_all(&self.pool)
                .await
                .map_err(|e| crate::ContractError::Internal(e.to_string()))?;
        Ok(rows
            .into_iter()
            .map(
                |(id, tenant_id, name, data_type)| crate::GermplasmAttribute {
                    id,
                    tenant_id,
                    name,
                    data_type,
                },
            )
            .collect())
    }
    async fn list_paginated(
        &self,
        tenant_id: uuid::Uuid,
        limit: usize,
        offset: usize,
    ) -> crate::Result<Vec<crate::GermplasmAttribute>> {
        let mut tx = self
            .pool
            .begin()
            .await
            .map_err(|e| crate::ContractError::Internal(e.to_string()))?;
        sqlx::query("SELECT set_config('app.current_tenant', $1, true)")
            .bind(tenant_id.to_string())
            .execute(&mut *tx)
            .await
            .map_err(|e| crate::ContractError::Internal(e.to_string()))?;
        let rows: Vec<(uuid::Uuid, uuid::Uuid, String, Option<String>)> = sqlx::query_as(
            "SELECT id, tenant_id, name, data_type FROM germplasm_attributes WHERE tenant_id = $1 ORDER BY id LIMIT $2 OFFSET $3",
        )
        .bind(tenant_id)
        .bind(limit as i64)
        .bind(offset as i64)
        .fetch_all(&mut *tx)
        .await
        .map_err(|e| crate::ContractError::Internal(e.to_string()))?;
        tx.commit()
            .await
            .map_err(|e| crate::ContractError::Internal(e.to_string()))?;
        Ok(rows
            .into_iter()
            .map(
                |(id, tenant_id, name, data_type)| crate::GermplasmAttribute {
                    id,
                    tenant_id,
                    name,
                    data_type,
                },
            )
            .collect())
    }
    async fn count(&self, tenant_id: uuid::Uuid) -> crate::Result<usize> {
        let mut tx = self
            .pool
            .begin()
            .await
            .map_err(|e| crate::ContractError::Internal(e.to_string()))?;
        sqlx::query("SELECT set_config('app.current_tenant', $1, true)")
            .bind(tenant_id.to_string())
            .execute(&mut *tx)
            .await
            .map_err(|e| crate::ContractError::Internal(e.to_string()))?;
        let row: (i64,) = sqlx::query_as("SELECT COUNT(*) FROM germplasm_attributes")
            .fetch_one(&mut *tx)
            .await
            .map_err(|e| crate::ContractError::Internal(e.to_string()))?;
        tx.commit()
            .await
            .map_err(|e| crate::ContractError::Internal(e.to_string()))?;
        Ok(row.0 as usize)
    }
}

/// PostgreSQL-backed store.
/// PostgreSQL-backed store.
pub struct PgGermplasmAttributeValueStore {
    pool: sqlx::PgPool,
}
impl PgGermplasmAttributeValueStore {
    /// Create a new PostgreSQL store with the given connection pool.
    pub fn new(pool: sqlx::PgPool) -> Self {
        Self { pool }
    }
    /// Run database migrations for this store.
    pub async fn migrate(&self) -> crate::Result<()> {
        Ok(())
    }
}
#[async_trait::async_trait]
impl crate::GermplasmAttributeValueStore for PgGermplasmAttributeValueStore {
    async fn register(
        &self,
        tenant_id: uuid::Uuid,
        input: crate::RegisterGermplasmAttributeValue,
    ) -> crate::Result<crate::GermplasmAttributeValue> {
        let id = uuid::Uuid::now_v7();
        let mut tx = self
            .pool
            .begin()
            .await
            .map_err(|e| crate::ContractError::Internal(e.to_string()))?;
        sqlx::query("SELECT set_config('app.current_tenant', $1, true)")
            .bind(tenant_id.to_string())
            .execute(&mut *tx)
            .await
            .map_err(|e| crate::ContractError::Internal(e.to_string()))?;
        // Validate referenced Germplasm belongs to tenant.
        let exists: (i64,) = sqlx::query_as("SELECT COUNT(*) FROM accessions WHERE id = $1")
            .bind(input.germplasm_id)
            .fetch_one(&mut *tx)
            .await
            .map_err(|e| crate::ContractError::Internal(e.to_string()))?;
        if exists.0 == 0 {
            tx.rollback().await.ok();
            return Err(crate::ContractError::Invalid(
                "germplasm accession not found for tenant".into(),
            ));
        }
        // Validate referenced GermplasmAttribute belongs to tenant.
        let exists: (i64,) =
            sqlx::query_as("SELECT COUNT(*) FROM germplasm_attributes WHERE id = $1")
                .bind(input.attribute_id)
                .fetch_one(&mut *tx)
                .await
                .map_err(|e| crate::ContractError::Internal(e.to_string()))?;
        if exists.0 == 0 {
            tx.rollback().await.ok();
            return Err(crate::ContractError::Invalid(
                "germplasm attribute not found for tenant".into(),
            ));
        }
        sqlx::query(
            "INSERT INTO germplasm_attribute_values (id, tenant_id, germplasm_id, attribute_id, value) VALUES ($1, $2, $3, $4, $5)",
        )
        .bind(id)
        .bind(tenant_id)
        .bind(input.germplasm_id)
        .bind(input.attribute_id)
        .bind(&input.value)
        .execute(&mut *tx)
        .await
        .map_err(|e| crate::ContractError::Internal(e.to_string()))?;
        tx.commit()
            .await
            .map_err(|e| crate::ContractError::Internal(e.to_string()))?;
        Ok(crate::GermplasmAttributeValue {
            id,
            tenant_id,
            germplasm_id: input.germplasm_id,
            attribute_id: input.attribute_id,
            value: input.value,
        })
    }
    async fn get(
        &self,
        tenant_id: uuid::Uuid,
        id: uuid::Uuid,
    ) -> crate::Result<crate::GermplasmAttributeValue> {
        let mut tx = self
            .pool
            .begin()
            .await
            .map_err(|e| crate::ContractError::Internal(e.to_string()))?;
        sqlx::query("SELECT set_config('app.current_tenant', $1, true)")
            .bind(tenant_id.to_string())
            .execute(&mut *tx)
            .await
            .map_err(|e| crate::ContractError::Internal(e.to_string()))?;
        let row: Option<(uuid::Uuid, uuid::Uuid, uuid::Uuid, uuid::Uuid, Option<String>)> =
            sqlx::query_as(
                "SELECT id, tenant_id, germplasm_id, attribute_id, value FROM germplasm_attribute_values WHERE id = $1",
            )
            .bind(id)
            .fetch_optional(&mut *tx)
            .await
            .map_err(|e| crate::ContractError::Internal(e.to_string()))?;
        tx.commit()
            .await
            .map_err(|e| crate::ContractError::Internal(e.to_string()))?;
        match row {
            Some((id, tenant_id, germplasm_id, attribute_id, value)) => {
                Ok(crate::GermplasmAttributeValue {
                    id,
                    tenant_id,
                    germplasm_id,
                    attribute_id,
                    value,
                })
            }
            None => Err(crate::ContractError::NotFound),
        }
    }
    async fn list(&self) -> crate::Result<Vec<crate::GermplasmAttributeValue>> {
        let rows: Vec<(uuid::Uuid, uuid::Uuid, uuid::Uuid, uuid::Uuid, Option<String>)> =
            sqlx::query_as(
                "SELECT id, tenant_id, germplasm_id, attribute_id, value FROM germplasm_attribute_values",
            )
            .fetch_all(&self.pool)
            .await
            .map_err(|e| crate::ContractError::Internal(e.to_string()))?;
        Ok(rows
            .into_iter()
            .map(|(id, tenant_id, germplasm_id, attribute_id, value)| {
                crate::GermplasmAttributeValue {
                    id,
                    tenant_id,
                    germplasm_id,
                    attribute_id,
                    value,
                }
            })
            .collect())
    }
    async fn list_paginated(
        &self,
        tenant_id: uuid::Uuid,
        limit: usize,
        offset: usize,
    ) -> crate::Result<Vec<crate::GermplasmAttributeValue>> {
        let mut tx = self
            .pool
            .begin()
            .await
            .map_err(|e| crate::ContractError::Internal(e.to_string()))?;
        sqlx::query("SELECT set_config('app.current_tenant', $1, true)")
            .bind(tenant_id.to_string())
            .execute(&mut *tx)
            .await
            .map_err(|e| crate::ContractError::Internal(e.to_string()))?;
        let rows: Vec<(uuid::Uuid, uuid::Uuid, uuid::Uuid, uuid::Uuid, Option<String>)> =
            sqlx::query_as(
                "SELECT id, tenant_id, germplasm_id, attribute_id, value FROM germplasm_attribute_values WHERE tenant_id = $1 ORDER BY id LIMIT $2 OFFSET $3",
            )
            .bind(tenant_id)
            .bind(limit as i64)
            .bind(offset as i64)
            .fetch_all(&mut *tx)
            .await
            .map_err(|e| crate::ContractError::Internal(e.to_string()))?;
        tx.commit()
            .await
            .map_err(|e| crate::ContractError::Internal(e.to_string()))?;
        Ok(rows
            .into_iter()
            .map(|(id, tenant_id, germplasm_id, attribute_id, value)| {
                crate::GermplasmAttributeValue {
                    id,
                    tenant_id,
                    germplasm_id,
                    attribute_id,
                    value,
                }
            })
            .collect())
    }
    async fn count(&self, tenant_id: uuid::Uuid) -> crate::Result<usize> {
        let mut tx = self
            .pool
            .begin()
            .await
            .map_err(|e| crate::ContractError::Internal(e.to_string()))?;
        sqlx::query("SELECT set_config('app.current_tenant', $1, true)")
            .bind(tenant_id.to_string())
            .execute(&mut *tx)
            .await
            .map_err(|e| crate::ContractError::Internal(e.to_string()))?;
        let row: (i64,) = sqlx::query_as("SELECT COUNT(*) FROM germplasm_attribute_values")
            .fetch_one(&mut *tx)
            .await
            .map_err(|e| crate::ContractError::Internal(e.to_string()))?;
        tx.commit()
            .await
            .map_err(|e| crate::ContractError::Internal(e.to_string()))?;
        Ok(row.0 as usize)
    }
}

/// PostgreSQL-backed store.
pub struct PgCrossingProjectStore {
    pool: sqlx::PgPool,
}
impl PgCrossingProjectStore {
    /// Create a new PostgreSQL store with the given connection pool.
    pub fn new(pool: sqlx::PgPool) -> Self {
        Self { pool }
    }
    /// Run database migrations for this store.
    pub async fn migrate(&self) -> crate::Result<()> {
        Ok(())
    }
}
#[async_trait::async_trait]
impl crate::CrossingProjectStore for PgCrossingProjectStore {
    async fn register(
        &self,
        tenant_id: uuid::Uuid,
        input: crate::RegisterCrossingProject,
    ) -> crate::Result<crate::CrossingProject> {
        if input.name.trim().is_empty() {
            return Err(crate::ContractError::Invalid("name required".into()));
        }
        let id = uuid::Uuid::now_v7();
        let mut tx = self
            .pool
            .begin()
            .await
            .map_err(|e| crate::ContractError::Internal(e.to_string()))?;
        sqlx::query("SELECT set_config('app.current_tenant', $1, true)")
            .bind(tenant_id.to_string())
            .execute(&mut *tx)
            .await
            .map_err(|e| crate::ContractError::Internal(e.to_string()))?;
        // Validate the program under the same organization as the crossing project.
        if let Some(pid) = input.program_id {
            let exists: (i64,) =
                sqlx::query_as("SELECT COUNT(*) FROM programs WHERE id = $1 AND tenant_id = $2")
                    .bind(pid)
                    .bind(tenant_id)
                    .fetch_one(&mut *tx)
                    .await
                    .map_err(|e| crate::ContractError::Internal(e.to_string()))?;
            if exists.0 == 0 {
                tx.rollback().await.ok();
                return Err(crate::ContractError::Invalid("program not found".into()));
            }
        }
        sqlx::query("INSERT INTO crossing_projects (id, tenant_id, name, program_id) VALUES ($1, $2, $3, $4)")
            .bind(id)
            .bind(tenant_id)
            .bind(&input.name)
            .bind(input.program_id)
            .execute(&mut *tx)
            .await
            .map_err(|e| crate::ContractError::Internal(e.to_string()))?;
        tx.commit()
            .await
            .map_err(|e| crate::ContractError::Internal(e.to_string()))?;
        Ok(crate::CrossingProject {
            id,
            tenant_id,
            name: input.name,
            program_id: input.program_id,
        })
    }
    async fn get(
        &self,
        tenant_id: uuid::Uuid,
        id: uuid::Uuid,
    ) -> crate::Result<crate::CrossingProject> {
        let mut tx = self
            .pool
            .begin()
            .await
            .map_err(|e| crate::ContractError::Internal(e.to_string()))?;
        sqlx::query("SELECT set_config('app.current_tenant', $1, true)")
            .bind(tenant_id.to_string())
            .execute(&mut *tx)
            .await
            .map_err(|e| crate::ContractError::Internal(e.to_string()))?;
        let row: Option<(uuid::Uuid, uuid::Uuid, String, Option<uuid::Uuid>)> = sqlx::query_as(
            "SELECT id, tenant_id, name, program_id FROM crossing_projects WHERE id = $1 AND tenant_id = $2",
        )
        .bind(id)
        .bind(tenant_id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(|e| crate::ContractError::Internal(e.to_string()))?;
        tx.commit()
            .await
            .map_err(|e| crate::ContractError::Internal(e.to_string()))?;
        match row {
            Some((id, tenant_id, name, program_id)) => Ok(crate::CrossingProject {
                id,
                tenant_id,
                name,
                program_id,
            }),
            None => Err(crate::ContractError::NotFound),
        }
    }
    async fn list(&self) -> crate::Result<Vec<crate::CrossingProject>> {
        let rows: Vec<(uuid::Uuid, uuid::Uuid, String, Option<uuid::Uuid>)> =
            sqlx::query_as("SELECT id, tenant_id, name, program_id FROM crossing_projects")
                .fetch_all(&self.pool)
                .await
                .map_err(|e| crate::ContractError::Internal(e.to_string()))?;
        Ok(rows
            .into_iter()
            .map(|(id, tenant_id, name, program_id)| crate::CrossingProject {
                id,
                tenant_id,
                name,
                program_id,
            })
            .collect())
    }
    async fn list_paginated(
        &self,
        tenant_id: uuid::Uuid,
        limit: usize,
        offset: usize,
    ) -> crate::Result<Vec<crate::CrossingProject>> {
        let mut tx = self
            .pool
            .begin()
            .await
            .map_err(|e| crate::ContractError::Internal(e.to_string()))?;
        sqlx::query("SELECT set_config('app.current_tenant', $1, true)")
            .bind(tenant_id.to_string())
            .execute(&mut *tx)
            .await
            .map_err(|e| crate::ContractError::Internal(e.to_string()))?;
        let rows: Vec<(uuid::Uuid, uuid::Uuid, String, Option<uuid::Uuid>)> = sqlx::query_as(
            "SELECT id, tenant_id, name, program_id FROM crossing_projects WHERE tenant_id = $1 ORDER BY id LIMIT $2 OFFSET $3",
        )
        .bind(tenant_id)
        .bind(limit as i64)
        .bind(offset as i64)
        .fetch_all(&mut *tx)
        .await
        .map_err(|e| crate::ContractError::Internal(e.to_string()))?;
        tx.commit()
            .await
            .map_err(|e| crate::ContractError::Internal(e.to_string()))?;
        Ok(rows
            .into_iter()
            .map(|(id, tenant_id, name, program_id)| crate::CrossingProject {
                id,
                tenant_id,
                name,
                program_id,
            })
            .collect())
    }
    async fn count(&self, tenant_id: uuid::Uuid) -> crate::Result<usize> {
        let mut tx = self
            .pool
            .begin()
            .await
            .map_err(|e| crate::ContractError::Internal(e.to_string()))?;
        sqlx::query("SELECT set_config('app.current_tenant', $1, true)")
            .bind(tenant_id.to_string())
            .execute(&mut *tx)
            .await
            .map_err(|e| crate::ContractError::Internal(e.to_string()))?;
        let row: (i64,) =
            sqlx::query_as("SELECT COUNT(*) FROM crossing_projects WHERE tenant_id = $1")
                .bind(tenant_id)
                .fetch_one(&mut *tx)
                .await
                .map_err(|e| crate::ContractError::Internal(e.to_string()))?;
        tx.commit()
            .await
            .map_err(|e| crate::ContractError::Internal(e.to_string()))?;
        Ok(row.0 as usize)
    }
}

/// PostgreSQL-backed store.
pub struct PgPlannedCrossStore {
    pool: sqlx::PgPool,
}
impl PgPlannedCrossStore {
    /// Create a new PostgreSQL store with the given connection pool.
    pub fn new(pool: sqlx::PgPool) -> Self {
        Self { pool }
    }
    /// Run database migrations for this store.
    pub async fn migrate(&self) -> crate::Result<()> {
        Ok(())
    }
}
#[async_trait::async_trait]
impl crate::PlannedCrossStore for PgPlannedCrossStore {
    async fn register(
        &self,
        tenant_id: uuid::Uuid,
        input: crate::RegisterPlannedCross,
    ) -> crate::Result<crate::PlannedCross> {
        let id = uuid::Uuid::now_v7();
        let mut tx = self
            .pool
            .begin()
            .await
            .map_err(|e| crate::ContractError::Internal(e.to_string()))?;
        sqlx::query("SELECT set_config('app.current_tenant', $1, true)")
            .bind(tenant_id.to_string())
            .execute(&mut *tx)
            .await
            .map_err(|e| crate::ContractError::Internal(e.to_string()))?;
        // Validate optional CrossingProject reference belongs to tenant.
        if let Some(pid) = input.crossing_project_id {
            let exists: (i64,) = sqlx::query_as(
                "SELECT COUNT(*) FROM crossing_projects WHERE id = $1 AND tenant_id = $2",
            )
            .bind(pid)
            .bind(tenant_id)
            .fetch_one(&mut *tx)
            .await
            .map_err(|e| crate::ContractError::Internal(e.to_string()))?;
            if exists.0 == 0 {
                tx.rollback().await.ok();
                return Err(crate::ContractError::Invalid(
                    "crossing project not found for tenant".into(),
                ));
            }
        }
        // Validate optional parent accession references belong to tenant.
        for pid in [input.parent1_id, input.parent2_id].into_iter().flatten() {
            let exists: (i64,) =
                sqlx::query_as("SELECT COUNT(*) FROM accessions WHERE id = $1 AND tenant_id = $2")
                    .bind(pid)
                    .bind(tenant_id)
                    .fetch_one(&mut *tx)
                    .await
                    .map_err(|e| crate::ContractError::Internal(e.to_string()))?;
            if exists.0 == 0 {
                tx.rollback().await.ok();
                return Err(crate::ContractError::Invalid(
                    "parent accession not found for tenant".into(),
                ));
            }
        }
        sqlx::query(
            "INSERT INTO planned_crosses (id, tenant_id, crossing_project_id, parent1_id, parent2_id) VALUES ($1, $2, $3, $4, $5)",
        )
        .bind(id)
        .bind(tenant_id)
        .bind(input.crossing_project_id)
        .bind(input.parent1_id)
        .bind(input.parent2_id)
        .execute(&mut *tx)
        .await
        .map_err(|e| crate::ContractError::Internal(e.to_string()))?;
        tx.commit()
            .await
            .map_err(|e| crate::ContractError::Internal(e.to_string()))?;
        Ok(crate::PlannedCross {
            id,
            tenant_id,
            crossing_project_id: input.crossing_project_id,
            parent1_id: input.parent1_id,
            parent2_id: input.parent2_id,
        })
    }
    async fn get(
        &self,
        tenant_id: uuid::Uuid,
        id: uuid::Uuid,
    ) -> crate::Result<crate::PlannedCross> {
        let mut tx = self
            .pool
            .begin()
            .await
            .map_err(|e| crate::ContractError::Internal(e.to_string()))?;
        sqlx::query("SELECT set_config('app.current_tenant', $1, true)")
            .bind(tenant_id.to_string())
            .execute(&mut *tx)
            .await
            .map_err(|e| crate::ContractError::Internal(e.to_string()))?;
        let row: Option<(
            uuid::Uuid,
            uuid::Uuid,
            Option<uuid::Uuid>,
            Option<uuid::Uuid>,
            Option<uuid::Uuid>,
        )> = sqlx::query_as(
            "SELECT id, tenant_id, crossing_project_id, parent1_id, parent2_id FROM planned_crosses WHERE id = $1 AND tenant_id = $2",
        )
        .bind(id)
        .bind(tenant_id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(|e| crate::ContractError::Internal(e.to_string()))?;
        tx.commit()
            .await
            .map_err(|e| crate::ContractError::Internal(e.to_string()))?;
        match row {
            Some((id, tenant_id, crossing_project_id, parent1_id, parent2_id)) => {
                Ok(crate::PlannedCross {
                    id,
                    tenant_id,
                    crossing_project_id,
                    parent1_id,
                    parent2_id,
                })
            }
            None => Err(crate::ContractError::NotFound),
        }
    }
    async fn list(&self) -> crate::Result<Vec<crate::PlannedCross>> {
        let rows: Vec<(
            uuid::Uuid,
            uuid::Uuid,
            Option<uuid::Uuid>,
            Option<uuid::Uuid>,
            Option<uuid::Uuid>,
        )> = sqlx::query_as(
            "SELECT id, tenant_id, crossing_project_id, parent1_id, parent2_id FROM planned_crosses",
        )
        .fetch_all(&self.pool)
        .await
        .map_err(|e| crate::ContractError::Internal(e.to_string()))?;
        Ok(rows
            .into_iter()
            .map(
                |(id, tenant_id, crossing_project_id, parent1_id, parent2_id)| {
                    crate::PlannedCross {
                        id,
                        tenant_id,
                        crossing_project_id,
                        parent1_id,
                        parent2_id,
                    }
                },
            )
            .collect())
    }
    async fn list_paginated(
        &self,
        tenant_id: uuid::Uuid,
        limit: usize,
        offset: usize,
    ) -> crate::Result<Vec<crate::PlannedCross>> {
        let mut tx = self
            .pool
            .begin()
            .await
            .map_err(|e| crate::ContractError::Internal(e.to_string()))?;
        sqlx::query("SELECT set_config('app.current_tenant', $1, true)")
            .bind(tenant_id.to_string())
            .execute(&mut *tx)
            .await
            .map_err(|e| crate::ContractError::Internal(e.to_string()))?;
        let rows: Vec<(
            uuid::Uuid,
            uuid::Uuid,
            Option<uuid::Uuid>,
            Option<uuid::Uuid>,
            Option<uuid::Uuid>,
        )> = sqlx::query_as(
            "SELECT id, tenant_id, crossing_project_id, parent1_id, parent2_id FROM planned_crosses WHERE tenant_id = $1 ORDER BY id LIMIT $2 OFFSET $3",
        )
        .bind(tenant_id)
        .bind(limit as i64)
        .bind(offset as i64)
        .fetch_all(&mut *tx)
        .await
        .map_err(|e| crate::ContractError::Internal(e.to_string()))?;
        tx.commit()
            .await
            .map_err(|e| crate::ContractError::Internal(e.to_string()))?;
        Ok(rows
            .into_iter()
            .map(
                |(id, tenant_id, crossing_project_id, parent1_id, parent2_id)| {
                    crate::PlannedCross {
                        id,
                        tenant_id,
                        crossing_project_id,
                        parent1_id,
                        parent2_id,
                    }
                },
            )
            .collect())
    }
    async fn count(&self, tenant_id: uuid::Uuid) -> crate::Result<usize> {
        let mut tx = self
            .pool
            .begin()
            .await
            .map_err(|e| crate::ContractError::Internal(e.to_string()))?;
        sqlx::query("SELECT set_config('app.current_tenant', $1, true)")
            .bind(tenant_id.to_string())
            .execute(&mut *tx)
            .await
            .map_err(|e| crate::ContractError::Internal(e.to_string()))?;
        let row: (i64,) =
            sqlx::query_as("SELECT COUNT(*) FROM planned_crosses WHERE tenant_id = $1")
                .bind(tenant_id)
                .fetch_one(&mut *tx)
                .await
                .map_err(|e| crate::ContractError::Internal(e.to_string()))?;
        tx.commit()
            .await
            .map_err(|e| crate::ContractError::Internal(e.to_string()))?;
        Ok(row.0 as usize)
    }
}

/// PostgreSQL-backed store.
pub struct PgSeedLotStore {
    pool: sqlx::PgPool,
}
impl PgSeedLotStore {
    /// Create a new PostgreSQL store with the given connection pool.
    pub fn new(pool: sqlx::PgPool) -> Self {
        Self { pool }
    }
    /// Run database migrations for this store.
    pub async fn migrate(&self) -> crate::Result<()> {
        sqlx::raw_sql(r#"CREATE TABLE IF NOT EXISTS seed_lots (
    id UUID PRIMARY KEY,
    tenant_id UUID NOT NULL,
    lot_number TEXT NOT NULL,
    accession_id UUID,
    quantity BIGINT NOT NULL
);
ALTER TABLE seed_lots ADD COLUMN IF NOT EXISTS tenant_id UUID;
DO $$ BEGIN
  IF EXISTS (SELECT 1 FROM seed_lots WHERE tenant_id IS NULL) THEN
    RAISE EXCEPTION 'seed_lots contains records without tenant ownership; explicit remediation required before migration can continue';
  END IF;
END $$;
ALTER TABLE seed_lots ALTER COLUMN tenant_id SET NOT NULL;
CREATE INDEX IF NOT EXISTS seed_lots_tenant_id_idx ON seed_lots (tenant_id);
ALTER TABLE seed_lots ENABLE ROW LEVEL SECURITY;
ALTER TABLE seed_lots FORCE ROW LEVEL SECURITY;
DO $$ BEGIN
  IF NOT EXISTS (SELECT 1 FROM pg_policies WHERE schemaname = current_schema() AND tablename='seed_lots' AND policyname='tenant_isolation') THEN
    CREATE POLICY tenant_isolation ON seed_lots
      USING (tenant_id = NULLIF(current_setting('app.current_tenant', true), '')::uuid);
  END IF;
END $$;"#).execute(&self.pool).await.map_err(|e| crate::ContractError::Internal(e.to_string()))?;
        Ok(())
    }
}
#[async_trait::async_trait]
impl crate::SeedLotStore for PgSeedLotStore {
    async fn register(
        &self,
        tenant_id: uuid::Uuid,
        input: crate::RegisterSeedLot,
    ) -> crate::Result<crate::SeedLot> {
        if input.lot_number.trim().is_empty() {
            return Err(crate::ContractError::Invalid("lot_number required".into()));
        }
        let id = uuid::Uuid::now_v7();
        let mut tx = self
            .pool
            .begin()
            .await
            .map_err(|e| crate::ContractError::Internal(e.to_string()))?;
        sqlx::query("SELECT set_config('app.current_tenant', $1, true)")
            .bind(tenant_id.to_string())
            .execute(&mut *tx)
            .await
            .map_err(|e| crate::ContractError::Internal(e.to_string()))?;
        // Validate optional accession reference belongs to tenant.
        if let Some(aid) = input.accession_id {
            let exists: (i64,) =
                sqlx::query_as("SELECT COUNT(*) FROM accessions WHERE id = $1 AND tenant_id = $2")
                    .bind(aid)
                    .bind(tenant_id)
                    .fetch_one(&mut *tx)
                    .await
                    .map_err(|e| crate::ContractError::Internal(e.to_string()))?;
            if exists.0 == 0 {
                tx.rollback().await.ok();
                return Err(crate::ContractError::Invalid(
                    "accession not found for tenant".into(),
                ));
            }
        }
        sqlx::query("INSERT INTO seed_lots (id, tenant_id, lot_number, accession_id, quantity) VALUES ($1, $2, $3, $4, $5)").bind(id).bind(tenant_id).bind(&input.lot_number).bind(input.accession_id).bind(input.quantity).execute(&mut *tx).await.map_err(|e| crate::ContractError::Internal(e.to_string()))?;
        tx.commit()
            .await
            .map_err(|e| crate::ContractError::Internal(e.to_string()))?;
        Ok(crate::SeedLot {
            id,
            tenant_id,
            lot_number: input.lot_number,
            accession_id: input.accession_id,
            quantity: input.quantity,
        })
    }
    async fn get(&self, tenant_id: uuid::Uuid, id: uuid::Uuid) -> crate::Result<crate::SeedLot> {
        let mut tx = self
            .pool
            .begin()
            .await
            .map_err(|e| crate::ContractError::Internal(e.to_string()))?;
        sqlx::query("SELECT set_config('app.current_tenant', $1, true)")
            .bind(tenant_id.to_string())
            .execute(&mut *tx)
            .await
            .map_err(|e| crate::ContractError::Internal(e.to_string()))?;
        let row: Option<(uuid::Uuid, uuid::Uuid, String, Option<uuid::Uuid>, i64)> = sqlx::query_as("SELECT id, tenant_id, lot_number, accession_id, quantity FROM seed_lots WHERE id = $1").bind(id).fetch_optional(&mut *tx).await.map_err(|e| crate::ContractError::Internal(e.to_string()))?;
        tx.commit()
            .await
            .map_err(|e| crate::ContractError::Internal(e.to_string()))?;
        match row {
            Some((id, tenant_id, lot_number, accession_id, quantity)) => Ok(crate::SeedLot {
                id,
                tenant_id,
                lot_number,
                accession_id,
                quantity,
            }),
            None => Err(crate::ContractError::NotFound),
        }
    }
    async fn list(&self) -> crate::Result<Vec<crate::SeedLot>> {
        let rows: Vec<(uuid::Uuid, uuid::Uuid, String, Option<uuid::Uuid>, i64)> = sqlx::query_as(
            "SELECT id, tenant_id, lot_number, accession_id, quantity FROM seed_lots",
        )
        .fetch_all(&self.pool)
        .await
        .map_err(|e| crate::ContractError::Internal(e.to_string()))?;
        Ok(rows
            .into_iter()
            .map(
                |(id, tenant_id, lot_number, accession_id, quantity)| crate::SeedLot {
                    id,
                    tenant_id,
                    lot_number,
                    accession_id,
                    quantity,
                },
            )
            .collect())
    }
    async fn list_paginated(
        &self,
        tenant_id: uuid::Uuid,
        limit: usize,
        offset: usize,
    ) -> crate::Result<Vec<crate::SeedLot>> {
        let mut tx = self
            .pool
            .begin()
            .await
            .map_err(|e| crate::ContractError::Internal(e.to_string()))?;
        sqlx::query("SELECT set_config('app.current_tenant', $1, true)")
            .bind(tenant_id.to_string())
            .execute(&mut *tx)
            .await
            .map_err(|e| crate::ContractError::Internal(e.to_string()))?;
        let rows: Vec<(uuid::Uuid, uuid::Uuid, String, Option<uuid::Uuid>, i64)> = sqlx::query_as("SELECT id, tenant_id, lot_number, accession_id, quantity FROM seed_lots ORDER BY id LIMIT $1 OFFSET $2").bind(limit as i64).bind(offset as i64).fetch_all(&mut *tx).await.map_err(|e| crate::ContractError::Internal(e.to_string()))?;
        tx.commit()
            .await
            .map_err(|e| crate::ContractError::Internal(e.to_string()))?;
        Ok(rows
            .into_iter()
            .map(
                |(id, tenant_id, lot_number, accession_id, quantity)| crate::SeedLot {
                    id,
                    tenant_id,
                    lot_number,
                    accession_id,
                    quantity,
                },
            )
            .collect())
    }
    async fn count(&self, tenant_id: uuid::Uuid) -> crate::Result<usize> {
        let mut tx = self
            .pool
            .begin()
            .await
            .map_err(|e| crate::ContractError::Internal(e.to_string()))?;
        sqlx::query("SELECT set_config('app.current_tenant', $1, true)")
            .bind(tenant_id.to_string())
            .execute(&mut *tx)
            .await
            .map_err(|e| crate::ContractError::Internal(e.to_string()))?;
        let row: (i64,) = sqlx::query_as("SELECT COUNT(*) FROM seed_lots")
            .fetch_one(&mut *tx)
            .await
            .map_err(|e| crate::ContractError::Internal(e.to_string()))?;
        tx.commit()
            .await
            .map_err(|e| crate::ContractError::Internal(e.to_string()))?;
        Ok(row.0 as usize)
    }
}

/// PostgreSQL-backed collection store.
pub struct PgGermplasmCollectionStore {
    pool: PgPool,
}
impl PgGermplasmCollectionStore {
    /// Use the supplied pool to read and write collections.
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }
    /// Return success without DDL. Germplasm owns the collection schema.
    pub async fn migrate(&self) -> Result<()> {
        Ok(())
    }
}
#[async_trait]
impl GermplasmCollectionStore for PgGermplasmCollectionStore {
    async fn register(
        &self,
        tenant_id: Uuid,
        input: RegisterGermplasmCollection,
    ) -> Result<GermplasmCollection> {
        if input.name.trim().is_empty() || input.collection_code.trim().is_empty() {
            return Err(ContractError::Invalid(
                "name and collection_code required".into(),
            ));
        }
        let id = Uuid::now_v7();
        let mut tx = self
            .pool
            .begin()
            .await
            .map_err(|e| ContractError::Internal(e.to_string()))?;
        sqlx::query("SELECT set_config('app.current_tenant', $1, true)")
            .bind(tenant_id.to_string())
            .execute(&mut *tx)
            .await
            .map_err(|e| ContractError::Internal(e.to_string()))?;
        sqlx::query("INSERT INTO germplasm_collections (id, tenant_id, collection_code, name, description, status) VALUES ($1,$2,$3,$4,$5,'active')")
            .bind(id).bind(tenant_id).bind(&input.collection_code).bind(&input.name).bind(&input.description)
            .execute(&mut *tx).await.map_err(|e| ContractError::Internal(e.to_string()))?;
        tx.commit()
            .await
            .map_err(|e| ContractError::Internal(e.to_string()))?;
        Ok(GermplasmCollection {
            id,
            tenant_id,
            collection_code: input.collection_code,
            name: input.name,
            description: input.description,
            status: "active".into(),
        })
    }
    async fn get(&self, tenant_id: Uuid, id: Uuid) -> Result<GermplasmCollection> {
        let mut tx = self
            .pool
            .begin()
            .await
            .map_err(|e| ContractError::Internal(e.to_string()))?;
        sqlx::query("SELECT set_config('app.current_tenant', $1, true)")
            .bind(tenant_id.to_string())
            .execute(&mut *tx)
            .await
            .map_err(|e| ContractError::Internal(e.to_string()))?;
        let row: Option<(Uuid, Uuid, String, String, Option<String>, String)> = sqlx::query_as(
            "SELECT id, tenant_id, collection_code, name, description, status FROM germplasm_collections WHERE id=$1 AND tenant_id=$2"
        ).bind(id).bind(tenant_id).fetch_optional(&mut *tx).await.map_err(|e| ContractError::Internal(e.to_string()))?;
        tx.commit()
            .await
            .map_err(|e| ContractError::Internal(e.to_string()))?;
        match row {
            Some((id, tenant_id, collection_code, name, description, status)) => {
                Ok(GermplasmCollection {
                    id,
                    tenant_id,
                    collection_code,
                    name,
                    description,
                    status,
                })
            }
            None => Err(ContractError::NotFound),
        }
    }
    async fn list(&self) -> Result<Vec<GermplasmCollection>> {
        let rows: Vec<(Uuid, Uuid, String, String, Option<String>, String)> = sqlx::query_as(
            "SELECT id, tenant_id, collection_code, name, description, status FROM germplasm_collections"
        ).fetch_all(&self.pool).await.map_err(|e| ContractError::Internal(e.to_string()))?;
        Ok(rows
            .into_iter()
            .map(
                |(id, tenant_id, collection_code, name, description, status)| GermplasmCollection {
                    id,
                    tenant_id,
                    collection_code,
                    name,
                    description,
                    status,
                },
            )
            .collect())
    }
    async fn list_by_tenant(&self, tenant_id: Uuid) -> Result<Vec<GermplasmCollection>> {
        let mut tx = self
            .pool
            .begin()
            .await
            .map_err(|e| ContractError::Internal(e.to_string()))?;
        sqlx::query("SELECT set_config('app.current_tenant', $1, true)")
            .bind(tenant_id.to_string())
            .execute(&mut *tx)
            .await
            .map_err(|e| ContractError::Internal(e.to_string()))?;
        let rows: Vec<(Uuid, Uuid, String, String, Option<String>, String)> = sqlx::query_as(
            "SELECT id, tenant_id, collection_code, name, description, status FROM germplasm_collections WHERE tenant_id=$1"
        ).bind(tenant_id).fetch_all(&mut *tx).await.map_err(|e| ContractError::Internal(e.to_string()))?;
        tx.commit()
            .await
            .map_err(|e| ContractError::Internal(e.to_string()))?;
        Ok(rows
            .into_iter()
            .map(
                |(id, tenant_id, collection_code, name, description, status)| GermplasmCollection {
                    id,
                    tenant_id,
                    collection_code,
                    name,
                    description,
                    status,
                },
            )
            .collect())
    }
    async fn list_paginated(
        &self,
        tenant_id: Uuid,
        limit: usize,
        offset: usize,
    ) -> Result<Vec<GermplasmCollection>> {
        let mut tx = self
            .pool
            .begin()
            .await
            .map_err(|e| ContractError::Internal(e.to_string()))?;
        sqlx::query("SELECT set_config('app.current_tenant', $1, true)")
            .bind(tenant_id.to_string())
            .execute(&mut *tx)
            .await
            .map_err(|e| ContractError::Internal(e.to_string()))?;
        let rows: Vec<(Uuid, Uuid, String, String, Option<String>, String)> = sqlx::query_as(
            "SELECT id, tenant_id, collection_code, name, description, status FROM germplasm_collections WHERE tenant_id=$1 ORDER BY id LIMIT $2 OFFSET $3"
        ).bind(tenant_id).bind(limit as i64).bind(offset as i64).fetch_all(&mut *tx).await.map_err(|e| ContractError::Internal(e.to_string()))?;
        tx.commit()
            .await
            .map_err(|e| ContractError::Internal(e.to_string()))?;
        Ok(rows
            .into_iter()
            .map(
                |(id, tenant_id, collection_code, name, description, status)| GermplasmCollection {
                    id,
                    tenant_id,
                    collection_code,
                    name,
                    description,
                    status,
                },
            )
            .collect())
    }
    async fn count(&self, tenant_id: Uuid) -> Result<usize> {
        let mut tx = self
            .pool
            .begin()
            .await
            .map_err(|e| ContractError::Internal(e.to_string()))?;
        sqlx::query("SELECT set_config('app.current_tenant', $1, true)")
            .bind(tenant_id.to_string())
            .execute(&mut *tx)
            .await
            .map_err(|e| ContractError::Internal(e.to_string()))?;
        let row: (i64,) =
            sqlx::query_as("SELECT COUNT(*) FROM germplasm_collections WHERE tenant_id=$1")
                .bind(tenant_id)
                .fetch_one(&mut *tx)
                .await
                .map_err(|e| ContractError::Internal(e.to_string()))?;
        tx.commit()
            .await
            .map_err(|e| ContractError::Internal(e.to_string()))?;
        Ok(row.0 as usize)
    }
    async fn archive(&self, tenant_id: Uuid, id: Uuid) -> Result<GermplasmCollection> {
        let mut tx = self
            .pool
            .begin()
            .await
            .map_err(|e| ContractError::Internal(e.to_string()))?;
        sqlx::query("SELECT set_config('app.current_tenant', $1, true)")
            .bind(tenant_id.to_string())
            .execute(&mut *tx)
            .await
            .map_err(|e| ContractError::Internal(e.to_string()))?;
        sqlx::query(
            "UPDATE germplasm_collections SET status='archived' WHERE id=$1 AND tenant_id=$2",
        )
        .bind(id)
        .bind(tenant_id)
        .execute(&mut *tx)
        .await
        .map_err(|e| ContractError::Internal(e.to_string()))?;
        tx.commit()
            .await
            .map_err(|e| ContractError::Internal(e.to_string()))?;
        self.get(tenant_id, id).await
    }
    async fn restore(&self, tenant_id: Uuid, id: Uuid) -> Result<GermplasmCollection> {
        let mut tx = self
            .pool
            .begin()
            .await
            .map_err(|e| ContractError::Internal(e.to_string()))?;
        sqlx::query("SELECT set_config('app.current_tenant', $1, true)")
            .bind(tenant_id.to_string())
            .execute(&mut *tx)
            .await
            .map_err(|e| ContractError::Internal(e.to_string()))?;
        sqlx::query(
            "UPDATE germplasm_collections SET status='active' WHERE id=$1 AND tenant_id=$2",
        )
        .bind(id)
        .bind(tenant_id)
        .execute(&mut *tx)
        .await
        .map_err(|e| ContractError::Internal(e.to_string()))?;
        tx.commit()
            .await
            .map_err(|e| ContractError::Internal(e.to_string()))?;
        self.get(tenant_id, id).await
    }
    async fn add_member(
        &self,
        tenant_id: Uuid,
        collection_id: Uuid,
        accession_id: Uuid,
    ) -> Result<()> {
        let mut tx = self
            .pool
            .begin()
            .await
            .map_err(|e| ContractError::Internal(e.to_string()))?;
        sqlx::query("SELECT set_config('app.current_tenant', $1, true)")
            .bind(tenant_id.to_string())
            .execute(&mut *tx)
            .await
            .map_err(|e| ContractError::Internal(e.to_string()))?;
        // validate accession
        let exists: (i64,) =
            sqlx::query_as("SELECT COUNT(*) FROM accessions WHERE id=$1 AND tenant_id=$2")
                .bind(accession_id)
                .bind(tenant_id)
                .fetch_one(&mut *tx)
                .await
                .map_err(|e| ContractError::Internal(e.to_string()))?;
        if exists.0 == 0 {
            tx.rollback().await.ok();
            return Err(ContractError::Invalid(
                "accession not found for tenant".into(),
            ));
        }
        sqlx::query("INSERT INTO germplasm_collection_members (collection_id, accession_id, tenant_id) VALUES ($1,$2,$3) ON CONFLICT (collection_id, accession_id) DO NOTHING")
            .bind(collection_id).bind(accession_id).bind(tenant_id)
            .execute(&mut *tx).await.map_err(|e| ContractError::Internal(e.to_string()))?;
        tx.commit()
            .await
            .map_err(|e| ContractError::Internal(e.to_string()))?;
        Ok(())
    }
    async fn remove_member(
        &self,
        tenant_id: Uuid,
        collection_id: Uuid,
        accession_id: Uuid,
    ) -> Result<()> {
        let mut tx = self
            .pool
            .begin()
            .await
            .map_err(|e| ContractError::Internal(e.to_string()))?;
        sqlx::query("SELECT set_config('app.current_tenant', $1, true)")
            .bind(tenant_id.to_string())
            .execute(&mut *tx)
            .await
            .map_err(|e| ContractError::Internal(e.to_string()))?;
        sqlx::query("DELETE FROM germplasm_collection_members WHERE collection_id=$1 AND accession_id=$2 AND tenant_id=$3")
            .bind(collection_id).bind(accession_id).bind(tenant_id)
            .execute(&mut *tx).await.map_err(|e| ContractError::Internal(e.to_string()))?;
        tx.commit()
            .await
            .map_err(|e| ContractError::Internal(e.to_string()))?;
        Ok(())
    }
    async fn list_members(&self, tenant_id: Uuid, collection_id: Uuid) -> Result<Vec<Uuid>> {
        let mut tx = self
            .pool
            .begin()
            .await
            .map_err(|e| ContractError::Internal(e.to_string()))?;
        sqlx::query("SELECT set_config('app.current_tenant', $1, true)")
            .bind(tenant_id.to_string())
            .execute(&mut *tx)
            .await
            .map_err(|e| ContractError::Internal(e.to_string()))?;
        let rows: Vec<(Uuid,)> = sqlx::query_as("SELECT accession_id FROM germplasm_collection_members WHERE collection_id=$1 AND tenant_id=$2")
            .bind(collection_id).bind(tenant_id).fetch_all(&mut *tx).await.map_err(|e| ContractError::Internal(e.to_string()))?;
        tx.commit()
            .await
            .map_err(|e| ContractError::Internal(e.to_string()))?;
        Ok(rows.into_iter().map(|(a,)| a).collect())
    }
}
