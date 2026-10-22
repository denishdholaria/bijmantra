//! Trial/study cell — Phase 12c third admission.
//!
//! ## Purpose
//! Own program, location, season, trial, and study records for one tenant
//! home-shard. Every accepted registration writes one record row and one
//! local-first audit row, atomically.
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
//! Trial/program/location/season refs on studies (and program refs on
//! trials) are stored opaque and never resolved here.
//!
//! ## Non-responsibilities
//! Observation values, analysis results, coordinates and layout positions,
//! dates, person identity, BrAPI-shaped bundle tables, HTTP, broker
//! transport, and event publication. Those belong in other cells or later
//! slices.
//!
//! ## Invariants
//! - Each kind carries a curator-assigned code, unique per tenant per kind,
//!   enforced by the database, not by caller habit.
//! - Replay of an identical key returns the existing record and adds no
//!   audit row.
//! - A reused key with a different payload is `IdempotencyConflict`.
//! - A reused code with a different payload is `InvalidInput` (identity
//!   collision, never a silent overwrite).
//! - A trial's program ref and a study's trial/location/season refs must
//!   exist in-tenant at registration; the registry is append-only, so the
//!   checks cannot go stale by deletion.
//! - The cell does not write unless the kernel gate admits the request.
//! - The store resolves idempotency and writes record + audit in one
//!   transaction; `MemoryStore` mirrors that atomic shape only for isolated
//!   tests.

pub mod cell;
pub mod pg;
pub mod store;
pub mod types;

pub use cell::{RecordPage, RegisterOutcome, TrialCell};
pub use pg::{PostgresTrialStore, run_migrations};
pub use store::{CommitOutcome, MemoryStore, TrialStore};
pub use types::{
    AuditRow, LOCATION_REGISTERED_ACTION, LocationEntry, LocationRegister, MAX_LAYOUT_REFS,
    PROGRAM_REGISTERED_ACTION, ProgramEntry, ProgramRegister, PublicId, RecordFilter,
    SEASON_REGISTERED_ACTION, STUDY_REGISTERED_ACTION, SeasonEntry, SeasonRegister, StudyEntry,
    StudyFilter, StudyRegister, TRIAL_CAPABILITY, TRIAL_READ_PERMISSION, TRIAL_REGISTERED_ACTION,
    TRIAL_SCHEMA, TRIAL_WRITE_PERMISSION, TrialCode, TrialEntry, TrialRegister,
};

pub const CELL_TYPE_ID: &str = "cell_type.trial_study";
