//! AI capability: model registry and AI-facing endpoints.
//!
//! Owner: BijMantra contributors.

#![warn(missing_docs)]
//!
//! Concurrency note: in-memory stores in this crate use `Arc<Mutex<...>>` (shared store handles).
//! This is a deliberate, documented exception to BRE-001 §6.1 for in-memory development stores;
//! production uses `Pg*Store` adapters with single ownership. See the engineering standard §6.1
//! and §23 for the exception record.
/// Re-exports of AI domain contracts.
pub mod interface;
/// PostgreSQL-backed store implementations.
pub mod pg;
/// REST API route handlers.
pub mod routes;
/// Re-export of PostgreSQL model store.
pub use pg::PgModelStore;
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

/// An AI model.
#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct Model {
    /// Model ID.
    pub id: Uuid,
    /// Model name.
    pub name: String,
    #[serde(default)]
    /// Model provider.
    pub provider: String,
    #[serde(default)]
    /// Model version.
    pub version: String,
    #[serde(default)]
    /// Model description.
    pub description: Option<String>,
}

/// Registration input for an AI model.
#[derive(Debug, Deserialize, ToSchema)]
pub struct RegisterModel {
    /// Model name.
    pub name: String,
    #[serde(default)]
    /// Model provider.
    pub provider: String,
    #[serde(default)]
    /// Model version.
    pub version: String,
    #[serde(default)]
    /// Model description.
    pub description: Option<String>,
}

/// Store trait for AI models.
#[async_trait]
pub trait ModelStore: Send + Sync {
    /// Register a new model.
    async fn register(&self, input: RegisterModel) -> Result<Model>;
    /// Get a model by ID.
    async fn get(&self, id: Uuid) -> Result<Model>;
    /// List all models.
    async fn list(&self) -> Result<Vec<Model>>;
    /// List models with pagination.
    async fn list_paginated(&self, limit: usize, offset: usize) -> Result<Vec<Model>>;
    /// Count models.
    async fn count(&self) -> Result<usize>;
    /// Update a model.
    async fn update(&self, id: Uuid, input: RegisterModel) -> Result<Model>;
    /// Delete a model.
    async fn delete(&self, id: Uuid) -> Result<()>;
}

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
        let x = Model {
            id: Uuid::now_v7(),
            name: input.name,
            provider: input.provider,
            version: input.version,
            description: input.description,
        };
        self.inner.lock().unwrap().insert(x.id, x.clone());
        Ok(x)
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
    async fn list_paginated(&self, limit: usize, offset: usize) -> Result<Vec<Model>> {
        let all: Vec<Model> = self.inner.lock().unwrap().values().cloned().collect();
        Ok(all.into_iter().skip(offset).take(limit).collect())
    }
    async fn count(&self) -> Result<usize> {
        Ok(self.inner.lock().unwrap().len())
    }
    async fn update(&self, id: Uuid, input: RegisterModel) -> Result<Model> {
        if input.name.trim().is_empty() {
            return Err(ContractError::Invalid("name required".into()));
        }
        let mut g = self.inner.lock().unwrap();
        if !g.contains_key(&id) {
            return Err(ContractError::NotFound);
        }
        let x = Model {
            id,
            name: input.name,
            provider: input.provider,
            version: input.version,
            description: input.description,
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

/// Application state for AI routes.
#[derive(Clone)]
pub struct AppState {
    /// Model store handle.
    pub store: Arc<dyn ModelStore>,
}
