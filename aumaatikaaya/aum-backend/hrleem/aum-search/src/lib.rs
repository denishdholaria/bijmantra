//! Persistent asynchronous BrAPI search job infrastructure.
//!
//! Owner: BijMantra contributors.

#![warn(missing_docs)]

use async_trait::async_trait;
use serde::{Deserialize, Serialize};
use std::sync::{Arc, Mutex};
use std::time::{SystemTime, UNIX_EPOCH};
use uuid::Uuid;

/// PostgreSQL storage for search requests, leases, and results.
pub mod pg;
pub use pg::PgSearchJobStore;

/// A search queued for a worker.
pub const STATUS_QUEUED: &str = "queued";
/// A search claimed by a worker.
pub const STATUS_RUNNING: &str = "running";
/// A search whose results are available.
pub const STATUS_COMPLETED: &str = "completed";
/// A search that reached a terminal execution error.
pub const STATUS_FAILED: &str = "failed";
/// A search past its retention deadline.
pub const STATUS_EXPIRED: &str = "expired";

/// Configuration for asynchronous search behavior.
#[derive(Clone, Debug)]
pub struct SearchConfig {
    /// Maximum matching results that still return synchronously.
    pub sync_max_results: usize,
    /// Maximum page size for result retrieval.
    pub max_page_size: usize,
    /// Maximum number of filter values allowed.
    pub max_filter_values: usize,
    /// Result retention in seconds.
    pub result_ttl_seconds: i64,
    /// Worker lease duration in seconds.
    pub worker_lease_seconds: i64,
    /// Maximum execution attempts per job.
    pub max_attempts: i32,
}

impl SearchConfig {
    /// Load configuration from environment variables with validation.
    pub fn from_env() -> Result<Self, String> {
        let sync_max_results = parse_usize_env("BRAPI_SEARCH_SYNC_MAX_RESULTS", 500)?;
        let max_page_size = parse_usize_env("BRAPI_SEARCH_MAX_PAGE_SIZE", 1000)?;
        let max_filter_values = parse_usize_env("BRAPI_SEARCH_MAX_FILTER_VALUES", 100)?;
        let result_ttl_seconds = parse_i64_env("BRAPI_SEARCH_RESULT_TTL_SECONDS", 1800)?;
        let worker_lease_seconds = parse_i64_env("BRAPI_SEARCH_WORKER_LEASE_SECONDS", 60)?;
        let max_attempts = parse_i32_env("BRAPI_SEARCH_MAX_ATTEMPTS", 3)?;
        if sync_max_results == 0 {
            return Err("BRAPI_SEARCH_SYNC_MAX_RESULTS must be > 0".into());
        }
        if max_page_size == 0 {
            return Err("BRAPI_SEARCH_MAX_PAGE_SIZE must be > 0".into());
        }
        if max_filter_values == 0 {
            return Err("BRAPI_SEARCH_MAX_FILTER_VALUES must be > 0".into());
        }
        if result_ttl_seconds <= 0 {
            return Err("BRAPI_SEARCH_RESULT_TTL_SECONDS must be > 0".into());
        }
        if worker_lease_seconds <= 0 {
            return Err("BRAPI_SEARCH_WORKER_LEASE_SECONDS must be > 0".into());
        }
        if max_attempts <= 0 {
            return Err("BRAPI_SEARCH_MAX_ATTEMPTS must be > 0".into());
        }
        Ok(Self {
            sync_max_results,
            max_page_size,
            max_filter_values,
            result_ttl_seconds,
            worker_lease_seconds,
            max_attempts,
        })
    }
}

fn parse_usize_env(name: &str, default: usize) -> Result<usize, String> {
    match std::env::var(name) {
        Ok(v) if v.trim().is_empty() => Ok(default),
        Ok(v) => v
            .trim()
            .parse::<usize>()
            .map_err(|_| format!("invalid {} value: {}", name, v)),
        Err(_) => Ok(default),
    }
}
fn parse_i64_env(name: &str, default: i64) -> Result<i64, String> {
    match std::env::var(name) {
        Ok(v) if v.trim().is_empty() => Ok(default),
        Ok(v) => v
            .trim()
            .parse::<i64>()
            .map_err(|_| format!("invalid {} value: {}", name, v)),
        Err(_) => Ok(default),
    }
}
fn parse_i32_env(name: &str, default: i32) -> Result<i32, String> {
    match std::env::var(name) {
        Ok(v) if v.trim().is_empty() => Ok(default),
        Ok(v) => v
            .trim()
            .parse::<i32>()
            .map_err(|_| format!("invalid {} value: {}", name, v)),
        Err(_) => Ok(default),
    }
}

fn now_secs() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs() as i64
}

/// A persistent search job record.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct SearchJob {
    /// Job UUID.
    pub id: Uuid,
    /// Tenant ID.
    pub tenant_id: Uuid,
    /// Requesting subject.
    pub subject: String,
    /// Token issuer.
    pub issuer: String,
    /// Search entity (e.g. "germplasm").
    pub entity: String,
    /// Validated filter JSON.
    pub filter: serde_json::Value,
    /// Job status.
    pub status: String,
    /// Creation timestamp (epoch seconds).
    pub created_at: i64,
    /// Start timestamp.
    pub started_at: Option<i64>,
    /// Completion timestamp.
    pub completed_at: Option<i64>,
    /// Expiry timestamp.
    pub expires_at: i64,
    /// Attempt count.
    pub attempt_count: i32,
    /// Max attempts.
    pub max_attempts: i32,
    /// Lease owner.
    pub lease_owner: Option<String>,
    /// Lease expiry.
    pub lease_expires_at: Option<i64>,
    /// Lease fencing token.
    pub lease_token: Option<Uuid>,
    /// Total result count.
    pub total_count: Option<i64>,
    /// Structured error info.
    pub error: Option<serde_json::Value>,
}

/// Result row.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct SearchResultRow {
    /// Job ID.
    pub job_id: Uuid,
    /// Tenant ID.
    pub tenant_id: Uuid,
    /// Stable ordinal.
    pub ordinal: i64,
    /// BrAPI-compatible payload.
    pub payload: serde_json::Value,
}

/// Search job store trait.
#[async_trait]
pub trait SearchJobStore: Send + Sync {
    /// Create a queued job.
    #[expect(
        clippy::too_many_arguments,
        reason = "Keep the existing job creation signature shared by the search stores and their callers."
    )]
    async fn create_job(
        &self,
        tenant_id: Uuid,
        subject: String,
        issuer: String,
        entity: String,
        filter: serde_json::Value,
        ttl_seconds: i64,
        max_attempts: i32,
    ) -> Result<SearchJob, String>;

    /// Get a job by id and tenant (fail-closed if tenant mismatch).
    async fn get_job(&self, tenant_id: Uuid, id: Uuid) -> Result<Option<SearchJob>, String>;

    /// Get a job without tenant filter (worker use).
    async fn get_job_by_id(&self, id: Uuid) -> Result<Option<SearchJob>, String>;

    /// Atomically claim next queued/abandoned job.
    async fn claim_job(
        &self,
        worker_id: String,
        lease_seconds: i64,
        max_attempts: i32,
    ) -> Result<Option<SearchJob>, String> {
        self.claim_job_for_entities(worker_id, lease_seconds, max_attempts, &[])
            .await
    }

    /// Claim work for the supplied entities. An empty slice accepts all entities.
    async fn claim_job_for_entities(
        &self,
        worker_id: String,
        lease_seconds: i64,
        max_attempts: i32,
        entities: &[&str],
    ) -> Result<Option<SearchJob>, String>;

    /// Save results and complete job transactionally-ish.
    async fn complete_job(
        &self,
        id: Uuid,
        tenant_id: Uuid,
        lease_token: Option<Uuid>,
        total_count: i64,
        results: Vec<serde_json::Value>,
    ) -> Result<(), String>;

    /// Fail a job with structured error.
    async fn fail_job(
        &self,
        id: Uuid,
        lease_token: Option<Uuid>,
        error: serde_json::Value,
        retryable: bool,
    ) -> Result<(), String>;

    /// Renew an active lease.
    async fn renew_lease(
        &self,
        id: Uuid,
        lease_token: Option<Uuid>,
        lease_seconds: i64,
    ) -> Result<(), String>;

    /// Recover abandoned jobs (lease expired while running).
    async fn recover_abandoned(&self) -> Result<u64, String>;

    /// Mark expired jobs.
    async fn expire_jobs(&self) -> Result<u64, String>;

    /// Delete expired results.
    async fn cleanup_expired(&self) -> Result<u64, String>;

    /// Persist individual result rows (idempotent: replaces existing for job).
    async fn save_results(
        &self,
        job_id: Uuid,
        tenant_id: Uuid,
        lease_token: Option<Uuid>,
        results: Vec<serde_json::Value>,
    ) -> Result<(), String>;

    /// List result rows paginated.
    async fn list_results(
        &self,
        tenant_id: Uuid,
        job_id: Uuid,
        offset: usize,
        limit: usize,
    ) -> Result<(Vec<serde_json::Value>, i64), String>;
}

/// In-memory implementation (testing/local dev only).
#[derive(Clone, Default)]
pub struct InMemorySearchJobStore {
    inner: Arc<Mutex<InMemoryState>>,
}

#[derive(Default)]
struct InMemoryState {
    jobs: std::collections::HashMap<Uuid, SearchJob>,
    results: std::collections::HashMap<Uuid, Vec<serde_json::Value>>,
}

impl InMemorySearchJobStore {
    /// Create an empty in-memory search store.
    pub fn new() -> Self {
        Self::default()
    }
}

#[async_trait]
impl SearchJobStore for InMemorySearchJobStore {
    async fn create_job(
        &self,
        tenant_id: Uuid,
        subject: String,
        issuer: String,
        entity: String,
        filter: serde_json::Value,
        ttl_seconds: i64,
        max_attempts: i32,
    ) -> Result<SearchJob, String> {
        let now = now_secs();
        let job = SearchJob {
            id: Uuid::now_v7(),
            tenant_id,
            subject,
            issuer,
            entity,
            filter,
            status: STATUS_QUEUED.into(),
            created_at: now,
            started_at: None,
            completed_at: None,
            expires_at: now + ttl_seconds,
            attempt_count: 0,
            max_attempts,
            lease_owner: None,
            lease_expires_at: None,
            lease_token: None,
            total_count: None,
            error: None,
        };
        self.inner.lock().unwrap().jobs.insert(job.id, job.clone());
        Ok(job)
    }

    async fn get_job(&self, tenant_id: Uuid, id: Uuid) -> Result<Option<SearchJob>, String> {
        let g = self.inner.lock().unwrap();
        Ok(g.jobs
            .get(&id)
            .filter(|j| j.tenant_id == tenant_id)
            .cloned())
    }

    async fn get_job_by_id(&self, id: Uuid) -> Result<Option<SearchJob>, String> {
        Ok(self.inner.lock().unwrap().jobs.get(&id).cloned())
    }

    async fn claim_job_for_entities(
        &self,
        worker_id: String,
        lease_seconds: i64,
        max_attempts: i32,
        entities: &[&str],
    ) -> Result<Option<SearchJob>, String> {
        let mut g = self.inner.lock().unwrap();
        let now = now_secs();
        // expire ttl jobs first
        for j in g.jobs.values_mut() {
            if j.expires_at <= now
                && (j.status == STATUS_COMPLETED
                    || j.status == STATUS_QUEUED
                    || j.status == STATUS_RUNNING)
            {
                j.status = STATUS_EXPIRED.into();
                j.lease_owner = None;
                j.lease_expires_at = None;
                j.lease_token = None;
            }
        }
        // terminalize abandoned final-attempt jobs
        for j in g.jobs.values_mut() {
            if j.status == STATUS_RUNNING
                && j.lease_expires_at
                    .is_some_and(|expires_at| now > expires_at)
                && j.attempt_count >= max_attempts
            {
                j.status = STATUS_FAILED.into();
                j.error =
                    Some(serde_json::json!({"message":"worker lease expired after final attempt"}));
                j.lease_owner = None;
                j.lease_expires_at = None;
                j.lease_token = None;
                j.completed_at = Some(now);
            }
        }
        let candidate = g
            .jobs
            .values()
            .filter(|j| {
                if j.expires_at <= now
                    || (!entities.is_empty() && !entities.contains(&j.entity.as_str()))
                {
                    return false;
                }
                if j.status == STATUS_QUEUED {
                    return true;
                }
                j.status == STATUS_RUNNING
                    && j.lease_expires_at
                        .is_some_and(|expires_at| now > expires_at)
                    && j.attempt_count < max_attempts
            })
            .min_by_key(|j| j.created_at)
            .map(|j| j.id);
        if let Some(id) = candidate {
            let j = g.jobs.get_mut(&id).unwrap();
            j.status = STATUS_RUNNING.into();
            j.attempt_count += 1;
            j.lease_owner = Some(worker_id);
            j.lease_expires_at = Some(now + lease_seconds);
            j.lease_token = Some(Uuid::now_v7());
            j.started_at = Some(j.started_at.unwrap_or(now));
            return Ok(Some(j.clone()));
        }
        Ok(None)
    }

    async fn complete_job(
        &self,
        id: Uuid,
        tenant_id: Uuid,
        lease_token: Option<Uuid>,
        total_count: i64,
        results: Vec<serde_json::Value>,
    ) -> Result<(), String> {
        let mut g = self.inner.lock().unwrap();
        let now = now_secs();
        {
            let j = g.jobs.get(&id).ok_or_else(|| "not found".to_string())?;
            if j.tenant_id != tenant_id {
                return Err("tenant mismatch".into());
            }
            if j.lease_token != lease_token {
                return Err("stale lease".into());
            }
            if j.expires_at <= now {
                return Err("expired".into());
            }
            if j.status != STATUS_RUNNING {
                return Err("not running".into());
            }
            if j.lease_expires_at.map(|e| now > e).unwrap_or(true) {
                return Err("lease expired".into());
            }
        }
        if let Some(j) = g.jobs.get_mut(&id) {
            j.status = STATUS_COMPLETED.into();
            j.total_count = Some(total_count);
            j.completed_at = Some(now);
            j.lease_owner = None;
            j.lease_expires_at = None;
            j.lease_token = None;
        }
        g.results.insert(id, results);
        Ok(())
    }

    async fn fail_job(
        &self,
        id: Uuid,
        lease_token: Option<Uuid>,
        error: serde_json::Value,
        retryable: bool,
    ) -> Result<(), String> {
        let mut g = self.inner.lock().unwrap();
        let now = now_secs();
        let job = g
            .jobs
            .get(&id)
            .cloned()
            .ok_or_else(|| "not found".to_string())?;
        if job.lease_token != lease_token {
            return Err("stale lease".into());
        }
        if job.status != STATUS_RUNNING {
            return Err("not running".into());
        }
        if let Some(exp) = job.lease_expires_at {
            if now >= exp {
                return Err("lease expired".into());
            }
        } else {
            return Err("lease expired".into());
        }
        if let Some(j) = g.jobs.get_mut(&id) {
            if j.expires_at <= now {
                // expired job: guarded transition
                j.status = STATUS_EXPIRED.into();
                j.error = Some(error);
                j.lease_owner = None;
                j.lease_expires_at = None;
                j.lease_token = None;
                return Ok(());
            }
            if retryable && j.attempt_count < j.max_attempts {
                // guarded: requeue
                j.status = STATUS_QUEUED.into();
            } else {
                j.status = STATUS_FAILED.into();
                j.completed_at = Some(now);
            }
            j.error = Some(error);
            j.lease_owner = None;
            j.lease_expires_at = None;
            j.lease_token = None;
        }
        Ok(())
    }

    async fn renew_lease(
        &self,
        id: Uuid,
        lease_token: Option<Uuid>,
        lease_seconds: i64,
    ) -> Result<(), String> {
        let mut g = self.inner.lock().unwrap();
        let now = now_secs();
        let job = g
            .jobs
            .get(&id)
            .cloned()
            .ok_or_else(|| "not found".to_string())?;
        if job.lease_token != lease_token {
            return Err("stale lease".into());
        }
        if job.status != STATUS_RUNNING {
            return Err("not running".into());
        }
        if job.expires_at <= now {
            return Err("expired".into());
        }
        if job.lease_expires_at.map(|e| now >= e).unwrap_or(true) {
            return Err("lease expired".into());
        }
        if let Some(j) = g.jobs.get_mut(&id) {
            j.lease_expires_at = Some(now + lease_seconds);
        }
        Ok(())
    }

    async fn recover_abandoned(&self) -> Result<u64, String> {
        let mut g = self.inner.lock().unwrap();
        let now = now_secs();
        let mut n = 0u64;
        for j in g.jobs.values_mut() {
            if j.status == STATUS_RUNNING
                && j.lease_expires_at
                    .is_some_and(|expires_at| now > expires_at)
                && j.attempt_count >= j.max_attempts
            {
                j.status = STATUS_FAILED.into();
                j.error =
                    Some(serde_json::json!({"message":"worker lease expired after final attempt"}));
                j.lease_owner = None;
                j.lease_expires_at = None;
                j.lease_token = None;
                j.completed_at = Some(now);
                n += 1;
            }
        }
        Ok(n)
    }

    async fn expire_jobs(&self) -> Result<u64, String> {
        let mut g = self.inner.lock().unwrap();
        let now = now_secs();
        let mut n = 0u64;
        for j in g.jobs.values_mut() {
            if j.expires_at <= now
                && (j.status == STATUS_COMPLETED
                    || j.status == STATUS_QUEUED
                    || j.status == STATUS_RUNNING)
            {
                j.status = STATUS_EXPIRED.into();
                j.lease_owner = None;
                j.lease_expires_at = None;
                j.lease_token = None;
                n += 1;
            }
        }
        Ok(n)
    }

    async fn cleanup_expired(&self) -> Result<u64, String> {
        let mut g = self.inner.lock().unwrap();
        let now = now_secs();
        let expired: Vec<Uuid> = g
            .jobs
            .iter()
            .filter(|(_, j)| j.expires_at <= now && j.status == STATUS_EXPIRED)
            .map(|(id, _)| *id)
            .collect();
        let n = expired.len() as u64;
        for id in expired {
            g.results.remove(&id);
        }
        Ok(n)
    }

    async fn save_results(
        &self,
        job_id: Uuid,
        tenant_id: Uuid,
        lease_token: Option<Uuid>,
        results: Vec<serde_json::Value>,
    ) -> Result<(), String> {
        let mut g = self.inner.lock().unwrap();
        if let Some(j) = g.jobs.get(&job_id) {
            if j.tenant_id != tenant_id {
                return Err("tenant mismatch".into());
            }
            if lease_token.is_some() && j.lease_token != lease_token {
                return Err("stale lease".into());
            }
        }
        g.results.insert(job_id, results);
        Ok(())
    }

    async fn list_results(
        &self,
        tenant_id: Uuid,
        job_id: Uuid,
        offset: usize,
        limit: usize,
    ) -> Result<(Vec<serde_json::Value>, i64), String> {
        let g = self.inner.lock().unwrap();
        let job = g.jobs.get(&job_id).ok_or_else(|| "not found".to_string())?;
        if job.tenant_id != tenant_id {
            return Err("access denied".into());
        }
        if job.status == STATUS_EXPIRED {
            return Err("expired".into());
        }
        let all = g.results.get(&job_id).cloned().unwrap_or_default();
        let total = all.len() as i64;
        let page: Vec<_> = all.into_iter().skip(offset).take(limit).collect();
        Ok((page, total))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn inmemory_claim_complete() {
        let store = InMemorySearchJobStore::new();
        let job = store
            .create_job(
                Uuid::now_v7(),
                "sub".into(),
                "iss".into(),
                "germplasm".into(),
                serde_json::json!({}),
                1000,
                3,
            )
            .await
            .unwrap();
        let claimed = store.claim_job("w1".into(), 60, 3).await.unwrap().unwrap();
        assert_eq!(claimed.id, job.id);
        store
            .complete_job(
                job.id,
                job.tenant_id,
                claimed.lease_token,
                1,
                vec![serde_json::json!({"x":1})],
            )
            .await
            .unwrap();
        let j = store.get_job_by_id(job.id).await.unwrap().unwrap();
        assert_eq!(j.status, STATUS_COMPLETED);
    }

    #[tokio::test]
    async fn inmemory_stale_worker_cannot_complete() {
        let store = InMemorySearchJobStore::new();
        let job = store
            .create_job(
                Uuid::now_v7(),
                "sub".into(),
                "iss".into(),
                "germplasm".into(),
                serde_json::json!({}),
                1000,
                3,
            )
            .await
            .unwrap();
        let old = store.claim_job("w1".into(), 1, 3).await.unwrap().unwrap();
        // force lease expiry by waiting
        tokio::time::sleep(std::time::Duration::from_secs(2)).await;
        let _new = store.claim_job("w2".into(), 60, 3).await.unwrap().unwrap();
        let res = store
            .complete_job(job.id, job.tenant_id, old.lease_token, 1, vec![])
            .await;
        assert!(res.is_err());
    }

    #[tokio::test]
    async fn inmemory_final_attempt_terminalizes() {
        let store = InMemorySearchJobStore::new();
        let tenant = Uuid::now_v7();
        let job = store
            .create_job(
                tenant,
                "sub".into(),
                "iss".into(),
                "germplasm".into(),
                serde_json::json!({}),
                1000,
                1,
            )
            .await
            .unwrap();
        let claimed = store.claim_job("w1".into(), 1, 1).await.unwrap().unwrap();
        assert_eq!(claimed.attempt_count, 1);
        tokio::time::sleep(std::time::Duration::from_secs(2)).await;
        let n = store.recover_abandoned().await.unwrap();
        assert!(n >= 1);
        let j = store.get_job_by_id(job.id).await.unwrap().unwrap();
        assert_eq!(j.status, STATUS_FAILED);
    }

    #[tokio::test]
    async fn inmemory_expiry_prevents_completion() {
        let store = InMemorySearchJobStore::new();
        let tenant = Uuid::now_v7();
        let job = store
            .create_job(
                tenant,
                "sub".into(),
                "iss".into(),
                "germplasm".into(),
                serde_json::json!({}),
                1,
                3,
            )
            .await
            .unwrap();
        let claimed = store.claim_job("w1".into(), 60, 3).await.unwrap().unwrap();
        // expire job ttl
        tokio::time::sleep(std::time::Duration::from_secs(2)).await;
        let _ = store.expire_jobs().await;
        let res = store
            .complete_job(job.id, tenant, claimed.lease_token, 1, vec![])
            .await;
        assert!(res.is_err());
        let j = store.get_job_by_id(job.id).await.unwrap().unwrap();
        assert_eq!(j.status, STATUS_EXPIRED);
    }

    #[tokio::test]
    async fn inmemory_cleanup_idempotent() {
        let store = InMemorySearchJobStore::new();
        let tenant = Uuid::now_v7();
        let job = store
            .create_job(
                tenant,
                "sub".into(),
                "iss".into(),
                "germplasm".into(),
                serde_json::json!({}),
                1,
                3,
            )
            .await
            .unwrap();
        let claimed = store.claim_job("w1".into(), 60, 3).await.unwrap().unwrap();
        store
            .complete_job(
                job.id,
                tenant,
                claimed.lease_token,
                1,
                vec![serde_json::json!({"x":1})],
            )
            .await
            .unwrap();
        tokio::time::sleep(std::time::Duration::from_secs(2)).await;
        let _ = store.expire_jobs().await;
        let n1 = store.cleanup_expired().await.unwrap();
        let n2 = store.cleanup_expired().await.unwrap();
        assert_eq!(n1, n2);
    }
    #[tokio::test]
    async fn inmemory_old_worker_fail_after_reclamation() {
        let store = InMemorySearchJobStore::new();
        let tenant = Uuid::now_v7();
        let job = store
            .create_job(
                tenant,
                "sub".into(),
                "iss".into(),
                "germplasm".into(),
                serde_json::json!({}),
                1000,
                3,
            )
            .await
            .unwrap();
        let old = store.claim_job("w1".into(), 1, 3).await.unwrap().unwrap();
        tokio::time::sleep(std::time::Duration::from_secs(2)).await;
        let _new = store.claim_job("w2".into(), 60, 3).await.unwrap().unwrap();
        let res = store
            .fail_job(
                job.id,
                old.lease_token,
                serde_json::json!({"message":"late"}),
                true,
            )
            .await;
        assert!(res.is_err());
    }

    #[tokio::test]
    async fn inmemory_concurrent_workers_no_overwrite() {
        let store = InMemorySearchJobStore::new();
        let tenant = Uuid::now_v7();
        let job = store
            .create_job(
                tenant,
                "sub".into(),
                "iss".into(),
                "germplasm".into(),
                serde_json::json!({}),
                1000,
                3,
            )
            .await
            .unwrap();
        let old = store.claim_job("w1".into(), 1, 3).await.unwrap().unwrap();
        tokio::time::sleep(std::time::Duration::from_secs(2)).await;
        let newc = store.claim_job("w2".into(), 60, 3).await.unwrap().unwrap();
        store
            .complete_job(
                job.id,
                tenant,
                newc.lease_token,
                1,
                vec![serde_json::json!({"v":"B"})],
            )
            .await
            .unwrap();
        // stale worker attempts overwrite
        let _ = store
            .complete_job(
                job.id,
                tenant,
                old.lease_token,
                1,
                vec![serde_json::json!({"v":"A"})],
            )
            .await;
        let rows = store.list_results(tenant, job.id, 0, 10).await.unwrap().0;
        assert_eq!(rows[0]["v"], "B");
    }

    #[tokio::test]
    async fn inmemory_worker_restart_preserves_state() {
        let store = InMemorySearchJobStore::new();
        let tenant = Uuid::now_v7();
        let job = store
            .create_job(
                tenant,
                "sub".into(),
                "iss".into(),
                "germplasm".into(),
                serde_json::json!({}),
                1000,
                3,
            )
            .await
            .unwrap();
        let c1 = store.claim_job("w1".into(), 1, 3).await.unwrap().unwrap();
        tokio::time::sleep(std::time::Duration::from_secs(2)).await;
        // "restart": new worker id reclaims
        let c2 = store
            .claim_job("worker-restarted".into(), 60, 3)
            .await
            .unwrap()
            .unwrap();
        assert_ne!(c1.lease_token, c2.lease_token);
        store
            .complete_job(
                job.id,
                tenant,
                c2.lease_token,
                2,
                vec![serde_json::json!({"ok":true})],
            )
            .await
            .unwrap();
        let j = store.get_job_by_id(job.id).await.unwrap().unwrap();
        assert_eq!(j.status, STATUS_COMPLETED);
    }

    #[tokio::test]
    async fn inmemory_concurrent_recovery() {
        let store = std::sync::Arc::new(InMemorySearchJobStore::new());
        let tenant = Uuid::now_v7();
        let job = store
            .create_job(
                tenant,
                "sub".into(),
                "iss".into(),
                "germplasm".into(),
                serde_json::json!({}),
                1000,
                1,
            )
            .await
            .unwrap();
        let _ = store.claim_job("w1".into(), 1, 1).await.unwrap();
        tokio::time::sleep(std::time::Duration::from_secs(2)).await;
        let mut handles = vec![];
        for _ in 0..5 {
            let s = store.clone();
            handles.push(tokio::spawn(async move { s.recover_abandoned().await }));
        }
        for h in handles {
            let _ = h.await.unwrap();
        }
        let j = store.get_job_by_id(job.id).await.unwrap().unwrap();
        assert_eq!(j.status, STATUS_FAILED);
    }
}
