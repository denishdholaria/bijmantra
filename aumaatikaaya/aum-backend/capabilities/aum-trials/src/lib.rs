//! Trials capability: trials.
//!
//! Owner: BijMantra contributors.

#![warn(missing_docs)]

/// Re-exports of trial domain contracts from `aum-contracts`.
pub mod interface;
/// PostgreSQL-backed store implementations for trial entities.
pub mod pg;
/// REST API route handlers for trial entities.
pub mod routes;
/// Re-export of the PostgreSQL trial store.
pub use pg::PgTrialStore;
/// Re-export of the route builder.
pub use routes::routes;

use aum_contracts::TrialStore;
use std::sync::Arc;

/// Tenant-scoped in-memory store shared with the BrAPI core capability.
pub use aum_core::InMemoryTrialStore;

/// Application state shared across trial route handlers.
#[derive(Clone)]
pub struct AppState {
    /// Trial store handle.
    pub store: Arc<dyn TrialStore>,
}
