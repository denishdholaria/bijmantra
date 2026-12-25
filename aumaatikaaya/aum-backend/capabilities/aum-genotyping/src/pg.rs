use async_trait::async_trait;
use aum_contracts::{
    AssignPlateWell, ContractError, CorrectPlateWell, PlateRegistrar, PlateWellAssignment,
    PlateWellCorrection, PlateWellHistory, RegisterSample, Result, Sample, SampleStore,
};
use sqlx::PgPool;
use uuid::Uuid;

macro_rules! visible_reference_set {
    () => {
        "(rs.ownership_scope='platform' OR rs.owner_tenant_id=$1
          OR EXISTS (SELECT 1 FROM reference_set_shares share
                     WHERE share.reference_set_id=rs.id AND share.recipient_tenant_id=$1 AND share.status='active'))"
    };
}

mod genotype_exchange;
mod mapped_coordinates;
mod reference_catalog;
pub use genotype_exchange::PgGenotypeExchange;
pub(crate) use genotype_exchange::{AxisPage, MatrixFilter, RecordFilter};
pub use reference_catalog::PgReferenceCatalog;
pub(crate) use reference_catalog::ReferenceFilter;

macro_rules! current_well_source {
    () => {
        " FROM plate_well_assignments AS original
          LEFT JOIN LATERAL (
             SELECT revision, sample_id, accession_id, assigned_by, assigned_at
             FROM plate_well_corrections
             WHERE tenant_id=original.tenant_id AND plate_id=original.plate_id AND well=original.well
             ORDER BY revision DESC LIMIT 1
          ) AS latest ON true "
    };
}

mod plate_manifest;
mod plate_map;
mod samples;

/// PostgreSQL-backed store.
pub struct PgSampleStore {
    pool: PgPool,
}
impl PgSampleStore {
    /// Create a new PostgreSQL store with the given connection pool.
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }
    /// Run database migrations for this store.
    pub async fn migrate(&self) -> Result<()> {
        let sql = r#"CREATE TABLE IF NOT EXISTS samples (id UUID PRIMARY KEY, name TEXT NOT NULL, germplasm_id UUID, tenant_id UUID);
ALTER TABLE samples ADD COLUMN IF NOT EXISTS tenant_id UUID;
DO $$ BEGIN
  IF EXISTS (SELECT 1 FROM samples WHERE tenant_id IS NULL) THEN
    RAISE EXCEPTION 'samples contains records without tenant ownership; explicit remediation required before migration can continue';
  END IF;
END $$;
ALTER TABLE samples ALTER COLUMN tenant_id SET NOT NULL;
CREATE INDEX IF NOT EXISTS samples_tenant_id_idx ON samples (tenant_id);
ALTER TABLE samples ENABLE ROW LEVEL SECURITY;
ALTER TABLE samples FORCE ROW LEVEL SECURITY;
DO $$ BEGIN
  IF NOT EXISTS (SELECT 1 FROM pg_policies WHERE schemaname = current_schema() AND tablename='samples' AND policyname='tenant_isolation') THEN
    CREATE POLICY tenant_isolation ON samples
      USING (tenant_id = NULLIF(current_setting('app.current_tenant', true), '')::uuid)
      WITH CHECK (tenant_id = NULLIF(current_setting('app.current_tenant', true), '')::uuid);
  END IF;
END $$;
-- Sample -> Accession referential integrity (conditional on accessions table).
DO $$ BEGIN
  IF EXISTS (SELECT 1 FROM information_schema.tables WHERE table_schema = current_schema() AND table_name = 'accessions') THEN
    IF EXISTS (SELECT 1 FROM samples s WHERE s.germplasm_id IS NOT NULL AND NOT EXISTS (SELECT 1 FROM accessions a WHERE a.tenant_id = s.tenant_id AND a.id = s.germplasm_id)) THEN
      RAISE EXCEPTION 'samples.germplasm_id references missing or cross-tenant accessions; explicit remediation required before migration can continue';
    END IF;
    IF NOT EXISTS (SELECT 1 FROM pg_constraint c JOIN pg_namespace n ON n.oid = c.connamespace WHERE n.nspname = current_schema() AND c.conname = 'samples_tenant_germplasm_fk') THEN
      ALTER TABLE samples ADD CONSTRAINT samples_tenant_germplasm_fk FOREIGN KEY (tenant_id, germplasm_id) REFERENCES accessions (tenant_id, id) ON DELETE RESTRICT;
    END IF;
  END IF;
END $$;
CREATE TABLE IF NOT EXISTS variant_sets (id UUID PRIMARY KEY, tenant_id UUID NOT NULL, name TEXT NOT NULL, reference_set_id UUID);
CREATE TABLE IF NOT EXISTS call_sets (id UUID PRIMARY KEY, tenant_id UUID NOT NULL, name TEXT NOT NULL, variant_set_id UUID);
CREATE TABLE IF NOT EXISTS variants (id UUID PRIMARY KEY, tenant_id UUID NOT NULL, name TEXT NOT NULL, variant_set_id UUID);
CREATE TABLE IF NOT EXISTS calls (id UUID PRIMARY KEY, tenant_id UUID NOT NULL, call_set_id UUID, variant_id UUID, genotype TEXT);
-- tenant_id columns for legacy tables
ALTER TABLE variant_sets ADD COLUMN IF NOT EXISTS tenant_id UUID;
ALTER TABLE call_sets ADD COLUMN IF NOT EXISTS tenant_id UUID;
ALTER TABLE variants ADD COLUMN IF NOT EXISTS tenant_id UUID;
ALTER TABLE calls ADD COLUMN IF NOT EXISTS tenant_id UUID;
-- fail-closed NULL tenant checks
DO $$ BEGIN
  IF EXISTS (SELECT 1 FROM variant_sets WHERE tenant_id IS NULL) THEN RAISE EXCEPTION 'variant_sets contains records without tenant ownership; explicit remediation required'; END IF;
  IF EXISTS (SELECT 1 FROM call_sets WHERE tenant_id IS NULL) THEN RAISE EXCEPTION 'call_sets contains records without tenant ownership; explicit remediation required'; END IF;
  IF EXISTS (SELECT 1 FROM variants WHERE tenant_id IS NULL) THEN RAISE EXCEPTION 'variants contains records without tenant ownership; explicit remediation required'; END IF;
  IF EXISTS (SELECT 1 FROM calls WHERE tenant_id IS NULL) THEN RAISE EXCEPTION 'calls contains records without tenant ownership; explicit remediation required'; END IF;
END $$;
ALTER TABLE variant_sets ALTER COLUMN tenant_id SET NOT NULL;
ALTER TABLE call_sets ALTER COLUMN tenant_id SET NOT NULL;
ALTER TABLE variants ALTER COLUMN tenant_id SET NOT NULL;
ALTER TABLE calls ALTER COLUMN tenant_id SET NOT NULL;
-- indexes
CREATE INDEX IF NOT EXISTS variant_sets_tenant_id_idx ON variant_sets (tenant_id);
CREATE INDEX IF NOT EXISTS call_sets_tenant_id_idx ON call_sets (tenant_id);
CREATE INDEX IF NOT EXISTS variants_tenant_id_idx ON variants (tenant_id);
CREATE INDEX IF NOT EXISTS calls_tenant_id_idx ON calls (tenant_id);
-- RLS
ALTER TABLE variant_sets ENABLE ROW LEVEL SECURITY;
ALTER TABLE variant_sets FORCE ROW LEVEL SECURITY;
ALTER TABLE call_sets ENABLE ROW LEVEL SECURITY;
ALTER TABLE call_sets FORCE ROW LEVEL SECURITY;
ALTER TABLE variants ENABLE ROW LEVEL SECURITY;
ALTER TABLE variants FORCE ROW LEVEL SECURITY;
ALTER TABLE calls ENABLE ROW LEVEL SECURITY;
ALTER TABLE calls FORCE ROW LEVEL SECURITY;
DO $$ BEGIN
  IF NOT EXISTS (SELECT 1 FROM pg_policies WHERE schemaname = current_schema() AND tablename='variant_sets' AND policyname='tenant_isolation') THEN
    CREATE POLICY tenant_isolation ON variant_sets USING (tenant_id = NULLIF(current_setting('app.current_tenant', true), '')::uuid) WITH CHECK (tenant_id = NULLIF(current_setting('app.current_tenant', true), '')::uuid);
  END IF;
  IF NOT EXISTS (SELECT 1 FROM pg_policies WHERE schemaname = current_schema() AND tablename='call_sets' AND policyname='tenant_isolation') THEN
    CREATE POLICY tenant_isolation ON call_sets USING (tenant_id = NULLIF(current_setting('app.current_tenant', true), '')::uuid) WITH CHECK (tenant_id = NULLIF(current_setting('app.current_tenant', true), '')::uuid);
  END IF;
  IF NOT EXISTS (SELECT 1 FROM pg_policies WHERE schemaname = current_schema() AND tablename='variants' AND policyname='tenant_isolation') THEN
    CREATE POLICY tenant_isolation ON variants USING (tenant_id = NULLIF(current_setting('app.current_tenant', true), '')::uuid) WITH CHECK (tenant_id = NULLIF(current_setting('app.current_tenant', true), '')::uuid);
  END IF;
  IF NOT EXISTS (SELECT 1 FROM pg_policies WHERE schemaname = current_schema() AND tablename='calls' AND policyname='tenant_isolation') THEN
    CREATE POLICY tenant_isolation ON calls USING (tenant_id = NULLIF(current_setting('app.current_tenant', true), '')::uuid) WITH CHECK (tenant_id = NULLIF(current_setting('app.current_tenant', true), '')::uuid);
  END IF;
END $$;
-- unique (tenant_id, id) for FK targets
DO $$ BEGIN
  IF NOT EXISTS (SELECT 1 FROM pg_constraint c JOIN pg_namespace n ON n.oid=c.connamespace WHERE n.nspname=current_schema() AND c.conname='variant_sets_tenant_id_id_key') THEN
    ALTER TABLE variant_sets ADD CONSTRAINT variant_sets_tenant_id_id_key UNIQUE (tenant_id, id);
  END IF;
  IF NOT EXISTS (SELECT 1 FROM pg_constraint c JOIN pg_namespace n ON n.oid=c.connamespace WHERE n.nspname=current_schema() AND c.conname='call_sets_tenant_id_id_key') THEN
    ALTER TABLE call_sets ADD CONSTRAINT call_sets_tenant_id_id_key UNIQUE (tenant_id, id);
  END IF;
  IF NOT EXISTS (SELECT 1 FROM pg_constraint c JOIN pg_namespace n ON n.oid=c.connamespace WHERE n.nspname=current_schema() AND c.conname='variants_tenant_id_id_key') THEN
    ALTER TABLE variants ADD CONSTRAINT variants_tenant_id_id_key UNIQUE (tenant_id, id);
  END IF;
END $$;
-- cross-entity FKs (tenant-scoped)
DO $$ BEGIN
  IF EXISTS (SELECT 1 FROM call_sets cs WHERE cs.variant_set_id IS NOT NULL AND NOT EXISTS (SELECT 1 FROM variant_sets vs WHERE vs.tenant_id = cs.tenant_id AND vs.id = cs.variant_set_id)) THEN
    RAISE EXCEPTION 'call_sets.variant_set_id references missing or cross-tenant variant sets; explicit remediation required';
  END IF;
  IF NOT EXISTS (SELECT 1 FROM pg_constraint c JOIN pg_namespace n ON n.oid=c.connamespace WHERE n.nspname=current_schema() AND c.conname='call_sets_tenant_variant_set_fk') THEN
    ALTER TABLE call_sets ADD CONSTRAINT call_sets_tenant_variant_set_fk FOREIGN KEY (tenant_id, variant_set_id) REFERENCES variant_sets (tenant_id, id) ON DELETE RESTRICT;
  END IF;
END $$;
DO $$ BEGIN
  IF EXISTS (SELECT 1 FROM variants v WHERE v.variant_set_id IS NOT NULL AND NOT EXISTS (SELECT 1 FROM variant_sets vs WHERE vs.tenant_id = v.tenant_id AND vs.id = v.variant_set_id)) THEN
    RAISE EXCEPTION 'variants.variant_set_id references missing or cross-tenant variant sets; explicit remediation required';
  END IF;
  IF NOT EXISTS (SELECT 1 FROM pg_constraint c JOIN pg_namespace n ON n.oid=c.connamespace WHERE n.nspname=current_schema() AND c.conname='variants_tenant_variant_set_fk') THEN
    ALTER TABLE variants ADD CONSTRAINT variants_tenant_variant_set_fk FOREIGN KEY (tenant_id, variant_set_id) REFERENCES variant_sets (tenant_id, id) ON DELETE RESTRICT;
  END IF;
END $$;
DO $$ BEGIN
  IF EXISTS (SELECT 1 FROM calls c WHERE c.call_set_id IS NOT NULL AND NOT EXISTS (SELECT 1 FROM call_sets cs WHERE cs.tenant_id = c.tenant_id AND cs.id = c.call_set_id)) THEN
    RAISE EXCEPTION 'calls.call_set_id references missing or cross-tenant call sets; explicit remediation required';
  END IF;
  IF EXISTS (SELECT 1 FROM calls c WHERE c.variant_id IS NOT NULL AND NOT EXISTS (SELECT 1 FROM variants v WHERE v.tenant_id = c.tenant_id AND v.id = c.variant_id)) THEN
    RAISE EXCEPTION 'calls.variant_id references missing or cross-tenant variants; explicit remediation required';
  END IF;
  IF NOT EXISTS (SELECT 1 FROM pg_constraint c JOIN pg_namespace n ON n.oid=c.connamespace WHERE n.nspname=current_schema() AND c.conname='calls_tenant_call_set_fk') THEN
    ALTER TABLE calls ADD CONSTRAINT calls_tenant_call_set_fk FOREIGN KEY (tenant_id, call_set_id) REFERENCES call_sets (tenant_id, id) ON DELETE RESTRICT;
  END IF;
  IF NOT EXISTS (SELECT 1 FROM pg_constraint c JOIN pg_namespace n ON n.oid=c.connamespace WHERE n.nspname=current_schema() AND c.conname='calls_tenant_variant_fk') THEN
    ALTER TABLE calls ADD CONSTRAINT calls_tenant_variant_fk FOREIGN KEY (tenant_id, variant_id) REFERENCES variants (tenant_id, id) ON DELETE RESTRICT;
  END IF;
END $$;
CREATE TABLE IF NOT EXISTS "references" (id UUID PRIMARY KEY, name TEXT NOT NULL, length BIGINT, ownership_scope TEXT NOT NULL DEFAULT 'platform', owner_tenant_id UUID, reference_set_id UUID);
CREATE TABLE IF NOT EXISTS plates (id UUID PRIMARY KEY, name TEXT NOT NULL, plate_format TEXT, tenant_id UUID);
ALTER TABLE plates ADD COLUMN IF NOT EXISTS tenant_id UUID;
DO $$ BEGIN
  IF EXISTS (SELECT 1 FROM plates WHERE tenant_id IS NULL) THEN RAISE EXCEPTION 'plates contains records without tenant ownership; explicit remediation required'; END IF;
END $$;
ALTER TABLE plates ALTER COLUMN tenant_id SET NOT NULL;
CREATE INDEX IF NOT EXISTS plates_tenant_id_idx ON plates (tenant_id);
ALTER TABLE plates ENABLE ROW LEVEL SECURITY;
ALTER TABLE plates FORCE ROW LEVEL SECURITY;
DO $$ BEGIN
  IF NOT EXISTS (SELECT 1 FROM pg_policies WHERE schemaname = current_schema() AND tablename='plates' AND policyname='tenant_isolation') THEN
    CREATE POLICY tenant_isolation ON plates USING (tenant_id = NULLIF(current_setting('app.current_tenant', true), '')::uuid) WITH CHECK (tenant_id = NULLIF(current_setting('app.current_tenant', true), '')::uuid);
  END IF;
END $$;
CREATE TABLE IF NOT EXISTS reference_sets (id UUID PRIMARY KEY, name TEXT NOT NULL, ownership_scope TEXT NOT NULL DEFAULT 'platform', owner_tenant_id UUID);
CREATE TABLE IF NOT EXISTS genome_maps (id UUID PRIMARY KEY, name TEXT NOT NULL, species TEXT, ownership_scope TEXT NOT NULL DEFAULT 'platform', owner_tenant_id UUID, reference_set_id UUID);
ALTER TABLE "references" ADD COLUMN IF NOT EXISTS ownership_scope TEXT NOT NULL DEFAULT 'platform';
ALTER TABLE "references" ADD COLUMN IF NOT EXISTS owner_tenant_id UUID;
ALTER TABLE "references" ADD COLUMN IF NOT EXISTS reference_set_id UUID;
ALTER TABLE reference_sets ADD COLUMN IF NOT EXISTS ownership_scope TEXT NOT NULL DEFAULT 'platform';
ALTER TABLE reference_sets ADD COLUMN IF NOT EXISTS owner_tenant_id UUID;
ALTER TABLE genome_maps ADD COLUMN IF NOT EXISTS ownership_scope TEXT NOT NULL DEFAULT 'platform';
ALTER TABLE genome_maps ADD COLUMN IF NOT EXISTS owner_tenant_id UUID;
ALTER TABLE genome_maps ADD COLUMN IF NOT EXISTS reference_set_id UUID;
CREATE TABLE IF NOT EXISTS vendor_samples (id UUID PRIMARY KEY, name TEXT NOT NULL, order_id TEXT, status TEXT, tenant_id UUID);
CREATE TABLE IF NOT EXISTS allele_matrices (id UUID PRIMARY KEY, name TEXT NOT NULL, data TEXT, tenant_id UUID);
ALTER TABLE vendor_samples ADD COLUMN IF NOT EXISTS tenant_id UUID;
ALTER TABLE allele_matrices ADD COLUMN IF NOT EXISTS tenant_id UUID;
DO $$ BEGIN
  IF EXISTS (SELECT 1 FROM vendor_samples WHERE tenant_id IS NULL) THEN RAISE EXCEPTION 'vendor_samples contains records without tenant ownership; explicit remediation required'; END IF;
  IF EXISTS (SELECT 1 FROM allele_matrices WHERE tenant_id IS NULL) THEN RAISE EXCEPTION 'allele_matrices contains records without tenant ownership; explicit remediation required'; END IF;
END $$;
ALTER TABLE vendor_samples ALTER COLUMN tenant_id SET NOT NULL;
ALTER TABLE allele_matrices ALTER COLUMN tenant_id SET NOT NULL;
CREATE INDEX IF NOT EXISTS vendor_samples_tenant_id_idx ON vendor_samples (tenant_id);
CREATE INDEX IF NOT EXISTS allele_matrices_tenant_id_idx ON allele_matrices (tenant_id);
ALTER TABLE vendor_samples ENABLE ROW LEVEL SECURITY;
ALTER TABLE vendor_samples FORCE ROW LEVEL SECURITY;
ALTER TABLE allele_matrices ENABLE ROW LEVEL SECURITY;
ALTER TABLE allele_matrices FORCE ROW LEVEL SECURITY;
DO $$ BEGIN
  IF NOT EXISTS (SELECT 1 FROM pg_policies WHERE schemaname = current_schema() AND tablename='vendor_samples' AND policyname='tenant_isolation') THEN
    CREATE POLICY tenant_isolation ON vendor_samples USING (tenant_id = NULLIF(current_setting('app.current_tenant', true), '')::uuid) WITH CHECK (tenant_id = NULLIF(current_setting('app.current_tenant', true), '')::uuid);
  END IF;
  IF NOT EXISTS (SELECT 1 FROM pg_policies WHERE schemaname = current_schema() AND tablename='allele_matrices' AND policyname='tenant_isolation') THEN
    CREATE POLICY tenant_isolation ON allele_matrices USING (tenant_id = NULLIF(current_setting('app.current_tenant', true), '')::uuid) WITH CHECK (tenant_id = NULLIF(current_setting('app.current_tenant', true), '')::uuid);
  END IF;
END $$;
-- MarkerPosition table
CREATE TABLE IF NOT EXISTS marker_positions (id UUID PRIMARY KEY, tenant_id UUID NOT NULL, variant_id UUID, map_id UUID, linkage_group_name TEXT, position DOUBLE PRECISION);
ALTER TABLE marker_positions ADD COLUMN IF NOT EXISTS tenant_id UUID;
DO $$ BEGIN
  IF EXISTS (SELECT 1 FROM marker_positions WHERE tenant_id IS NULL) THEN RAISE EXCEPTION 'marker_positions contains records without tenant ownership; explicit remediation required'; END IF;
END $$;
ALTER TABLE marker_positions ALTER COLUMN tenant_id SET NOT NULL;
CREATE INDEX IF NOT EXISTS marker_positions_tenant_id_idx ON marker_positions (tenant_id);
ALTER TABLE marker_positions ENABLE ROW LEVEL SECURITY;
ALTER TABLE marker_positions FORCE ROW LEVEL SECURITY;
DO $$ BEGIN
  IF NOT EXISTS (SELECT 1 FROM pg_policies WHERE schemaname = current_schema() AND tablename='marker_positions' AND policyname='tenant_isolation') THEN
    CREATE POLICY tenant_isolation ON marker_positions USING (tenant_id = NULLIF(current_setting('app.current_tenant', true), '')::uuid) WITH CHECK (tenant_id = NULLIF(current_setting('app.current_tenant', true), '')::uuid);
  END IF;
END $$;
DO $$ BEGIN
  IF EXISTS (SELECT 1 FROM marker_positions mp WHERE mp.variant_id IS NOT NULL AND NOT EXISTS (SELECT 1 FROM variants v WHERE v.tenant_id = mp.tenant_id AND v.id = mp.variant_id)) THEN
    RAISE EXCEPTION 'marker_positions.variant_id references missing or cross-tenant variants; explicit remediation required';
  END IF;
  IF NOT EXISTS (SELECT 1 FROM pg_constraint c JOIN pg_namespace n ON n.oid=c.connamespace WHERE n.nspname=current_schema() AND c.conname='marker_positions_tenant_variant_fk') THEN
    ALTER TABLE marker_positions ADD CONSTRAINT marker_positions_tenant_variant_fk FOREIGN KEY (tenant_id, variant_id) REFERENCES variants (tenant_id, id) ON DELETE RESTRICT;
  END IF;
END $$;
-- MarkerPosition table
CREATE TABLE IF NOT EXISTS marker_positions (id UUID PRIMARY KEY, tenant_id UUID NOT NULL, variant_id UUID, map_id UUID, linkage_group_name TEXT, position DOUBLE PRECISION);
ALTER TABLE marker_positions ADD COLUMN IF NOT EXISTS tenant_id UUID;
DO $$ BEGIN
  IF EXISTS (SELECT 1 FROM marker_positions WHERE tenant_id IS NULL) THEN RAISE EXCEPTION 'marker_positions contains records without tenant ownership; explicit remediation required'; END IF;
END $$;
ALTER TABLE marker_positions ALTER COLUMN tenant_id SET NOT NULL;
CREATE INDEX IF NOT EXISTS marker_positions_tenant_id_idx ON marker_positions (tenant_id);
ALTER TABLE marker_positions ENABLE ROW LEVEL SECURITY;
ALTER TABLE marker_positions FORCE ROW LEVEL SECURITY;
DO $$ BEGIN
  IF NOT EXISTS (SELECT 1 FROM pg_policies WHERE schemaname = current_schema() AND tablename='marker_positions' AND policyname='tenant_isolation') THEN
    CREATE POLICY tenant_isolation ON marker_positions USING (tenant_id = NULLIF(current_setting('app.current_tenant', true), '')::uuid) WITH CHECK (tenant_id = NULLIF(current_setting('app.current_tenant', true), '')::uuid);
  END IF;
END $$;
DO $$ BEGIN
  IF EXISTS (SELECT 1 FROM marker_positions mp WHERE mp.variant_id IS NOT NULL AND NOT EXISTS (SELECT 1 FROM variants v WHERE v.tenant_id = mp.tenant_id AND v.id = mp.variant_id)) THEN
    RAISE EXCEPTION 'marker_positions.variant_id references missing or cross-tenant variants; explicit remediation required';
  END IF;
  IF NOT EXISTS (SELECT 1 FROM pg_constraint c JOIN pg_namespace n ON n.oid=c.connamespace WHERE n.nspname=current_schema() AND c.conname='marker_positions_tenant_variant_fk') THEN
    ALTER TABLE marker_positions ADD CONSTRAINT marker_positions_tenant_variant_fk FOREIGN KEY (tenant_id, variant_id) REFERENCES variants (tenant_id, id) ON DELETE RESTRICT;
  END IF;
END $$;
-- Reference / ReferenceSet / GenomeMap ownership integrity
DO $$ BEGIN
  IF EXISTS (SELECT 1 FROM "references" WHERE ownership_scope NOT IN ('platform','tenant')) THEN RAISE EXCEPTION 'references contains invalid ownership_scope'; END IF;
  IF EXISTS (SELECT 1 FROM reference_sets WHERE ownership_scope NOT IN ('platform','tenant')) THEN RAISE EXCEPTION 'reference_sets contains invalid ownership_scope'; END IF;
  IF EXISTS (SELECT 1 FROM genome_maps WHERE ownership_scope NOT IN ('platform','tenant')) THEN RAISE EXCEPTION 'genome_maps contains invalid ownership_scope'; END IF;
  IF EXISTS (SELECT 1 FROM "references" WHERE ownership_scope='platform' AND owner_tenant_id IS NOT NULL) THEN RAISE EXCEPTION 'platform references must not have owner'; END IF;
  IF EXISTS (SELECT 1 FROM "references" WHERE ownership_scope='tenant' AND owner_tenant_id IS NULL) THEN RAISE EXCEPTION 'tenant references require owner'; END IF;
  IF EXISTS (SELECT 1 FROM reference_sets WHERE ownership_scope='platform' AND owner_tenant_id IS NOT NULL) THEN RAISE EXCEPTION 'platform reference_sets must not have owner'; END IF;
  IF EXISTS (SELECT 1 FROM reference_sets WHERE ownership_scope='tenant' AND owner_tenant_id IS NULL) THEN RAISE EXCEPTION 'tenant reference_sets require owner'; END IF;
  IF EXISTS (SELECT 1 FROM genome_maps WHERE ownership_scope='platform' AND owner_tenant_id IS NOT NULL) THEN RAISE EXCEPTION 'platform genome_maps must not have owner'; END IF;
  IF EXISTS (SELECT 1 FROM genome_maps WHERE ownership_scope='tenant' AND owner_tenant_id IS NULL) THEN RAISE EXCEPTION 'tenant genome_maps require owner'; END IF;
END $$;
DO $$ BEGIN
  IF NOT EXISTS (SELECT 1 FROM pg_constraint WHERE conname='references_scope_check') THEN
    ALTER TABLE "references" ADD CONSTRAINT references_scope_check CHECK (ownership_scope IN ('platform','tenant'));
  END IF;
  IF NOT EXISTS (SELECT 1 FROM pg_constraint WHERE conname='references_owner_check') THEN
    ALTER TABLE "references" ADD CONSTRAINT references_owner_check CHECK ((ownership_scope='platform' AND owner_tenant_id IS NULL) OR (ownership_scope='tenant' AND owner_tenant_id IS NOT NULL));
  END IF;
  IF NOT EXISTS (SELECT 1 FROM pg_constraint WHERE conname='reference_sets_scope_check') THEN
    ALTER TABLE reference_sets ADD CONSTRAINT reference_sets_scope_check CHECK (ownership_scope IN ('platform','tenant'));
  END IF;
  IF NOT EXISTS (SELECT 1 FROM pg_constraint WHERE conname='reference_sets_owner_check') THEN
    ALTER TABLE reference_sets ADD CONSTRAINT reference_sets_owner_check CHECK ((ownership_scope='platform' AND owner_tenant_id IS NULL) OR (ownership_scope='tenant' AND owner_tenant_id IS NOT NULL));
  END IF;
  IF NOT EXISTS (SELECT 1 FROM pg_constraint WHERE conname='genome_maps_scope_check') THEN
    ALTER TABLE genome_maps ADD CONSTRAINT genome_maps_scope_check CHECK (ownership_scope IN ('platform','tenant'));
  END IF;
  IF NOT EXISTS (SELECT 1 FROM pg_constraint WHERE conname='genome_maps_owner_check') THEN
    ALTER TABLE genome_maps ADD CONSTRAINT genome_maps_owner_check CHECK ((ownership_scope='platform' AND owner_tenant_id IS NULL) OR (ownership_scope='tenant' AND owner_tenant_id IS NOT NULL));
  END IF;
END $$;
-- sharing table (created before RLS policies that reference it)
CREATE TABLE IF NOT EXISTS reference_set_shares (
  id UUID PRIMARY KEY,
  reference_set_id UUID NOT NULL,
  owner_tenant_id UUID NOT NULL,
  recipient_tenant_id UUID NOT NULL,
  granted_by UUID,
  created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
  status TEXT NOT NULL DEFAULT 'active'
);
ALTER TABLE reference_set_shares ADD COLUMN IF NOT EXISTS status TEXT NOT NULL DEFAULT 'active';
CREATE INDEX IF NOT EXISTS reference_set_shares_recipient_idx ON reference_set_shares (recipient_tenant_id);
CREATE INDEX IF NOT EXISTS reference_set_shares_owner_idx ON reference_set_shares (owner_tenant_id);
-- indexes
CREATE INDEX IF NOT EXISTS references_owner_tenant_id_idx ON "references" (owner_tenant_id);
CREATE INDEX IF NOT EXISTS references_reference_set_id_idx ON "references" (reference_set_id);
CREATE INDEX IF NOT EXISTS reference_sets_owner_tenant_id_idx ON reference_sets (owner_tenant_id);
CREATE INDEX IF NOT EXISTS genome_maps_owner_tenant_id_idx ON genome_maps (owner_tenant_id);
CREATE INDEX IF NOT EXISTS genome_maps_reference_set_id_idx ON genome_maps (reference_set_id);
-- Parent ownership inheritance trigger
CREATE OR REPLACE FUNCTION enforce_reference_child_ownership() RETURNS trigger AS $$
DECLARE p_scope text; p_owner uuid;
BEGIN
  IF NEW.reference_set_id IS NOT NULL THEN
    SELECT ownership_scope, owner_tenant_id INTO p_scope, p_owner FROM reference_sets WHERE id = NEW.reference_set_id;
    IF NOT FOUND THEN
      RAISE EXCEPTION 'parent reference set not found';
    END IF;
    IF NEW.ownership_scope <> p_scope OR NEW.owner_tenant_id IS DISTINCT FROM p_owner THEN
      RAISE EXCEPTION 'child ownership must inherit parent reference set ownership';
    END IF;
  END IF;
  RETURN NEW;
END; $$ LANGUAGE plpgsql;
DROP TRIGGER IF EXISTS references_inherit_ownership ON "references";
CREATE TRIGGER references_inherit_ownership BEFORE INSERT OR UPDATE ON "references" FOR EACH ROW EXECUTE FUNCTION enforce_reference_child_ownership();
DROP TRIGGER IF EXISTS genome_maps_inherit_ownership ON genome_maps;
CREATE TRIGGER genome_maps_inherit_ownership BEFORE INSERT OR UPDATE ON genome_maps FOR EACH ROW EXECUTE FUNCTION enforce_reference_child_ownership();
-- RLS
ALTER TABLE "references" ENABLE ROW LEVEL SECURITY;
ALTER TABLE "references" FORCE ROW LEVEL SECURITY;
ALTER TABLE reference_sets ENABLE ROW LEVEL SECURITY;
ALTER TABLE reference_sets FORCE ROW LEVEL SECURITY;
ALTER TABLE genome_maps ENABLE ROW LEVEL SECURITY;
ALTER TABLE genome_maps FORCE ROW LEVEL SECURITY;
DO $$ BEGIN
  IF NOT EXISTS (SELECT 1 FROM pg_policies WHERE schemaname=current_schema() AND tablename='references' AND policyname='catalog_visibility') THEN
    CREATE POLICY catalog_visibility ON "references"
      USING (ownership_scope='platform' OR owner_tenant_id = NULLIF(current_setting('app.current_tenant', true), '')::uuid
             OR EXISTS (SELECT 1 FROM reference_set_shares sh JOIN reference_sets rs ON rs.id = "references".reference_set_id
                        WHERE sh.reference_set_id = "references".reference_set_id AND sh.recipient_tenant_id = NULLIF(current_setting('app.current_tenant', true), '')::uuid AND sh.status='active'))
      WITH CHECK (ownership_scope='platform' OR owner_tenant_id = NULLIF(current_setting('app.current_tenant', true), '')::uuid);
  END IF;
  IF NOT EXISTS (SELECT 1 FROM pg_policies WHERE schemaname=current_schema() AND tablename='reference_sets' AND policyname='catalog_visibility') THEN
    CREATE POLICY catalog_visibility ON reference_sets
      USING (ownership_scope='platform' OR owner_tenant_id = NULLIF(current_setting('app.current_tenant', true), '')::uuid
             OR EXISTS (SELECT 1 FROM reference_set_shares sh WHERE sh.reference_set_id = reference_sets.id AND sh.recipient_tenant_id = NULLIF(current_setting('app.current_tenant', true), '')::uuid AND sh.status='active'))
      WITH CHECK (ownership_scope='platform' OR owner_tenant_id = NULLIF(current_setting('app.current_tenant', true), '')::uuid);
  END IF;
  IF NOT EXISTS (SELECT 1 FROM pg_policies WHERE schemaname=current_schema() AND tablename='genome_maps' AND policyname='catalog_visibility') THEN
    CREATE POLICY catalog_visibility ON genome_maps
      USING (ownership_scope='platform' OR owner_tenant_id = NULLIF(current_setting('app.current_tenant', true), '')::uuid
             OR EXISTS (SELECT 1 FROM reference_set_shares sh WHERE sh.reference_set_id = genome_maps.reference_set_id AND sh.recipient_tenant_id = NULLIF(current_setting('app.current_tenant', true), '')::uuid AND sh.status='active'))
      WITH CHECK (ownership_scope='platform' OR owner_tenant_id = NULLIF(current_setting('app.current_tenant', true), '')::uuid);
  END IF;
END $$;
ALTER TABLE reference_set_shares ENABLE ROW LEVEL SECURITY;
ALTER TABLE reference_set_shares FORCE ROW LEVEL SECURITY;
DO $$ BEGIN
  IF NOT EXISTS (SELECT 1 FROM pg_policies WHERE schemaname=current_schema() AND tablename='reference_set_shares' AND policyname='tenant_isolation') THEN
    CREATE POLICY tenant_isolation ON reference_set_shares
      USING (owner_tenant_id = NULLIF(current_setting('app.current_tenant', true), '')::uuid OR recipient_tenant_id = NULLIF(current_setting('app.current_tenant', true), '')::uuid)
      WITH CHECK (owner_tenant_id = NULLIF(current_setting('app.current_tenant', true), '')::uuid);
  END IF;
END $$;
"#;
        sqlx::raw_sql(sql)
            .execute(&self.pool)
            .await
            .map_err(|e| ContractError::Internal(e.to_string()))?;
        sqlx::raw_sql(include_str!("../migrations/002_plate_registration.sql"))
            .execute(&self.pool)
            .await
            .map_err(plate_db_error)?;
        sqlx::raw_sql(include_str!("../migrations/003_plate_well_assignments.sql"))
            .execute(&self.pool)
            .await
            .map_err(plate_db_error)?;
        sqlx::raw_sql(include_str!("../migrations/004_plate_well_corrections.sql"))
            .execute(&self.pool)
            .await
            .map_err(plate_db_error)?;
        sqlx::raw_sql(include_str!("../migrations/005_plate_map_events.sql"))
            .execute(&self.pool)
            .await
            .map_err(plate_db_error)?;
        sqlx::raw_sql(include_str!("../migrations/006_brapi_sample_lineage.sql"))
            .execute(&self.pool)
            .await
            .map_err(plate_db_error)?;
        sqlx::raw_sql(include_str!("../migrations/007_reference_catalog.sql"))
            .execute(&self.pool)
            .await
            .map_err(reference_catalog::db_error)?;
        sqlx::raw_sql(include_str!("../migrations/008_mapped_coordinates.sql"))
            .execute(&self.pool)
            .await
            .map_err(reference_catalog::db_error)?;
        sqlx::raw_sql(include_str!("../migrations/009_genotype_datasets.sql"))
            .execute(&self.pool)
            .await
            .map_err(reference_catalog::db_error)?;
        sqlx::raw_sql(include_str!(
            "../migrations/010_reference_source_reports.sql"
        ))
        .execute(&self.pool)
        .await
        .map_err(reference_catalog::db_error)?;
        sqlx::raw_sql(include_str!("../migrations/011_map_source_reports.sql"))
            .execute(&self.pool)
            .await
            .map_err(reference_catalog::db_error)?;
        sqlx::raw_sql(include_str!(
            "../migrations/012_genotype_file_provenance.sql"
        ))
        .execute(&self.pool)
        .await
        .map_err(reference_catalog::db_error)?;
        sqlx::raw_sql(include_str!(
            "../migrations/013_plate_submission_manifests.sql"
        ))
        .execute(&self.pool)
        .await
        .map_err(plate_db_error)?;
        sqlx::raw_sql(include_str!(
            "../migrations/014_marker_reference_identity.sql"
        ))
        .execute(&self.pool)
        .await
        .map_err(reference_catalog::db_error)?;
        sqlx::raw_sql(include_str!("../migrations/015_plate_return_receipts.sql"))
            .execute(&self.pool)
            .await
            .map_err(plate_db_error)?;
        sqlx::raw_sql(include_str!("../migrations/016_plate_manifest_exports.sql"))
            .execute(&self.pool)
            .await
            .map_err(plate_db_error)?;
        sqlx::raw_sql(include_str!("../migrations/017_plate_lab_handoffs.sql"))
            .execute(&self.pool)
            .await
            .map_err(plate_db_error)?;
        sqlx::raw_sql(include_str!("../migrations/018_lab_order_returns.sql"))
            .execute(&self.pool)
            .await
            .map_err(plate_db_error)?;
        Ok(())
    }
}
#[async_trait]
impl SampleStore for PgSampleStore {
    async fn register(&self, tenant_id: Uuid, input: RegisterSample) -> Result<Sample> {
        if input.name.trim().is_empty() {
            return Err(ContractError::Invalid("name required".into()));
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
        if let Some(gid) = input.germplasm_id {
            let exists: (i64,) =
                sqlx::query_as("SELECT COUNT(*) FROM accessions WHERE id = $1 AND tenant_id = $2")
                    .bind(gid)
                    .bind(tenant_id)
                    .fetch_one(&mut *tx)
                    .await
                    .map_err(|e| ContractError::Internal(e.to_string()))?;
            if exists.0 == 0 {
                tx.rollback().await.ok();
                return Err(ContractError::Invalid(
                    "germplasm not found for tenant".into(),
                ));
            }
        }
        sqlx::query(
            "INSERT INTO samples (id, name, germplasm_id, tenant_id) VALUES ($1, $2, $3, $4)",
        )
        .bind(id)
        .bind(&input.name)
        .bind(input.germplasm_id)
        .bind(tenant_id)
        .execute(&mut *tx)
        .await
        .map_err(|e| ContractError::Internal(e.to_string()))?;
        tx.commit()
            .await
            .map_err(|e| ContractError::Internal(e.to_string()))?;
        Ok(Sample {
            id,
            tenant_id,
            name: input.name,
            germplasm_id: input.germplasm_id,
        })
    }
    async fn get(&self, tenant_id: Uuid, id: Uuid) -> Result<Sample> {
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
        let row: Option<(Uuid, Uuid, String, Option<Uuid>)> = sqlx::query_as("SELECT id, tenant_id, name, germplasm_id FROM samples WHERE id = $1 AND tenant_id = $2")
            .bind(id)
            .bind(tenant_id)
            .fetch_optional(&mut *tx)
            .await
            .map_err(|e| ContractError::Internal(e.to_string()))?;
        tx.commit()
            .await
            .map_err(|e| ContractError::Internal(e.to_string()))?;
        match row {
            Some((id, tenant_id, name, germplasm_id)) => Ok(Sample {
                id,
                tenant_id,
                name,
                germplasm_id,
            }),
            None => Err(ContractError::NotFound),
        }
    }
    async fn list(&self) -> Result<Vec<Sample>> {
        let rows: Vec<(Uuid, Uuid, String, Option<Uuid>)> =
            sqlx::query_as("SELECT id, tenant_id, name, germplasm_id FROM samples")
                .fetch_all(&self.pool)
                .await
                .map_err(|e| ContractError::Internal(e.to_string()))?;
        Ok(rows
            .into_iter()
            .map(|(id, tenant_id, name, germplasm_id)| Sample {
                id,
                tenant_id,
                name,
                germplasm_id,
            })
            .collect())
    }
    async fn list_by_tenant(&self, tenant_id: Uuid) -> Result<Vec<Sample>> {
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
        let rows: Vec<(Uuid, Uuid, String, Option<Uuid>)> = sqlx::query_as(
            "SELECT id, tenant_id, name, germplasm_id FROM samples WHERE tenant_id = $1",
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
            .map(|(id, tenant_id, name, germplasm_id)| Sample {
                id,
                tenant_id,
                name,
                germplasm_id,
            })
            .collect())
    }
    async fn list_paginated(
        &self,
        tenant_id: Uuid,
        limit: usize,
        offset: usize,
    ) -> Result<Vec<Sample>> {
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
        let rows: Vec<(Uuid, Uuid, String, Option<Uuid>)> = sqlx::query_as("SELECT id, tenant_id, name, germplasm_id FROM samples WHERE tenant_id = $1 ORDER BY id LIMIT $2 OFFSET $3")
            .bind(tenant_id).bind(limit as i64).bind(offset as i64)
            .fetch_all(&mut *tx)
            .await
            .map_err(|e| ContractError::Internal(e.to_string()))?;
        tx.commit()
            .await
            .map_err(|e| ContractError::Internal(e.to_string()))?;
        Ok(rows
            .into_iter()
            .map(|(id, tenant_id, name, germplasm_id)| Sample {
                id,
                tenant_id,
                name,
                germplasm_id,
            })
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
        let row: (i64,) = sqlx::query_as("SELECT COUNT(*) FROM samples WHERE tenant_id = $1")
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
pub struct PgVariantSetStore {
    pool: sqlx::PgPool,
}
impl PgVariantSetStore {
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
impl crate::VariantSetStore for PgVariantSetStore {
    async fn register(
        &self,
        tenant_id: uuid::Uuid,
        input: crate::RegisterVariantSet,
    ) -> crate::Result<crate::VariantSet> {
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
        sqlx::query("INSERT INTO variant_sets (id, tenant_id, name, reference_set_id) VALUES ($1, $2, $3, $4)")
            .bind(id)
            .bind(tenant_id)
            .bind(&input.name)
            .bind(input.reference_set_id)
            .execute(&mut *tx)
            .await
            .map_err(|e| crate::ContractError::Internal(e.to_string()))?;
        tx.commit()
            .await
            .map_err(|e| crate::ContractError::Internal(e.to_string()))?;
        Ok(crate::VariantSet {
            id,
            tenant_id,
            name: input.name,
            reference_set_id: input.reference_set_id,
        })
    }
    async fn get(&self, tenant_id: uuid::Uuid, id: uuid::Uuid) -> crate::Result<crate::VariantSet> {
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
        let row: Option<(uuid::Uuid, uuid::Uuid, String, Option<uuid::Uuid>)> =
            sqlx::query_as("SELECT id, tenant_id, name, reference_set_id FROM variant_sets WHERE id = $1 AND tenant_id = $2")
                .bind(id)
                .bind(tenant_id)
                .fetch_optional(&mut *tx)
                .await
                .map_err(|e| crate::ContractError::Internal(e.to_string()))?;
        tx.commit()
            .await
            .map_err(|e| crate::ContractError::Internal(e.to_string()))?;
        match row {
            Some((id, tenant_id, name, reference_set_id)) => Ok(crate::VariantSet {
                id,
                tenant_id,
                name,
                reference_set_id,
            }),
            None => Err(crate::ContractError::NotFound),
        }
    }
    async fn list(&self) -> crate::Result<Vec<crate::VariantSet>> {
        let rows: Vec<(uuid::Uuid, uuid::Uuid, String, Option<uuid::Uuid>)> =
            sqlx::query_as("SELECT id, tenant_id, name, reference_set_id FROM variant_sets")
                .fetch_all(&self.pool)
                .await
                .map_err(|e| crate::ContractError::Internal(e.to_string()))?;
        Ok(rows
            .into_iter()
            .map(
                |(id, tenant_id, name, reference_set_id)| crate::VariantSet {
                    id,
                    tenant_id,
                    name,
                    reference_set_id,
                },
            )
            .collect())
    }
    async fn list_by_tenant(&self, tenant_id: uuid::Uuid) -> crate::Result<Vec<crate::VariantSet>> {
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
            "SELECT id, tenant_id, name, reference_set_id FROM variant_sets WHERE tenant_id = $1",
        )
        .bind(tenant_id)
        .fetch_all(&mut *tx)
        .await
        .map_err(|e| crate::ContractError::Internal(e.to_string()))?;
        tx.commit()
            .await
            .map_err(|e| crate::ContractError::Internal(e.to_string()))?;
        Ok(rows
            .into_iter()
            .map(
                |(id, tenant_id, name, reference_set_id)| crate::VariantSet {
                    id,
                    tenant_id,
                    name,
                    reference_set_id,
                },
            )
            .collect())
    }
    async fn list_paginated(
        &self,
        tenant_id: uuid::Uuid,
        limit: usize,
        offset: usize,
    ) -> crate::Result<Vec<crate::VariantSet>> {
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
        let rows: Vec<(uuid::Uuid, uuid::Uuid, String, Option<uuid::Uuid>)> =
            sqlx::query_as("SELECT id, tenant_id, name, reference_set_id FROM variant_sets WHERE tenant_id = $1 ORDER BY id LIMIT $2 OFFSET $3")
                .bind(tenant_id).bind(limit as i64).bind(offset as i64)
                .fetch_all(&mut *tx)
                .await
                .map_err(|e| crate::ContractError::Internal(e.to_string()))?;
        tx.commit()
            .await
            .map_err(|e| crate::ContractError::Internal(e.to_string()))?;
        Ok(rows
            .into_iter()
            .map(
                |(id, tenant_id, name, reference_set_id)| crate::VariantSet {
                    id,
                    tenant_id,
                    name,
                    reference_set_id,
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
        let row: (i64,) = sqlx::query_as("SELECT COUNT(*) FROM variant_sets WHERE tenant_id = $1")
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
pub struct PgCallSetStore {
    pool: sqlx::PgPool,
}
impl PgCallSetStore {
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
impl crate::CallSetStore for PgCallSetStore {
    async fn register(
        &self,
        tenant_id: uuid::Uuid,
        input: crate::RegisterCallSet,
    ) -> crate::Result<crate::CallSet> {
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
        if let Some(vsid) = input.variant_set_id {
            let exists: (i64,) = sqlx::query_as(
                "SELECT COUNT(*) FROM variant_sets WHERE id = $1 AND tenant_id = $2",
            )
            .bind(vsid)
            .bind(tenant_id)
            .fetch_one(&mut *tx)
            .await
            .map_err(|e| crate::ContractError::Internal(e.to_string()))?;
            if exists.0 == 0 {
                tx.rollback().await.ok();
                return Err(crate::ContractError::Invalid(
                    "variant set not found for tenant".into(),
                ));
            }
        }
        sqlx::query(
            "INSERT INTO call_sets (id, tenant_id, name, variant_set_id) VALUES ($1, $2, $3, $4)",
        )
        .bind(id)
        .bind(tenant_id)
        .bind(&input.name)
        .bind(input.variant_set_id)
        .execute(&mut *tx)
        .await
        .map_err(|e| crate::ContractError::Internal(e.to_string()))?;
        tx.commit()
            .await
            .map_err(|e| crate::ContractError::Internal(e.to_string()))?;
        Ok(crate::CallSet {
            id,
            tenant_id,
            name: input.name,
            variant_set_id: input.variant_set_id,
        })
    }
    async fn get(&self, tenant_id: uuid::Uuid, id: uuid::Uuid) -> crate::Result<crate::CallSet> {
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
        let row: Option<(uuid::Uuid, uuid::Uuid, String, Option<uuid::Uuid>)> =
            sqlx::query_as("SELECT id, tenant_id, name, variant_set_id FROM call_sets WHERE id = $1 AND tenant_id = $2")
                .bind(id).bind(tenant_id).fetch_optional(&mut *tx).await
                .map_err(|e| crate::ContractError::Internal(e.to_string()))?;
        tx.commit()
            .await
            .map_err(|e| crate::ContractError::Internal(e.to_string()))?;
        match row {
            Some((id, tenant_id, name, variant_set_id)) => Ok(crate::CallSet {
                id,
                tenant_id,
                name,
                variant_set_id,
            }),
            None => Err(crate::ContractError::NotFound),
        }
    }
    async fn list(&self) -> crate::Result<Vec<crate::CallSet>> {
        let rows: Vec<(uuid::Uuid, uuid::Uuid, String, Option<uuid::Uuid>)> =
            sqlx::query_as("SELECT id, tenant_id, name, variant_set_id FROM call_sets")
                .fetch_all(&self.pool)
                .await
                .map_err(|e| crate::ContractError::Internal(e.to_string()))?;
        Ok(rows
            .into_iter()
            .map(|(id, tenant_id, name, variant_set_id)| crate::CallSet {
                id,
                tenant_id,
                name,
                variant_set_id,
            })
            .collect())
    }
    async fn list_by_tenant(&self, tenant_id: uuid::Uuid) -> crate::Result<Vec<crate::CallSet>> {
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
            "SELECT id, tenant_id, name, variant_set_id FROM call_sets WHERE tenant_id = $1",
        )
        .bind(tenant_id)
        .fetch_all(&mut *tx)
        .await
        .map_err(|e| crate::ContractError::Internal(e.to_string()))?;
        tx.commit()
            .await
            .map_err(|e| crate::ContractError::Internal(e.to_string()))?;
        Ok(rows
            .into_iter()
            .map(|(id, tenant_id, name, variant_set_id)| crate::CallSet {
                id,
                tenant_id,
                name,
                variant_set_id,
            })
            .collect())
    }
    async fn list_paginated(
        &self,
        tenant_id: uuid::Uuid,
        limit: usize,
        offset: usize,
    ) -> crate::Result<Vec<crate::CallSet>> {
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
        let rows: Vec<(uuid::Uuid, uuid::Uuid, String, Option<uuid::Uuid>)> =
            sqlx::query_as("SELECT id, tenant_id, name, variant_set_id FROM call_sets WHERE tenant_id = $1 ORDER BY id LIMIT $2 OFFSET $3")
                .bind(tenant_id).bind(limit as i64).bind(offset as i64)
                .fetch_all(&mut *tx).await
                .map_err(|e| crate::ContractError::Internal(e.to_string()))?;
        tx.commit()
            .await
            .map_err(|e| crate::ContractError::Internal(e.to_string()))?;
        Ok(rows
            .into_iter()
            .map(|(id, tenant_id, name, variant_set_id)| crate::CallSet {
                id,
                tenant_id,
                name,
                variant_set_id,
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
        let row: (i64,) = sqlx::query_as("SELECT COUNT(*) FROM call_sets WHERE tenant_id = $1")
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
pub struct PgGenVariantStore {
    pool: sqlx::PgPool,
}
impl PgGenVariantStore {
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
impl crate::GenVariantStore for PgGenVariantStore {
    async fn register(
        &self,
        tenant_id: uuid::Uuid,
        input: crate::RegisterGenVariant,
    ) -> crate::Result<crate::GenVariant> {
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
        if let Some(vsid) = input.variant_set_id {
            let exists: (i64,) = sqlx::query_as(
                "SELECT COUNT(*) FROM variant_sets WHERE id = $1 AND tenant_id = $2",
            )
            .bind(vsid)
            .bind(tenant_id)
            .fetch_one(&mut *tx)
            .await
            .map_err(|e| crate::ContractError::Internal(e.to_string()))?;
            if exists.0 == 0 {
                tx.rollback().await.ok();
                return Err(crate::ContractError::Invalid(
                    "variant set not found for tenant".into(),
                ));
            }
        }
        sqlx::query(
            "INSERT INTO variants (id, tenant_id, name, variant_set_id) VALUES ($1, $2, $3, $4)",
        )
        .bind(id)
        .bind(tenant_id)
        .bind(&input.name)
        .bind(input.variant_set_id)
        .execute(&mut *tx)
        .await
        .map_err(|e| crate::ContractError::Internal(e.to_string()))?;
        tx.commit()
            .await
            .map_err(|e| crate::ContractError::Internal(e.to_string()))?;
        Ok(crate::GenVariant {
            id,
            tenant_id,
            name: input.name,
            variant_set_id: input.variant_set_id,
        })
    }
    async fn get(&self, tenant_id: uuid::Uuid, id: uuid::Uuid) -> crate::Result<crate::GenVariant> {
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
        let row: Option<(uuid::Uuid, uuid::Uuid, String, Option<uuid::Uuid>)> =
            sqlx::query_as("SELECT id, tenant_id, name, variant_set_id FROM variants WHERE id = $1 AND tenant_id = $2").bind(id).bind(tenant_id).fetch_optional(&mut *tx).await.map_err(|e| crate::ContractError::Internal(e.to_string()))?;
        tx.commit()
            .await
            .map_err(|e| crate::ContractError::Internal(e.to_string()))?;
        match row {
            Some((id, tenant_id, name, variant_set_id)) => Ok(crate::GenVariant {
                id,
                tenant_id,
                name,
                variant_set_id,
            }),
            None => Err(crate::ContractError::NotFound),
        }
    }
    async fn list(&self) -> crate::Result<Vec<crate::GenVariant>> {
        let rows: Vec<(uuid::Uuid, uuid::Uuid, String, Option<uuid::Uuid>)> =
            sqlx::query_as("SELECT id, tenant_id, name, variant_set_id FROM variants")
                .fetch_all(&self.pool)
                .await
                .map_err(|e| crate::ContractError::Internal(e.to_string()))?;
        Ok(rows
            .into_iter()
            .map(|(id, tenant_id, name, variant_set_id)| crate::GenVariant {
                id,
                tenant_id,
                name,
                variant_set_id,
            })
            .collect())
    }
    async fn list_by_tenant(&self, tenant_id: uuid::Uuid) -> crate::Result<Vec<crate::GenVariant>> {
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
            "SELECT id, tenant_id, name, variant_set_id FROM variants WHERE tenant_id = $1",
        )
        .bind(tenant_id)
        .fetch_all(&mut *tx)
        .await
        .map_err(|e| crate::ContractError::Internal(e.to_string()))?;
        tx.commit()
            .await
            .map_err(|e| crate::ContractError::Internal(e.to_string()))?;
        Ok(rows
            .into_iter()
            .map(|(id, tenant_id, name, variant_set_id)| crate::GenVariant {
                id,
                tenant_id,
                name,
                variant_set_id,
            })
            .collect())
    }
    async fn list_paginated(
        &self,
        tenant_id: uuid::Uuid,
        limit: usize,
        offset: usize,
    ) -> crate::Result<Vec<crate::GenVariant>> {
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
        let rows: Vec<(uuid::Uuid, uuid::Uuid, String, Option<uuid::Uuid>)> = sqlx::query_as("SELECT id, tenant_id, name, variant_set_id FROM variants WHERE tenant_id = $1 ORDER BY id LIMIT $2 OFFSET $3").bind(tenant_id).bind(limit as i64).bind(offset as i64).fetch_all(&mut *tx).await.map_err(|e| crate::ContractError::Internal(e.to_string()))?;
        tx.commit()
            .await
            .map_err(|e| crate::ContractError::Internal(e.to_string()))?;
        Ok(rows
            .into_iter()
            .map(|(id, tenant_id, name, variant_set_id)| crate::GenVariant {
                id,
                tenant_id,
                name,
                variant_set_id,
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
        let row: (i64,) = sqlx::query_as("SELECT COUNT(*) FROM variants WHERE tenant_id = $1")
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
pub struct PgCallStore {
    pool: sqlx::PgPool,
}
impl PgCallStore {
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
impl crate::CallStore for PgCallStore {
    async fn register(
        &self,
        tenant_id: uuid::Uuid,
        input: crate::RegisterCall,
    ) -> crate::Result<crate::Call> {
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
        if let Some(csid) = input.call_set_id {
            let exists: (i64,) =
                sqlx::query_as("SELECT COUNT(*) FROM call_sets WHERE id = $1 AND tenant_id = $2")
                    .bind(csid)
                    .bind(tenant_id)
                    .fetch_one(&mut *tx)
                    .await
                    .map_err(|e| crate::ContractError::Internal(e.to_string()))?;
            if exists.0 == 0 {
                tx.rollback().await.ok();
                return Err(crate::ContractError::Invalid(
                    "call set not found for tenant".into(),
                ));
            }
        }
        if let Some(vid) = input.variant_id {
            let exists: (i64,) =
                sqlx::query_as("SELECT COUNT(*) FROM variants WHERE id = $1 AND tenant_id = $2")
                    .bind(vid)
                    .bind(tenant_id)
                    .fetch_one(&mut *tx)
                    .await
                    .map_err(|e| crate::ContractError::Internal(e.to_string()))?;
            if exists.0 == 0 {
                tx.rollback().await.ok();
                return Err(crate::ContractError::Invalid(
                    "variant not found for tenant".into(),
                ));
            }
        }
        sqlx::query("INSERT INTO calls (id, tenant_id, call_set_id, variant_id, genotype) VALUES ($1, $2, $3, $4, $5)").bind(id).bind(tenant_id).bind(input.call_set_id).bind(input.variant_id).bind(&input.genotype).execute(&mut *tx).await.map_err(|e| crate::ContractError::Internal(e.to_string()))?;
        tx.commit()
            .await
            .map_err(|e| crate::ContractError::Internal(e.to_string()))?;
        Ok(crate::Call {
            id,
            tenant_id,
            call_set_id: input.call_set_id,
            variant_id: input.variant_id,
            genotype: input.genotype,
        })
    }
    async fn get(&self, tenant_id: uuid::Uuid, id: uuid::Uuid) -> crate::Result<crate::Call> {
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
        let row: Option<(uuid::Uuid, uuid::Uuid, Option<uuid::Uuid>, Option<uuid::Uuid>, Option<String>)> =
            sqlx::query_as("SELECT id, tenant_id, call_set_id, variant_id, genotype FROM calls WHERE id = $1 AND tenant_id = $2").bind(id).bind(tenant_id).fetch_optional(&mut *tx).await.map_err(|e| crate::ContractError::Internal(e.to_string()))?;
        tx.commit()
            .await
            .map_err(|e| crate::ContractError::Internal(e.to_string()))?;
        match row {
            Some((id, tenant_id, call_set_id, variant_id, genotype)) => Ok(crate::Call {
                id,
                tenant_id,
                call_set_id,
                variant_id,
                genotype,
            }),
            None => Err(crate::ContractError::NotFound),
        }
    }
    async fn list(&self) -> crate::Result<Vec<crate::Call>> {
        let rows: Vec<(
            uuid::Uuid,
            uuid::Uuid,
            Option<uuid::Uuid>,
            Option<uuid::Uuid>,
            Option<String>,
        )> = sqlx::query_as("SELECT id, tenant_id, call_set_id, variant_id, genotype FROM calls")
            .fetch_all(&self.pool)
            .await
            .map_err(|e| crate::ContractError::Internal(e.to_string()))?;
        Ok(rows
            .into_iter()
            .map(
                |(id, tenant_id, call_set_id, variant_id, genotype)| crate::Call {
                    id,
                    tenant_id,
                    call_set_id,
                    variant_id,
                    genotype,
                },
            )
            .collect())
    }
    async fn list_by_tenant(&self, tenant_id: uuid::Uuid) -> crate::Result<Vec<crate::Call>> {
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
        let rows: Vec<(uuid::Uuid, uuid::Uuid, Option<uuid::Uuid>, Option<uuid::Uuid>, Option<String>)> = sqlx::query_as("SELECT id, tenant_id, call_set_id, variant_id, genotype FROM calls WHERE tenant_id = $1").bind(tenant_id).fetch_all(&mut *tx).await.map_err(|e| crate::ContractError::Internal(e.to_string()))?;
        tx.commit()
            .await
            .map_err(|e| crate::ContractError::Internal(e.to_string()))?;
        Ok(rows
            .into_iter()
            .map(
                |(id, tenant_id, call_set_id, variant_id, genotype)| crate::Call {
                    id,
                    tenant_id,
                    call_set_id,
                    variant_id,
                    genotype,
                },
            )
            .collect())
    }
    async fn list_paginated(
        &self,
        tenant_id: uuid::Uuid,
        limit: usize,
        offset: usize,
    ) -> crate::Result<Vec<crate::Call>> {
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
        let rows: Vec<(uuid::Uuid, uuid::Uuid, Option<uuid::Uuid>, Option<uuid::Uuid>, Option<String>)> = sqlx::query_as("SELECT id, tenant_id, call_set_id, variant_id, genotype FROM calls WHERE tenant_id = $1 ORDER BY id LIMIT $2 OFFSET $3").bind(tenant_id).bind(limit as i64).bind(offset as i64).fetch_all(&mut *tx).await.map_err(|e| crate::ContractError::Internal(e.to_string()))?;
        tx.commit()
            .await
            .map_err(|e| crate::ContractError::Internal(e.to_string()))?;
        Ok(rows
            .into_iter()
            .map(
                |(id, tenant_id, call_set_id, variant_id, genotype)| crate::Call {
                    id,
                    tenant_id,
                    call_set_id,
                    variant_id,
                    genotype,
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
        let row: (i64,) = sqlx::query_as("SELECT COUNT(*) FROM calls WHERE tenant_id = $1")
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
pub struct PgMarkerPositionStore {
    pool: sqlx::PgPool,
}
impl PgMarkerPositionStore {
    /// Create a new PostgreSQL store.
    pub fn new(pool: sqlx::PgPool) -> Self {
        Self { pool }
    }
    /// Run database migrations.
    pub async fn migrate(&self) -> crate::Result<()> {
        Ok(())
    }
}
#[async_trait::async_trait]
impl crate::MarkerPositionStore for PgMarkerPositionStore {
    async fn register(
        &self,
        tenant_id: uuid::Uuid,
        input: crate::RegisterMarkerPosition,
    ) -> crate::Result<crate::MarkerPosition> {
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
        if let Some(vid) = input.variant_id {
            let exists: (i64,) =
                sqlx::query_as("SELECT COUNT(*) FROM variants WHERE id = $1 AND tenant_id = $2")
                    .bind(vid)
                    .bind(tenant_id)
                    .fetch_one(&mut *tx)
                    .await
                    .map_err(|e| crate::ContractError::Internal(e.to_string()))?;
            if exists.0 == 0 {
                tx.rollback().await.ok();
                return Err(crate::ContractError::Invalid(
                    "variant not found for tenant".into(),
                ));
            }
        }
        sqlx::query("INSERT INTO marker_positions (id, tenant_id, variant_id, map_id, linkage_group_name, position) VALUES ($1, $2, $3, $4, $5, $6)")
            .bind(id).bind(tenant_id).bind(input.variant_id).bind(input.map_id).bind(&input.linkage_group_name).bind(input.position)
            .execute(&mut *tx).await.map_err(mapped_coordinates::coordinate_error)?;
        tx.commit()
            .await
            .map_err(|e| crate::ContractError::Internal(e.to_string()))?;
        Ok(crate::MarkerPosition {
            id,
            tenant_id,
            variant_id: input.variant_id,
            map_id: input.map_id,
            linkage_group_name: input.linkage_group_name,
            position: input.position,
        })
    }
    async fn get(
        &self,
        tenant_id: uuid::Uuid,
        id: uuid::Uuid,
    ) -> crate::Result<crate::MarkerPosition> {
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
        let row: Option<(uuid::Uuid, uuid::Uuid, Option<uuid::Uuid>, Option<uuid::Uuid>, Option<String>, Option<f64>)> =
            sqlx::query_as("SELECT id, tenant_id, variant_id, map_id, linkage_group_name, position FROM marker_positions WHERE id = $1 AND tenant_id = $2")
                .bind(id).bind(tenant_id).fetch_optional(&mut *tx).await
                .map_err(|e| crate::ContractError::Internal(e.to_string()))?;
        tx.commit()
            .await
            .map_err(|e| crate::ContractError::Internal(e.to_string()))?;
        match row {
            Some((id, tenant_id, variant_id, map_id, linkage_group_name, position)) => {
                Ok(crate::MarkerPosition {
                    id,
                    tenant_id,
                    variant_id,
                    map_id,
                    linkage_group_name,
                    position,
                })
            }
            None => Err(crate::ContractError::NotFound),
        }
    }
    async fn list(&self) -> crate::Result<Vec<crate::MarkerPosition>> {
        let rows: Vec<(uuid::Uuid, uuid::Uuid, Option<uuid::Uuid>, Option<uuid::Uuid>, Option<String>, Option<f64>)> =
            sqlx::query_as("SELECT id, tenant_id, variant_id, map_id, linkage_group_name, position FROM marker_positions")
                .fetch_all(&self.pool).await
                .map_err(|e| crate::ContractError::Internal(e.to_string()))?;
        Ok(rows
            .into_iter()
            .map(
                |(id, tenant_id, variant_id, map_id, linkage_group_name, position)| {
                    crate::MarkerPosition {
                        id,
                        tenant_id,
                        variant_id,
                        map_id,
                        linkage_group_name,
                        position,
                    }
                },
            )
            .collect())
    }
    async fn list_by_tenant(
        &self,
        tenant_id: uuid::Uuid,
    ) -> crate::Result<Vec<crate::MarkerPosition>> {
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
        let rows: Vec<(uuid::Uuid, uuid::Uuid, Option<uuid::Uuid>, Option<uuid::Uuid>, Option<String>, Option<f64>)> =
            sqlx::query_as("SELECT id, tenant_id, variant_id, map_id, linkage_group_name, position FROM marker_positions WHERE tenant_id = $1")
                .bind(tenant_id).fetch_all(&mut *tx).await
                .map_err(|e| crate::ContractError::Internal(e.to_string()))?;
        tx.commit()
            .await
            .map_err(|e| crate::ContractError::Internal(e.to_string()))?;
        Ok(rows
            .into_iter()
            .map(
                |(id, tenant_id, variant_id, map_id, linkage_group_name, position)| {
                    crate::MarkerPosition {
                        id,
                        tenant_id,
                        variant_id,
                        map_id,
                        linkage_group_name,
                        position,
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
    ) -> crate::Result<Vec<crate::MarkerPosition>> {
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
        let rows: Vec<(uuid::Uuid, uuid::Uuid, Option<uuid::Uuid>, Option<uuid::Uuid>, Option<String>, Option<f64>)> =
            sqlx::query_as("SELECT id, tenant_id, variant_id, map_id, linkage_group_name, position FROM marker_positions WHERE tenant_id = $1 ORDER BY id LIMIT $2 OFFSET $3")
                .bind(tenant_id).bind(limit as i64).bind(offset as i64).fetch_all(&mut *tx).await
                .map_err(|e| crate::ContractError::Internal(e.to_string()))?;
        tx.commit()
            .await
            .map_err(|e| crate::ContractError::Internal(e.to_string()))?;
        Ok(rows
            .into_iter()
            .map(
                |(id, tenant_id, variant_id, map_id, linkage_group_name, position)| {
                    crate::MarkerPosition {
                        id,
                        tenant_id,
                        variant_id,
                        map_id,
                        linkage_group_name,
                        position,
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
            sqlx::query_as("SELECT COUNT(*) FROM marker_positions WHERE tenant_id = $1")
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
pub struct PgReferenceStore {
    pool: sqlx::PgPool,
}
impl PgReferenceStore {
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
impl crate::ReferenceStore for PgReferenceStore {
    async fn register(
        &self,
        tenant_id: Option<Uuid>,
        scope: String,
        input: crate::RegisterReference,
    ) -> crate::Result<crate::Reference> {
        if input.name.trim().is_empty() {
            return Err(crate::ContractError::Invalid("name required".into()));
        }
        // validate scope/owner
        match scope.as_str() {
            "platform" => {
                if tenant_id.is_some() {
                    return Err(crate::ContractError::Invalid(
                        "platform records must have no owner".into(),
                    ));
                }
            }
            "tenant" => {
                if tenant_id.is_none() {
                    return Err(crate::ContractError::Invalid(
                        "tenant records require owner".into(),
                    ));
                }
            }
            _ => {
                return Err(crate::ContractError::Invalid(
                    "invalid ownership scope".into(),
                ));
            }
        }
        let id = uuid::Uuid::now_v7();
        let mut tx = self
            .pool
            .begin()
            .await
            .map_err(|e| crate::ContractError::Internal(e.to_string()))?;
        if let Some(tid) = tenant_id {
            sqlx::query("SELECT set_config('app.current_tenant', $1, true)")
                .bind(tid.to_string())
                .execute(&mut *tx)
                .await
                .map_err(|e| crate::ContractError::Internal(e.to_string()))?;
        }
        // parent inheritance
        let mut scope = scope;
        let mut tenant_id = tenant_id;
        let reference_set_id = input.reference_set_id;
        if let Some(rsid) = reference_set_id {
            let row: Option<(String, Option<Uuid>)> = sqlx::query_as(
                "SELECT ownership_scope, owner_tenant_id FROM reference_sets WHERE id = $1",
            )
            .bind(rsid)
            .fetch_optional(&mut *tx)
            .await
            .map_err(|e| crate::ContractError::Internal(e.to_string()))?;
            match row {
                Some((pscope, powner)) => {
                    scope = pscope;
                    tenant_id = powner;
                }
                None => {
                    return Err(crate::ContractError::Invalid(
                        "reference set not found".into(),
                    ));
                }
            }
        }
        sqlx::query("INSERT INTO \"references\" (id, ownership_scope, owner_tenant_id, reference_set_id, name, length) VALUES ($1, $2, $3, $4, $5, $6)")
            .bind(id).bind(&scope).bind(tenant_id).bind(reference_set_id).bind(&input.name).bind(input.length)
            .execute(&mut *tx).await.map_err(|e| crate::ContractError::Internal(e.to_string()))?;
        tx.commit()
            .await
            .map_err(|e| crate::ContractError::Internal(e.to_string()))?;
        Ok(crate::Reference {
            id,
            ownership_scope: scope,
            owner_tenant_id: tenant_id,
            reference_set_id,
            name: input.name,
            length: input.length,
        })
    }
    async fn get(&self, id: uuid::Uuid) -> crate::Result<crate::Reference> {
        let row: Option<(uuid::Uuid, String, Option<uuid::Uuid>, Option<uuid::Uuid>, String, Option<i64>)> =
            sqlx::query_as("SELECT id, ownership_scope, owner_tenant_id, reference_set_id, name, length FROM \"references\" WHERE id = $1")
                .bind(id).fetch_optional(&self.pool).await
                .map_err(|e| crate::ContractError::Internal(e.to_string()))?;
        match row {
            Some((id, ownership_scope, owner_tenant_id, reference_set_id, name, length)) => {
                Ok(crate::Reference {
                    id,
                    ownership_scope,
                    owner_tenant_id,
                    reference_set_id,
                    name,
                    length,
                })
            }
            None => Err(crate::ContractError::NotFound),
        }
    }
    async fn get_visible(
        &self,
        tenant_id: Option<Uuid>,
        id: uuid::Uuid,
    ) -> crate::Result<crate::Reference> {
        let mut tx = self
            .pool
            .begin()
            .await
            .map_err(|e| crate::ContractError::Internal(e.to_string()))?;
        if let Some(tid) = tenant_id {
            sqlx::query("SELECT set_config('app.current_tenant', $1, true)")
                .bind(tid.to_string())
                .execute(&mut *tx)
                .await
                .map_err(|e| crate::ContractError::Internal(e.to_string()))?;
        }
        let row: Option<(uuid::Uuid, String, Option<uuid::Uuid>, Option<uuid::Uuid>, String, Option<i64>)> =
            sqlx::query_as("SELECT id, ownership_scope, owner_tenant_id, reference_set_id, name, length FROM \"references\" WHERE id = $1")
                .bind(id).fetch_optional(&mut *tx).await
                .map_err(|e| crate::ContractError::Internal(e.to_string()))?;
        tx.commit()
            .await
            .map_err(|e| crate::ContractError::Internal(e.to_string()))?;
        match row {
            Some((id, ownership_scope, owner_tenant_id, reference_set_id, name, length)) => {
                let r = crate::Reference {
                    id,
                    ownership_scope: ownership_scope.clone(),
                    owner_tenant_id,
                    reference_set_id,
                    name,
                    length,
                };
                if r.ownership_scope == "platform" || r.owner_tenant_id == tenant_id {
                    return Ok(r);
                }
                if let Some(rsid) = r.reference_set_id {
                    let mut tx = self
                        .pool
                        .begin()
                        .await
                        .map_err(|e| crate::ContractError::Internal(e.to_string()))?;
                    if let Some(tid) = tenant_id {
                        sqlx::query("SELECT set_config('app.current_tenant', $1, true)")
                            .bind(tid.to_string())
                            .execute(&mut *tx)
                            .await
                            .map_err(|e| crate::ContractError::Internal(e.to_string()))?;
                    }
                    let cnt: Option<(i64,)> = sqlx::query_as("SELECT COUNT(*) FROM reference_sets rs WHERE rs.id=$1 AND (rs.ownership_scope='platform' OR rs.owner_tenant_id=$2 OR EXISTS (SELECT 1 FROM reference_set_shares sh WHERE sh.reference_set_id=rs.id AND sh.recipient_tenant_id=$2 AND sh.status='active'))")
                        .bind(rsid).bind(tenant_id).fetch_optional(&mut *tx).await.map_err(|e| crate::ContractError::Internal(e.to_string()))?;
                    tx.commit()
                        .await
                        .map_err(|e| crate::ContractError::Internal(e.to_string()))?;
                    if cnt.map(|x| x.0 > 0).unwrap_or(false) {
                        return Ok(r);
                    }
                }
                Err(crate::ContractError::NotFound)
            }
            None => Err(crate::ContractError::NotFound),
        }
    }
    async fn list(&self) -> crate::Result<Vec<crate::Reference>> {
        let rows: Vec<(uuid::Uuid, String, Option<uuid::Uuid>, Option<uuid::Uuid>, String, Option<i64>)> =
            sqlx::query_as(
                "SELECT id, ownership_scope, owner_tenant_id, reference_set_id, name, length FROM \"references\"",
            )
            .fetch_all(&self.pool)
            .await
            .map_err(|e| crate::ContractError::Internal(e.to_string()))?;
        Ok(rows
            .into_iter()
            .map(
                |(id, ownership_scope, owner_tenant_id, reference_set_id, name, length)| {
                    crate::Reference {
                        id,
                        ownership_scope,
                        owner_tenant_id,
                        reference_set_id,
                        name,
                        length,
                    }
                },
            )
            .collect())
    }
    async fn list_visible(&self, tenant_id: Option<Uuid>) -> crate::Result<Vec<crate::Reference>> {
        let mut tx = self
            .pool
            .begin()
            .await
            .map_err(|e| crate::ContractError::Internal(e.to_string()))?;
        if let Some(tid) = tenant_id {
            sqlx::query("SELECT set_config('app.current_tenant', $1, true)")
                .bind(tid.to_string())
                .execute(&mut *tx)
                .await
                .map_err(|e| crate::ContractError::Internal(e.to_string()))?;
        }
        let rows: Vec<(uuid::Uuid, String, Option<uuid::Uuid>, Option<uuid::Uuid>, String, Option<i64>)> =
            sqlx::query_as(
                "SELECT id, ownership_scope, owner_tenant_id, reference_set_id, name, length FROM \"references\" WHERE ownership_scope='platform' OR owner_tenant_id=$1 OR reference_set_id IN (SELECT rs.id FROM reference_sets rs WHERE rs.ownership_scope='platform' OR rs.owner_tenant_id=$1 OR EXISTS (SELECT 1 FROM reference_set_shares sh WHERE sh.reference_set_id=rs.id AND sh.recipient_tenant_id=$1 AND sh.status='active'))"
            )
            .bind(tenant_id).fetch_all(&mut *tx).await
            .map_err(|e| crate::ContractError::Internal(e.to_string()))?;
        tx.commit()
            .await
            .map_err(|e| crate::ContractError::Internal(e.to_string()))?;
        Ok(rows
            .into_iter()
            .map(
                |(id, ownership_scope, owner_tenant_id, reference_set_id, name, length)| {
                    crate::Reference {
                        id,
                        ownership_scope,
                        owner_tenant_id,
                        reference_set_id,
                        name,
                        length,
                    }
                },
            )
            .collect())
    }
}

macro_rules! plate_fields {
    () => {
        "id, tenant_id, name, plate_format, plate_barcode, sample_type,
         registered_by, (extract(epoch FROM registered_at) * 1000)::bigint AS registered_at_ms"
    };
}
macro_rules! plate_filter {
    () => {
        "tenant_id=$1 AND ($2::uuid IS NULL OR id=$2)
         AND ($3::text IS NULL OR name=$3) AND ($4::text IS NULL OR plate_barcode=$4)
         AND ($5::text IS NULL OR position(lower($5) in lower(name)) > 0
              OR position(lower($5) in lower(plate_barcode)) > 0)"
    };
}

#[derive(sqlx::FromRow)]
struct PlateRow {
    id: Uuid,
    tenant_id: Uuid,
    name: String,
    plate_format: Option<String>,
    plate_barcode: Option<String>,
    sample_type: Option<String>,
    registered_by: Option<sqlx::types::Json<aum_contracts::PlateRegistrar>>,
    registered_at_ms: Option<i64>,
}

impl From<PlateRow> for crate::Plate {
    fn from(row: PlateRow) -> Self {
        Self {
            id: row.id,
            tenant_id: row.tenant_id,
            name: row.name,
            plate_format: row.plate_format,
            plate_barcode: row.plate_barcode,
            sample_type: row.sample_type,
            registered_by: row.registered_by.map(|actor| actor.0),
            registered_at_ms: row.registered_at_ms,
        }
    }
}

macro_rules! well_fields {
    () => {
        "well, sample_id, accession_id, assigned_by,
          (extract(epoch FROM assigned_at) * 1000)::bigint AS assigned_at_ms"
    };
}

#[derive(sqlx::FromRow)]
struct WellRow {
    well: String,
    revision: i32,
    sample_id: Uuid,
    accession_id: Uuid,
    assigned_by: sqlx::types::Json<PlateRegistrar>,
    assigned_at_ms: i64,
}

impl From<WellRow> for PlateWellAssignment {
    fn from(row: WellRow) -> Self {
        Self {
            well: row.well,
            revision: row.revision,
            sample_id: row.sample_id,
            accession_id: row.accession_id,
            assigned_by: row.assigned_by.0,
            assigned_at_ms: row.assigned_at_ms,
        }
    }
}

#[derive(sqlx::FromRow)]
struct OriginalWellRow {
    request_id: Uuid,
    #[sqlx(flatten)]
    assignment: WellRow,
}

#[derive(sqlx::FromRow)]
struct WellCorrectionRow {
    previous_sample_id: Uuid,
    previous_accession_id: Uuid,
    reason: String,
    #[sqlx(flatten)]
    assignment: WellRow,
}

impl From<WellCorrectionRow> for PlateWellCorrection {
    fn from(row: WellCorrectionRow) -> Self {
        Self {
            previous_sample_id: row.previous_sample_id,
            previous_accession_id: row.previous_accession_id,
            reason: row.reason,
            assignment: row.assignment.into(),
        }
    }
}

macro_rules! correction_fields {
    () => {
        concat!(
            "revision, previous_sample_id, previous_accession_id, reason, ",
            well_fields!()
        )
    };
}

async fn correction_by_request(
    connection: &mut sqlx::PgConnection,
    tenant_id: Uuid,
    plate_id: Uuid,
    request_id: Uuid,
) -> Result<Option<WellCorrectionRow>> {
    sqlx::query_as(concat!(
        "SELECT ",
        correction_fields!(),
        " FROM plate_well_corrections WHERE tenant_id=$1 AND plate_id=$2 AND request_id=$3",
    ))
    .bind(tenant_id)
    .bind(plate_id)
    .bind(request_id)
    .fetch_optional(connection)
    .await
    .map_err(plate_db_error)
}

async fn current_wells(
    connection: &mut sqlx::PgConnection,
    tenant_id: Uuid,
    plate_id: Uuid,
    well: Option<&str>,
) -> Result<Vec<WellRow>> {
    sqlx::query_as(concat!(
        "SELECT original.well, COALESCE(latest.revision, 0) AS revision,
                COALESCE(latest.sample_id, original.sample_id) AS sample_id,
                COALESCE(latest.accession_id, original.accession_id) AS accession_id,
                COALESCE(latest.assigned_by, original.assigned_by) AS assigned_by,
                (extract(epoch FROM COALESCE(latest.assigned_at, original.assigned_at)) * 1000)::bigint AS assigned_at_ms",
        current_well_source!(),
        "WHERE original.tenant_id=$1 AND original.plate_id=$2 AND ($3::text IS NULL OR original.well=$3)
         ORDER BY original.well",
    ))
    .bind(tenant_id)
    .bind(plate_id)
    .bind(well)
    .fetch_all(connection)
    .await
    .map_err(plate_db_error)
}

fn plate_db_error(error: sqlx::Error) -> ContractError {
    match error
        .as_database_error()
        .and_then(|error| error.constraint())
    {
        Some("plates_tenant_barcode_key") => crate::plate_registration::barcode_conflict(),
        _ => ContractError::Internal(error.to_string()),
    }
}

/// PostgreSQL-backed store.
pub struct PgPlateStore {
    pool: sqlx::PgPool,
}

impl PgPlateStore {
    /// Create a new PostgreSQL store with the given connection pool.
    pub fn new(pool: sqlx::PgPool) -> Self {
        Self { pool }
    }

    async fn transaction(
        &self,
        tenant_id: Uuid,
        read_snapshot: bool,
    ) -> Result<sqlx::Transaction<'_, sqlx::Postgres>> {
        let mut tx = self.pool.begin().await.map_err(plate_db_error)?;
        if read_snapshot {
            sqlx::query("SET TRANSACTION ISOLATION LEVEL REPEATABLE READ READ ONLY")
                .execute(&mut *tx)
                .await
                .map_err(plate_db_error)?;
        }
        sqlx::query("SELECT set_config('app.current_tenant', $1, true)")
            .bind(tenant_id.to_string())
            .execute(&mut *tx)
            .await
            .map_err(plate_db_error)?;
        Ok(tx)
    }
}

#[async_trait::async_trait]
impl crate::PlateStore for PgPlateStore {
    async fn register(
        &self,
        tenant_id: Uuid,
        input: crate::RegisterPlate,
        actor: aum_contracts::PlateRegistrar,
    ) -> Result<crate::Plate> {
        let input = crate::plate_registration::validate(input)?;
        let mut tx = self.transaction(tenant_id, false).await?;
        let insert = concat!(
            "INSERT INTO plates (id, tenant_id, name, plate_format, plate_barcode, sample_type,
                    request_id, registered_by, registered_at)
             VALUES ($1,$2,$3,$4,$5,$6,$7,$8,clock_timestamp())
             ON CONFLICT (tenant_id, request_id) WHERE request_id IS NOT NULL DO NOTHING
             RETURNING ",
            plate_fields!(),
        );
        let created: Option<PlateRow> = sqlx::query_as(insert)
            .bind(Uuid::now_v7())
            .bind(tenant_id)
            .bind(&input.name)
            .bind(&input.plate_format)
            .bind(&input.plate_barcode)
            .bind(&input.sample_type)
            .bind(input.request_id)
            .bind(sqlx::types::Json(&actor))
            .fetch_optional(&mut *tx)
            .await
            .map_err(plate_db_error)?;
        let plate = match created {
            Some(row) => row.into(),
            None => {
                let query = concat!(
                    "SELECT ",
                    plate_fields!(),
                    " FROM plates WHERE tenant_id=$1 AND request_id=$2"
                );
                let existing: PlateRow = sqlx::query_as(query)
                    .bind(tenant_id)
                    .bind(input.request_id)
                    .fetch_one(&mut *tx)
                    .await
                    .map_err(plate_db_error)?;
                crate::plate_registration::replay(existing.into(), &input, &actor)?
            }
        };
        tx.commit().await.map_err(plate_db_error)?;
        Ok(plate)
    }

    async fn get(&self, tenant_id: Uuid, id: Uuid) -> Result<crate::Plate> {
        let mut tx = self.transaction(tenant_id, false).await?;
        let query = concat!(
            "SELECT ",
            plate_fields!(),
            " FROM plates WHERE tenant_id=$1 AND id=$2"
        );
        let row: PlateRow = sqlx::query_as(query)
            .bind(tenant_id)
            .bind(id)
            .fetch_optional(&mut *tx)
            .await
            .map_err(plate_db_error)?
            .ok_or(ContractError::NotFound)?;
        tx.commit().await.map_err(plate_db_error)?;
        Ok(row.into())
    }

    async fn assign_well(
        &self,
        tenant_id: Uuid,
        plate_id: Uuid,
        mut input: AssignPlateWell,
        sample: Sample,
        actor: PlateRegistrar,
    ) -> Result<PlateWellAssignment> {
        let plate = self.get(tenant_id, plate_id).await?;
        crate::plate_wells::require_96(&plate)?;
        input.well = crate::plate_wells::canonical_well(&input.well)?;
        let accession = crate::plate_wells::accession(tenant_id, &sample, input.sample_id)?;
        let mut tx = self.transaction(tenant_id, false).await?;
        let created: Option<WellRow> = sqlx::query_as(concat!(
            "INSERT INTO plate_well_assignments (tenant_id, plate_id, well, sample_id, accession_id, request_id, assigned_by)
             VALUES ($1,$2,$3,$4,$5,$6,$7) ON CONFLICT DO NOTHING RETURNING 0 AS revision, ", well_fields!(),
        )).bind(tenant_id).bind(plate_id).bind(&input.well).bind(sample.id).bind(accession)
           .bind(input.request_id).bind(sqlx::types::Json(&actor))
           .fetch_optional(&mut *tx).await.map_err(plate_db_error)?;
        let result = match created {
            Some(row) => row.into(),
            None => {
                let row: OriginalWellRow = sqlx::query_as(concat!(
                    "SELECT request_id, 0 AS revision, ",
                    well_fields!(),
                    " FROM plate_well_assignments
                     WHERE tenant_id=$1 AND plate_id=$2 AND (well=$3 OR request_id=$4)
                     ORDER BY (request_id=$4) DESC LIMIT 1",
                ))
                .bind(tenant_id)
                .bind(plate_id)
                .bind(&input.well)
                .bind(input.request_id)
                .fetch_one(&mut *tx)
                .await
                .map_err(plate_db_error)?;
                crate::plate_wells::replay(row.assignment.into(), row.request_id, &input, &actor)?
            }
        };
        tx.commit().await.map_err(plate_db_error)?;
        Ok(result)
    }

    async fn wells(&self, tenant_id: Uuid, plate_id: Uuid) -> Result<Vec<PlateWellAssignment>> {
        self.get(tenant_id, plate_id).await?;
        let mut tx = self.transaction(tenant_id, false).await?;
        let rows = current_wells(&mut tx, tenant_id, plate_id, None).await?;
        tx.commit().await.map_err(plate_db_error)?;
        Ok(rows.into_iter().map(Into::into).collect())
    }

    async fn correct_well(
        &self,
        tenant_id: Uuid,
        plate_id: Uuid,
        well: &str,
        mut input: CorrectPlateWell,
        sample: Sample,
        actor: PlateRegistrar,
    ) -> Result<PlateWellCorrection> {
        use crate::plate_wells;

        let plate = self.get(tenant_id, plate_id).await?;
        plate_wells::require_96(&plate)?;
        let well = plate_wells::canonical_well(well)?;
        plate_wells::validate_correction(&mut input)?;
        let accession_id = plate_wells::accession(tenant_id, &sample, input.sample_id)?;
        let mut tx = self.transaction(tenant_id, false).await?;
        let current: PlateWellAssignment = current_wells(&mut tx, tenant_id, plate_id, Some(&well))
            .await?
            .pop()
            .ok_or(ContractError::NotFound)?
            .into();
        if let Some(row) =
            correction_by_request(&mut tx, tenant_id, plate_id, input.request_id).await?
        {
            let replay = plate_wells::replay_correction(row.into(), &well, &input, &actor)?;
            tx.commit().await.map_err(plate_db_error)?;
            return Ok(replay);
        }
        let revision = plate_wells::next_revision(&current, &input)?;
        let created: Option<WellCorrectionRow> = sqlx::query_as(concat!(
            "INSERT INTO plate_well_corrections
             (tenant_id, plate_id, well, revision, request_id, previous_sample_id, previous_accession_id,
              sample_id, accession_id, reason, assigned_by)
             VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$9,$10,$11) ON CONFLICT DO NOTHING RETURNING ",
            correction_fields!(),
        ))
        .bind(tenant_id)
        .bind(plate_id)
        .bind(&well)
        .bind(revision)
        .bind(input.request_id)
        .bind(current.sample_id)
        .bind(current.accession_id)
        .bind(sample.id)
        .bind(accession_id)
        .bind(&input.reason)
        .bind(sqlx::types::Json(&actor))
        .fetch_optional(&mut *tx)
        .await
        .map_err(plate_db_error)?;
        // The unique well/revision key only lets one correction win from the reviewed version.
        let correction = match created {
            Some(row) => row.into(),
            None => {
                let row = correction_by_request(&mut tx, tenant_id, plate_id, input.request_id)
                    .await?
                    .ok_or_else(plate_wells::stale_correction)?;
                plate_wells::replay_correction(row.into(), &well, &input, &actor)?
            }
        };
        tx.commit().await.map_err(plate_db_error)?;
        Ok(correction)
    }

    async fn well_history(
        &self,
        tenant_id: Uuid,
        plate_id: Uuid,
        well: &str,
    ) -> Result<PlateWellHistory> {
        self.get(tenant_id, plate_id).await?;
        let well = crate::plate_wells::canonical_well(well)?;
        let mut tx = self.transaction(tenant_id, false).await?;
        let original: WellRow = sqlx::query_as(concat!(
            "SELECT 0 AS revision, ",
            well_fields!(),
            " FROM plate_well_assignments WHERE tenant_id=$1 AND plate_id=$2 AND well=$3",
        ))
        .bind(tenant_id)
        .bind(plate_id)
        .bind(&well)
        .fetch_optional(&mut *tx)
        .await
        .map_err(plate_db_error)?
        .ok_or(ContractError::NotFound)?;
        let corrections: Vec<WellCorrectionRow> = sqlx::query_as(concat!(
            "SELECT ", correction_fields!(),
            " FROM plate_well_corrections WHERE tenant_id=$1 AND plate_id=$2 AND well=$3 ORDER BY revision",
        ))
        .bind(tenant_id)
        .bind(plate_id)
        .bind(&well)
        .fetch_all(&mut *tx)
        .await
        .map_err(plate_db_error)?;
        tx.commit().await.map_err(plate_db_error)?;
        Ok(PlateWellHistory {
            original: original.into(),
            corrections: corrections.into_iter().map(Into::into).collect(),
        })
    }

    async fn list_by_tenant(&self, tenant_id: Uuid) -> Result<Vec<crate::Plate>> {
        let (_, rows) = self
            .find_page(
                tenant_id,
                aum_contracts::PlateFilters::default(),
                i64::MAX as usize,
                0,
            )
            .await?;
        Ok(rows)
    }

    async fn find_page(
        &self,
        tenant_id: Uuid,
        filters: aum_contracts::PlateFilters,
        limit: usize,
        offset: usize,
    ) -> Result<(usize, Vec<crate::Plate>)> {
        let mut tx = self.transaction(tenant_id, true).await?;
        let count = concat!("SELECT count(*) FROM plates WHERE ", plate_filter!());
        let total: i64 = sqlx::query_scalar(count)
            .bind(tenant_id)
            .bind(filters.id)
            .bind(&filters.name)
            .bind(&filters.barcode)
            .bind(&filters.search)
            .fetch_one(&mut *tx)
            .await
            .map_err(plate_db_error)?;
        let query = concat!(
            "SELECT ",
            plate_fields!(),
            " FROM plates WHERE ",
            plate_filter!(),
            " ORDER BY id DESC LIMIT $6 OFFSET $7"
        );
        let rows: Vec<PlateRow> = sqlx::query_as(query)
            .bind(tenant_id)
            .bind(filters.id)
            .bind(filters.name)
            .bind(filters.barcode)
            .bind(filters.search)
            .bind(limit.min(i64::MAX as usize) as i64)
            .bind(offset.min(i64::MAX as usize) as i64)
            .fetch_all(&mut *tx)
            .await
            .map_err(plate_db_error)?;
        tx.commit().await.map_err(plate_db_error)?;
        Ok((total as usize, rows.into_iter().map(Into::into).collect()))
    }

    async fn count(&self, tenant_id: Uuid) -> Result<usize> {
        let mut tx = self.transaction(tenant_id, false).await?;
        let rows: i64 = sqlx::query_scalar("SELECT count(*) FROM plates WHERE tenant_id=$1")
            .bind(tenant_id)
            .fetch_one(&mut *tx)
            .await
            .map_err(plate_db_error)?;
        tx.commit().await.map_err(plate_db_error)?;
        Ok(rows as usize)
    }
}

/// PostgreSQL-backed store.
pub struct PgReferenceSetStore {
    pool: sqlx::PgPool,
}
impl PgReferenceSetStore {
    /// Create a new PostgreSQL store with the given connection pool.
    pub fn new(pool: sqlx::PgPool) -> Self {
        Self { pool }
    }
    /// Run database migrations for this store.
    pub async fn migrate(&self) -> crate::Result<()> {
        Ok(())
    }
}
type ReferenceSetRow = (
    Uuid,
    String,
    Option<Uuid>,
    String,
    Option<String>,
    Option<String>,
    Option<String>,
);

macro_rules! reference_set_columns {
    () => {
        "id, ownership_scope, owner_tenant_id, name, assembly_pui, source_uri, source_sha256"
    };
}

fn reference_set_from_row(
    (id, ownership_scope, owner_tenant_id, name, assembly_pui, source_uri, source_sha256): ReferenceSetRow,
) -> crate::ReferenceSet {
    crate::ReferenceSet {
        id,
        ownership_scope,
        owner_tenant_id,
        name,
        assembly_pui,
        source_uri,
        source_sha256,
    }
}

#[async_trait::async_trait]
impl crate::ReferenceSetStore for PgReferenceSetStore {
    async fn register(
        &self,
        tenant_id: Option<Uuid>,
        scope: String,
        input: crate::RegisterReferenceSet,
    ) -> crate::Result<crate::ReferenceSet> {
        if input.name.trim().is_empty() {
            return Err(crate::ContractError::Invalid("name required".into()));
        }
        match scope.as_str() {
            "platform" => {
                if tenant_id.is_some() {
                    return Err(crate::ContractError::Invalid(
                        "platform records must have no owner".into(),
                    ));
                }
            }
            "tenant" => {
                if tenant_id.is_none() {
                    return Err(crate::ContractError::Invalid(
                        "tenant records require owner".into(),
                    ));
                }
            }
            _ => {
                return Err(crate::ContractError::Invalid(
                    "invalid ownership scope".into(),
                ));
            }
        }
        crate::validate_reference_source(&input)?;
        let id = uuid::Uuid::now_v7();
        let mut tx = self
            .pool
            .begin()
            .await
            .map_err(|e| crate::ContractError::Internal(e.to_string()))?;
        if let Some(tid) = tenant_id {
            sqlx::query("SELECT set_config('app.current_tenant', $1, true)")
                .bind(tid.to_string())
                .execute(&mut *tx)
                .await
                .map_err(|e| crate::ContractError::Internal(e.to_string()))?;
        }
        sqlx::query("INSERT INTO reference_sets (id, ownership_scope, owner_tenant_id, name, assembly_pui, source_uri, source_sha256)
                     VALUES ($1, $2, $3, $4, $5, $6, $7)")
            .bind(id).bind(&scope).bind(tenant_id).bind(&input.name).bind(&input.assembly_pui)
            .bind(&input.source_uri).bind(&input.source_sha256)
            .execute(&mut *tx).await.map_err(|error| {
                if error.as_database_error().is_some_and(|error| matches!(
                    error.constraint(),
                    Some("reference_sets_owner_assembly_pui_key" | "reference_sets_platform_assembly_pui_key")
                )) {
                    ContractError::Conflict("Assembly PUI already exists in this catalog".into())
                } else {
                    reference_catalog::db_error(error)
                }
            })?;
        tx.commit()
            .await
            .map_err(|e| crate::ContractError::Internal(e.to_string()))?;
        Ok(crate::ReferenceSet {
            id,
            ownership_scope: scope,
            owner_tenant_id: tenant_id,
            name: input.name,
            assembly_pui: input.assembly_pui,
            source_uri: input.source_uri,
            source_sha256: input.source_sha256,
        })
    }
    async fn get(&self, id: Uuid) -> crate::Result<crate::ReferenceSet> {
        sqlx::query_as::<_, ReferenceSetRow>(concat!(
            "SELECT ",
            reference_set_columns!(),
            " FROM reference_sets WHERE id=$1"
        ))
        .bind(id)
        .fetch_optional(&self.pool)
        .await
        .map_err(reference_catalog::db_error)?
        .map(reference_set_from_row)
        .ok_or(ContractError::NotFound)
    }

    async fn get_visible(
        &self,
        tenant_id: Option<Uuid>,
        id: Uuid,
    ) -> crate::Result<crate::ReferenceSet> {
        let mut tx = reference_catalog::catalog_tx(&self.pool, tenant_id).await?;
        let row = sqlx::query_as::<_, ReferenceSetRow>(concat!(
            "SELECT ",
            reference_set_columns!(),
            " FROM reference_sets rs WHERE ",
            visible_reference_set!(),
            " AND rs.id=$2"
        ))
        .bind(tenant_id)
        .bind(id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(reference_catalog::db_error)?
        .ok_or(ContractError::NotFound)?;
        tx.commit().await.map_err(reference_catalog::db_error)?;
        Ok(reference_set_from_row(row))
    }

    async fn list(&self) -> crate::Result<Vec<crate::ReferenceSet>> {
        sqlx::query_as::<_, ReferenceSetRow>(concat!(
            "SELECT ",
            reference_set_columns!(),
            " FROM reference_sets"
        ))
        .fetch_all(&self.pool)
        .await
        .map(|rows| rows.into_iter().map(reference_set_from_row).collect())
        .map_err(reference_catalog::db_error)
    }

    async fn list_visible(
        &self,
        tenant_id: Option<Uuid>,
    ) -> crate::Result<Vec<crate::ReferenceSet>> {
        let mut tx = reference_catalog::catalog_tx(&self.pool, tenant_id).await?;
        let rows = sqlx::query_as::<_, ReferenceSetRow>(concat!(
            "SELECT ",
            reference_set_columns!(),
            " FROM reference_sets rs WHERE ",
            visible_reference_set!()
        ))
        .bind(tenant_id)
        .fetch_all(&mut *tx)
        .await
        .map_err(reference_catalog::db_error)?;
        tx.commit().await.map_err(reference_catalog::db_error)?;
        Ok(rows.into_iter().map(reference_set_from_row).collect())
    }

    async fn grant_share(
        &self,
        owner_tenant_id: Uuid,
        granted_by: Option<Uuid>,
        input: crate::RegisterReferenceSetShare,
    ) -> crate::Result<crate::ReferenceSetShare> {
        if input.recipient_tenant_id == owner_tenant_id {
            return Err(ContractError::Invalid("cannot grant to self".into()));
        }
        let id = Uuid::now_v7();
        let mut tx = reference_catalog::catalog_tx(&self.pool, Some(owner_tenant_id)).await?;
        let created_at: Option<i64> = sqlx::query_scalar(
            "INSERT INTO reference_set_shares (id, reference_set_id, owner_tenant_id, recipient_tenant_id, granted_by)
             SELECT $1, rs.id, rs.owner_tenant_id, $4, $5 FROM reference_sets rs
             WHERE rs.id=$2 AND rs.owner_tenant_id=$3 AND rs.ownership_scope='tenant'
             RETURNING floor(extract(epoch FROM created_at))::bigint",
        )
        .bind(id)
        .bind(input.reference_set_id)
        .bind(owner_tenant_id)
        .bind(input.recipient_tenant_id)
        .bind(granted_by)
        .fetch_optional(&mut *tx)
        .await
        .map_err(reference_catalog::db_error)?;
        let created_at = created_at.ok_or(ContractError::NotFound)?;
        tx.commit().await.map_err(reference_catalog::db_error)?;
        Ok(crate::ReferenceSetShare {
            id,
            reference_set_id: input.reference_set_id,
            owner_tenant_id,
            recipient_tenant_id: input.recipient_tenant_id,
            granted_by,
            created_at,
            status: "active".into(),
        })
    }
    async fn revoke_share(
        &self,
        owner_tenant_id: Uuid,
        reference_set_id: Uuid,
        recipient_tenant_id: Uuid,
    ) -> crate::Result<()> {
        let mut tx = self
            .pool
            .begin()
            .await
            .map_err(|e| crate::ContractError::Internal(e.to_string()))?;
        sqlx::query("SELECT set_config('app.current_tenant', $1, true)")
            .bind(owner_tenant_id.to_string())
            .execute(&mut *tx)
            .await
            .map_err(|e| crate::ContractError::Internal(e.to_string()))?;
        sqlx::query("UPDATE reference_set_shares SET status='revoked' WHERE reference_set_id=$1 AND owner_tenant_id=$2 AND recipient_tenant_id=$3 AND status='active'")
            .bind(reference_set_id).bind(owner_tenant_id).bind(recipient_tenant_id).execute(&mut *tx).await.map_err(|e| crate::ContractError::Internal(e.to_string()))?;
        tx.commit()
            .await
            .map_err(|e| crate::ContractError::Internal(e.to_string()))?;
        Ok(())
    }
    async fn list_shares(
        &self,
        owner_tenant_id: Uuid,
        reference_set_id: Uuid,
    ) -> crate::Result<Vec<crate::ReferenceSetShare>> {
        let mut tx = self
            .pool
            .begin()
            .await
            .map_err(|e| crate::ContractError::Internal(e.to_string()))?;
        sqlx::query("SELECT set_config('app.current_tenant', $1, true)")
            .bind(owner_tenant_id.to_string())
            .execute(&mut *tx)
            .await
            .map_err(|e| crate::ContractError::Internal(e.to_string()))?;
        let rows: Vec<(uuid::Uuid, uuid::Uuid, uuid::Uuid, uuid::Uuid, Option<uuid::Uuid>, f64, String)> = sqlx::query_as(
            "SELECT id, reference_set_id, owner_tenant_id, recipient_tenant_id, granted_by, EXTRACT(EPOCH FROM created_at)::double precision, status FROM reference_set_shares WHERE owner_tenant_id=$1 AND reference_set_id=$2"
        )
        .bind(owner_tenant_id).bind(reference_set_id).fetch_all(&mut *tx).await
        .map_err(|e| crate::ContractError::Internal(e.to_string()))?;
        tx.commit()
            .await
            .map_err(|e| crate::ContractError::Internal(e.to_string()))?;
        Ok(rows
            .into_iter()
            .map(|(id, rsid, owner, recipient, granted, created, status)| {
                crate::ReferenceSetShare {
                    id,
                    reference_set_id: rsid,
                    owner_tenant_id: owner,
                    recipient_tenant_id: recipient,
                    granted_by: granted,
                    created_at: created as i64,
                    status,
                }
            })
            .collect())
    }
    async fn has_share(
        &self,
        recipient_tenant_id: Uuid,
        reference_set_id: Uuid,
    ) -> crate::Result<bool> {
        let row: Option<(i64,)> = sqlx::query_as(
            "SELECT COUNT(*) FROM reference_set_shares WHERE reference_set_id=$1 AND recipient_tenant_id=$2 AND status='active'"
        )
        .bind(reference_set_id).bind(recipient_tenant_id).fetch_optional(&self.pool).await
        .map_err(|e| crate::ContractError::Internal(e.to_string()))?;
        Ok(row.map(|x| x.0 > 0).unwrap_or(false))
    }
}

/// PostgreSQL-backed store.
pub struct PgGenomeMapStore {
    pool: sqlx::PgPool,
}
impl PgGenomeMapStore {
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
impl crate::GenomeMapStore for PgGenomeMapStore {
    async fn register(
        &self,
        tenant_id: Option<Uuid>,
        scope: String,
        input: crate::RegisterGenomeMap,
    ) -> crate::Result<crate::GenomeMap> {
        if input.name.trim().is_empty() {
            return Err(crate::ContractError::Invalid("name required".into()));
        }
        match scope.as_str() {
            "platform" => {
                if tenant_id.is_some() {
                    return Err(crate::ContractError::Invalid(
                        "platform records must have no owner".into(),
                    ));
                }
            }
            "tenant" => {
                if tenant_id.is_none() {
                    return Err(crate::ContractError::Invalid(
                        "tenant records require owner".into(),
                    ));
                }
            }
            _ => {
                return Err(crate::ContractError::Invalid(
                    "invalid ownership scope".into(),
                ));
            }
        }
        let id = uuid::Uuid::now_v7();
        let mut tx = self
            .pool
            .begin()
            .await
            .map_err(|e| crate::ContractError::Internal(e.to_string()))?;
        if let Some(tid) = tenant_id {
            sqlx::query("SELECT set_config('app.current_tenant', $1, true)")
                .bind(tid.to_string())
                .execute(&mut *tx)
                .await
                .map_err(|e| crate::ContractError::Internal(e.to_string()))?;
        }
        let mut scope = scope;
        let mut tenant_id = tenant_id;
        let reference_set_id = input.reference_set_id;
        if let Some(rsid) = reference_set_id {
            let row: Option<(String, Option<Uuid>)> = sqlx::query_as(
                "SELECT ownership_scope, owner_tenant_id FROM reference_sets WHERE id = $1",
            )
            .bind(rsid)
            .fetch_optional(&mut *tx)
            .await
            .map_err(|e| crate::ContractError::Internal(e.to_string()))?;
            match row {
                Some((pscope, powner)) => {
                    scope = pscope;
                    tenant_id = powner;
                }
                None => {
                    return Err(crate::ContractError::Invalid(
                        "reference set not found".into(),
                    ));
                }
            }
        }
        sqlx::query("INSERT INTO genome_maps (id, ownership_scope, owner_tenant_id, reference_set_id, name, species) VALUES ($1, $2, $3, $4, $5, $6)")
            .bind(id).bind(&scope).bind(tenant_id).bind(reference_set_id).bind(&input.name).bind(&input.species)
            .execute(&mut *tx).await.map_err(|e| crate::ContractError::Internal(e.to_string()))?;
        tx.commit()
            .await
            .map_err(|e| crate::ContractError::Internal(e.to_string()))?;
        Ok(crate::GenomeMap {
            id,
            ownership_scope: scope,
            owner_tenant_id: tenant_id,
            reference_set_id,
            name: input.name,
            species: input.species,
        })
    }
    async fn get(&self, id: uuid::Uuid) -> crate::Result<crate::GenomeMap> {
        let row: Option<(uuid::Uuid, String, Option<uuid::Uuid>, Option<uuid::Uuid>, String, Option<String>)> =
            sqlx::query_as("SELECT id, ownership_scope, owner_tenant_id, reference_set_id, name, species FROM genome_maps WHERE id = $1")
                .bind(id).fetch_optional(&self.pool).await
                .map_err(|e| crate::ContractError::Internal(e.to_string()))?;
        match row {
            Some((id, ownership_scope, owner_tenant_id, reference_set_id, name, species)) => {
                Ok(crate::GenomeMap {
                    id,
                    ownership_scope,
                    owner_tenant_id,
                    reference_set_id,
                    name,
                    species,
                })
            }
            None => Err(crate::ContractError::NotFound),
        }
    }
    async fn get_visible(
        &self,
        tenant_id: Option<Uuid>,
        id: uuid::Uuid,
    ) -> crate::Result<crate::GenomeMap> {
        let mut tx = self
            .pool
            .begin()
            .await
            .map_err(|e| crate::ContractError::Internal(e.to_string()))?;
        if let Some(tid) = tenant_id {
            sqlx::query("SELECT set_config('app.current_tenant', $1, true)")
                .bind(tid.to_string())
                .execute(&mut *tx)
                .await
                .map_err(|e| crate::ContractError::Internal(e.to_string()))?;
        }
        let row: Option<(uuid::Uuid, String, Option<uuid::Uuid>, Option<uuid::Uuid>, String, Option<String>)> =
            sqlx::query_as("SELECT id, ownership_scope, owner_tenant_id, reference_set_id, name, species FROM genome_maps WHERE id=$1")
                .bind(id).fetch_optional(&mut *tx).await.map_err(|e| crate::ContractError::Internal(e.to_string()))?;
        tx.commit()
            .await
            .map_err(|e| crate::ContractError::Internal(e.to_string()))?;
        match row {
            Some((id, ownership_scope, owner_tenant_id, reference_set_id, name, species)) => {
                let g = crate::GenomeMap {
                    id,
                    ownership_scope: ownership_scope.clone(),
                    owner_tenant_id,
                    reference_set_id,
                    name,
                    species,
                };
                if g.ownership_scope == "platform" || g.owner_tenant_id == tenant_id {
                    return Ok(g);
                }
                if let Some(rsid) = g.reference_set_id {
                    let mut tx = self
                        .pool
                        .begin()
                        .await
                        .map_err(|e| crate::ContractError::Internal(e.to_string()))?;
                    if let Some(tid) = tenant_id {
                        sqlx::query("SELECT set_config('app.current_tenant', $1, true)")
                            .bind(tid.to_string())
                            .execute(&mut *tx)
                            .await
                            .map_err(|e| crate::ContractError::Internal(e.to_string()))?;
                    }
                    let cnt: Option<(i64,)> = sqlx::query_as("SELECT COUNT(*) FROM reference_sets rs WHERE rs.id=$1 AND (rs.ownership_scope='platform' OR rs.owner_tenant_id=$2 OR EXISTS (SELECT 1 FROM reference_set_shares sh WHERE sh.reference_set_id=rs.id AND sh.recipient_tenant_id=$2 AND sh.status='active'))")
                        .bind(rsid).bind(tenant_id).fetch_optional(&mut *tx).await.map_err(|e| crate::ContractError::Internal(e.to_string()))?;
                    tx.commit()
                        .await
                        .map_err(|e| crate::ContractError::Internal(e.to_string()))?;
                    if cnt.map(|x| x.0 > 0).unwrap_or(false) {
                        return Ok(g);
                    }
                }
                Err(crate::ContractError::NotFound)
            }
            None => Err(crate::ContractError::NotFound),
        }
    }
    async fn list(&self) -> crate::Result<Vec<crate::GenomeMap>> {
        let rows: Vec<(uuid::Uuid, String, Option<uuid::Uuid>, Option<uuid::Uuid>, String, Option<String>)> =
            sqlx::query_as("SELECT id, ownership_scope, owner_tenant_id, reference_set_id, name, species FROM genome_maps")
                .fetch_all(&self.pool)
                .await
                .map_err(|e| crate::ContractError::Internal(e.to_string()))?;
        Ok(rows
            .into_iter()
            .map(
                |(id, ownership_scope, owner_tenant_id, reference_set_id, name, species)| {
                    crate::GenomeMap {
                        id,
                        ownership_scope,
                        owner_tenant_id,
                        reference_set_id,
                        name,
                        species,
                    }
                },
            )
            .collect())
    }
    async fn list_visible(&self, tenant_id: Option<Uuid>) -> crate::Result<Vec<crate::GenomeMap>> {
        let mut tx = self
            .pool
            .begin()
            .await
            .map_err(|e| crate::ContractError::Internal(e.to_string()))?;
        if let Some(tid) = tenant_id {
            sqlx::query("SELECT set_config('app.current_tenant', $1, true)")
                .bind(tid.to_string())
                .execute(&mut *tx)
                .await
                .map_err(|e| crate::ContractError::Internal(e.to_string()))?;
        }
        let rows: Vec<(uuid::Uuid, String, Option<uuid::Uuid>, Option<uuid::Uuid>, String, Option<String>)> =
            sqlx::query_as("SELECT id, ownership_scope, owner_tenant_id, reference_set_id, name, species FROM genome_maps WHERE ownership_scope='platform' OR owner_tenant_id=$1 OR reference_set_id IN (SELECT rs.id FROM reference_sets rs WHERE rs.ownership_scope='platform' OR rs.owner_tenant_id=$1 OR EXISTS (SELECT 1 FROM reference_set_shares sh WHERE sh.reference_set_id=rs.id AND sh.recipient_tenant_id=$1 AND sh.status='active'))")
                .bind(tenant_id).fetch_all(&mut *tx).await
                .map_err(|e| crate::ContractError::Internal(e.to_string()))?;
        tx.commit()
            .await
            .map_err(|e| crate::ContractError::Internal(e.to_string()))?;
        Ok(rows
            .into_iter()
            .map(
                |(id, ownership_scope, owner_tenant_id, reference_set_id, name, species)| {
                    crate::GenomeMap {
                        id,
                        ownership_scope,
                        owner_tenant_id,
                        reference_set_id,
                        name,
                        species,
                    }
                },
            )
            .collect())
    }
}

/// PostgreSQL-backed store.
pub struct PgVendorSampleStore {
    pool: sqlx::PgPool,
}
impl PgVendorSampleStore {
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
impl crate::VendorSampleStore for PgVendorSampleStore {
    async fn register(
        &self,
        tenant_id: uuid::Uuid,
        input: crate::RegisterVendorSample,
    ) -> crate::Result<crate::VendorSample> {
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
        sqlx::query("INSERT INTO vendor_samples (id, tenant_id, name, order_id, status) VALUES ($1, $2, $3, $4, $5)")
            .bind(id).bind(tenant_id).bind(&input.name).bind(&input.order_id).bind(&input.status)
            .execute(&mut *tx).await.map_err(|e| crate::ContractError::Internal(e.to_string()))?;
        tx.commit()
            .await
            .map_err(|e| crate::ContractError::Internal(e.to_string()))?;
        Ok(crate::VendorSample {
            id,
            tenant_id,
            name: input.name,
            order_id: input.order_id,
            status: input.status,
        })
    }
    async fn get(
        &self,
        tenant_id: uuid::Uuid,
        id: uuid::Uuid,
    ) -> crate::Result<crate::VendorSample> {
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
        let row: Option<(uuid::Uuid, uuid::Uuid, String, Option<String>, Option<String>)> =
            sqlx::query_as("SELECT id, tenant_id, name, order_id, status FROM vendor_samples WHERE id = $1 AND tenant_id = $2")
                .bind(id).bind(tenant_id).fetch_optional(&mut *tx).await
                .map_err(|e| crate::ContractError::Internal(e.to_string()))?;
        tx.commit()
            .await
            .map_err(|e| crate::ContractError::Internal(e.to_string()))?;
        match row {
            Some((id, tenant_id, name, order_id, status)) => Ok(crate::VendorSample {
                id,
                tenant_id,
                name,
                order_id,
                status,
            }),
            None => Err(crate::ContractError::NotFound),
        }
    }
    async fn list(&self) -> crate::Result<Vec<crate::VendorSample>> {
        let rows: Vec<(
            uuid::Uuid,
            uuid::Uuid,
            String,
            Option<String>,
            Option<String>,
        )> = sqlx::query_as("SELECT id, tenant_id, name, order_id, status FROM vendor_samples")
            .fetch_all(&self.pool)
            .await
            .map_err(|e| crate::ContractError::Internal(e.to_string()))?;
        Ok(rows
            .into_iter()
            .map(
                |(id, tenant_id, name, order_id, status)| crate::VendorSample {
                    id,
                    tenant_id,
                    name,
                    order_id,
                    status,
                },
            )
            .collect())
    }
    async fn list_by_tenant(
        &self,
        tenant_id: uuid::Uuid,
    ) -> crate::Result<Vec<crate::VendorSample>> {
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
            String,
            Option<String>,
            Option<String>,
        )> = sqlx::query_as(
            "SELECT id, tenant_id, name, order_id, status FROM vendor_samples WHERE tenant_id = $1",
        )
        .bind(tenant_id)
        .fetch_all(&mut *tx)
        .await
        .map_err(|e| crate::ContractError::Internal(e.to_string()))?;
        tx.commit()
            .await
            .map_err(|e| crate::ContractError::Internal(e.to_string()))?;
        Ok(rows
            .into_iter()
            .map(
                |(id, tenant_id, name, order_id, status)| crate::VendorSample {
                    id,
                    tenant_id,
                    name,
                    order_id,
                    status,
                },
            )
            .collect())
    }
    async fn list_paginated(
        &self,
        tenant_id: uuid::Uuid,
        limit: usize,
        offset: usize,
    ) -> crate::Result<Vec<crate::VendorSample>> {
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
        let rows: Vec<(uuid::Uuid, uuid::Uuid, String, Option<String>, Option<String>)> =
            sqlx::query_as("SELECT id, tenant_id, name, order_id, status FROM vendor_samples WHERE tenant_id = $1 ORDER BY id LIMIT $2 OFFSET $3")
                .bind(tenant_id).bind(limit as i64).bind(offset as i64).fetch_all(&mut *tx).await
                .map_err(|e| crate::ContractError::Internal(e.to_string()))?;
        tx.commit()
            .await
            .map_err(|e| crate::ContractError::Internal(e.to_string()))?;
        Ok(rows
            .into_iter()
            .map(
                |(id, tenant_id, name, order_id, status)| crate::VendorSample {
                    id,
                    tenant_id,
                    name,
                    order_id,
                    status,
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
            sqlx::query_as("SELECT COUNT(*) FROM vendor_samples WHERE tenant_id = $1")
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
pub struct PgAlleleMatrixStore {
    pool: sqlx::PgPool,
}
impl PgAlleleMatrixStore {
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
impl crate::AlleleMatrixStore for PgAlleleMatrixStore {
    async fn register(
        &self,
        tenant_id: uuid::Uuid,
        input: crate::RegisterAlleleMatrix,
    ) -> crate::Result<crate::AlleleMatrix> {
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
            "INSERT INTO allele_matrices (id, tenant_id, name, data) VALUES ($1, $2, $3, $4)",
        )
        .bind(id)
        .bind(tenant_id)
        .bind(&input.name)
        .bind(&input.data)
        .execute(&mut *tx)
        .await
        .map_err(|e| crate::ContractError::Internal(e.to_string()))?;
        tx.commit()
            .await
            .map_err(|e| crate::ContractError::Internal(e.to_string()))?;
        Ok(crate::AlleleMatrix {
            id,
            tenant_id,
            name: input.name,
            data: input.data,
        })
    }
    async fn get(
        &self,
        tenant_id: uuid::Uuid,
        id: uuid::Uuid,
    ) -> crate::Result<crate::AlleleMatrix> {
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
        let row: Option<(uuid::Uuid, uuid::Uuid, String, Option<String>)> =
            sqlx::query_as("SELECT id, tenant_id, name, data FROM allele_matrices WHERE id = $1 AND tenant_id = $2")
                .bind(id).bind(tenant_id).fetch_optional(&mut *tx).await
                .map_err(|e| crate::ContractError::Internal(e.to_string()))?;
        tx.commit()
            .await
            .map_err(|e| crate::ContractError::Internal(e.to_string()))?;
        match row {
            Some((id, tenant_id, name, data)) => Ok(crate::AlleleMatrix {
                id,
                tenant_id,
                name,
                data,
            }),
            None => Err(crate::ContractError::NotFound),
        }
    }
    async fn list(&self) -> crate::Result<Vec<crate::AlleleMatrix>> {
        let rows: Vec<(uuid::Uuid, uuid::Uuid, String, Option<String>)> =
            sqlx::query_as("SELECT id, tenant_id, name, data FROM allele_matrices")
                .fetch_all(&self.pool)
                .await
                .map_err(|e| crate::ContractError::Internal(e.to_string()))?;
        Ok(rows
            .into_iter()
            .map(|(id, tenant_id, name, data)| crate::AlleleMatrix {
                id,
                tenant_id,
                name,
                data,
            })
            .collect())
    }
    async fn list_by_tenant(
        &self,
        tenant_id: uuid::Uuid,
    ) -> crate::Result<Vec<crate::AlleleMatrix>> {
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
            "SELECT id, tenant_id, name, data FROM allele_matrices WHERE tenant_id = $1",
        )
        .bind(tenant_id)
        .fetch_all(&mut *tx)
        .await
        .map_err(|e| crate::ContractError::Internal(e.to_string()))?;
        tx.commit()
            .await
            .map_err(|e| crate::ContractError::Internal(e.to_string()))?;
        Ok(rows
            .into_iter()
            .map(|(id, tenant_id, name, data)| crate::AlleleMatrix {
                id,
                tenant_id,
                name,
                data,
            })
            .collect())
    }
    async fn list_paginated(
        &self,
        tenant_id: uuid::Uuid,
        limit: usize,
        offset: usize,
    ) -> crate::Result<Vec<crate::AlleleMatrix>> {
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
        let rows: Vec<(uuid::Uuid, uuid::Uuid, String, Option<String>)> =
            sqlx::query_as("SELECT id, tenant_id, name, data FROM allele_matrices WHERE tenant_id = $1 ORDER BY id LIMIT $2 OFFSET $3")
                .bind(tenant_id).bind(limit as i64).bind(offset as i64).fetch_all(&mut *tx).await
                .map_err(|e| crate::ContractError::Internal(e.to_string()))?;
        tx.commit()
            .await
            .map_err(|e| crate::ContractError::Internal(e.to_string()))?;
        Ok(rows
            .into_iter()
            .map(|(id, tenant_id, name, data)| crate::AlleleMatrix {
                id,
                tenant_id,
                name,
                data,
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
            sqlx::query_as("SELECT COUNT(*) FROM allele_matrices WHERE tenant_id = $1")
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
