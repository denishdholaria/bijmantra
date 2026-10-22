//! Research asset cell — Phase 12f sixth admission.
//!
//! ## Purpose
//! Own FAIR metadata envelopes and explicit promotion decisions for one
//! tenant home-shard. Every accepted registration writes one record row
//! and one local-first audit row, atomically.
//!
//! ## Mental model
//! ```text
//! HTTP / caller
//!    → kernel admit_write
//!    → atomic commit (idempotency + record + audit)
//! ```
//!
//! ## Responsibilities
//! Record command validation, idempotent register, tenant-scoped reads.
//! Source refs are stored opaque and never resolved here; the promotion's
//! asset ref is existence-gated in-tenant (same cell) — cross-cell reads
//! are forbidden in the critical write path.
//!
//! ## Non-responsibilities
//! Source scientific facts, resolved source records, contributor/person
//! identity, persistent identifiers, connectors, knowledge graph, vector
//! search, BrAPI-shaped bundle tables, HTTP, broker transport, and event
//! publication. Those belong in other cells or later slices.
//!
//! ## Invariants
//! - Each kind carries a curator-assigned code, unique per tenant per kind,
//!   enforced by the database, not by caller habit.
//! - Replay of an identical key returns the existing record and adds no
//!   audit row.
//! - A reused key with a different payload is `IdempotencyConflict`.
//! - A reused code with a different payload is `InvalidInput` (identity
//!   collision, never a silent overwrite).
//! - A promotion's asset ref must exist in-tenant at registration; the
//!   registry is append-only, so the check cannot go stale by deletion.
//! - Asset kinds are the prototype's federated vocabulary verbatim, exact
//!   match, no aliases.
//! - The cell does not write unless the kernel gate admits the request.
//! - The store resolves idempotency and writes record + audit in one
//!   transaction; `MemoryStore` mirrors that atomic shape only for isolated
//!   tests.

pub mod cell;
pub mod pg;
pub mod store;
pub mod types;

pub use cell::{RecordPage, RegisterOutcome, ResearchCell};
pub use pg::{PostgresResearchStore, run_migrations};
pub use store::{CommitOutcome, MemoryStore, ResearchStore};
pub use types::{
    ACCESS_LEVELS, ASSET_KINDS, ASSET_REGISTERED_ACTION, AssetEntry, AssetRegister, AuditRow,
    MAX_CREATORS, MAX_KEYWORDS, MAX_SOURCE_REFS, PROMOTION_DECISIONS, PROMOTION_RECORDED_ACTION,
    PromotionEntry, PromotionFilter, PromotionRegister, PublicId, RESEARCH_CAPABILITY,
    RESEARCH_READ_PERMISSION, RESEARCH_SCHEMA, RESEARCH_WRITE_PERMISSION, RecordCode, RecordFilter,
};

pub const CELL_TYPE_ID: &str = "cell_type.research_asset";
