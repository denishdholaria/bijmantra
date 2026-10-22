//! Shared PostgreSQL mechanics for the BijMantra cell fabric.
//!
//! ## Purpose
//!
//! Every cell that persists to PostgreSQL repeated the same mechanical
//! helpers: how to build a pool, how to read the session tenant, how to turn a
//! driver error into a [`Denial`], how to detect a unique violation, how to
//! apply a cell's own migrations, and how to spin up a disposable test
//! database. Nine cells carried nine copies. A change to, say, the acquire
//! timeout had to be made in nine places, and nothing recorded that the copies
//! were required to stay equal.
//!
//! This crate owns those mechanics once.
//!
//! ## What this crate may know
//!
//! How to talk to PostgreSQL: pools, transactions, driver error codes, session
//! settings, migration execution, and disposable test databases.
//!
//! ## What this crate must never know
//!
//! What a BijMantra domain record means. There is no knowledge of any cell's
//! tables, columns, queries, validation, commands, or event payloads. Domain
//! SQL stays in the owning cell, and so does the meaning of a transaction.
//!
//! ## Tenant context is defense in depth, not authorization
//!
//! [`transaction::set_tenant`] sets the `app.tenant_id` session variable that
//! row-level-security policies read. It is a second line of defence behind the
//! kernel admission gate, and it is deliberately weak on its own: it trusts its
//! caller. Passing a tenant to it is not evidence that a request was admitted.
//! The layering stays
//!
//! ```text
//! HTTP identity -> kernel admission -> cell operation -> database tenant context
//! ```
//!
//! ## Test support
//!
//! [`test_support`] provisions and resets disposable test databases. It is
//! gated behind the `test-support` feature, which cells enable from
//! `[dev-dependencies]` only, so no production binary links it. It never
//! requires the application role to hold database-creation authority; the
//! harness that provisions infrastructure owns that.

pub mod errors;
pub mod migrations;
pub mod pool;
pub mod transaction;

#[cfg(any(test, feature = "test-support"))]
pub mod test_support;

pub use errors::{is_unique_violation, map_db_error};
pub use pool::{PgPoolConfig, connect, ping};
pub use transaction::{CommitOutcome, escape_like, finish_tx, set_tenant};
