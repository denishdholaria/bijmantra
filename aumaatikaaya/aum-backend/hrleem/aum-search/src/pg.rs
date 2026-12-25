use crate::{STATUS_EXPIRED, STATUS_QUEUED, STATUS_RUNNING, SearchJob, SearchJobStore};
use async_trait::async_trait;
use aum_contracts::ContractError;
use serde_json::Value;
use sqlx::{PgPool, Row};
use uuid::Uuid;

/// PostgreSQL-backed search job store.
pub struct PgSearchJobStore {
    app_pool: PgPool,
    worker_pool: PgPool,
}

impl PgSearchJobStore {
    /// Create a new store using one pool for both app and worker operations.
    pub fn new(pool: PgPool) -> Self {
        Self {
            app_pool: pool.clone(),
            worker_pool: pool,
        }
    }

    /// Create a store with a dedicated worker pool.
    pub fn with_worker_pool(app_pool: PgPool, worker_pool: PgPool) -> Self {
        Self {
            app_pool,
            worker_pool,
        }
    }

    /// Run migrations.
    pub async fn migrate(&self) -> aum_contracts::Result<()> {
        let sql = r#"
CREATE TABLE IF NOT EXISTS brapi_search_jobs (
    id UUID PRIMARY KEY,
    tenant_id UUID NOT NULL,
    subject TEXT NOT NULL,
    issuer TEXT NOT NULL,
    entity TEXT NOT NULL,
    filter JSONB NOT NULL,
    status TEXT NOT NULL,
    created_at BIGINT NOT NULL,
    started_at BIGINT,
    completed_at BIGINT,
    expires_at BIGINT NOT NULL,
    attempt_count INT NOT NULL DEFAULT 0,
    max_attempts INT NOT NULL DEFAULT 3,
    lease_owner TEXT,
    lease_expires_at BIGINT,
    lease_token UUID,
    total_count BIGINT,
    error JSONB
);
CREATE INDEX IF NOT EXISTS brapi_search_jobs_tenant_idx ON brapi_search_jobs (tenant_id);
CREATE INDEX IF NOT EXISTS brapi_search_jobs_status_idx ON brapi_search_jobs (status);
CREATE INDEX IF NOT EXISTS brapi_search_jobs_lease_idx ON brapi_search_jobs (lease_expires_at);
ALTER TABLE brapi_search_jobs ADD COLUMN IF NOT EXISTS lease_token UUID;
ALTER TABLE brapi_search_jobs ENABLE ROW LEVEL SECURITY;
ALTER TABLE brapi_search_jobs FORCE ROW LEVEL SECURITY;
DROP POLICY IF EXISTS tenant_isolation ON brapi_search_jobs;
CREATE POLICY tenant_isolation ON brapi_search_jobs
  USING (
    tenant_id = NULLIF(current_setting('app.current_tenant', true), '')::uuid
  )
  WITH CHECK (
    tenant_id = NULLIF(current_setting('app.current_tenant', true), '')::uuid
  );

CREATE TABLE IF NOT EXISTS brapi_search_results (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    job_id UUID NOT NULL REFERENCES brapi_search_jobs(id) ON DELETE CASCADE,
    tenant_id UUID NOT NULL,
    ordinal BIGINT NOT NULL,
    payload JSONB NOT NULL,
    UNIQUE (job_id, ordinal)
);
CREATE INDEX IF NOT EXISTS brapi_search_results_job_idx ON brapi_search_results (job_id);
CREATE INDEX IF NOT EXISTS brapi_search_results_tenant_idx ON brapi_search_results (tenant_id);
ALTER TABLE brapi_search_results ENABLE ROW LEVEL SECURITY;
ALTER TABLE brapi_search_results FORCE ROW LEVEL SECURITY;
DROP POLICY IF EXISTS tenant_isolation ON brapi_search_results;
CREATE POLICY tenant_isolation ON brapi_search_results
  USING (
    tenant_id = NULLIF(current_setting('app.current_tenant', true), '')::uuid
  )
  WITH CHECK (
    tenant_id = NULLIF(current_setting('app.current_tenant', true), '')::uuid
  );
"#;
        sqlx::raw_sql(sql)
            .execute(&self.app_pool)
            .await
            .map_err(|e| ContractError::Internal(e.to_string()))?;
        Ok(())
    }

    fn row_to_job(row: &sqlx::postgres::PgRow) -> SearchJob {
        use sqlx::Row as _;
        SearchJob {
            id: row.get("id"),
            tenant_id: row.get("tenant_id"),
            subject: row.get("subject"),
            issuer: row.get("issuer"),
            entity: row.get("entity"),
            filter: row.get("filter"),
            status: row.get("status"),
            created_at: row.get("created_at"),
            started_at: row.get("started_at"),
            completed_at: row.get("completed_at"),
            expires_at: row.get("expires_at"),
            attempt_count: row.get("attempt_count"),
            max_attempts: row.get("max_attempts"),
            lease_owner: row.get("lease_owner"),
            lease_expires_at: row.get("lease_expires_at"),
            lease_token: row.get("lease_token"),
            total_count: row.get("total_count"),
            error: row.get("error"),
        }
    }
}

#[async_trait]
impl SearchJobStore for PgSearchJobStore {
    async fn create_job(
        &self,
        tenant_id: Uuid,
        subject: String,
        issuer: String,
        entity: String,
        filter: Value,
        ttl_seconds: i64,
        max_attempts: i32,
    ) -> Result<SearchJob, String> {
        let id = Uuid::now_v7();
        let mut tx = self.app_pool.begin().await.map_err(|e| e.to_string())?;
        sqlx::query("SELECT set_config('app.current_tenant', $1, true)")
            .bind(tenant_id.to_string())
            .execute(&mut *tx)
            .await
            .map_err(|e| e.to_string())?;
        let now: i64 = sqlx::query_scalar("SELECT EXTRACT(EPOCH FROM clock_timestamp())::bigint")
            .fetch_one(&mut *tx)
            .await
            .map_err(|e| e.to_string())?;
        let expires_at = now + ttl_seconds;
        sqlx::query(
            "INSERT INTO brapi_search_jobs (id, tenant_id, subject, issuer, entity, filter, status, created_at, expires_at, attempt_count, max_attempts, lease_token) VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$9,$10,$11,$12)",
        )
        .bind(id)
        .bind(tenant_id)
        .bind(&subject)
        .bind(&issuer)
        .bind(&entity)
        .bind(&filter)
        .bind(STATUS_QUEUED)
        .bind(now)
        .bind(expires_at)
        .bind(0i32)
        .bind(max_attempts)
        .bind(Option::<Uuid>::None)
        .execute(&mut *tx)
        .await
        .map_err(|e| e.to_string())?;
        tx.commit().await.map_err(|e| e.to_string())?;
        Ok(SearchJob {
            id,
            tenant_id,
            subject,
            issuer,
            entity,
            filter,
            status: STATUS_QUEUED.into(),
            created_at: now,
            started_at: None,
            completed_at: None,
            expires_at,
            attempt_count: 0,
            max_attempts,
            lease_owner: None,
            lease_expires_at: None,
            lease_token: None,
            total_count: None,
            error: None,
        })
    }

    async fn get_job(&self, tenant_id: Uuid, id: Uuid) -> Result<Option<SearchJob>, String> {
        let mut tx = self.app_pool.begin().await.map_err(|e| e.to_string())?;
        sqlx::query("SELECT set_config('app.current_tenant', $1, true)")
            .bind(tenant_id.to_string())
            .execute(&mut *tx)
            .await
            .map_err(|e| e.to_string())?;
        let row = sqlx::query(
            "SELECT id, tenant_id, subject, issuer, entity, filter, status, created_at, started_at, completed_at, expires_at, attempt_count, max_attempts, lease_owner, lease_expires_at, lease_token, total_count, error FROM brapi_search_jobs WHERE id=$1",
        )
        .bind(id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(|e| e.to_string())?;
        tx.commit().await.map_err(|e| e.to_string())?;
        Ok(row.as_ref().map(Self::row_to_job))
    }

    async fn get_job_by_id(&self, id: Uuid) -> Result<Option<SearchJob>, String> {
        let mut tx = self.worker_pool.begin().await.map_err(|e| e.to_string())?;
        let row = sqlx::query(
            "SELECT id, tenant_id, subject, issuer, entity, filter, status, created_at, started_at, completed_at, expires_at, attempt_count, max_attempts, lease_owner, lease_expires_at, lease_token, total_count, error FROM brapi_search_jobs WHERE id=$1",
        )
        .bind(id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(|e| e.to_string())?;
        tx.commit().await.map_err(|e| e.to_string())?;
        Ok(row.as_ref().map(Self::row_to_job))
    }

    async fn claim_job_for_entities(
        &self,
        worker_id: String,
        lease_seconds: i64,
        max_attempts: i32,
        entities: &[&str],
    ) -> Result<Option<SearchJob>, String> {
        let mut tx = self.worker_pool.begin().await.map_err(|e| e.to_string())?;
        // expire ttl jobs using database wall clock
        sqlx::query("UPDATE brapi_search_jobs SET status='expired', lease_owner=NULL, lease_expires_at=NULL, lease_token=NULL WHERE expires_at <= EXTRACT(EPOCH FROM clock_timestamp())::bigint AND status IN ('queued','running','completed')")
            .execute(&mut *tx)
            .await
            .map_err(|e| e.to_string())?;
        // terminalize abandoned final-attempt jobs
        sqlx::query("UPDATE brapi_search_jobs SET status='failed', error=$1, completed_at=EXTRACT(EPOCH FROM clock_timestamp())::bigint, lease_owner=NULL, lease_expires_at=NULL, lease_token=NULL WHERE status='running' AND lease_expires_at < EXTRACT(EPOCH FROM clock_timestamp())::bigint AND attempt_count >= $2")
            .bind(serde_json::json!({"message":"worker lease expired after final attempt"}))
            .bind(max_attempts)
            .execute(&mut *tx)
            .await
            .map_err(|e| e.to_string())?;
        let row = sqlx::query(
            "SELECT id FROM brapi_search_jobs WHERE (status='queued' OR (status='running' AND lease_expires_at < EXTRACT(EPOCH FROM clock_timestamp())::bigint AND attempt_count < $1)) AND expires_at > EXTRACT(EPOCH FROM clock_timestamp())::bigint AND (cardinality($2::text[]) = 0 OR entity = ANY($2)) ORDER BY created_at ASC LIMIT 1 FOR UPDATE SKIP LOCKED",
        )
        .bind(max_attempts)
        .bind(entities)
        .fetch_optional(&mut *tx)
        .await
        .map_err(|e| e.to_string())?;
        let Some(r) = row else {
            tx.commit().await.map_err(|e| e.to_string())?;
            return Ok(None);
        };
        let id: Uuid = r.get("id");
        let token = Uuid::now_v7();
        sqlx::query(
            "UPDATE brapi_search_jobs SET status='running', attempt_count=attempt_count+1, lease_owner=$1, lease_expires_at=(EXTRACT(EPOCH FROM clock_timestamp())::bigint + $2), lease_token=$3, started_at=COALESCE(started_at, EXTRACT(EPOCH FROM clock_timestamp())::bigint) WHERE id=$4",
        )
        .bind(&worker_id)
        .bind(lease_seconds)
        .bind(token)
        .bind(id)
        .execute(&mut *tx)
        .await
        .map_err(|e| e.to_string())?;
        tx.commit().await.map_err(|e| e.to_string())?;
        // fetch
        let mut tx = self.worker_pool.begin().await.map_err(|e| e.to_string())?;
        let row = sqlx::query(
            "SELECT id, tenant_id, subject, issuer, entity, filter, status, created_at, started_at, completed_at, expires_at, attempt_count, max_attempts, lease_owner, lease_expires_at, lease_token, total_count, error FROM brapi_search_jobs WHERE id=$1",
        )
        .bind(id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(|e| e.to_string())?;
        tx.commit().await.map_err(|e| e.to_string())?;
        Ok(row.as_ref().map(Self::row_to_job))
    }

    async fn complete_job(
        &self,
        id: Uuid,
        tenant_id: Uuid,
        lease_token: Option<Uuid>,
        total_count: i64,
        results: Vec<Value>,
    ) -> Result<(), String> {
        let mut tx = self.worker_pool.begin().await.map_err(|e| e.to_string())?;
        let now_db: i64 =
            sqlx::query_scalar("SELECT EXTRACT(EPOCH FROM clock_timestamp())::bigint")
                .fetch_one(&mut *tx)
                .await
                .map_err(|e| e.to_string())?;
        let row = sqlx::query(
            "SELECT expires_at, lease_token, status, lease_expires_at FROM brapi_search_jobs WHERE id=$1 AND tenant_id=$2 FOR UPDATE",
        )
        .bind(id)
        .bind(tenant_id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(|e| e.to_string())?;
        let Some(r) = row else {
            let _ = tx.rollback().await;
            return Err("not found".into());
        };
        let expires_at: i64 = r.get("expires_at");
        let db_token: Option<Uuid> = r.get("lease_token");
        let status: String = r.get("status");
        let lease_exp: Option<i64> = r.get("lease_expires_at");
        if expires_at <= now_db {
            let _ = tx.rollback().await;
            return Err("expired".into());
        }
        if db_token != lease_token {
            let _ = tx.rollback().await;
            return Err("stale lease".into());
        }
        if status != STATUS_RUNNING {
            let _ = tx.rollback().await;
            return Err("not running".into());
        }
        if lease_exp.map(|e| now_db > e).unwrap_or(true) {
            let _ = tx.rollback().await;
            return Err("lease expired".into());
        }
        sqlx::query("DELETE FROM brapi_search_results WHERE job_id=$1")
            .bind(id)
            .execute(&mut *tx)
            .await
            .map_err(|e| e.to_string())?;
        for (i, r) in results.iter().enumerate() {
            sqlx::query("INSERT INTO brapi_search_results (job_id, tenant_id, ordinal, payload) VALUES ($1,$2,$3,$4)")
                .bind(id)
                .bind(tenant_id)
                .bind(i as i64)
                .bind(r)
                .execute(&mut *tx)
                .await
                .map_err(|e| e.to_string())?;
        }
        let res = sqlx::query(
            "UPDATE brapi_search_jobs SET status='completed', total_count=$1, completed_at=$2, lease_owner=NULL, lease_expires_at=NULL, lease_token=NULL WHERE id=$3 AND tenant_id=$4 AND status='running' AND lease_token=$5 AND expires_at > EXTRACT(EPOCH FROM clock_timestamp())::bigint AND COALESCE(lease_expires_at,0) > EXTRACT(EPOCH FROM clock_timestamp())::bigint",
        )
        .bind(total_count)
        .bind(now_db)
        .bind(id)
        .bind(tenant_id)
        .bind(lease_token)
        .execute(&mut *tx)
        .await
        .map_err(|e| e.to_string())?;
        if res.rows_affected() != 1 {
            let _ = tx.rollback().await;
            return Err("stale lease".into());
        }
        tx.commit().await.map_err(|e| e.to_string())?;
        Ok(())
    }

    async fn fail_job(
        &self,
        id: Uuid,
        lease_token: Option<Uuid>,
        error: Value,
        retryable: bool,
    ) -> Result<(), String> {
        let mut tx = self.worker_pool.begin().await.map_err(|e| e.to_string())?;
        let row = sqlx::query(
            "SELECT expires_at, lease_token, status, lease_expires_at, attempt_count, max_attempts FROM brapi_search_jobs WHERE id=$1 FOR UPDATE",
        )
        .bind(id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(|e| e.to_string())?;
        let Some(r) = row else {
            let _ = tx.rollback().await;
            return Err("not found".into());
        };
        let expires_at: i64 = r.get("expires_at");
        let db_token: Option<Uuid> = r.get("lease_token");
        let status: String = r.get("status");
        let lease_exp: Option<i64> = r.get("lease_expires_at");
        let attempt_count: i32 = r.get("attempt_count");
        let max_attempts: i32 = r.get("max_attempts");
        let now_db: i64 =
            sqlx::query_scalar("SELECT EXTRACT(EPOCH FROM clock_timestamp())::bigint")
                .fetch_one(&mut *tx)
                .await
                .map_err(|e| e.to_string())?;
        if db_token != lease_token {
            let _ = tx.rollback().await;
            return Err("stale lease".into());
        }
        if status != STATUS_RUNNING {
            let _ = tx.rollback().await;
            return Err("not running".into());
        }
        if lease_exp.map(|e| now_db >= e).unwrap_or(true) {
            let _ = tx.rollback().await;
            return Err("lease expired".into());
        }
        if expires_at <= now_db {
            // expired job: guarded transition
            let res = sqlx::query(
                "UPDATE brapi_search_jobs SET status='expired', error=$1, lease_owner=NULL, lease_expires_at=NULL, lease_token=NULL WHERE id=$2 AND lease_token=$3 AND status='running' AND lease_expires_at > EXTRACT(EPOCH FROM clock_timestamp())::bigint AND expires_at <= EXTRACT(EPOCH FROM clock_timestamp())::bigint",
            )
            .bind(&error)
            .bind(id)
            .bind(lease_token)
            .execute(&mut *tx)
            .await
            .map_err(|e| e.to_string())?;
            if res.rows_affected() != 1 {
                let _ = tx.rollback().await;
                return Err("stale lease".into());
            }
            tx.commit().await.map_err(|e| e.to_string())?;
            return Ok(());
        }
        if retryable && attempt_count < max_attempts {
            let res = sqlx::query(
                "UPDATE brapi_search_jobs SET status='queued', error=$1, lease_owner=NULL, lease_expires_at=NULL, lease_token=NULL WHERE id=$2 AND lease_token=$3 AND status='running' AND lease_expires_at > EXTRACT(EPOCH FROM clock_timestamp())::bigint AND expires_at > EXTRACT(EPOCH FROM clock_timestamp())::bigint AND attempt_count < max_attempts",
            )
            .bind(&error)
            .bind(id)
            .bind(lease_token)
            .execute(&mut *tx)
            .await
            .map_err(|e| e.to_string())?;
            if res.rows_affected() != 1 {
                let _ = tx.rollback().await;
                return Err("stale lease".into());
            }
        } else {
            let res = sqlx::query(
                "UPDATE brapi_search_jobs SET status='failed', error=$1, completed_at=$2, lease_owner=NULL, lease_expires_at=NULL, lease_token=NULL WHERE id=$3 AND lease_token=$4 AND status='running' AND lease_expires_at > EXTRACT(EPOCH FROM clock_timestamp())::bigint AND expires_at > EXTRACT(EPOCH FROM clock_timestamp())::bigint",
            )
            .bind(&error)
            .bind(now_db)
            .bind(id)
            .bind(lease_token)
            .execute(&mut *tx)
            .await
            .map_err(|e| e.to_string())?;
            if res.rows_affected() != 1 {
                let _ = tx.rollback().await;
                return Err("stale lease".into());
            }
        }
        tx.commit().await.map_err(|e| e.to_string())?;
        Ok(())
    }

    async fn renew_lease(
        &self,
        id: Uuid,
        lease_token: Option<Uuid>,
        lease_seconds: i64,
    ) -> Result<(), String> {
        let mut tx = self.worker_pool.begin().await.map_err(|e| e.to_string())?;
        let res = sqlx::query(
            "UPDATE brapi_search_jobs SET lease_expires_at = (EXTRACT(EPOCH FROM clock_timestamp())::bigint + $1) WHERE id=$2 AND lease_token=$3 AND status='running' AND expires_at > EXTRACT(EPOCH FROM clock_timestamp())::bigint AND lease_expires_at > EXTRACT(EPOCH FROM clock_timestamp())::bigint",
        )
        .bind(lease_seconds)
        .bind(id)
        .bind(lease_token)
        .execute(&mut *tx)
        .await
        .map_err(|e| e.to_string())?;
        if res.rows_affected() != 1 {
            let _ = tx.rollback().await;
            return Err("stale lease".into());
        }
        tx.commit().await.map_err(|e| e.to_string())?;
        Ok(())
    }

    async fn recover_abandoned(&self) -> Result<u64, String> {
        let mut tx = self.worker_pool.begin().await.map_err(|e| e.to_string())?;
        let res = sqlx::query("UPDATE brapi_search_jobs SET status='failed', error=$1, completed_at=EXTRACT(EPOCH FROM clock_timestamp())::bigint, lease_owner=NULL, lease_expires_at=NULL, lease_token=NULL WHERE status='running' AND lease_expires_at < EXTRACT(EPOCH FROM clock_timestamp())::bigint AND attempt_count >= max_attempts")
            .bind(serde_json::json!({"message":"worker lease expired after final attempt"}))
            .execute(&mut *tx)
            .await
            .map_err(|e| e.to_string())?;
        tx.commit().await.map_err(|e| e.to_string())?;
        Ok(res.rows_affected())
    }

    async fn expire_jobs(&self) -> Result<u64, String> {
        let mut tx = self.worker_pool.begin().await.map_err(|e| e.to_string())?;
        let res = sqlx::query("UPDATE brapi_search_jobs SET status='expired', lease_owner=NULL, lease_expires_at=NULL, lease_token=NULL WHERE expires_at <= EXTRACT(EPOCH FROM clock_timestamp())::bigint AND status IN ('queued','running','completed')")
            .execute(&mut *tx)
            .await
            .map_err(|e| e.to_string())?;
        tx.commit().await.map_err(|e| e.to_string())?;
        Ok(res.rows_affected())
    }

    async fn cleanup_expired(&self) -> Result<u64, String> {
        let mut tx = self.worker_pool.begin().await.map_err(|e| e.to_string())?;
        let res = sqlx::query("DELETE FROM brapi_search_results WHERE job_id IN (SELECT id FROM brapi_search_jobs WHERE status='expired' AND expires_at <= EXTRACT(EPOCH FROM clock_timestamp())::bigint)")
            .execute(&mut *tx)
            .await
            .map_err(|e| e.to_string())?;
        tx.commit().await.map_err(|e| e.to_string())?;
        Ok(res.rows_affected())
    }

    async fn save_results(
        &self,
        job_id: Uuid,
        tenant_id: Uuid,
        lease_token: Option<Uuid>,
        results: Vec<Value>,
    ) -> Result<(), String> {
        self.complete_job(
            job_id,
            tenant_id,
            lease_token,
            results.len() as i64,
            results,
        )
        .await
    }

    async fn list_results(
        &self,
        tenant_id: Uuid,
        job_id: Uuid,
        offset: usize,
        limit: usize,
    ) -> Result<(Vec<Value>, i64), String> {
        let mut tx = self.app_pool.begin().await.map_err(|e| e.to_string())?;
        sqlx::query("SELECT set_config('app.current_tenant', $1, true)")
            .bind(tenant_id.to_string())
            .execute(&mut *tx)
            .await
            .map_err(|e| e.to_string())?;
        let status: Option<(String,)> =
            sqlx::query_as("SELECT status FROM brapi_search_jobs WHERE id=$1")
                .bind(job_id)
                .fetch_optional(&mut *tx)
                .await
                .map_err(|e| e.to_string())?;
        let Some((st,)) = status else {
            tx.commit().await.map_err(|e| e.to_string())?;
            return Err("not found".into());
        };
        if st == STATUS_EXPIRED {
            tx.commit().await.map_err(|e| e.to_string())?;
            return Err("expired".into());
        }
        // prevent result publication after expiry by re-check expires_at
        let exp: Option<(i64,)> =
            sqlx::query_as("SELECT expires_at FROM brapi_search_jobs WHERE id=$1")
                .bind(job_id)
                .fetch_optional(&mut *tx)
                .await
                .map_err(|e| e.to_string())?;
        if let Some((e,)) = exp {
            let db_now: i64 =
                sqlx::query_scalar("SELECT EXTRACT(EPOCH FROM clock_timestamp())::bigint")
                    .fetch_one(&mut *tx)
                    .await
                    .map_err(|e| e.to_string())?;
            if e <= db_now {
                tx.commit().await.map_err(|e| e.to_string())?;
                return Err("expired".into());
            }
        }
        let total: (i64,) =
            sqlx::query_as("SELECT COUNT(*) FROM brapi_search_results WHERE job_id=$1")
                .bind(job_id)
                .fetch_one(&mut *tx)
                .await
                .map_err(|e| e.to_string())?;
        let rows: Vec<(Value,)> = sqlx::query_as("SELECT payload FROM brapi_search_results WHERE job_id=$1 ORDER BY ordinal ASC LIMIT $2 OFFSET $3")
            .bind(job_id)
            .bind(limit as i64)
            .bind(offset as i64)
            .fetch_all(&mut *tx)
            .await
            .map_err(|e| e.to_string())?;
        tx.commit().await.map_err(|e| e.to_string())?;
        let data: Vec<Value> = rows.into_iter().map(|r| r.0).collect();
        Ok((data, total.0))
    }
}
