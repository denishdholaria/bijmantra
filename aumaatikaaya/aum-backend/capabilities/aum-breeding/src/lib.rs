//! Breeding capability: crosses, crossing projects, planned crosses.
//!
//! Owner: BijMantra contributors.

#![warn(missing_docs)]
/// Cell/shard compatibility module.
pub mod cell;
/// Re-exports of breeding domain contracts.
pub mod interface;
/// PostgreSQL-backed store implementations.
pub mod pg;
/// REST API route handlers.
pub mod routes;
/// Re-export of API documentation.
pub use routes::ApiDoc;
/// Re-export of route builder.
pub use routes::routes;
/// PostgreSQL-backed cell store.
pub mod pg_cell;
use async_trait::async_trait;
use aum_contracts::{ContractError, Result};
/// Re-export of in-memory routes.
pub use cell::in_memory_routes;
/// Re-export of PostgreSQL cross store.
pub use pg::PgCrossStore;
/// Re-export of PostgreSQL cell store.
pub use pg_cell::PgCellStore;
use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use uuid::Uuid;

pub use aum_contracts::{Cross, CrossStore, RegisterCross};

/// In-memory cross store for development and testing.
#[derive(Clone)]
pub struct InMemoryCrossStore {
    inner: Arc<Mutex<HashMap<Uuid, Cross>>>,
}
impl Default for InMemoryCrossStore {
    fn default() -> Self {
        Self::new()
    }
}

impl InMemoryCrossStore {
    /// Create a new empty in-memory cross store.
    pub fn new() -> Self {
        Self {
            inner: Arc::new(Mutex::new(HashMap::new())),
        }
    }
}
#[async_trait]
impl CrossStore for InMemoryCrossStore {
    async fn register(&self, input: RegisterCross) -> Result<Cross> {
        if input.female.trim().is_empty() || input.male.trim().is_empty() {
            return Err(ContractError::Invalid("parents required".into()));
        }
        let c = Cross {
            id: Uuid::now_v7(),
            female: input.female,
            male: input.male,
            cross_date: input.cross_date,
            notes: input.notes,
            status: input.status,
        };
        self.inner.lock().unwrap().insert(c.id, c.clone());
        Ok(c)
    }
    async fn get(&self, id: Uuid) -> Result<Cross> {
        self.inner
            .lock()
            .unwrap()
            .get(&id)
            .cloned()
            .ok_or(ContractError::NotFound)
    }
    async fn list(&self) -> Result<Vec<Cross>> {
        Ok(self.inner.lock().unwrap().values().cloned().collect())
    }
    async fn list_paginated(&self, limit: usize, offset: usize) -> Result<Vec<Cross>> {
        let all: Vec<Cross> = self.inner.lock().unwrap().values().cloned().collect();
        Ok(all.into_iter().skip(offset).take(limit).collect())
    }
    async fn count(&self) -> Result<usize> {
        Ok(self.inner.lock().unwrap().len())
    }
    async fn update(&self, id: Uuid, input: RegisterCross) -> Result<Cross> {
        if input.female.trim().is_empty() || input.male.trim().is_empty() {
            return Err(ContractError::Invalid("parents required".into()));
        }
        let mut g = self.inner.lock().unwrap();
        if !g.contains_key(&id) {
            return Err(ContractError::NotFound);
        }
        let c = Cross {
            id,
            female: input.female,
            male: input.male,
            cross_date: input.cross_date,
            notes: input.notes,
            status: input.status,
        };
        g.insert(id, c.clone());
        Ok(c)
    }
    async fn delete(&self, id: Uuid) -> Result<()> {
        let mut g = self.inner.lock().unwrap();
        if g.remove(&id).is_none() {
            return Err(ContractError::NotFound);
        }
        Ok(())
    }
}

/// Application state for breeding routes.
#[derive(Clone)]
pub struct AppState {
    /// Cross store handle.
    pub store: Arc<dyn CrossStore>,
}
