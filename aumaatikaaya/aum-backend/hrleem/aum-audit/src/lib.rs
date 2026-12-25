//! Audit capability: standalone audit log store.
//!
//! Owner: BijMantra contributors.

#![warn(missing_docs)]
use async_trait::async_trait;
use aum_contracts::Result;
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
use std::sync::{Arc, Mutex};

/// PostgreSQL-backed store implementations.
pub mod pg;
/// REST API route handlers.
pub mod routes;
/// Re-export of PostgreSQL audit store.
pub use pg::PgAuditStore;
/// Re-export of in-memory routes.
pub use routes::in_memory_routes;
/// Re-export of route builder.
pub use routes::routes;

/// An audit entry.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AuditEntry {
    /// Entry ID.
    pub id: String,
    /// Timestamp.
    pub timestamp: String,
    /// Category.
    pub category: String,
    /// Severity.
    pub severity: String,
    /// Action performed.
    pub action: String,
    /// Actor.
    pub actor: Option<String>,
    /// Target resource.
    pub target: Option<String>,
    /// Source IP address.
    pub source_ip: Option<String>,
    /// Entry details.
    pub details: serde_json::Value,
    /// Whether the action succeeded.
    pub success: bool,
}

/// Audit statistics.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AuditStats {
    /// Total entries.
    pub total_entries: usize,
    /// Entries in the last 24 hours.
    pub entries_last_24h: usize,
    /// Entries by category.
    pub by_category: HashMap<String, usize>,
    /// Entries by severity.
    pub by_severity: HashMap<String, usize>,
    /// Number of failed actions.
    pub failed_actions: usize,
    /// Number of unique actors.
    pub unique_actors: usize,
    /// Number of unique IPs.
    pub unique_ips: usize,
}

/// Store trait for audit entries.
#[async_trait]
pub trait AuditStore: Send + Sync {
    /// List audit entries with pagination.
    async fn list_entries(&self, limit: usize, offset: usize) -> Result<(Vec<AuditEntry>, usize)>;
    /// Get audit statistics.
    async fn stats(&self, hours: i64) -> Result<AuditStats>;
    /// Search audit entries.
    async fn search(&self, q: &str, limit: usize) -> Result<(Vec<AuditEntry>, usize)>;
    /// Export audit entries.
    async fn export(
        &self,
        _start: Option<String>,
        _end: Option<String>,
        _format: String,
    ) -> Result<serde_json::Value>;
}

/// In-memory audit store for development and testing.
#[derive(Clone, Default)]
pub struct InMemoryAuditStore {
    inner: Arc<Mutex<Vec<AuditEntry>>>,
}

impl InMemoryAuditStore {
    /// Create a new empty in-memory audit store.
    pub fn new() -> Self {
        Self::default()
    }
}

#[async_trait]
impl AuditStore for InMemoryAuditStore {
    async fn list_entries(&self, limit: usize, offset: usize) -> Result<(Vec<AuditEntry>, usize)> {
        let all = self.inner.lock().unwrap().clone();
        let total = all.len();
        let data = all.into_iter().skip(offset).take(limit).collect();
        Ok((data, total))
    }
    async fn stats(&self, _hours: i64) -> Result<AuditStats> {
        let all = self.inner.lock().unwrap().clone();
        let mut by_category: HashMap<String, usize> = HashMap::new();
        let mut by_severity: HashMap<String, usize> = HashMap::new();
        let mut actors: HashSet<String> = HashSet::new();
        let mut ips: HashSet<String> = HashSet::new();
        let mut failed = 0usize;
        for e in &all {
            *by_category.entry(e.category.clone()).or_insert(0) += 1;
            *by_severity.entry(e.severity.clone()).or_insert(0) += 1;
            if !e.success {
                failed += 1;
            }
            if let Some(a) = &e.actor {
                actors.insert(a.clone());
            }
            if let Some(ip) = &e.source_ip {
                ips.insert(ip.clone());
            }
        }
        Ok(AuditStats {
            total_entries: all.len(),
            entries_last_24h: all.len(),
            by_category,
            by_severity,
            failed_actions: failed,
            unique_actors: actors.len(),
            unique_ips: ips.len(),
        })
    }
    async fn search(&self, q: &str, limit: usize) -> Result<(Vec<AuditEntry>, usize)> {
        let q = q.to_lowercase();
        let all: Vec<AuditEntry> = self
            .inner
            .lock()
            .unwrap()
            .iter()
            .filter(|e| {
                e.action.to_lowercase().contains(&q) || e.category.to_lowercase().contains(&q)
            })
            .cloned()
            .collect();
        let total = all.len();
        let data = all.into_iter().take(limit).collect();
        Ok((data, total))
    }
    async fn export(
        &self,
        _start: Option<String>,
        _end: Option<String>,
        _format: String,
    ) -> Result<serde_json::Value> {
        Ok(serde_json::json!({ "data": [] }))
    }
}

/// Application state for audit routes.
#[derive(Clone)]
pub struct AppState {
    /// Audit store handle.
    pub store: Arc<dyn AuditStore>,
}

impl AppState {
    /// Create a new audit app state.
    pub fn new(store: Arc<dyn AuditStore>) -> Self {
        Self { store }
    }
}

#[derive(Deserialize, Default)]
struct EntriesParams {
    limit: Option<usize>,
    offset: Option<usize>,
    skip: Option<usize>,
}

#[derive(Deserialize, Default)]
struct StatsParams {
    hours: Option<i64>,
}

#[derive(Deserialize, Default)]
struct SearchParams {
    q: Option<String>,
    limit: Option<usize>,
}

#[derive(Deserialize, Default)]
struct ExportParams {
    start_date: Option<String>,
    end_date: Option<String>,
    format: Option<String>,
}
