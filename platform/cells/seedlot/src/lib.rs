//! Seedlot transactional cell — first product slice (S18 / ADR-003).
//!
//! ## Purpose
//! Own seed-lot inventory adjustments for one tenant home-shard. Every accepted
//! write appends one ledger entry, one local-first audit row, and one outbox item.
//!
//! ## Mental model
//! ```text
//! HTTP / caller
//!    → kernel admit_write
//!    → atomic commit (idempotency + sequence + ledger + audit + outbox)
//! ```
//!
//! ## Responsibilities
//! Adjustment command validation, idempotent apply, tenant-scoped reads.
//!
//! ## Non-responsibilities
//! Germplasm identity, legal title, dispatch, pricing, BrAPI catalog reads,
//! HTTP, and broker transport. Those belong in other cells or adapters.
//!
//! ## Invariants
//! - Quantity is a non-zero fixed-scale integer (6 fractional digits).
//! - Replay of an identical key returns the existing entry and adds no audit row.
//! - A reused key with a different payload is `IdempotencyConflict`.
//! - The cell does not write unless the kernel gate admits the request.
//! - The store resolves idempotency, allocates the sequence, and writes all
//!   three rows in one transaction; `MemoryStore` mirrors that atomic shape
//!   only for isolated tests.

pub mod cell;
pub mod pg;
pub mod store;
pub mod types;

pub use cell::{AdjustOutcome, SeedlotCell};
pub use pg::{PostgresOutboxDrain, PostgresSeedlotStore, run_migrations};
pub use store::{
    CommitOutcome, MemoryOutboxDrain, MemoryStore, OutboxDrain, OutboxRow, SeedlotStore,
};
pub use types::{
    AdjustmentType, AdjustmentUnit, AuditRow, LedgerEntry, LotId, OutboxItem, PublicId, Quantity,
    SEEDLOT_ADJUSTED_EVENT_KIND, SEEDLOT_CAPABILITY, SEEDLOT_OUTBOX_SCHEMA,
    SEEDLOT_READ_PERMISSION, SEEDLOT_WRITE_PERMISSION, SeedlotAdjust, SeedlotAdjustedEvent,
};

pub const CELL_TYPE_ID: &str = "cell_type.seedlot_transactional";
