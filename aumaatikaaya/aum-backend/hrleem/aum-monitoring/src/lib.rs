//! Monitoring capability: metrics, audit, governance, compliance.
//!
//! Owner: BijMantra contributors.

#![warn(missing_docs)]
/// Re-exports of monitoring domain contracts.
pub mod interface;
/// PostgreSQL-backed store implementations.
pub mod pg;
/// REST API route handlers.
pub mod routes;
/// Re-export of PostgreSQL audit store.
pub use pg::PgAuditStore;
/// Re-export of PostgreSQL metric store.
pub use pg::PgMetricStore;
/// Re-export of route handlers.
pub use routes::*;

use async_trait::async_trait;
use aum_contracts::{ContractError, Result};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use uuid::Uuid;

/// A monitoring metric.
#[derive(Debug, Clone, Serialize, Deserialize, utoipa::ToSchema)]
pub struct Metric {
    /// Metric ID.
    pub id: Uuid,
    /// Metric name.
    pub name: String,
}

/// Registration input for a monitoring metric.
#[derive(Debug, Deserialize, utoipa::ToSchema)]
pub struct RegisterMetric {
    /// Metric name.
    pub name: String,
}

/// Store trait for monitoring metrics.
#[async_trait]
pub trait MetricStore: Send + Sync {
    /// Register a new metric.
    async fn register(&self, input: RegisterMetric) -> Result<Metric>;
    /// Get a metric by ID.
    async fn get(&self, id: Uuid) -> Result<Metric>;
    /// List all metrics.
    async fn list(&self) -> Result<Vec<Metric>>;
}

/// In-memory metric store for development and testing.
#[derive(Clone)]
pub struct InMemoryMetricStore {
    inner: Arc<Mutex<HashMap<Uuid, Metric>>>,
}
impl Default for InMemoryMetricStore {
    fn default() -> Self {
        Self::new()
    }
}

impl InMemoryMetricStore {
    /// Create a new empty in-memory metric store.
    pub fn new() -> Self {
        Self {
            inner: Arc::new(Mutex::new(HashMap::new())),
        }
    }
}
#[async_trait]
impl MetricStore for InMemoryMetricStore {
    async fn register(&self, input: RegisterMetric) -> Result<Metric> {
        if input.name.trim().is_empty() {
            return Err(ContractError::Invalid("name required".into()));
        }
        let x = Metric {
            id: Uuid::now_v7(),
            name: input.name,
        };
        self.inner.lock().unwrap().insert(x.id, x.clone());
        Ok(x)
    }
    async fn get(&self, id: Uuid) -> Result<Metric> {
        self.inner
            .lock()
            .unwrap()
            .get(&id)
            .cloned()
            .ok_or(ContractError::NotFound)
    }
    async fn list(&self) -> Result<Vec<Metric>> {
        Ok(self.inner.lock().unwrap().values().cloned().collect())
    }
}

/// Application state for monitoring routes.
#[derive(Clone)]
pub struct AppState {
    /// Metric store handle.
    pub store: Arc<dyn MetricStore>,
}
