//! Research capability: reports and knowledge base.
//!
//! Owner: BijMantra contributors.

#![warn(missing_docs)]
/// Re-exports of research domain contracts.
pub mod interface;
/// PostgreSQL-backed store implementations.
pub mod pg;
/// REST API route handlers.
pub mod routes;
/// Re-export of PostgreSQL knowledge store.
pub use pg::PgKnowledgeStore;
/// Re-export of PostgreSQL report store.
pub use pg::PgReportStore;
/// Re-export of API documentation.
pub use routes::ApiDoc;
/// Re-export of route builder.
pub use routes::routes;
use utoipa::ToSchema;

use async_trait::async_trait;
use aum_contracts::{ContractError, Result};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use uuid::Uuid;

/// A research report.
#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct Report {
    /// Report ID.
    pub id: Uuid,
    /// Report name.
    pub name: String,
    #[serde(default)]
    /// Report description.
    pub description: Option<String>,
    #[serde(default)]
    /// Report category.
    pub category: String,
}

/// Registration input for a research report.
#[derive(Debug, Deserialize, ToSchema)]
pub struct RegisterReport {
    /// Report name.
    pub name: String,
    #[serde(default)]
    /// Report description.
    pub description: Option<String>,
    #[serde(default)]
    /// Report category.
    pub category: String,
}

/// Store trait for research reports.
#[async_trait]
pub trait ReportStore: Send + Sync {
    /// Register a new report.
    async fn register(&self, input: RegisterReport) -> Result<Report>;
    /// Get a report by ID.
    async fn get(&self, id: Uuid) -> Result<Report>;
    /// List all reports.
    async fn list(&self) -> Result<Vec<Report>>;
    /// List reports with pagination.
    async fn list_paginated(&self, limit: usize, offset: usize) -> Result<Vec<Report>>;
    /// Count reports.
    async fn count(&self) -> Result<usize>;
    /// Update a report.
    async fn update(&self, id: Uuid, input: RegisterReport) -> Result<Report>;
    /// Delete a report.
    async fn delete(&self, id: Uuid) -> Result<()>;
}

/// In-memory report store for development and testing.
#[derive(Clone)]
pub struct InMemoryReportStore {
    inner: Arc<Mutex<HashMap<Uuid, Report>>>,
}
impl Default for InMemoryReportStore {
    fn default() -> Self {
        Self::new()
    }
}

impl InMemoryReportStore {
    /// Create a new empty in-memory report store.
    pub fn new() -> Self {
        Self {
            inner: Arc::new(Mutex::new(HashMap::new())),
        }
    }
}
#[async_trait]
impl ReportStore for InMemoryReportStore {
    async fn register(&self, input: RegisterReport) -> Result<Report> {
        if input.name.trim().is_empty() {
            return Err(ContractError::Invalid("name required".into()));
        }
        let x = Report {
            id: Uuid::now_v7(),
            name: input.name,
            description: input.description,
            category: input.category,
        };
        self.inner.lock().unwrap().insert(x.id, x.clone());
        Ok(x)
    }
    async fn get(&self, id: Uuid) -> Result<Report> {
        self.inner
            .lock()
            .unwrap()
            .get(&id)
            .cloned()
            .ok_or(ContractError::NotFound)
    }
    async fn list(&self) -> Result<Vec<Report>> {
        Ok(self.inner.lock().unwrap().values().cloned().collect())
    }
    async fn list_paginated(&self, limit: usize, offset: usize) -> Result<Vec<Report>> {
        let all: Vec<Report> = self.inner.lock().unwrap().values().cloned().collect();
        Ok(all.into_iter().skip(offset).take(limit).collect())
    }
    async fn count(&self) -> Result<usize> {
        Ok(self.inner.lock().unwrap().len())
    }
    async fn update(&self, id: Uuid, input: RegisterReport) -> Result<Report> {
        if input.name.trim().is_empty() {
            return Err(ContractError::Invalid("name required".into()));
        }
        let mut g = self.inner.lock().unwrap();
        if !g.contains_key(&id) {
            return Err(ContractError::NotFound);
        }
        let x = Report {
            id,
            name: input.name,
            description: input.description,
            category: input.category,
        };
        g.insert(id, x.clone());
        Ok(x)
    }
    async fn delete(&self, id: Uuid) -> Result<()> {
        let mut g = self.inner.lock().unwrap();
        if g.remove(&id).is_none() {
            return Err(ContractError::NotFound);
        }
        Ok(())
    }
}

// --- Knowledge items (CRUD store, ReportStore pattern) ---

/// Research knowledge entry.
#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct Knowledge {
    /// Knowledge ID.
    pub id: Uuid,
    /// Knowledge name.
    pub name: String,
    #[serde(default)]
    /// Knowledge description.
    pub description: Option<String>,
    #[serde(default)]
    /// Knowledge category.
    pub category: String,
    #[serde(default)]
    /// Knowledge tags.
    pub tags: Vec<String>,
}

/// Registration input for research knowledge.
#[derive(Debug, Deserialize, ToSchema)]
pub struct RegisterKnowledge {
    /// Knowledge name.
    pub name: String,
    #[serde(default)]
    /// Knowledge description.
    pub description: Option<String>,
    #[serde(default)]
    /// Knowledge category.
    pub category: String,
    #[serde(default)]
    /// Knowledge tags.
    pub tags: Vec<String>,
}

/// Store trait for research knowledge.
#[async_trait]
pub trait KnowledgeStore: Send + Sync {
    /// Register new knowledge.
    async fn register(&self, input: RegisterKnowledge) -> Result<Knowledge>;
    /// Get knowledge by ID.
    async fn get(&self, id: Uuid) -> Result<Knowledge>;
    /// List all knowledge.
    async fn list(&self) -> Result<Vec<Knowledge>>;
    /// List knowledge with pagination.
    async fn list_paginated(&self, limit: usize, offset: usize) -> Result<Vec<Knowledge>>;
    /// Count knowledge entries.
    async fn count(&self) -> Result<usize>;
    /// Update knowledge.
    async fn update(&self, id: Uuid, input: RegisterKnowledge) -> Result<Knowledge>;
    /// Delete knowledge.
    async fn delete(&self, id: Uuid) -> Result<()>;
}

/// In-memory knowledge store for development and testing.
#[derive(Clone)]
pub struct InMemoryKnowledgeStore {
    inner: Arc<Mutex<HashMap<Uuid, Knowledge>>>,
}
impl Default for InMemoryKnowledgeStore {
    fn default() -> Self {
        Self::new()
    }
}
impl InMemoryKnowledgeStore {
    /// Create a new empty in-memory knowledge store.
    pub fn new() -> Self {
        Self {
            inner: Arc::new(Mutex::new(HashMap::new())),
        }
    }
}
#[async_trait]
impl KnowledgeStore for InMemoryKnowledgeStore {
    async fn register(&self, input: RegisterKnowledge) -> Result<Knowledge> {
        if input.name.trim().is_empty() {
            return Err(ContractError::Invalid("name required".into()));
        }
        let x = Knowledge {
            id: Uuid::now_v7(),
            name: input.name,
            description: input.description,
            category: input.category,
            tags: input.tags,
        };
        self.inner.lock().unwrap().insert(x.id, x.clone());
        Ok(x)
    }
    async fn get(&self, id: Uuid) -> Result<Knowledge> {
        self.inner
            .lock()
            .unwrap()
            .get(&id)
            .cloned()
            .ok_or(ContractError::NotFound)
    }
    async fn list(&self) -> Result<Vec<Knowledge>> {
        Ok(self.inner.lock().unwrap().values().cloned().collect())
    }
    async fn list_paginated(&self, limit: usize, offset: usize) -> Result<Vec<Knowledge>> {
        let all: Vec<Knowledge> = self.inner.lock().unwrap().values().cloned().collect();
        Ok(all.into_iter().skip(offset).take(limit).collect())
    }
    async fn count(&self) -> Result<usize> {
        Ok(self.inner.lock().unwrap().len())
    }
    async fn update(&self, id: Uuid, input: RegisterKnowledge) -> Result<Knowledge> {
        if input.name.trim().is_empty() {
            return Err(ContractError::Invalid("name required".into()));
        }
        let mut g = self.inner.lock().unwrap();
        if !g.contains_key(&id) {
            return Err(ContractError::NotFound);
        }
        let x = Knowledge {
            id,
            name: input.name,
            description: input.description,
            category: input.category,
            tags: input.tags,
        };
        g.insert(id, x.clone());
        Ok(x)
    }
    async fn delete(&self, id: Uuid) -> Result<()> {
        let mut g = self.inner.lock().unwrap();
        if g.remove(&id).is_none() {
            return Err(ContractError::NotFound);
        }
        Ok(())
    }
}

/// Application state for research routes.
#[derive(Clone)]
pub struct AppState {
    /// Report store handle.
    pub store: Arc<dyn ReportStore>,
    /// Knowledge store handle.
    pub knowledge_store: Arc<dyn KnowledgeStore>,
}
