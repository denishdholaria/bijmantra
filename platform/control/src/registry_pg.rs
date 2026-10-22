//! PostgreSQL adapter behind [`RegistryStore`](crate::registry::RegistryStore).
//!
//! Same conventions as the cell stores: migrations live beside the crate and
//! are applied by tests and deploy tooling (never in a request path), and
//! database constraint violations fail closed as [`Denial::InvalidInput`].
//! Unlike cell stores there is no tenant RLS here: this is control-plane
//! administration data, readable and writable only through the service's
//! explicit binding-admin boundary.

use bij_kernel::{Denial, TenantId};
use sqlx::postgres::{PgPool, Postgres};
use sqlx::{Row, Transaction};

use crate::registry::{
    AuthorityMeta, BindingStatus, HistoryEntry, OrganizationId, RegistryStore, TenantBinding,
    Transition,
};

/// Apply this crate's owned registry migrations. Called by tests and deploy
/// tooling, never in a request path.
pub async fn run_registry_migrations(pool: &PgPool) -> Result<(), sqlx::migrate::MigrateError> {
    let migrator = sqlx::migrate::Migrator::new(
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("migrations"),
    )
    .await?;
    migrator.run(pool).await
}

#[derive(Debug, Clone)]
pub struct PostgresRegistryStore {
    pool: PgPool,
}

impl PostgresRegistryStore {
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }

    /// Bounded reachability probe for readiness checks. Never panics.
    pub async fn ping(&self) -> bool {
        tokio::time::timeout(
            std::time::Duration::from_millis(500),
            sqlx::query("select 1").execute(&self.pool),
        )
        .await
        .map(|result| result.is_ok())
        .unwrap_or(false)
    }
}

fn row_binding(row: &sqlx::postgres::PgRow) -> Result<TenantBinding, Denial> {
    let tenant: String = row.try_get("tenant_id").map_err(|_| Denial::Storage)?;
    let successor: Option<String> = row
        .try_get("successor_tenant_id")
        .map_err(|_| Denial::Storage)?;
    let status: String = row.try_get("status").map_err(|_| Denial::Storage)?;
    let org: i64 = row
        .try_get("organization_id")
        .map_err(|_| Denial::Storage)?;
    Ok(TenantBinding {
        tenant_id: TenantId::parse(tenant).map_err(|_| Denial::Storage)?,
        organization_id: OrganizationId::new(org).map_err(|_| Denial::Storage)?,
        status: BindingStatus::parse(&status).map_err(|_| Denial::Storage)?,
        authority: AuthorityMeta {
            issuer: row.try_get("issuer").map_err(|_| Denial::Storage)?,
            realm: row.try_get("realm").map_err(|_| Denial::Storage)?,
            source_attribute: row
                .try_get("source_attribute")
                .map_err(|_| Denial::Storage)?,
            provisioning_version: row
                .try_get("provisioning_version")
                .map_err(|_| Denial::Storage)?,
            first_seen_secs: row
                .try_get::<i64, _>("first_seen_secs")
                .map_err(|_| Denial::Storage)?
                .max(0) as u64,
        },
        created_at_secs: row
            .try_get::<i64, _>("created_at_secs")
            .map_err(|_| Denial::Storage)?
            .max(0) as u64,
        updated_at_secs: row
            .try_get::<i64, _>("updated_at_secs")
            .map_err(|_| Denial::Storage)?
            .max(0) as u64,
        successor: successor
            .map(TenantId::parse)
            .transpose()
            .map_err(|_| Denial::Storage)?,
    })
}

fn row_history(row: &sqlx::postgres::PgRow) -> Result<HistoryEntry, Denial> {
    let tenant: String = row.try_get("tenant_id").map_err(|_| Denial::Storage)?;
    let transition: String = row.try_get("transition").map_err(|_| Denial::Storage)?;
    let prev: Option<String> = row.try_get("prev_status").map_err(|_| Denial::Storage)?;
    let new: String = row.try_get("new_status").map_err(|_| Denial::Storage)?;
    let successor: Option<String> = row
        .try_get("successor_tenant_id")
        .map_err(|_| Denial::Storage)?;
    Ok(HistoryEntry {
        id: row.try_get("id").map_err(|_| Denial::Storage)?,
        tenant_id: TenantId::parse(tenant).map_err(|_| Denial::Storage)?,
        transition: Transition::parse(&transition).map_err(|_| Denial::Storage)?,
        prev_status: prev
            .map(|s| BindingStatus::parse(&s))
            .transpose()
            .map_err(|_| Denial::Storage)?,
        new_status: BindingStatus::parse(&new).map_err(|_| Denial::Storage)?,
        actor: row.try_get("actor").map_err(|_| Denial::Storage)?,
        at_secs: row
            .try_get::<i64, _>("at_secs")
            .map_err(|_| Denial::Storage)?
            .max(0) as u64,
        reason: row.try_get("reason").map_err(|_| Denial::Storage)?,
        successor: successor
            .map(TenantId::parse)
            .transpose()
            .map_err(|_| Denial::Storage)?,
    })
}

const BINDING_COLUMNS: &str = "tenant_id, organization_id, status, issuer, realm, \
    source_attribute, provisioning_version, first_seen_secs, created_at_secs, \
    updated_at_secs, successor_tenant_id";

/// Unique/foreign-key violations are the database enforcing the 1:1 and
/// append-only invariants under concurrency: they fail the write closed.
fn fail_closed(error: sqlx::Error) -> Denial {
    if let sqlx::Error::Database(db) = &error
        && let Some(code) = db.code()
        && matches!(code.as_ref(), "23505" | "23503" | "23514" | "P0001")
    {
        return Denial::InvalidInput;
    }
    Denial::Storage
}

async fn insert_tx(
    tx: &mut Transaction<'_, Postgres>,
    binding: &TenantBinding,
) -> Result<(), Denial> {
    sqlx::query(
        "insert into tenant_binding (tenant_id, organization_id, status, issuer, realm, \
         source_attribute, provisioning_version, first_seen_secs, created_at_secs, \
         updated_at_secs, successor_tenant_id) \
         values ($1,$2,$3,$4,$5,$6,$7,$8,$9,$10,$11)",
    )
    .bind(binding.tenant_id.as_str())
    .bind(binding.organization_id.get())
    .bind(binding.status.as_str())
    .bind(&binding.authority.issuer)
    .bind(&binding.authority.realm)
    .bind(&binding.authority.source_attribute)
    .bind(&binding.authority.provisioning_version)
    .bind(binding.authority.first_seen_secs as i64)
    .bind(binding.created_at_secs as i64)
    .bind(binding.updated_at_secs as i64)
    .bind(binding.successor.as_ref().map(|t| t.as_str().to_owned()))
    .execute(&mut **tx)
    .await
    .map(|_| ())
    .map_err(fail_closed)
}

impl RegistryStore for PostgresRegistryStore {
    async fn insert_binding(&self, binding: &TenantBinding) -> Result<(), Denial> {
        let mut tx = self.pool.begin().await.map_err(|_| Denial::Storage)?;
        insert_tx(&mut tx, binding).await?;
        tx.commit().await.map_err(|_| Denial::Storage)
    }

    async fn load_binding(&self, tenant: &TenantId) -> Result<Option<TenantBinding>, Denial> {
        let row: Option<sqlx::postgres::PgRow> = sqlx::query(&format!(
            "select {BINDING_COLUMNS} from tenant_binding where tenant_id = $1"
        ))
        .bind(tenant.as_str())
        .fetch_optional(&self.pool)
        .await
        .map_err(|_| Denial::Storage)?;
        row.map(|r| row_binding(&r)).transpose()
    }

    async fn active_binding_for_org(
        &self,
        org: &OrganizationId,
    ) -> Result<Option<TenantBinding>, Denial> {
        let row: Option<sqlx::postgres::PgRow> = sqlx::query(&format!(
            "select {BINDING_COLUMNS} from tenant_binding \
             where organization_id = $1 and status = 'active'"
        ))
        .bind(org.get())
        .fetch_optional(&self.pool)
        .await
        .map_err(|_| Denial::Storage)?;
        row.map(|r| row_binding(&r)).transpose()
    }

    async fn update_binding(&self, binding: &TenantBinding) -> Result<(), Denial> {
        let mut tx = self.pool.begin().await.map_err(|_| Denial::Storage)?;
        // Identity fields are immutable: the WHERE clause pins them so a
        // caller cannot silently reassign a tenant to another organization.
        let updated = sqlx::query(
            "update tenant_binding set status = $2, updated_at_secs = $3, \
             successor_tenant_id = $4 \
             where tenant_id = $1 and organization_id = $5",
        )
        .bind(binding.tenant_id.as_str())
        .bind(binding.status.as_str())
        .bind(binding.updated_at_secs as i64)
        .bind(binding.successor.as_ref().map(|t| t.as_str().to_owned()))
        .bind(binding.organization_id.get())
        .execute(&mut *tx)
        .await
        .map_err(fail_closed)?;
        if updated.rows_affected() != 1 {
            return Err(Denial::InvalidInput);
        }
        tx.commit().await.map_err(|_| Denial::Storage)
    }

    async fn append_history(&self, entry: &HistoryEntry) -> Result<i64, Denial> {
        let id: i64 = sqlx::query_scalar(
            "insert into tenant_binding_history (tenant_id, transition, prev_status, \
             new_status, actor, at_secs, reason, successor_tenant_id) \
             values ($1,$2,$3,$4,$5,$6,$7,$8) returning id",
        )
        .bind(entry.tenant_id.as_str())
        .bind(entry.transition.as_str())
        .bind(entry.prev_status.map(|s| s.as_str()))
        .bind(entry.new_status.as_str())
        .bind(&entry.actor)
        .bind(entry.at_secs as i64)
        .bind(&entry.reason)
        .bind(entry.successor.as_ref().map(|t| t.as_str().to_owned()))
        .fetch_one(&self.pool)
        .await
        .map_err(fail_closed)?;
        Ok(id)
    }

    async fn history_for_tenant(&self, tenant: &TenantId) -> Result<Vec<HistoryEntry>, Denial> {
        let rows = sqlx::query(
            "select id, tenant_id, transition, prev_status, new_status, actor, \
             at_secs, reason, successor_tenant_id \
             from tenant_binding_history where tenant_id = $1 order by id",
        )
        .bind(tenant.as_str())
        .fetch_all(&self.pool)
        .await
        .map_err(|_| Denial::Storage)?;
        rows.iter().map(row_history).collect()
    }

    async fn active_tenants(&self) -> Result<Vec<TenantId>, Denial> {
        let rows = sqlx::query("select tenant_id from tenant_binding where status = 'active'")
            .fetch_all(&self.pool)
            .await
            .map_err(|_| Denial::Storage)?;
        rows.iter()
            .map(|r| {
                r.try_get::<String, _>("tenant_id")
                    .map_err(|_| Denial::Storage)
                    .and_then(|t| TenantId::parse(t).map_err(|_| Denial::Storage))
            })
            .collect()
    }
}
