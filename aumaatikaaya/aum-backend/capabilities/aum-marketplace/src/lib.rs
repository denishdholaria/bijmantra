//! Marketplace capability: orders.
//!
//! Owner: BijMantra contributors.

#![warn(missing_docs)]
/// Re-exports of marketplace domain contracts.
pub mod interface;
/// PostgreSQL-backed store implementations.
pub mod pg;
/// REST API route handlers.
pub mod routes;
/// Re-export of PostgreSQL order store.
pub use pg::PgOrderStore;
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

/// A marketplace order.
#[derive(Debug, Clone, Serialize, Deserialize, ts_rs::TS, utoipa::ToSchema)]
#[ts(export)]
pub struct Order {
    /// Order ID.
    pub id: Uuid,
    /// Product name.
    pub product_name: String,
    /// Variety name.
    pub variety_name: String,
    /// Order quantity.
    pub quantity: i32,
    /// Unit price.
    pub unit_price: f64,
    /// Total price.
    pub total_price: f64,
    /// Customer name.
    pub customer_name: String,
    /// Order status.
    pub status: String,
}

/// Registration input for a marketplace order.
#[derive(Debug, Deserialize, ts_rs::TS, utoipa::ToSchema)]
#[ts(export)]
pub struct RegisterOrder {
    /// Product name.
    pub product_name: String,
    /// Variety name.
    pub variety_name: String,
    /// Order quantity.
    /// Order quantity.
    pub quantity: i32,
    /// Unit price.
    pub unit_price: f64,
    /// Customer name.
    pub customer_name: String,
}

/// Store trait for marketplace orders.
#[async_trait]
pub trait OrderStore: Send + Sync {
    /// Register a new order.
    async fn register(&self, input: RegisterOrder) -> Result<Order>;
    /// Get an order by ID.
    async fn get(&self, id: Uuid) -> Result<Order>;
    /// List all orders.
    async fn list(&self) -> Result<Vec<Order>>;
    /// Update order status.
    async fn update_status(&self, id: Uuid, status: String) -> Result<Order>;
    /// Cancel an order.
    async fn cancel(&self, id: Uuid) -> Result<Order>;
    /// Refund an order.
    async fn refund(&self, id: Uuid) -> Result<Order>;
}

/// In-memory order store for development and testing.
#[derive(Clone)]
pub struct InMemoryOrderStore {
    inner: Arc<Mutex<HashMap<Uuid, Order>>>,
}
impl Default for InMemoryOrderStore {
    fn default() -> Self {
        Self::new()
    }
}
impl InMemoryOrderStore {
    /// Create a new empty in-memory order store.
    pub fn new() -> Self {
        Self {
            inner: Arc::new(Mutex::new(HashMap::new())),
        }
    }
}
#[async_trait]
impl OrderStore for InMemoryOrderStore {
    async fn register(&self, input: RegisterOrder) -> Result<Order> {
        if input.product_name.trim().is_empty() {
            return Err(ContractError::Invalid("product_name required".into()));
        }
        let total = input.quantity as f64 * input.unit_price;
        let x = Order {
            id: Uuid::now_v7(),
            product_name: input.product_name,
            variety_name: input.variety_name,
            quantity: input.quantity,
            unit_price: input.unit_price,
            total_price: total,
            customer_name: input.customer_name,
            status: "pending".into(),
        };
        self.inner.lock().unwrap().insert(x.id, x.clone());
        Ok(x)
    }
    async fn get(&self, id: Uuid) -> Result<Order> {
        self.inner
            .lock()
            .unwrap()
            .get(&id)
            .cloned()
            .ok_or(ContractError::NotFound)
    }
    async fn list(&self) -> Result<Vec<Order>> {
        Ok(self.inner.lock().unwrap().values().cloned().collect())
    }
    async fn update_status(&self, id: Uuid, status: String) -> Result<Order> {
        let mut g = self.inner.lock().unwrap();
        let x = g.get_mut(&id).ok_or(ContractError::NotFound)?;
        x.status = status;
        Ok(x.clone())
    }
    async fn cancel(&self, id: Uuid) -> Result<Order> {
        let mut g = self.inner.lock().unwrap();
        let x = g.get_mut(&id).ok_or(ContractError::NotFound)?;
        if x.status != "pending" && x.status != "processing" {
            return Err(ContractError::Invalid("order cannot be cancelled".into()));
        }
        x.status = "cancelled".into();
        Ok(x.clone())
    }
    async fn refund(&self, id: Uuid) -> Result<Order> {
        let mut g = self.inner.lock().unwrap();
        let x = g.get_mut(&id).ok_or(ContractError::NotFound)?;
        if x.status != "completed" && x.status != "delivered" {
            return Err(ContractError::Invalid("order cannot be refunded".into()));
        }
        x.status = "refunded".into();
        Ok(x.clone())
    }
}

/// Application state for marketplace routes.
#[derive(Clone)]
pub struct AppState {
    /// Order store handle.
    pub store: Arc<dyn OrderStore>,
}
