//! Phenotype observation cell — Phase 12d fourth admission.
//!
//! ## Purpose
//! Own observation units and observation values for one tenant home-shard.
//! Every accepted registration writes one record row and one local-first
//! audit row, atomically.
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
//! The observation's unit ref is existence-gated in-tenant (same cell);
//! variable, germplasm, and study refs are stored opaque and never resolved
//! here — cross-cell reads are forbidden in the critical write path.
//!
//! ## Non-responsibilities
//! Variable definitions, value interpretation and scores, trial facts,
//! samples, images, resolved germplasm/study/variable records, BrAPI-shaped
//! bundle tables, HTTP, broker transport, and event publication. Those belong
//! in other cells or later slices.
//!
//! ## Invariants
//! - Each kind carries a curator-assigned code, unique per tenant per kind,
//!   enforced by the database, not by caller habit.
//! - Replay of an identical key returns the existing record and adds no
//!   audit row.
//! - A reused key with a different payload is `IdempotencyConflict`.
//! - A reused code with a different payload is `InvalidInput` (identity
//!   collision, never a silent overwrite).
//! - An observation's unit ref must exist in-tenant at registration; the
//!   registry is append-only, so the check cannot go stale by deletion.
//! - The recorded value is one opaque string, never parsed; the recorded
//!   timestamp is preserved byte-identical after RFC3339 validation.
//! - The cell does not write unless the kernel gate admits the request.
//! - The store resolves idempotency and writes record + audit in one
//!   transaction; `MemoryStore` mirrors that atomic shape only for isolated
//!   tests.

pub mod cell;
pub mod pg;
pub mod store;
pub mod types;

pub use cell::{PhenotypeCell, RecordPage, RegisterOutcome};
pub use pg::{PostgresPhenotypeStore, run_migrations};
pub use store::{CommitOutcome, MemoryStore, PhenotypeStore};
pub use types::{
    AuditRow, MAX_VALUE_LEN, OBSERVATION_REGISTERED_ACTION, ObservationEntry, ObservationFilter,
    ObservationRegister, PHENOTYPE_CAPABILITY, PHENOTYPE_READ_PERMISSION, PHENOTYPE_SCHEMA,
    PHENOTYPE_WRITE_PERMISSION, PublicId, RecordCode, RecordFilter, UNIT_REGISTERED_ACTION,
    UnitEntry, UnitRegister,
};

pub const CELL_TYPE_ID: &str = "cell_type.phenotype_observation";
