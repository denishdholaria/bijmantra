use crate::{Exchange, InventoryItem, RegisterExchange, RegisterInventory, RegisterVault, Vault};
use async_trait::async_trait;
use aum_contracts::{ContractError, Result};
use sqlx::PgPool;
use uuid::Uuid;

/// PostgreSQL-backed seed bank store.
pub struct PgSeedBankStore {
    pub(crate) pool: PgPool,
}

impl PgSeedBankStore {
    /// Create a new PostgreSQL seed bank store.
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }

    /// Run database migrations.
    pub async fn migrate(&self) -> Result<()> {
        let sql = r#"
CREATE TABLE IF NOT EXISTS seedbank_vaults (
    id UUID PRIMARY KEY,
    tenant_id UUID NOT NULL,
    name TEXT NOT NULL,
    location TEXT,
    capacity INTEGER
);
ALTER TABLE seedbank_vaults ADD COLUMN IF NOT EXISTS tenant_id UUID;
DO $$ BEGIN
  IF EXISTS (SELECT 1 FROM seedbank_vaults WHERE tenant_id IS NULL) THEN
    RAISE EXCEPTION 'seedbank_vaults contains records without tenant ownership; explicit remediation required before migration can continue';
  END IF;
END $$;
ALTER TABLE seedbank_vaults ALTER COLUMN tenant_id SET NOT NULL;
DO $$ BEGIN
  IF NOT EXISTS (SELECT 1 FROM pg_constraint c JOIN pg_namespace n ON n.oid = c.connamespace WHERE n.nspname = current_schema() AND c.conname = 'seedbank_vaults_tenant_id_id_key') THEN
    ALTER TABLE seedbank_vaults ADD CONSTRAINT seedbank_vaults_tenant_id_id_key UNIQUE (tenant_id, id);
  END IF;
END $$;
CREATE INDEX IF NOT EXISTS seedbank_vaults_tenant_id_idx ON seedbank_vaults (tenant_id);
ALTER TABLE seedbank_vaults ENABLE ROW LEVEL SECURITY;
ALTER TABLE seedbank_vaults FORCE ROW LEVEL SECURITY;
DO $$ BEGIN
  IF NOT EXISTS (SELECT 1 FROM pg_policies WHERE schemaname = current_schema() AND tablename='seedbank_vaults' AND policyname='tenant_isolation') THEN
    CREATE POLICY tenant_isolation ON seedbank_vaults
      USING (tenant_id = NULLIF(current_setting('app.current_tenant', true), '')::uuid)
      WITH CHECK (tenant_id = NULLIF(current_setting('app.current_tenant', true), '')::uuid);
  END IF;
END $$;

CREATE TABLE IF NOT EXISTS seedbank_exchanges (
    id UUID PRIMARY KEY,
    tenant_id UUID NOT NULL,
    accession_id UUID,
    partner TEXT NOT NULL,
    quantity INTEGER NOT NULL,
    status TEXT NOT NULL
);
ALTER TABLE seedbank_exchanges ADD COLUMN IF NOT EXISTS tenant_id UUID;
DO $$ BEGIN
  IF EXISTS (SELECT 1 FROM seedbank_exchanges WHERE tenant_id IS NULL) THEN
    RAISE EXCEPTION 'seedbank_exchanges contains records without tenant ownership; explicit remediation required before migration can continue';
  END IF;
END $$;
ALTER TABLE seedbank_exchanges ALTER COLUMN tenant_id SET NOT NULL;
CREATE INDEX IF NOT EXISTS seedbank_exchanges_tenant_id_idx ON seedbank_exchanges (tenant_id);
ALTER TABLE seedbank_exchanges ENABLE ROW LEVEL SECURITY;
ALTER TABLE seedbank_exchanges FORCE ROW LEVEL SECURITY;
DO $$ BEGIN
  IF NOT EXISTS (SELECT 1 FROM pg_policies WHERE schemaname = current_schema() AND tablename='seedbank_exchanges' AND policyname='tenant_isolation') THEN
    CREATE POLICY tenant_isolation ON seedbank_exchanges
      USING (tenant_id = NULLIF(current_setting('app.current_tenant', true), '')::uuid)
      WITH CHECK (tenant_id = NULLIF(current_setting('app.current_tenant', true), '')::uuid);
  END IF;
END $$;
-- Exchange -> Accession (conditional on accessions table).
DO $$ BEGIN
  IF EXISTS (SELECT 1 FROM information_schema.tables WHERE table_schema = current_schema() AND table_name = 'accessions') THEN
    IF EXISTS (SELECT 1 FROM seedbank_exchanges e WHERE e.accession_id IS NOT NULL AND NOT EXISTS (SELECT 1 FROM accessions a WHERE a.tenant_id = e.tenant_id AND a.id = e.accession_id)) THEN
      RAISE EXCEPTION 'seedbank_exchanges.accession_id references missing or cross-tenant accessions; explicit remediation required before migration can continue';
    END IF;
    IF NOT EXISTS (SELECT 1 FROM pg_constraint c JOIN pg_namespace n ON n.oid = c.connamespace WHERE n.nspname = current_schema() AND c.conname = 'seedbank_exchanges_tenant_accession_fk') THEN
      ALTER TABLE seedbank_exchanges ADD CONSTRAINT seedbank_exchanges_tenant_accession_fk FOREIGN KEY (tenant_id, accession_id) REFERENCES accessions (tenant_id, id) ON DELETE RESTRICT;
    END IF;
  END IF;
END $$;

CREATE TABLE IF NOT EXISTS seedbank_inventory (
    id UUID PRIMARY KEY,
    tenant_id UUID NOT NULL,
    vault_id UUID,
    accession_id UUID,
    quantity INTEGER NOT NULL,
    initial_viability DOUBLE PRECISION,
    current_viability DOUBLE PRECISION,
    last_viability_test TEXT
);
ALTER TABLE seedbank_inventory ADD COLUMN IF NOT EXISTS tenant_id UUID;
ALTER TABLE seedbank_inventory ADD COLUMN IF NOT EXISTS initial_viability DOUBLE PRECISION;
ALTER TABLE seedbank_inventory ADD COLUMN IF NOT EXISTS current_viability DOUBLE PRECISION;
ALTER TABLE seedbank_inventory ADD COLUMN IF NOT EXISTS last_viability_test TEXT;
DO $$ BEGIN
  IF EXISTS (SELECT 1 FROM seedbank_inventory WHERE tenant_id IS NULL) THEN
    RAISE EXCEPTION 'seedbank_inventory contains records without tenant ownership; explicit remediation required before migration can continue';
  END IF;
END $$;
ALTER TABLE seedbank_inventory ALTER COLUMN tenant_id SET NOT NULL;
CREATE INDEX IF NOT EXISTS seedbank_inventory_tenant_id_idx ON seedbank_inventory (tenant_id);
ALTER TABLE seedbank_inventory ENABLE ROW LEVEL SECURITY;
ALTER TABLE seedbank_inventory FORCE ROW LEVEL SECURITY;
DO $$ BEGIN
  IF NOT EXISTS (SELECT 1 FROM pg_policies WHERE schemaname = current_schema() AND tablename='seedbank_inventory' AND policyname='tenant_isolation') THEN
    CREATE POLICY tenant_isolation ON seedbank_inventory
      USING (tenant_id = NULLIF(current_setting('app.current_tenant', true), '')::uuid)
      WITH CHECK (tenant_id = NULLIF(current_setting('app.current_tenant', true), '')::uuid);
  END IF;
END $$;
-- Inventory -> Vault (same-capability tenant-owned) composite FK.
DO $$ BEGIN
  IF EXISTS (SELECT 1 FROM seedbank_inventory i WHERE i.vault_id IS NOT NULL AND NOT EXISTS (SELECT 1 FROM seedbank_vaults v WHERE v.tenant_id = i.tenant_id AND v.id = i.vault_id)) THEN
    RAISE EXCEPTION 'seedbank_inventory.vault_id references missing or cross-tenant vaults; explicit remediation required before migration can continue';
  END IF;
  IF NOT EXISTS (SELECT 1 FROM pg_constraint c JOIN pg_namespace n ON n.oid = c.connamespace WHERE n.nspname = current_schema() AND c.conname = 'seedbank_inventory_tenant_vault_fk') THEN
    ALTER TABLE seedbank_inventory ADD CONSTRAINT seedbank_inventory_tenant_vault_fk FOREIGN KEY (tenant_id, vault_id) REFERENCES seedbank_vaults (tenant_id, id) ON DELETE RESTRICT;
  END IF;
END $$;
-- Inventory -> Accession (conditional on accessions table).
DO $$ BEGIN
  IF EXISTS (SELECT 1 FROM information_schema.tables WHERE table_schema = current_schema() AND table_name = 'accessions') THEN
    IF EXISTS (SELECT 1 FROM seedbank_inventory i WHERE i.accession_id IS NOT NULL AND NOT EXISTS (SELECT 1 FROM accessions a WHERE a.tenant_id = i.tenant_id AND a.id = i.accession_id)) THEN
      RAISE EXCEPTION 'seedbank_inventory.accession_id references missing or cross-tenant accessions; explicit remediation required before migration can continue';
    END IF;
    IF NOT EXISTS (SELECT 1 FROM pg_constraint c JOIN pg_namespace n ON n.oid = c.connamespace WHERE n.nspname = current_schema() AND c.conname = 'seedbank_inventory_tenant_accession_fk') THEN
      ALTER TABLE seedbank_inventory ADD CONSTRAINT seedbank_inventory_tenant_accession_fk FOREIGN KEY (tenant_id, accession_id) REFERENCES accessions (tenant_id, id) ON DELETE RESTRICT;
    END IF;
  END IF;
END $$;
"#;
        sqlx::raw_sql(sql)
            .execute(&self.pool)
            .await
            .map_err(|e| ContractError::Internal(e.to_string()))?;
        for migration in [
            include_str!("../migrations/001_lot_movements.sql"),
            include_str!("../migrations/002_lot_transfers.sql"),
            include_str!("../migrations/003_brapi_transfer_batches.sql"),
            include_str!("../migrations/004_lot_read_receipts.sql"),
            include_str!("../migrations/005_vault_registrations.sql"),
        ] {
            sqlx::raw_sql(migration)
                .execute(&self.pool)
                .await
                .map_err(|e| ContractError::Internal(e.to_string()))?;
        }
        Ok(())
    }
}

#[async_trait]
impl crate::SeedBankStore for PgSeedBankStore {
    async fn register_vault(&self, tenant_id: Uuid, input: RegisterVault) -> Result<Vault> {
        self.save_vault(tenant_id, input, None).await
    }

    async fn register_attributed_vault(
        &self,
        tenant: Uuid,
        input: RegisterVault,
        registration: crate::VaultRegistration,
    ) -> Result<Vault> {
        self.save_vault(tenant, input, Some(registration)).await
    }

    async fn list_vaults(&self, tenant_id: Uuid) -> Result<Vec<Vault>> {
        self.vault_records(tenant_id, None).await
    }

    async fn get_vault(&self, tenant_id: Uuid, id: Uuid) -> Result<Vault> {
        self.vault_records(tenant_id, Some(id))
            .await?
            .pop()
            .ok_or(ContractError::NotFound)
    }

    async fn register_exchange(
        &self,
        tenant_id: Uuid,
        input: RegisterExchange,
    ) -> Result<Exchange> {
        if let Some(aid) = input.accession_id {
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
                sqlx::query_as("SELECT COUNT(*) FROM accessions WHERE id = $1 AND tenant_id = $2")
                    .bind(aid)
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
            tx.commit()
                .await
                .map_err(|e| ContractError::Internal(e.to_string()))?;
        }
        let e = Exchange {
            id: Uuid::now_v7(),
            tenant_id,
            accession_id: input.accession_id,
            partner: input.partner,
            quantity: input.quantity,
            status: "pending".into(),
        };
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
        sqlx::query("INSERT INTO seedbank_exchanges (id, tenant_id, accession_id, partner, quantity, status) VALUES ($1, $2, $3, $4, $5, $6)")
            .bind(e.id)
            .bind(tenant_id)
            .bind(e.accession_id)
            .bind(&e.partner)
            .bind(e.quantity)
            .bind(&e.status)
            .execute(&mut *tx)
            .await
            .map_err(|e| ContractError::Internal(e.to_string()))?;
        tx.commit()
            .await
            .map_err(|e| ContractError::Internal(e.to_string()))?;
        Ok(e)
    }

    async fn list_exchanges(&self, tenant_id: Uuid) -> Result<Vec<Exchange>> {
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
        let rows: Vec<(Uuid, Uuid, Option<Uuid>, String, i32, String)> = sqlx::query_as(
            "SELECT id, tenant_id, accession_id, partner, quantity, status FROM seedbank_exchanges WHERE tenant_id = $1",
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
                |(id, tenant_id, accession_id, partner, quantity, status)| Exchange {
                    id,
                    tenant_id,
                    accession_id,
                    partner,
                    quantity,
                    status,
                },
            )
            .collect())
    }

    async fn register_inventory(
        &self,
        tenant_id: Uuid,
        input: RegisterInventory,
    ) -> Result<InventoryItem> {
        if let Some(vid) = input.vault_id {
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
            let exists: (i64,) = sqlx::query_as(
                "SELECT COUNT(*) FROM seedbank_vaults WHERE id = $1 AND tenant_id = $2",
            )
            .bind(vid)
            .bind(tenant_id)
            .fetch_one(&mut *tx)
            .await
            .map_err(|e| ContractError::Internal(e.to_string()))?;
            if exists.0 == 0 {
                tx.rollback().await.ok();
                return Err(ContractError::Invalid("vault not found for tenant".into()));
            }
            tx.commit()
                .await
                .map_err(|e| ContractError::Internal(e.to_string()))?;
        }
        if let Some(aid) = input.accession_id {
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
                sqlx::query_as("SELECT COUNT(*) FROM accessions WHERE id = $1 AND tenant_id = $2")
                    .bind(aid)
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
            tx.commit()
                .await
                .map_err(|e| ContractError::Internal(e.to_string()))?;
        }
        let i = InventoryItem {
            id: Uuid::now_v7(),
            tenant_id,
            vault_id: input.vault_id,
            accession_id: input.accession_id,
            quantity: input.quantity,
            initial_viability: input.initial_viability,
            current_viability: input.current_viability,
            last_viability_test: input.last_viability_test,
        };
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
        sqlx::query("INSERT INTO seedbank_inventory (id, tenant_id, vault_id, accession_id, quantity, initial_viability, current_viability, last_viability_test) VALUES ($1, $2, $3, $4, $5, $6, $7, $8)")
            .bind(i.id)
            .bind(tenant_id)
            .bind(i.vault_id)
            .bind(i.accession_id)
            .bind(i.quantity)
            .bind(i.initial_viability)
            .bind(i.current_viability)
            .bind(&i.last_viability_test)
            .execute(&mut *tx)
            .await
            .map_err(|e| ContractError::Internal(e.to_string()))?;
        tx.commit()
            .await
            .map_err(|e| ContractError::Internal(e.to_string()))?;
        Ok(i)
    }

    async fn list_inventory(&self, tenant_id: Uuid) -> Result<Vec<InventoryItem>> {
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
        let rows: Vec<(Uuid, Uuid, Option<Uuid>, Option<Uuid>, i32, Option<f64>, Option<f64>, Option<String>)> =
            sqlx::query_as("SELECT id, tenant_id, vault_id, accession_id, quantity, initial_viability, current_viability, last_viability_test FROM seedbank_inventory WHERE tenant_id = $1")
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
                    vault_id,
                    accession_id,
                    quantity,
                    initial_viability,
                    current_viability,
                    last_viability_test,
                )| InventoryItem {
                    id,
                    tenant_id,
                    vault_id,
                    accession_id,
                    quantity,
                    initial_viability,
                    current_viability,
                    last_viability_test,
                },
            )
            .collect())
    }

    async fn stats(&self, tenant_id: Uuid) -> Result<serde_json::Value> {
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
        let vaults: (i64,) =
            sqlx::query_as("SELECT COUNT(*) FROM seedbank_vaults WHERE tenant_id = $1")
                .bind(tenant_id)
                .fetch_one(&mut *tx)
                .await
                .map_err(|e| ContractError::Internal(e.to_string()))?;
        tx.commit()
            .await
            .map_err(|e| ContractError::Internal(e.to_string()))?;
        Ok(serde_json::json!({
            "total_accessions": 0,
            "active_vaults": vaults.0,
            "pending_viability": 0,
            "scheduled_regeneration": 0
        }))
    }
}
