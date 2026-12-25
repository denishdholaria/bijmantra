use async_trait::async_trait;
use aum_contracts::{ContractError, Result};
use sqlx::{PgConnection, PgPool, Postgres, Transaction};
use uuid::Uuid;

use crate::analysis::{
    AnalysisRun, AnalysisRunEvent, AnalysisRunStatus, AnalysisRunStore, hash_input,
};

/// PostgreSQL-backed analysis run store.
pub struct PgAnalysisRunStore {
    pool: PgPool,
}

impl PgAnalysisRunStore {
    /// Create a new PostgreSQL analysis run store.
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }

    /// Run database migrations.
    pub async fn migrate(&self) -> Result<()> {
        sqlx::raw_sql(include_str!("../migrations/002_create_analysis_runs.sql"))
            .execute(&self.pool)
            .await
            .map_err(internal)?;
        Ok(())
    }

    async fn begin_tenant_tx(&self, tenant_id: Uuid) -> Result<Transaction<'_, Postgres>> {
        let mut tx = self.pool.begin().await.map_err(internal)?;
        sqlx::query("SELECT set_config('app.current_tenant', $1, true)")
            .bind(tenant_id.to_string())
            .execute(&mut *tx)
            .await
            .map_err(internal)?;
        Ok(tx)
    }
}

#[async_trait]
impl AnalysisRunStore for PgAnalysisRunStore {
    async fn submit(
        &self,
        tenant_id: Uuid,
        actor_subject: String,
        method_id: String,
        method_version: String,
        implementation_version: String,
        input: serde_json::Value,
    ) -> Result<AnalysisRun> {
        let now = now_micros();
        let id = Uuid::now_v7();
        let input_sha256 = hash_input(&input)?;
        let mut tx = self.begin_tenant_tx(tenant_id).await?;
        sqlx::query("INSERT INTO compute_analysis_runs (id,tenant_id,actor_subject,method_id,method_version,implementation_version,input_sha256,status,input,submitted_at) VALUES ($1,$2,$3,$4,$5,$6,$7,'running',$8,$9)")
            .bind(id).bind(tenant_id).bind(&actor_subject).bind(&method_id).bind(&method_version)
            .bind(&implementation_version).bind(&input_sha256).bind(&input).bind(now)
            .execute(&mut *tx).await.map_err(internal)?;
        sqlx::query("INSERT INTO compute_analysis_run_events (id,tenant_id,run_id,actor_subject,event_type,details,created_at) VALUES ($1,$2,$3,$4,'submitted',$5,$6)")
            .bind(Uuid::now_v7()).bind(tenant_id).bind(id).bind(&actor_subject)
            .bind(serde_json::json!({"input_sha256": input_sha256})).bind(now)
            .execute(&mut *tx).await.map_err(internal)?;
        let run = load_run(&mut tx, tenant_id, id).await?;
        tx.commit().await.map_err(internal)?;
        Ok(run)
    }

    async fn succeed(
        &self,
        tenant_id: Uuid,
        id: Uuid,
        result: serde_json::Value,
    ) -> Result<AnalysisRun> {
        self.finish(tenant_id, id, Some(result), None, "succeeded")
            .await
    }

    async fn fail(&self, tenant_id: Uuid, id: Uuid, error: String) -> Result<AnalysisRun> {
        self.finish(tenant_id, id, None, Some(error), "failed")
            .await
    }

    async fn get(&self, tenant_id: Uuid, id: Uuid) -> Result<AnalysisRun> {
        let mut tx = self.begin_tenant_tx(tenant_id).await?;
        let run = load_run(&mut tx, tenant_id, id).await?;
        tx.commit().await.map_err(internal)?;
        Ok(run)
    }
}

impl PgAnalysisRunStore {
    async fn finish(
        &self,
        tenant_id: Uuid,
        id: Uuid,
        result: Option<serde_json::Value>,
        error: Option<String>,
        terminal_status: &'static str,
    ) -> Result<AnalysisRun> {
        let now = now_micros();
        let mut tx = self.begin_tenant_tx(tenant_id).await?;
        let existing: Option<(String, String)> = sqlx::query_as(
            "SELECT actor_subject,status FROM compute_analysis_runs WHERE tenant_id=$1 AND id=$2 FOR UPDATE")
            .bind(tenant_id).bind(id).fetch_optional(&mut *tx).await.map_err(internal)?;
        let (actor, status) = existing.ok_or(ContractError::NotFound)?;
        if status != "running" {
            return Err(ContractError::Conflict(
                "analysis run is no longer running".into(),
            ));
        }
        if result.is_some() == error.is_some() {
            return Err(ContractError::Invalid(
                "terminal run requires exactly one of result or error".into(),
            ));
        }
        let updated = sqlx::query("UPDATE compute_analysis_runs SET status=$3,result=$4,error=$5,completed_at=$6 WHERE tenant_id=$1 AND id=$2 AND status='running'")
            .bind(tenant_id).bind(id).bind(terminal_status).bind(&result).bind(&error).bind(now)
            .execute(&mut *tx).await.map_err(internal)?;
        if updated.rows_affected() != 1 {
            return Err(ContractError::Conflict(
                "analysis run status changed concurrently".into(),
            ));
        }
        let details = match (&result, &error) {
            (Some(_), None) => serde_json::json!({"result_persisted": true}),
            (None, Some(message)) => serde_json::json!({"error": message}),
            _ => {
                return Err(ContractError::Invalid(
                    "invalid terminal analysis state".into(),
                ));
            }
        };
        sqlx::query("INSERT INTO compute_analysis_run_events (id,tenant_id,run_id,actor_subject,event_type,details,created_at) VALUES ($1,$2,$3,$4,$5,$6,$7)")
            .bind(Uuid::now_v7()).bind(tenant_id).bind(id).bind(actor).bind(terminal_status).bind(details).bind(now)
            .execute(&mut *tx).await.map_err(internal)?;
        let run = load_run(&mut tx, tenant_id, id).await?;
        tx.commit().await.map_err(internal)?;
        Ok(run)
    }
}

#[allow(clippy::type_complexity)]
async fn load_run(conn: &mut PgConnection, tenant_id: Uuid, id: Uuid) -> Result<AnalysisRun> {
    let row: (Uuid, Uuid, String, String, String, String, Option<String>, String, serde_json::Value,
        Option<serde_json::Value>, Option<String>, i64, Option<i64>) = sqlx::query_as(
        "SELECT id,tenant_id,actor_subject,method_id,method_version,implementation_version,input_sha256,status,input,result,error,submitted_at,completed_at FROM compute_analysis_runs WHERE tenant_id=$1 AND id=$2")
        .bind(tenant_id).bind(id).fetch_optional(&mut *conn).await.map_err(internal)?
        .ok_or(ContractError::NotFound)?;
    let events: Vec<(Uuid, String, String, serde_json::Value, i64)> = sqlx::query_as(
        "SELECT id,actor_subject,event_type,details,created_at FROM compute_analysis_run_events WHERE tenant_id=$1 AND run_id=$2 ORDER BY created_at,id")
        .bind(tenant_id).bind(id).fetch_all(&mut *conn).await.map_err(internal)?;
    Ok(AnalysisRun {
        id: row.0,
        tenant_id: row.1,
        actor_subject: row.2,
        method_id: row.3,
        method_version: row.4,
        implementation_version: row.5,
        input_sha256: row.6,
        status: AnalysisRunStatus::parse(&row.7)?,
        input: row.8,
        result: row.9,
        error: row.10,
        submitted_at: row.11,
        completed_at: row.12,
        events: events
            .into_iter()
            .map(
                |(id, actor_subject, event_type, details, created_at)| AnalysisRunEvent {
                    id,
                    actor_subject,
                    event_type,
                    details,
                    created_at,
                },
            )
            .collect(),
    })
}

fn now_micros() -> i64 {
    let value = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_micros();
    i64::try_from(value).unwrap_or(i64::MAX)
}

fn internal(error: impl std::fmt::Display) -> ContractError {
    ContractError::Internal(error.to_string())
}
