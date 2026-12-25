//! Inventory capability: items and stock.
//!
//! Owner: BijMantra contributors.

#![warn(missing_docs)]
/// Re-exports of inventory domain contracts.
pub mod interface;
/// PostgreSQL-backed store implementations.
pub mod pg;
/// REST API route handlers.
pub mod routes;
/// Re-export of PostgreSQL item store.
pub use pg::PgItemStore;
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

/// An inventory item.
#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct Item {
    /// Item ID.
    pub id: Uuid,
    /// Item name.
    pub name: String,
    #[serde(default)]
    /// Item quantity.
    pub quantity: i64,
    #[serde(default)]
    /// Item unit.
    pub unit: String,
    #[serde(default)]
    /// Item location.
    pub location: Option<String>,
    #[serde(default = "default_status")]
    /// Item status.
    pub status: String,
}

fn default_status() -> String {
    "available".to_string()
}

/// Registration input for an inventory item.
#[derive(Debug, Deserialize, ToSchema)]
pub struct RegisterItem {
    /// Item name.
    pub name: String,
    #[serde(default)]
    /// Item quantity.
    pub quantity: i64,
    #[serde(default)]
    /// Item unit.
    pub unit: String,
    #[serde(default)]
    /// Item location.
    pub location: Option<String>,
    #[serde(default = "default_status")]
    /// Item status.
    pub status: String,
}

/// Store trait for inventory items.
#[async_trait]
pub trait ItemStore: Send + Sync {
    /// Register a new item.
    async fn register(&self, input: RegisterItem) -> Result<Item>;
    /// Get an item by ID.
    async fn get(&self, id: Uuid) -> Result<Item>;
    /// List all items.
    async fn list(&self) -> Result<Vec<Item>>;
    /// List items with pagination.
    async fn list_paginated(&self, limit: usize, offset: usize) -> Result<Vec<Item>>;
    /// Count items.
    async fn count(&self) -> Result<usize>;
    /// Update an item.
    async fn update(&self, id: Uuid, input: RegisterItem) -> Result<Item>;
    /// Delete an item.
    async fn delete(&self, id: Uuid) -> Result<()>;
}

/// In-memory item store for development and testing.
#[derive(Clone)]
pub struct InMemoryItemStore {
    inner: Arc<Mutex<HashMap<Uuid, Item>>>,
}
impl Default for InMemoryItemStore {
    fn default() -> Self {
        Self::new()
    }
}

impl InMemoryItemStore {
    /// Create a new empty in-memory item store.
    pub fn new() -> Self {
        Self {
            inner: Arc::new(Mutex::new(HashMap::new())),
        }
    }
}
#[async_trait]
impl ItemStore for InMemoryItemStore {
    async fn register(&self, input: RegisterItem) -> Result<Item> {
        if input.name.trim().is_empty() {
            return Err(ContractError::Invalid("name required".into()));
        }
        let x = Item {
            id: Uuid::now_v7(),
            name: input.name,
            quantity: input.quantity,
            unit: input.unit,
            location: input.location,
            status: input.status,
        };
        self.inner.lock().unwrap().insert(x.id, x.clone());
        Ok(x)
    }
    async fn get(&self, id: Uuid) -> Result<Item> {
        self.inner
            .lock()
            .unwrap()
            .get(&id)
            .cloned()
            .ok_or(ContractError::NotFound)
    }
    async fn list(&self) -> Result<Vec<Item>> {
        Ok(self.inner.lock().unwrap().values().cloned().collect())
    }
    async fn list_paginated(&self, limit: usize, offset: usize) -> Result<Vec<Item>> {
        let all: Vec<Item> = self.inner.lock().unwrap().values().cloned().collect();
        Ok(all.into_iter().skip(offset).take(limit).collect())
    }
    async fn count(&self) -> Result<usize> {
        Ok(self.inner.lock().unwrap().len())
    }
    async fn update(&self, id: Uuid, input: RegisterItem) -> Result<Item> {
        if input.name.trim().is_empty() {
            return Err(ContractError::Invalid("name required".into()));
        }
        let mut g = self.inner.lock().unwrap();
        if !g.contains_key(&id) {
            return Err(ContractError::NotFound);
        }
        let x = Item {
            id,
            name: input.name,
            quantity: input.quantity,
            unit: input.unit,
            location: input.location,
            status: input.status,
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

/// Application state for inventory routes.
#[derive(Clone)]
pub struct AppState {
    /// Item store handle.
    pub store: Arc<dyn ItemStore>,
}
