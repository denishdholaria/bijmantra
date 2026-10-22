//! Breeding record cell — Phase 12e fifth admission.
//!
//! ## Purpose
//! Own crossing projects, planned crosses, crosses, progeny associations,
//! and selection decisions for one tenant home-shard. Every accepted
//! registration writes one record row and one local-first audit row,
//! atomically. Pedigree lineage resolution over owned cross records is a
//! domain read (see `lineage`); pedigree relationship mathematics lives
//! in the compute cell and never here.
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
//! Project refs are existence-gated in-tenant (same cell); parent, subject,
//! trial, and planned-cross-execution refs are stored opaque and never
//! resolved here — cross-cell reads are forbidden in the critical write
//! path. Execution of a planned cross is evidenced by a later Cross record
//! naming it, never by a status transition (the registry has no updates).
//!
//! ## Non-responsibilities
//! Genomic scores, design compute, DH/speed-breeding advancement records,
//! pedigree relationship mathematics, tree computation, dates beyond the crossing year,
//! person identity, BrAPI-shaped bundle tables, HTTP, broker transport, and
//! event publication. Those belong in other cells or later slices.
//!
//! ## Invariants
//! - Each kind carries a curator-assigned code, unique per tenant per kind,
//!   enforced by the database, not by caller habit.
//! - Replay of an identical key returns the existing record and adds no
//!   audit row.
//! - A reused key with a different payload is `IdempotencyConflict`.
//! - A reused code with a different payload is `InvalidInput` (identity
//!   collision, never a silent overwrite).
//! - In-tenant refs (project; planned-cross execution link; progeny
//!   producing-cross link) must exist at registration; the registry is
//!   append-only, so the checks cannot go stale by deletion.
//! - The cell does not write unless the kernel gate admits the request.
//! - The store resolves idempotency and writes record + audit in one
//!   transaction; `MemoryStore` mirrors that atomic shape only for isolated
//!   tests.

pub mod cell;
pub mod lineage;
pub mod pg;
pub mod store;
pub mod types;

pub use cell::{BreedingCell, RecordPage, RegisterOutcome};
pub use lineage::{LineageResolution, LineageStatus, LineageTriple, MAX_LINEAGE_INDIVIDUALS};
pub use pg::{PostgresBreedingStore, run_migrations};
pub use store::{BreedingStore, CommitOutcome, MemoryStore};
pub use types::{
    AuditRow, BREEDING_CAPABILITY, BREEDING_READ_PERMISSION, BREEDING_SCHEMA,
    BREEDING_WRITE_PERMISSION, CROSS_REGISTERED_ACTION, CrossEntry, CrossFilter, CrossRegister,
    PLANNED_CROSS_REGISTERED_ACTION, PROGENY_REGISTERED_ACTION, PROJECT_REGISTERED_ACTION,
    PlannedCrossEntry, PlannedCrossRegister, ProgenyEntry, ProgenyRegister, ProjectEntry,
    ProjectRegister, PublicId, RecordCode, RecordFilter, SELECTION_DECISIONS,
    SELECTION_REGISTERED_ACTION, SelectionEntry, SelectionRegister,
};

pub const CELL_TYPE_ID: &str = "cell_type.breeding_record";
