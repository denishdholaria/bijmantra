//! Scientific-compute cell — Phase 9 first capability (thermal-time GDD).
//!
//! ## Purpose
//! Own deterministic job results with provenance and explicit uncertainty
//! for one tenant home-shard. Every accepted submission runs the versioned
//! pure-integer kernel at registration and stores one job row plus one
//! local-first audit row, atomically.
//!
//! ## Mental model
//! ```text
//! HTTP / caller
//!    → kernel admit_write
//!    → validate inputs → run pure kernel → atomic commit (idempotency + job + audit)
//! ```
//!
//! ## Responsibilities
//! Job command validation, deterministic compute, idempotent submit,
//! tenant-scoped reads. Source refs are stored opaque and never resolved
//! here.
//!
//! ## Non-responsibilities
//! Source trial/weather facts, worker databases, async workers and
//! cancellation, GWAS and sibling methods, value scoring, BrAPI-shaped
//! tables, HTTP, broker transport, and event publication. Those belong in
//! other cells or later slices.
//!
//! ## Invariants
//! - Each job carries a curator-assigned code, unique per tenant, enforced
//!   by the database, not by caller habit.
//! - Replay of an identical key returns the existing job and adds no audit
//!   row.
//! - A reused key with a different payload is `IdempotencyConflict`.
//! - A reused code with a different payload is `InvalidInput` (identity
//!   collision, never a silent overwrite).
//! - The stored result always equals a fresh kernel run over the stored
//!   inputs — bit-for-bit, no tolerance band, no floats anywhere.
//! - The stored assumptions string is never empty.
//! - At most 366 daily inputs per job (one leap year): the resource budget
//!   is a contract bound, not a suggestion.
//! - The cell does not write unless the kernel gate admits the request.
//! - The store resolves idempotency and writes job + audit in one
//!   transaction; `MemoryStore` mirrors that atomic shape only for isolated
//!   tests.
//!
//! ## Genomic kernel family (port of the retired Fortran prototype)
//!
//! Pure-Rust, std-only numerical kernels: PCA/SVD shared matrix utilities
//! (`pca_svd`, also the home of `Matrix`), relationship matrices
//! (`kinship`), BLUP/GBLUP + PCG (`blup_solver`), two-component REML
//! (`reml_engine`), AMMI/GGE/Finlay-Wilkinson (`gxe_analysis`), LD
//! statistics (`ld_analysis`), selection indices (`selection_index`), and
//! stability analysis (`stability_analysis`). Ported September 2026 from the
//! retired `fortran/` prototype (BLUP/GBLUP, REML, kinship, PCA/SVD, LD,
//! GxE, selection index, stability + C layer); the Fortran sources and their
//! ctest oracles now live only in git history.
//!
//! These modules are currently library-housed but not yet wired to a job
//! kind: no gateway route, store write, or provenance version consumes them.
//! The port corrects known defects in the Fortran sources (documented per
//! module) and is float-based, so it cannot reuse the bit-for-bit integer
//! invariant of `thermal-time-gdd-1`; wiring needs its own kernel version,
//! tolerance-based recompute check, and uncertainty in provenance.
//!
//! Promotion to a wired job kind requires all of:
//! - documented equations, assumptions, inputs, outputs, and failure modes;
//! - comparison against trusted reference implementations and
//!   representative datasets;
//! - tolerance, convergence, property, and edge-case tests;
//! - reproducible compiler and numerical-library configuration;
//! - benchmark evidence showing an advantage over a simpler Rust
//!   implementation;
//! - provenance and version information at the calling boundary.
//!
//! A second wave adapts the non-duplicated value of the retired `rust/`
//! browser prototype (now git history): genotype QC (`genotype_qc`),
//! pedigree relationships (`pedigree`), IBS similarity (`ibs`), diversity
//! indices (`diversity`), sequence alignment (`sequence`), and descriptive
//! trait statistics (`trait_stats`). Prototype `JsValue` shells are gone,
//! panics on caller input became `Err`, and two defects were corrected with
//! tests: the pedigree loop now completes rows from the younger side (the
//! prototype returned near-identity), and trait correlations use
//! pairwise-complete `(k - 1)` normalization (the prototype scored
//! perfectly correlated traits at `(n - 1) / n`).
//!
//! Deliberately not ported from that prototype: LD pair/matrix, GRM,
//! eigenvalues, heuristic BLUP/GBLUP solvers, and PCA/AMMI — the housed
//! `ld_analysis`, `kinship`, `pca_svd`, `blup_solver`, and `gxe_analysis`
//! modules supersede them with stricter undefined-handling, determinism,
//! and solved (not iterated-heuristic) estimators.

pub mod cell;
pub mod kernel;
pub mod methods;
pub mod pg;
pub mod store;
pub mod types;

pub mod blup_solver;
pub mod diversity;
pub mod genotype_qc;
pub mod gxe_analysis;
pub mod ibs;
pub mod kinship;
pub mod ld_analysis;
pub mod pca_svd;
pub mod pedigree;
pub mod reml_engine;
pub mod selection_index;
pub mod sequence;
pub mod stability_analysis;
pub mod trait_stats;

pub use cell::{ComputeCell, JobPage, ScientificJobPage, SubmitOutcome};
pub use kernel::{GddDay, GddMethod, GddResult, KERNEL_VERSION, thermal_time};
pub use methods::{
    ABS_TOL, MethodInputs, REL_TOL, ScientificEntry, ScientificMethod, ScientificSubmit,
};
pub use pg::{PostgresComputeStore, run_migrations};
pub use store::{CommitOutcome, ComputeStore, MemoryStore};
pub use types::{
    AuditRow, COMPUTE_CAPABILITY, COMPUTE_READ_PERMISSION, COMPUTE_SCHEMA,
    COMPUTE_WRITE_PERMISSION, ComputeSubmit, DailyInput, JOB_SUBMITTED_ACTION, JobCode, JobEntry,
    JobFilter, MAX_DAILY_INPUTS, MAX_SOURCE_REFS, PublicId, inputs_digest,
};

pub const CELL_TYPE_ID: &str = "cell_type.scientific_compute";
