//! Germplasm passport cell — Phase 12a first admission.
//!
//! ## Purpose
//! Own accession identity, the MCPD-aligned passport core, and collection
//! membership refs for one tenant home-shard. Every accepted registration
//! writes one accession row and one local-first audit row, atomically.
//!
//! ## Mental model
//! ```text
//! HTTP / caller
//!    → kernel admit_write
//!    → atomic commit (idempotency + accession + audit)
//! ```
//!
//! ## Responsibilities
//! Accession command validation, idempotent register, tenant-scoped reads.
//! Pedigree links are stored as opaque refs and never resolved here.
//!
//! ## Non-responsibilities
//! Seed lots, inventory, legal title, observations, pedigree resolution,
//! GRIN/external registry sync, HTTP, broker transport, and event
//! publication. Those belong in other cells or later slices.
//!
//! ## Invariants
//! - The accession number is the curator-assigned identity; it is unique per
//!   tenant and enforced by the database, not by caller habit.
//! - Replay of an identical key returns the existing accession and adds no
//!   audit row.
//! - A reused key with a different payload is `IdempotencyConflict`.
//! - A reused accession number with a different payload is `InvalidInput`
//!   (identity collision, never a silent overwrite).
//! - The cell does not write unless the kernel gate admits the request.
//! - The store resolves idempotency and writes accession + audit in one
//!   transaction; `MemoryStore` mirrors that atomic shape only for isolated
//!   tests.

pub mod cell;
pub mod pg;
pub mod store;
pub mod types;

pub use cell::{AccessionPage, GermplasmCell, RegisterOutcome};
pub use pg::{PostgresGermplasmStore, run_migrations};
pub use store::{CommitOutcome, GermplasmStore, MemoryStore};
pub use types::{
    ACCESSION_REGISTERED_ACTION, ACCESSION_SCHEMA, AccessionEntry, AccessionFilter,
    AccessionNumber, AuditRow, BIOLOGICAL_STATUSES, FilterValues, GERMPLASM_CAPABILITY,
    GERMPLASM_READ_PERMISSION, GERMPLASM_WRITE_PERMISSION, GermplasmRegister, MAX_PEDIGREE_REFS,
    PublicId, STORAGE_TYPES,
};

pub const CELL_TYPE_ID: &str = "cell_type.germplasm_passport";
