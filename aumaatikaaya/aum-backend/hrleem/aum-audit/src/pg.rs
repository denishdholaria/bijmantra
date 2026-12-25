use crate::{AuditEntry, AuditStats, AuditStore};
use async_trait::async_trait;
use aum_contracts::{ContractError, Result};
use sqlx::PgPool;

/// PostgreSQL-backed audit store.
pub struct PgAuditStore {
    pool: PgPool,
}

impl PgAuditStore {
    /// Create a new PostgreSQL audit store.
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }

    /// Run database migrations.
    pub async fn migrate(&self) -> Result<()> {
        let sql = r#"
CREATE TABLE IF NOT EXISTS audit_entries (
    id TEXT PRIMARY KEY,
    timestamp TEXT NOT NULL,
    category TEXT NOT NULL,
    severity TEXT NOT NULL,
    action TEXT NOT NULL,
    actor TEXT,
    target TEXT,
    source_ip TEXT,
    details TEXT NOT NULL,
    success BOOLEAN NOT NULL
);
"#;
        sqlx::raw_sql(sql)
            .execute(&self.pool)
            .await
            .map_err(|e| ContractError::Internal(e.to_string()))?;
        Ok(())
    }
}

#[async_trait]
impl AuditStore for PgAuditStore {
    async fn list_entries(&self, limit: usize, offset: usize) -> Result<(Vec<AuditEntry>, usize)> {
        let total: (i64,) = sqlx::query_as("SELECT COUNT(*) FROM audit_entries")
            .fetch_one(&self.pool)
            .await
            .map_err(|e| ContractError::Internal(e.to_string()))?;
        let rows: Vec<(String, String, String, String, String, Option<String>, Option<String>, Option<String>, String, bool)> =
            sqlx::query_as(
                "SELECT id, timestamp, category, severity, action, actor, target, source_ip, details, success FROM audit_entries ORDER BY timestamp DESC LIMIT $1 OFFSET $2",
            )
            .bind(limit as i64)
            .bind(offset as i64)
            .fetch_all(&self.pool)
            .await
            .map_err(|e| ContractError::Internal(e.to_string()))?;
        let entries = rows
            .into_iter()
            .map(|r| AuditEntry {
                id: r.0,
                timestamp: r.1,
                category: r.2,
                severity: r.3,
                action: r.4,
                actor: r.5,
                target: r.6,
                source_ip: r.7,
                details: serde_json::from_str(&r.8).unwrap_or(serde_json::Value::Null),
                success: r.9,
            })
            .collect();
        Ok((entries, total.0 as usize))
    }

    async fn stats(&self, _hours: i64) -> Result<AuditStats> {
        let total: (i64,) = sqlx::query_as("SELECT COUNT(*) FROM audit_entries")
            .fetch_one(&self.pool)
            .await
            .map_err(|e| ContractError::Internal(e.to_string()))?;
        let rows: Vec<(String,)> = sqlx::query_as("SELECT category FROM audit_entries")
            .fetch_all(&self.pool)
            .await
            .map_err(|e| ContractError::Internal(e.to_string()))?;
        let mut by_category = std::collections::HashMap::new();
        for (c,) in &rows {
            *by_category.entry(c.clone()).or_insert(0usize) += 1;
        }
        let sev_rows: Vec<(String,)> = sqlx::query_as("SELECT severity FROM audit_entries")
            .fetch_all(&self.pool)
            .await
            .map_err(|e| ContractError::Internal(e.to_string()))?;
        let mut by_severity = std::collections::HashMap::new();
        for (s,) in &sev_rows {
            *by_severity.entry(s.clone()).or_insert(0usize) += 1;
        }
        let failed: (i64,) =
            sqlx::query_as("SELECT COUNT(*) FROM audit_entries WHERE success = FALSE")
                .fetch_one(&self.pool)
                .await
                .map_err(|e| ContractError::Internal(e.to_string()))?;
        let actors: Vec<(Option<String>,)> = sqlx::query_as("SELECT actor FROM audit_entries")
            .fetch_all(&self.pool)
            .await
            .map_err(|e| ContractError::Internal(e.to_string()))?;
        let unique_actors = actors
            .iter()
            .filter_map(|(a,)| a.clone())
            .collect::<std::collections::HashSet<_>>()
            .len();
        let ips: Vec<(Option<String>,)> = sqlx::query_as("SELECT source_ip FROM audit_entries")
            .fetch_all(&self.pool)
            .await
            .map_err(|e| ContractError::Internal(e.to_string()))?;
        let unique_ips = ips
            .iter()
            .filter_map(|(a,)| a.clone())
            .collect::<std::collections::HashSet<_>>()
            .len();
        Ok(AuditStats {
            total_entries: total.0 as usize,
            entries_last_24h: total.0 as usize,
            by_category,
            by_severity,
            failed_actions: failed.0 as usize,
            unique_actors,
            unique_ips,
        })
    }

    async fn search(&self, q: &str, limit: usize) -> Result<(Vec<AuditEntry>, usize)> {
        let pattern = format!("%{}%", q);
        let total: (i64,) = sqlx::query_as(
            "SELECT COUNT(*) FROM audit_entries WHERE action ILIKE $1 OR category ILIKE $1 OR COALESCE(actor,'') ILIKE $1",
        )
        .bind(&pattern)
        .fetch_one(&self.pool)
        .await
        .map_err(|e| ContractError::Internal(e.to_string()))?;
        let rows: Vec<(String, String, String, String, String, Option<String>, Option<String>, Option<String>, String, bool)> =
            sqlx::query_as(
                "SELECT id, timestamp, category, severity, action, actor, target, source_ip, details, success FROM audit_entries WHERE action ILIKE $1 OR category ILIKE $1 OR COALESCE(actor,'') ILIKE $1 ORDER BY timestamp DESC LIMIT $2",
            )
            .bind(&pattern)
            .bind(limit as i64)
            .fetch_all(&self.pool)
            .await
            .map_err(|e| ContractError::Internal(e.to_string()))?;
        let entries = rows
            .into_iter()
            .map(|r| AuditEntry {
                id: r.0,
                timestamp: r.1,
                category: r.2,
                severity: r.3,
                action: r.4,
                actor: r.5,
                target: r.6,
                source_ip: r.7,
                details: serde_json::from_str(&r.8).unwrap_or(serde_json::Value::Null),
                success: r.9,
            })
            .collect();
        Ok((entries, total.0 as usize))
    }

    async fn export(
        &self,
        _start: Option<String>,
        _end: Option<String>,
        _format: String,
    ) -> Result<serde_json::Value> {
        let rows: Vec<(String, String, String, String, String, Option<String>, Option<String>, Option<String>, String, bool)> =
            sqlx::query_as(
                "SELECT id, timestamp, category, severity, action, actor, target, source_ip, details, success FROM audit_entries",
            )
            .fetch_all(&self.pool)
            .await
            .map_err(|e| ContractError::Internal(e.to_string()))?;
        let entries: Vec<serde_json::Value> = rows
            .into_iter()
            .map(|r| {
                serde_json::json!({
                    "id": r.0,
                    "timestamp": r.1,
                    "category": r.2,
                    "severity": r.3,
                    "action": r.4,
                    "actor": r.5,
                    "target": r.6,
                    "source_ip": r.7,
                    "details": serde_json::from_str::<serde_json::Value>(&r.8).unwrap_or(serde_json::Value::Null),
                    "success": r.9,
                })
            })
            .collect();
        Ok(serde_json::json!(entries))
    }
}
