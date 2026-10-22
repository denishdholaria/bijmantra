//! Polyglot worker cell — Phase 10 reference cell.
//!
//! ## Purpose
//! Own deterministic job results for Python-delegated numerical methods,
//! with Rust-owned authority: no worker output commits without an exact
//! Rust-side recompute match. Every accepted submission stores one job row
//! plus one local-first audit row, atomically.
//!
//! ## Mental model
//! ```text
//! HTTP / caller
//!    → kernel admit_write
//!    → validate inputs → dispatch to isolated worker (bounded attempts)
//!    → Rust recompute over the same inputs → exact match required
//!    → atomic commit (idempotency + job + audit)
//! ```
//!
//! ## Responsibilities
//! Job command validation, worker dispatch with timeout kill and artifact
//! verification, recompute-before-commit, idempotent submit, tenant-scoped
//! reads. Source refs are stored opaque and never resolved here.
//!
//! ## Non-responsibilities
//! Source trial/weather facts, worker databases or broker access, async
//! workers and cancellation, GWAS and sibling delegations, cgroup memory
//! enforcement, value scoring, BrAPI-shaped tables, HTTP, broker transport,
//! and event publication. Those belong in other cells or later slices.
//!
//! ## Invariants
//! - Each job carries a curator-assigned code, unique per tenant, enforced
//!   by the database, not by caller habit.
//! - Replay of an identical key returns the existing job and adds no audit
//!   row.
//! - A reused key with a different payload is `IdempotencyConflict`.
//! - A reused code with a different payload is `InvalidInput` (identity
//!   collision, never a silent overwrite).
//! - The worker subprocess receives a scrubbed environment (no DATABASE_URL,
//!   no PG* vars, no credentials) and stdin/stdout pipes only.
//! - Only crash/timeout failures retry, at most once (`MAX_ATTEMPTS = 2`);
//!   stale, unknown-artifact, and validation-mismatch failures never retry.
//! - A worker result commits only when the Rust recompute matches it
//!   exactly — bit-for-bit, no tolerance band, no floats anywhere.
//! - The stored assumptions string is never empty.
//! - At most 366 daily inputs per job (one leap year): the resource budget
//!   is a contract bound, not a suggestion.
//! - The cell does not write unless the kernel gate admits the request.
//! - The store resolves idempotency and writes job + audit in one
//!   transaction; `MemoryStore` mirrors that atomic shape only for isolated
//!   tests.

pub mod cell;
pub mod pg;
pub mod store;
pub mod types;

pub use cell::{JobPage, PolyglotCell, SubmitOutcome, WorkerBackend};
pub use pg::{PostgresOutboxDrain, PostgresPolyglotStore, run_migrations};
pub use store::{
    CommitOutcome, MemoryOutboxDrain, MemoryStore, OutboxDrain, OutboxRow, PolyglotStore,
};
pub use types::{
    AuditRow, DelegationCompletedEvent, DispatchFailure, JobCode, JobEntry, JobFilter,
    MAX_ATTEMPTS, MAX_DAILY_INPUTS, MAX_SOURCE_REFS, OutboxItem, POLYGLOT_CAPABILITY,
    POLYGLOT_DELEGATION_COMPLETED_EVENT_KIND, POLYGLOT_OUTBOX_SCHEMA, POLYGLOT_READ_PERMISSION,
    POLYGLOT_SCHEMA, POLYGLOT_WRITE_PERMISSION, PolyglotSubmit, PublicId, WORKER_CONTRACT,
    WorkerArtifact, dispatch_bounded, inputs_digest, recompute,
};

pub const CELL_TYPE_ID: &str = "cell_type.polyglot_worker";
