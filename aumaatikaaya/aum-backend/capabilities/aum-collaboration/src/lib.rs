//! Collaboration capability: forums and shared discussion.
//!
//! Owner: BijMantra contributors.

#![warn(missing_docs)]
/// Re-exports of collaboration domain contracts.
pub mod interface;
/// PostgreSQL-backed store implementations.
pub mod pg;
/// REST API route handlers.
pub mod routes;
/// Re-export of PostgreSQL forum store.
pub use pg::PgForumStore;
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

/// A collaboration forum.
#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct Forum {
    /// Forum ID.
    pub id: Uuid,
    /// Forum name.
    pub name: String,
    #[serde(default)]
    /// Forum description.
    pub description: Option<String>,
    #[serde(default)]
    /// Forum topic.
    pub topic: String,
}

/// Registration input for a forum.
#[derive(Debug, Deserialize, ToSchema)]
pub struct RegisterForum {
    /// Forum name.
    pub name: String,
    #[serde(default)]
    /// Forum description.
    pub description: Option<String>,
    #[serde(default)]
    /// Forum topic.
    pub topic: String,
}

/// Store trait for forums.
#[async_trait]
pub trait ForumStore: Send + Sync {
    /// Register a new forum.
    async fn register(&self, input: RegisterForum) -> Result<Forum>;
    /// Get a forum by ID.
    async fn get(&self, id: Uuid) -> Result<Forum>;
    /// List all forums.
    async fn list(&self) -> Result<Vec<Forum>>;
    /// List forums with pagination.
    async fn list_paginated(&self, limit: usize, offset: usize) -> Result<Vec<Forum>>;
    /// Count forums.
    async fn count(&self) -> Result<usize>;
    /// Update a forum.
    async fn update(&self, id: Uuid, input: RegisterForum) -> Result<Forum>;
    /// Delete a forum.
    async fn delete(&self, id: Uuid) -> Result<()>;
}

/// In-memory forum store for development and testing.
#[derive(Clone)]
pub struct InMemoryForumStore {
    inner: Arc<Mutex<HashMap<Uuid, Forum>>>,
}
impl Default for InMemoryForumStore {
    fn default() -> Self {
        Self::new()
    }
}

impl InMemoryForumStore {
    /// Create a new empty in-memory forum store.
    pub fn new() -> Self {
        Self {
            inner: Arc::new(Mutex::new(HashMap::new())),
        }
    }
}
#[async_trait]
impl ForumStore for InMemoryForumStore {
    async fn register(&self, input: RegisterForum) -> Result<Forum> {
        if input.name.trim().is_empty() {
            return Err(ContractError::Invalid("name required".into()));
        }
        let x = Forum {
            id: Uuid::now_v7(),
            name: input.name,
            description: input.description,
            topic: input.topic,
        };
        self.inner.lock().unwrap().insert(x.id, x.clone());
        Ok(x)
    }
    async fn get(&self, id: Uuid) -> Result<Forum> {
        self.inner
            .lock()
            .unwrap()
            .get(&id)
            .cloned()
            .ok_or(ContractError::NotFound)
    }
    async fn list(&self) -> Result<Vec<Forum>> {
        Ok(self.inner.lock().unwrap().values().cloned().collect())
    }
    async fn list_paginated(&self, limit: usize, offset: usize) -> Result<Vec<Forum>> {
        let all: Vec<Forum> = self.inner.lock().unwrap().values().cloned().collect();
        Ok(all.into_iter().skip(offset).take(limit).collect())
    }
    async fn count(&self) -> Result<usize> {
        Ok(self.inner.lock().unwrap().len())
    }
    async fn update(&self, id: Uuid, input: RegisterForum) -> Result<Forum> {
        if input.name.trim().is_empty() {
            return Err(ContractError::Invalid("name required".into()));
        }
        let mut g = self.inner.lock().unwrap();
        if !g.contains_key(&id) {
            return Err(ContractError::NotFound);
        }
        let x = Forum {
            id,
            name: input.name,
            description: input.description,
            topic: input.topic,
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

/// Application state for collaboration routes.
#[derive(Clone)]
pub struct AppState {
    /// Forum store handle.
    pub store: Arc<dyn ForumStore>,
}
