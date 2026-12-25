//! Developer capability: tool registry and developer utilities.
//!
//! Owner: BijMantra contributors.

#![warn(missing_docs)]
/// Re-exports of developer domain contracts.
pub mod interface;
/// PostgreSQL-backed store implementations.
pub mod pg;
/// REST API route handlers.
pub mod routes;
/// Re-export of PostgreSQL tool store.
pub use pg::PgToolStore;
/// Re-export of API documentation.
pub use routes::ApiDoc;
/// Re-export of route builder.
pub use routes::routes;

use async_trait::async_trait;
use aum_contracts::{ContractError, Result};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use uuid::Uuid;

/// A developer tool.
#[derive(Debug, Clone, Serialize, Deserialize, utoipa::ToSchema)]
pub struct Tool {
    /// Tool ID.
    pub id: Uuid,
    /// Tool name.
    pub name: String,
}

/// Registration input for a developer tool.
#[derive(Debug, Deserialize, utoipa::ToSchema)]
pub struct RegisterTool {
    /// Tool name.
    pub name: String,
}

/// Store trait for developer tools.
#[async_trait]
pub trait ToolStore: Send + Sync {
    /// Register a new tool.
    async fn register(&self, input: RegisterTool) -> Result<Tool>;
    /// Get a tool by ID.
    async fn get(&self, id: Uuid) -> Result<Tool>;
    /// List all tools.
    async fn list(&self) -> Result<Vec<Tool>>;
}

/// In-memory tool store for development and testing.
#[derive(Clone)]
pub struct InMemoryToolStore {
    inner: Arc<Mutex<HashMap<Uuid, Tool>>>,
}
impl Default for InMemoryToolStore {
    fn default() -> Self {
        Self::new()
    }
}

impl InMemoryToolStore {
    /// Create a new empty in-memory tool store.
    pub fn new() -> Self {
        Self {
            inner: Arc::new(Mutex::new(HashMap::new())),
        }
    }
}
#[async_trait]
impl ToolStore for InMemoryToolStore {
    async fn register(&self, input: RegisterTool) -> Result<Tool> {
        if input.name.trim().is_empty() {
            return Err(ContractError::Invalid("name required".into()));
        }
        let x = Tool {
            id: Uuid::now_v7(),
            name: input.name,
        };
        self.inner.lock().unwrap().insert(x.id, x.clone());
        Ok(x)
    }
    async fn get(&self, id: Uuid) -> Result<Tool> {
        self.inner
            .lock()
            .unwrap()
            .get(&id)
            .cloned()
            .ok_or(ContractError::NotFound)
    }
    async fn list(&self) -> Result<Vec<Tool>> {
        Ok(self.inner.lock().unwrap().values().cloned().collect())
    }
}

/// Application state for developer routes.
#[derive(Clone)]
pub struct AppState {
    /// Tool store handle.
    pub store: Arc<dyn ToolStore>,
}
