//! Ontology vocabulary cell — Phase 12b second admission.
//!
//! ## Purpose
//! Own trait, scale, method, and variable definitions for one tenant
//! home-shard. Every accepted registration writes one definition row and one
//! local-first audit row, atomically.
//!
//! ## Mental model
//! ```text
//! HTTP / caller
//!    → kernel admit_write
//!    → atomic commit (idempotency + definition + audit)
//! ```
//!
//! ## Responsibilities
//! Definition command validation, idempotent register, tenant-scoped reads.
//! Ontology refs (CO terms) and variable component refs are stored opaque
//! and never resolved here.
//!
//! ## Non-responsibilities
//! Observation values, trial facts, resolved ontology imports, BrAPI-shaped
//! bundle tables, HTTP, broker transport, and event publication. Those belong
//! in other cells or later slices.
//!
//! ## Invariants
//! - Each kind carries a curator-assigned code, unique per tenant per kind,
//!   enforced by the database, not by caller habit.
//! - Replay of an identical key returns the existing definition and adds no
//!   audit row.
//! - A reused key with a different payload is `IdempotencyConflict`.
//! - A reused code with a different payload is `InvalidInput` (identity
//!   collision, never a silent overwrite).
//! - A variable's trait/method/scale refs must exist in-tenant at
//!   registration; the registry is append-only, so the check cannot go stale
//!   by deletion.
//! - The cell does not write unless the kernel gate admits the request.
//! - The store resolves idempotency and writes definition + audit in one
//!   transaction; `MemoryStore` mirrors that atomic shape only for isolated
//!   tests.

pub mod cell;
pub mod pg;
pub mod store;
pub mod types;

pub use cell::{OntologyCell, RegisterOutcome, TermPage};
pub use pg::{PostgresOntologyStore, run_migrations};
pub use store::{CommitOutcome, MemoryStore, OntologyStore};
pub use types::{
    AuditRow, MAX_ONTOLOGY_REFS, MAX_VALID_VALUES, METHOD_REGISTERED_ACTION, MethodEntry,
    MethodRegister, ONTOLOGY_CAPABILITY, ONTOLOGY_READ_PERMISSION, ONTOLOGY_SCHEMA,
    ONTOLOGY_WRITE_PERMISSION, PublicId, SCALE_DATATYPES, SCALE_REGISTERED_ACTION, ScaleEntry,
    ScaleRegister, TRAIT_REGISTERED_ACTION, TermCode, TermFilter, TraitEntry, TraitRegister,
    VARIABLE_REGISTERED_ACTION, VARIABLE_STATUSES, VariableEntry, VariableFilter, VariableRegister,
};

pub const CELL_TYPE_ID: &str = "cell_type.ontology_vocabulary";
