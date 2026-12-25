use crate::{
    AuditEvent, AuditStore, ContractError, Metric, MetricStore, RegisterAuditEvent, RegisterMetric,
    Result,
};
use async_trait::async_trait;
use sqlx::PgPool;
use uuid::Uuid;

/// PostgreSQL-backed metric store.
pub struct PgMetricStore {
    pool: PgPool,
}
impl PgMetricStore {
    /// Create a new PostgreSQL metric store.
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }
    /// Run database migrations.
    pub async fn migrate(&self) -> Result<()> {
        sqlx::raw_sql(
            r#"CREATE TABLE IF NOT EXISTS metrics (
    id UUID PRIMARY KEY,
    name TEXT NOT NULL
);"#,
        )
        .execute(&self.pool)
        .await
        .map_err(|e| ContractError::Internal(e.to_string()))?;
        Ok(())
    }
}
#[async_trait]
impl MetricStore for PgMetricStore {
    async fn register(&self, input: RegisterMetric) -> Result<Metric> {
        if input.name.trim().is_empty() {
            return Err(ContractError::Invalid("name required".into()));
        }
        let id = Uuid::now_v7();
        sqlx::query("INSERT INTO metrics (id, name) VALUES ($1, $2)")
            .bind(id)
            .bind(&input.name)
            .execute(&self.pool)
            .await
            .map_err(|e| ContractError::Internal(e.to_string()))?;
        Ok(Metric {
            id,
            name: input.name,
        })
    }
    async fn get(&self, id: Uuid) -> Result<Metric> {
        let row: Option<(Uuid, String)> =
            sqlx::query_as("SELECT id, name FROM metrics WHERE id = $1")
                .bind(id)
                .fetch_optional(&self.pool)
                .await
                .map_err(|e| ContractError::Internal(e.to_string()))?;
        match row {
            Some((id, name)) => Ok(Metric { id, name }),
            None => Err(ContractError::NotFound),
        }
    }
    async fn list(&self) -> Result<Vec<Metric>> {
        let rows: Vec<(Uuid, String)> = sqlx::query_as("SELECT id, name FROM metrics")
            .fetch_all(&self.pool)
            .await
            .map_err(|e| ContractError::Internal(e.to_string()))?;
        Ok(rows
            .into_iter()
            .map(|(id, name)| Metric { id, name })
            .collect())
    }
}

use std::time::{SystemTime, UNIX_EPOCH};

/// PostgreSQL-backed audit store.
pub struct PgAuditStore {
    pool: PgPool,
}
impl PgAuditStore {
    /// Create a new PostgreSQL metric store.
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }
    /// Run database migrations.
    pub async fn migrate(&self) -> Result<()> {
        let sql = r#"CREATE TABLE IF NOT EXISTS audit_events (id UUID PRIMARY KEY, actor TEXT NOT NULL, action TEXT NOT NULL, resource TEXT NOT NULL, tenant_id UUID, created_at BIGINT NOT NULL);"#;
        sqlx::raw_sql(sql)
            .execute(&self.pool)
            .await
            .map_err(|e| ContractError::Internal(e.to_string()))?;
        Ok(())
    }
}
#[async_trait]
impl AuditStore for PgAuditStore {
    async fn append(&self, input: RegisterAuditEvent) -> Result<AuditEvent> {
        let id = Uuid::now_v7();
        let created_at = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_secs();
        sqlx::query("INSERT INTO audit_events (id, actor, action, resource, tenant_id, created_at) VALUES ($1,$2,$3,$4,$5,$6)")
            .bind(id).bind(&input.actor).bind(&input.action).bind(&input.resource).bind(input.tenant_id).bind(created_at as i64)
            .execute(&self.pool).await.map_err(|e| ContractError::Internal(e.to_string()))?;
        Ok(AuditEvent {
            id,
            actor: input.actor,
            action: input.action,
            resource: input.resource,
            tenant_id: input.tenant_id,
            created_at,
        })
    }
    async fn list(&self, tenant_id: Option<Uuid>) -> Result<Vec<AuditEvent>> {
        let rows: Vec<(Uuid,String,String,String,Option<Uuid>,i64)> = if let Some(tenant) = tenant_id {
            sqlx::query_as("SELECT id, actor, action, resource, tenant_id, created_at FROM audit_events WHERE tenant_id = $1")
                .bind(tenant).fetch_all(&self.pool).await
        } else {
            sqlx::query_as("SELECT id, actor, action, resource, tenant_id, created_at FROM audit_events")
                .fetch_all(&self.pool).await
        }.map_err(|e| ContractError::Internal(e.to_string()))?;
        Ok(rows
            .into_iter()
            .map(
                |(id, actor, action, resource, tenant_id, created_at)| AuditEvent {
                    id,
                    actor,
                    action,
                    resource,
                    tenant_id,
                    created_at: created_at as u64,
                },
            )
            .collect())
    }
}
