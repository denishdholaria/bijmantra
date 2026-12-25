//! GenX capability: jobs, models, provenance, and scientific analysis runs.
//!
//! Owner: BijMantra contributors.

#![warn(missing_docs)]
/// Analysis module.
pub mod analysis;
/// Analysis PostgreSQL module.
pub mod analysis_pg;
/// Re-exports of genx domain contracts.
pub mod interface;
/// PostgreSQL-backed store implementations.
pub mod pg;
/// REST API route handlers.
pub mod routes;
/// Re-export of analysis types.
pub use analysis::{
    AnalysisRun, AnalysisRunEvent, AnalysisRunStatus, AnalysisRunStore, InMemoryAnalysisRunStore,
};
/// Re-export of PostgreSQL analysis run store.
pub use analysis_pg::PgAnalysisRunStore;
/// Re-export of PostgreSQL job store.
pub use pg::PgJobStore;
/// Re-export of PostgreSQL model store.
pub use pg::PgModelStore;
/// Re-export of PostgreSQL provenance store.
pub use pg::PgProvenanceStore;
/// Re-export of route handlers.
pub use routes::*;

use async_trait::async_trait;
use aum_contracts::{ContractError, Result};
use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use uuid::Uuid;

pub use aum_contracts::{
    Job, JobStore, Model, ModelStore, Provenance, ProvenanceStore, RegisterJob, RegisterModel,
    RegisterProvenance,
};

// --- Job store ---
/// In-memory job store for development and testing.
#[derive(Clone)]
pub struct InMemoryJobStore {
    inner: Arc<Mutex<HashMap<Uuid, Job>>>,
}
impl Default for InMemoryJobStore {
    fn default() -> Self {
        Self::new()
    }
}

impl InMemoryJobStore {
    /// Create a new empty in-memory job store.
    pub fn new() -> Self {
        Self {
            inner: Arc::new(Mutex::new(HashMap::new())),
        }
    }
}
#[async_trait]
impl JobStore for InMemoryJobStore {
    async fn register(&self, input: RegisterJob) -> Result<Job> {
        if input.name.trim().is_empty() {
            return Err(ContractError::Invalid("name required".into()));
        }
        let j = Job {
            id: Uuid::now_v7(),
            name: input.name,
            status: "queued".into(),
        };
        self.inner.lock().unwrap().insert(j.id, j.clone());
        Ok(j)
    }
    async fn get(&self, id: Uuid) -> Result<Job> {
        self.inner
            .lock()
            .unwrap()
            .get(&id)
            .cloned()
            .ok_or(ContractError::NotFound)
    }
    async fn list(&self) -> Result<Vec<Job>> {
        Ok(self.inner.lock().unwrap().values().cloned().collect())
    }
    async fn update_status(&self, id: Uuid, status: String) -> Result<Job> {
        let mut g = self.inner.lock().unwrap();
        let j = g.get_mut(&id).ok_or(ContractError::NotFound)?;
        j.status = status;
        Ok(j.clone())
    }
}

// --- Model store ---
/// In-memory model store for development and testing.
#[derive(Clone)]
pub struct InMemoryModelStore {
    inner: Arc<Mutex<HashMap<Uuid, Model>>>,
}
impl Default for InMemoryModelStore {
    fn default() -> Self {
        Self::new()
    }
}

impl InMemoryModelStore {
    /// Create a new empty in-memory model store.
    pub fn new() -> Self {
        Self {
            inner: Arc::new(Mutex::new(HashMap::new())),
        }
    }
}
#[async_trait]
impl ModelStore for InMemoryModelStore {
    async fn register(&self, input: RegisterModel) -> Result<Model> {
        if input.name.trim().is_empty() {
            return Err(ContractError::Invalid("name required".into()));
        }
        let m = Model {
            id: Uuid::now_v7(),
            name: input.name,
            model_type: input.model_type,
        };
        self.inner.lock().unwrap().insert(m.id, m.clone());
        Ok(m)
    }
    async fn get(&self, id: Uuid) -> Result<Model> {
        self.inner
            .lock()
            .unwrap()
            .get(&id)
            .cloned()
            .ok_or(ContractError::NotFound)
    }
    async fn list(&self) -> Result<Vec<Model>> {
        Ok(self.inner.lock().unwrap().values().cloned().collect())
    }
}

// --- AppState ---

// --- Provenance store ---
/// In-memory provenance store for development and testing.
#[derive(Clone)]
pub struct InMemoryProvenanceStore {
    inner: Arc<Mutex<HashMap<Uuid, Provenance>>>,
}
impl Default for InMemoryProvenanceStore {
    fn default() -> Self {
        Self::new()
    }
}

impl InMemoryProvenanceStore {
    /// Create a new empty in-memory provenance store.
    pub fn new() -> Self {
        Self {
            inner: Arc::new(Mutex::new(HashMap::new())),
        }
    }
}
#[async_trait]
impl ProvenanceStore for InMemoryProvenanceStore {
    async fn register(&self, input: RegisterProvenance) -> Result<Provenance> {
        if input.entity_type.trim().is_empty() {
            return Err(ContractError::Invalid("entity_type required".into()));
        }
        let p = Provenance {
            id: Uuid::now_v7(),
            entity_type: input.entity_type,
            entity_id: input.entity_id,
            source: input.source,
        };
        self.inner.lock().unwrap().insert(p.id, p.clone());
        Ok(p)
    }
    async fn get(&self, id: Uuid) -> Result<Provenance> {
        self.inner
            .lock()
            .unwrap()
            .get(&id)
            .cloned()
            .ok_or(ContractError::NotFound)
    }
    async fn list(&self) -> Result<Vec<Provenance>> {
        Ok(self.inner.lock().unwrap().values().cloned().collect())
    }
}

/// Application state for genx routes.
#[derive(Clone)]
pub struct AppState {
    /// Job store handle.
    pub job_store: Arc<dyn JobStore>,
    /// Model store handle.
    pub model_store: Arc<dyn ModelStore>,
    /// Provenance store handle.
    pub provenance_store: Arc<dyn ProvenanceStore>,
    /// Analysis run store handle.
    pub analysis_run_store: Arc<dyn AnalysisRunStore>,
}
