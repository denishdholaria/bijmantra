//! Second job family: versioned scientific methods over float kernels.
//!
//! ## Purpose
//! Promote the cell's genomic kernel modules to the job model without
//! disturbing the integer-exact GDD family. Each method names its algorithm
//! version, validates its inputs against documented resource budgets, runs
//! the kernel at registration, and stores inputs plus result as canonical
//! JSON with a digest — the same submit/run/commit shape as GDD, with one
//! principled difference: float results verify within an explicit tolerance
//! band instead of bit-for-bit.
//!
//! ## Method registry
//! | method | kernel | version |
//! |---|---|---|
//! | `grm-vanraden1` | `kinship::compute_grm_vanraden1` | `kinship-1` |
//! | `gblup` | `blup_solver::compute_gblup` | `blup-1` |
//! | `diversity` | `diversity::calculate_diversity` | `diversity-1` |
//! | `fst` | `diversity::calculate_fst` | `diversity-1` |
//! | `pca` | `pca_svd::compute_pca` | `pca-1` |
//! | `selection-rank` | `trait_stats::selection_rank_index` | `trait-stats-1` |
//! | `ld-pair` | `ld_analysis::compute_r2` | `ld-1` |
//! | `ld-matrix` | `ld_analysis::compute_ld_matrix` | `ld-1` |
//! | `align-global` | `sequence::needleman_wunsch` | `sequence-1` |
//! | `align-local` | `sequence::smith_waterman` | `sequence-1` |
//! | `motif-scan` | `sequence::search_motif` | `sequence-1` |
//! | `reml-ai` | `reml_engine::estimate_variance_components` (AI updates) | `reml-1` |
//! | `blup-mme` | `blup_solver::compute_blup_pev` (Henderson MME, direct solve + PEV diagonal) | `blup-1` |
//! | `pedigree-relationship` | `pedigree::a_inverse` (Henderson direct A^-1) | `pedigree-1` |
//!
//! Deliberately unwired here (kernel-complete, pending their own slices):
//! REML EM updates, PCG iterative MME solve, GxE (AMMI/GGE/Finlay-Wilkinson),
//! selection-coefficient solvers, stability analyses, genotype QC,
//! pedigree, IBS, trait correlations, and the heritability heuristic.
//!
//! ## Numerical contract
//! - Recomputation over identical inputs is deterministic (no RNG in any
//!   wired kernel), so idempotent replay on the inputs digest is sound.
//! - `verify` re-runs the kernel and accepts the stored result within
//!   [`REL_TOL`] relative or [`ABS_TOL`] absolute tolerance per number,
//!   exact match elsewhere. Do not claim bit-for-bit determinism for this
//!   family.
//! - Resource budgets are contract bounds: genotype cells, trait cells, LD
//!   pair length, PCA dimensions, and sequence lengths are all capped so a
//!   job fits the boundary body limit with room to spare.

use bij_kernel::{Denial, IdempotencyKey};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use crate::pca_svd::{Matrix, Result as KernelResult};
use crate::types::{JobCode, PublicId};

/// Relative tolerance for float verify comparisons.
pub const REL_TOL: f64 = 1e-9;
/// Absolute tolerance for float verify comparisons near zero.
pub const ABS_TOL: f64 = 1e-12;
/// Max genotype cells (samples x markers) per matrix job. ~200KB JSON at
/// the cap; fits the 512KiB boundary body limit with envelope headroom.
pub const MAX_GENOTYPE_CELLS: usize = 100_000;
/// Max trait-table cells per statistics job.
pub const MAX_TRAIT_CELLS: usize = 100_000;
/// Max observations per LD-pair job.
pub const MAX_LD_OBSERVATIONS: usize = 100_000;
/// Max PCA dimension (samples or markers).
pub const MAX_PCA_DIM: usize = 500;
/// Max markers per LD-matrix job (result is markers-squared entries).
pub const MAX_LD_MATRIX_MARKERS: usize = 200;
/// Max genome characters per motif-scan job (~100KB JSON).
pub const MAX_MOTIF_GENOME: usize = 100_000;
/// Max motif characters per motif-scan job.
pub const MAX_MOTIF_LEN: usize = 10_000;
/// Max characters per input sequence per alignment job.
pub const MAX_ALIGN_SEQ: usize = 10_000;
/// Max observations per REML job. The estimator is dense O(n^3) per AI
/// iteration with explicit n x n covariance/projection matrices, so n is
/// capped well below the budget that fits the 512KiB boundary body limit.
pub const MAX_REML_OBSERVATIONS: usize = 1000;
/// Max random-effect groups per REML job. Bounds the q x q relationship
/// matrix on the wire (200^2 f64 ≈ 320KB JSON worst case) and the ZAZ'
/// product in the kernel.
pub const MAX_REML_GROUPS: usize = 200;
/// Max AI-REML iterations per job. Bounds total work (each iteration is
/// dense O(n^3)); callers use the kernel default of 100.
pub const MAX_REML_ITERATIONS: usize = 1000;
/// Max observations per BLUP-MME job. The Henderson system is (p+q) dense
/// with a direct O((p+q)^3) solve; same dense rationale as the REML cap.
pub const MAX_BLUP_OBSERVATIONS: usize = 1000;
/// Max fixed-effect (p) or random-effect (q) dimensions per BLUP-MME job.
/// Bounds the q x q precision matrix on the wire and the (p+q)^2 system.
pub const MAX_BLUP_GROUPS: usize = 200;
/// Max individuals per pedigree-relationship job. Bounds the n x n inverse
/// on the wire (200^2 entries; pedigree A^-1 entries are small rationals
/// that serialize compactly) and the O(n^2) tabular construction. Matches
/// the BLUP group cap so a pedigree built over an analysis population
/// always fits the downstream solve.
pub const MAX_PEDIGREE_INDIVIDUALS: usize = 200;
/// Max characters per pedigree identifier. Identifiers ride the wire as
/// strings (self-describing jobs); the cap keeps the input envelope
/// bounded at the boundary.
pub const MAX_PEDIGREE_ID_LEN: usize = 128;

/// Versioned scientific method. Unknown strings fail closed at parse.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ScientificMethod {
    GrmVanRaden1,
    Gblup,
    Diversity,
    Fst,
    Pca,
    SelectionRank,
    LdPair,
    LdMatrix,
    AlignGlobal,
    AlignLocal,
    MotifScan,
    RemlAi,
    BlupMme,
    PedigreeRelationship,
}

impl ScientificMethod {
    pub fn parse(value: &str) -> Option<Self> {
        match value.trim() {
            "grm-vanraden1" => Some(Self::GrmVanRaden1),
            "gblup" => Some(Self::Gblup),
            "diversity" => Some(Self::Diversity),
            "fst" => Some(Self::Fst),
            "pca" => Some(Self::Pca),
            "selection-rank" => Some(Self::SelectionRank),
            "ld-pair" => Some(Self::LdPair),
            "ld-matrix" => Some(Self::LdMatrix),
            "align-global" => Some(Self::AlignGlobal),
            "align-local" => Some(Self::AlignLocal),
            "motif-scan" => Some(Self::MotifScan),
            "reml-ai" => Some(Self::RemlAi),
            "blup-mme" => Some(Self::BlupMme),
            "pedigree-relationship" => Some(Self::PedigreeRelationship),
            _ => None,
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::GrmVanRaden1 => "grm-vanraden1",
            Self::Gblup => "gblup",
            Self::Diversity => "diversity",
            Self::Fst => "fst",
            Self::Pca => "pca",
            Self::SelectionRank => "selection-rank",
            Self::LdPair => "ld-pair",
            Self::LdMatrix => "ld-matrix",
            Self::AlignGlobal => "align-global",
            Self::AlignLocal => "align-local",
            Self::MotifScan => "motif-scan",
            Self::RemlAi => "reml-ai",
            Self::BlupMme => "blup-mme",
            Self::PedigreeRelationship => "pedigree-relationship",
        }
    }

    /// Algorithm version recorded in provenance. One version per owning
    /// kernel module; methods sharing a module share its version.
    pub fn kernel_version(self) -> &'static str {
        match self {
            Self::GrmVanRaden1 => "kinship-1",
            Self::Gblup | Self::BlupMme => "blup-1",
            Self::Diversity | Self::Fst => "diversity-1",
            Self::Pca => "pca-1",
            Self::SelectionRank => "trait-stats-1",
            Self::LdPair | Self::LdMatrix => "ld-1",
            Self::AlignGlobal | Self::AlignLocal | Self::MotifScan => "sequence-1",
            Self::RemlAi => "reml-1",
            Self::PedigreeRelationship => "pedigree-1",
        }
    }

    pub fn all() -> &'static [&'static str] {
        &[
            "grm-vanraden1",
            "gblup",
            "diversity",
            "fst",
            "pca",
            "selection-rank",
            "ld-pair",
            "ld-matrix",
            "align-global",
            "align-local",
            "motif-scan",
            "reml-ai",
            "blup-mme",
            "pedigree-relationship",
        ]
    }
}

// ---------------------------------------------------------------------------
// Validated inputs. JSON field names are camelCase to match the boundary.
// ---------------------------------------------------------------------------

fn check_genotype_dims(n_samples: usize, n_markers: usize, len: usize) -> Result<(), &'static str> {
    if n_samples == 0 || n_markers == 0 {
        return Err("genotype dimensions must be positive");
    }
    let cells = n_samples
        .checked_mul(n_markers)
        .ok_or("genotype dimensions overflow")?;
    if cells > MAX_GENOTYPE_CELLS {
        return Err("genotype matrix exceeds the cell budget");
    }
    if len != cells {
        return Err("genotype buffer length mismatch");
    }
    Ok(())
}

/// Row-major complete i32 dosages (0/1/2; missing rejected — impute first).
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GenotypeMatrixInput {
    pub genotypes: Vec<i32>,
    pub n_samples: usize,
    pub n_markers: usize,
}

impl GenotypeMatrixInput {
    fn validate(&self) -> KernelResult<()> {
        check_genotype_dims(self.n_samples, self.n_markers, self.genotypes.len())
    }

    /// Column-major finite f64 matrix; missing dosages fail closed because
    /// the kernels require pre-imputed input.
    fn to_matrix(&self) -> KernelResult<Matrix> {
        self.validate()?;
        let (n, m) = (self.n_samples, self.n_markers);
        let mut data = Vec::with_capacity(n * m);
        for j in 0..m {
            for i in 0..n {
                let g = self.genotypes[i * m + j];
                if !(0..=2).contains(&g) {
                    return Err("dosages must be complete 0/1/2: impute missing values first");
                }
                data.push(g as f64);
            }
        }
        Matrix::new(n, m, data)
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GblupInput {
    #[serde(flatten)]
    pub genotypes: GenotypeMatrixInput,
    pub phenotypes: Vec<f64>,
    pub heritability: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FstInput {
    #[serde(flatten)]
    pub genotypes: GenotypeMatrixInput,
    pub population_ids: Vec<i32>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PcaInput {
    #[serde(flatten)]
    pub genotypes: GenotypeMatrixInput,
    pub components: usize,
    pub center: bool,
    pub scale: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SelectionRankInput {
    pub trait_values: Vec<f64>,
    pub economic_weights: Vec<f64>,
    pub n_individuals: usize,
    pub n_traits: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LdPairInput {
    pub a: Vec<f64>,
    pub b: Vec<f64>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AlignInput {
    pub seq_a: String,
    pub seq_b: String,
    pub match_score: i32,
    pub mismatch_score: i32,
    pub gap_penalty: i32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MotifInput {
    pub genome: String,
    pub motif: String,
}

/// Average-information REML over V = varA * Z*A*Z' + varE * I.
///
/// The three contract categories are kept distinct:
/// - Observed data: `phenotypes` (y, length n), `fixed_effects` (X, n x p),
///   `random_effects` (Z, n x q), `relationship` (A, q x q). Row i of y, X,
///   and Z describe the same observation; matrices cross the boundary
///   row-major and are converted to the kernel's column-major storage.
/// - Model assumptions: carried in the job assumptions string (e.g. the
///   identity-relationship no-pedigree policy), never as silent fields.
/// - Algorithm controls: `init_var_a`/`init_var_e` (strictly positive
///   optimizer starting points, not estimates), `tolerance` (log-variance
///   score units), `max_iterations` (dense-solve work bound).
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RemlAiInput {
    pub phenotypes: Vec<f64>,
    pub fixed_effects: MatrixView,
    pub random_effects: MatrixView,
    pub relationship: MatrixView,
    pub init_var_a: f64,
    pub init_var_e: f64,
    pub tolerance: f64,
    pub max_iterations: usize,
}

/// Henderson mixed-model equations over y = Xb + Zu + e with
/// V = varA * Z*A*Z' + varE * I and R = varE * I.
///
/// The contract categories are kept distinct:
/// - Observed data: `phenotypes` (y, length n). Row i matches row i of
///   both design matrices.
/// - Model structure: `fixed_effects` (X, n x p), `random_effects`
///   (Z, n x q), `relationship_inverse` (A^-1, q x q precision), and
///   `a_diagonal` (the diagonal of the actual shipped A, length q —
///   inbreeding-aware since A_ii = 1 + F_i). The kernel consumes the
///   precision matrix directly; callers pass the
///   `relationshipInverse` of the authoritative pedigree-relationship job
///   (or the explicit identity for the marked no-pedigree policy) and
///   the matching `relationship` diagonal from the same job.
///   Matrices cross the boundary row-major.
/// - Estimated parameters: `var_a` / `var_e`, consumed as returned by a
///   `reml-ai` job — never re-estimated here. `var_a == 0.0` with
///   `var_e > 0.0` is the KKT-certified boundary state and resolves
///   without invoking the numerical solver (see below).
/// - Numerical controls: none — the interior path is a direct
///   (non-iterative) solve, so there is nothing to tune. Budgets bound
///   the dense system instead.
/// Authentication of position: solution u[j] belongs to Z column j and
/// A row/column j; beta[k] belongs to X column k. Identifier binding
/// (which genotype is column j) stays with the submitting service, which
/// owns ordering — exactly as in the current Python implementation.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BlupMmeInput {
    pub phenotypes: Vec<f64>,
    pub fixed_effects: MatrixView,
    pub random_effects: MatrixView,
    pub relationship_inverse: MatrixView,
    pub a_diagonal: Vec<f64>,
    pub var_a: f64,
    pub var_e: f64,
}

/// One pedigree record triple is (individuals[i], sires[i], dams[i]) with
/// null for an unknown parent. The individuals array is the canonical
/// order: parents must precede their offspring (topological order), so the
/// same pedigree submitted in any database row order canonicalizes to one
/// digest. The cell validates topology and rejects cycles, duplicates,
/// self-parents, dangling references, and malformed identifiers — never
/// silently repairing them. Unknown parents are base founders by the same
/// convention as the tabular kernel (no contribution, diagonal 1.0); the
/// model does not distinguish unknown from known-unrelated founders.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PedigreeInput {
    pub individuals: Vec<String>,
    pub sires: Vec<Option<String>>,
    pub dams: Vec<Option<String>>,
}

/// Validated per-method inputs. The `kind` tag vocabulary is frozen to the
/// method strings in [`ScientificMethod::as_str`]; digests derive from the
/// canonical shapes, so variant shapes change only with the schema.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "kind")]
pub enum MethodInputs {
    #[serde(rename = "grm-vanraden1")]
    GrmVanRaden1(GenotypeMatrixInput),
    #[serde(rename = "gblup")]
    Gblup(GblupInput),
    #[serde(rename = "diversity")]
    Diversity(GenotypeMatrixInput),
    #[serde(rename = "fst")]
    Fst(FstInput),
    #[serde(rename = "pca")]
    Pca(PcaInput),
    #[serde(rename = "selection-rank")]
    SelectionRank(SelectionRankInput),
    #[serde(rename = "ld-pair")]
    LdPair(LdPairInput),
    #[serde(rename = "ld-matrix")]
    LdMatrix(GenotypeMatrixInput),
    #[serde(rename = "align-global")]
    AlignGlobal(AlignInput),
    #[serde(rename = "align-local")]
    AlignLocal(AlignInput),
    #[serde(rename = "motif-scan")]
    MotifScan(MotifInput),
    #[serde(rename = "reml-ai")]
    RemlAi(RemlAiInput),
    #[serde(rename = "blup-mme")]
    BlupMme(BlupMmeInput),
    #[serde(rename = "pedigree-relationship")]
    PedigreeRelationship(PedigreeInput),
}

impl MethodInputs {
    pub fn method(&self) -> ScientificMethod {
        match self {
            Self::GrmVanRaden1(_) => ScientificMethod::GrmVanRaden1,
            Self::Gblup(_) => ScientificMethod::Gblup,
            Self::Diversity(_) => ScientificMethod::Diversity,
            Self::Fst(_) => ScientificMethod::Fst,
            Self::Pca(_) => ScientificMethod::Pca,
            Self::SelectionRank(_) => ScientificMethod::SelectionRank,
            Self::LdPair(_) => ScientificMethod::LdPair,
            Self::LdMatrix(_) => ScientificMethod::LdMatrix,
            Self::AlignGlobal(_) => ScientificMethod::AlignGlobal,
            Self::AlignLocal(_) => ScientificMethod::AlignLocal,
            Self::MotifScan(_) => ScientificMethod::MotifScan,
            Self::RemlAi(_) => ScientificMethod::RemlAi,
            Self::BlupMme(_) => ScientificMethod::BlupMme,
            Self::PedigreeRelationship(_) => ScientificMethod::PedigreeRelationship,
        }
    }
}

// ---------------------------------------------------------------------------
// Result DTOs. Matrices cross the boundary row-major with explicit dims.
// ---------------------------------------------------------------------------

/// Dense matrix, row-major, with explicit dimensions.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MatrixView {
    pub rows: usize,
    pub cols: usize,
    pub values_row_major: Vec<f64>,
}

fn matrix_view(matrix: &Matrix) -> MatrixView {
    let (rows, cols) = (matrix.rows(), matrix.cols());
    let col_major = matrix.as_slice();
    let mut values = Vec::with_capacity(rows * cols);
    for i in 0..rows {
        for j in 0..cols {
            values.push(col_major[i + j * rows]);
        }
    }
    MatrixView {
        rows,
        cols,
        values_row_major: values,
    }
}

impl MatrixView {
    /// Boundary-to-kernel orientation: the wire is row-major, the kernel
    /// stores column-major (Fortran convention). Dimensions, shape, and
    /// finiteness fail closed here; rank and definiteness belong to the
    /// kernel that consumes the matrix.
    fn to_column_major(&self) -> KernelResult<Matrix> {
        if self.rows == 0 || self.cols == 0 {
            return Err("matrix dimensions must be positive");
        }
        let len = self
            .rows
            .checked_mul(self.cols)
            .ok_or("matrix dimensions overflow")?;
        if self.values_row_major.len() != len {
            return Err("matrix buffer length mismatch");
        }
        let mut data = Vec::with_capacity(len);
        for j in 0..self.cols {
            for i in 0..self.rows {
                let value = self.values_row_major[i * self.cols + j];
                if !value.is_finite() {
                    return Err("matrix contains nonfinite values");
                }
                data.push(value);
            }
        }
        Matrix::new(self.rows, self.cols, data)
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GrmResult {
    pub matrix: MatrixView,
    pub n_markers_used: usize,
    pub mean_diagonal: f64,
    pub mean_off_diagonal: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GblupResult {
    pub values: Vec<f64>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PcaResultView {
    pub scores: MatrixView,
    pub loadings: MatrixView,
    pub variance: Vec<f64>,
    pub means: Vec<f64>,
    pub scales: Vec<f64>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LdPairResult {
    pub r_squared: Option<f64>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MotifScanResult {
    pub hits: Vec<crate::sequence::MotifHit>,
}

/// AI-REML variance-component estimate. `heritability` is varA / (varA +
/// varE), the repository's established narrow-sense interpretation under
/// V = varA * Z*A*Z' + varE * I (same ratio the legacy estimator
/// returns). `converged` is always true on a stored job: the kernel
/// returns Ok only on score convergence, and any Err fails the submission
/// before anything is stored — a failed estimation never becomes a result.
/// `boundary_solution` marks a KKT-certified varA = 0 constrained optimum
/// (reported as exactly 0.0, never clipped); `boundary_kkt_score` is its
/// dimensionless KKT residual and exactly 0.0 for interior solutions.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RemlAiResult {
    pub var_a: f64,
    pub var_e: f64,
    pub heritability: f64,
    pub converged: bool,
    pub iterations: usize,
    pub boundary_solution: bool,
    pub boundary_kkt_score: f64,
}

/// Henderson MME solution: `beta` (fixed effects, length p) and
/// `breeding_values` (random effects u, length q — the EBVs).
/// `boundary_solution` marks the varA = 0 branch: u is exactly zero by
/// the closed-form identity u_hat = G Z' V^-1 (y - X b_hat) with G = 0
/// (no solver invoked, no epsilon substituted), while beta is the
/// ordinary least-squares BLUE under V = varE * I.
///
/// `prediction_error_variance` carries PEV_i = Var(u_hat_i - u_i), the
/// diagonal of the random-effect block of the inverse MME coefficient
/// matrix scaled by the residual variance — fixed-effect estimation
/// uncertainty included, same system as the solve, same ordering as
/// `breeding_values`. At the boundary the prediction is exactly zero
/// while the truth is exactly zero under the fitted degenerate model,
/// so PEV is exactly zero (a mathematical consequence, not a default).
///
/// `reliability` carries r_i = 1 - PEV_i / (varA * A_ii), the
/// model-based prediction reliability with the inbreeding-aware
/// denominator — never a bare varA, never an empirical validation
/// number. At the boundary the ratio 0/0 is undefined: `reliability`
/// is null per position and `reliability_status` says so explicitly
/// (`UNDEFINED_ZERO_GENETIC_VARIANCE`, never a fabricated zero).
/// Interior jobs report `DEFINED`. No PEV or reliability beyond this
/// model is computed: the kernel never had them, and none is invented.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BlupMmeResult {
    pub beta: Vec<f64>,
    pub breeding_values: Vec<f64>,
    pub prediction_error_variance: Vec<f64>,
    pub reliability: Vec<Option<f64>>,
    pub reliability_status: String,
    pub boundary_solution: bool,
}

/// Reliability status vocabulary for `blup-mme` results. A closed pair:
/// interior estimates are defined, the certified zero-variance boundary
/// is explicitly undefined. Unknown strings fail closed at parse.
pub mod reliability_status {
    pub const DEFINED: &str = "DEFINED";
    pub const UNDEFINED_ZERO_GENETIC_VARIANCE: &str = "UNDEFINED_ZERO_GENETIC_VARIANCE";

    pub fn is_known(value: &str) -> bool {
        matches!(value, "DEFINED" | "UNDEFINED_ZERO_GENETIC_VARIANCE")
    }
}

/// Pedigree relationship result: the canonical relationship matrix plus the
/// derived direct Henderson inverse, both over the submitted canonical
/// order, plus the inbreeding coefficient per individual (A diagonal
/// minus one).
///
/// - CANONICAL: `relationship` (A) is the relationship model itself, built
///   by the tabular Henderson construction. `reml-ai` consumes this form
///   (V = varA * Z*A*Z' + varE * I).
/// - DERIVED: `relationship_inverse` (A^-1) is computed from the same
///   run by Henderson's direct TDT' rules and shipped for Henderson MME
///   consumption (`blup-mme`). It is never an independent calculation:
///   one pedigree-relationship job defines both representations, and both
///   downstream jobs reuse that job's persisted result by value.
/// Shipping both keeps each downstream job self-contained (deterministic
/// execution, digest-covered identity, store-independent replay and
/// verify); the n <= 200 budget keeps the pair inside the body limit
/// (see the budget test below).
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PedigreeResult {
    pub relationship: MatrixView,
    pub relationship_inverse: MatrixView,
    pub inbreeding: Vec<f64>,
}

// ---------------------------------------------------------------------------
// Kernel dispatch. Pure: validated inputs in, canonical result JSON out.
// ---------------------------------------------------------------------------

fn check_trait_dims(
    len: usize,
    n_individuals: usize,
    n_traits: usize,
) -> KernelResult<(usize, usize)> {
    if n_individuals == 0 || n_traits == 0 {
        return Err("trait table dimensions must be positive");
    }
    let cells = n_individuals
        .checked_mul(n_traits)
        .ok_or("trait table dimensions overflow")?;
    if cells > MAX_TRAIT_CELLS {
        return Err("trait table exceeds the cell budget");
    }
    if len != cells {
        return Err("trait table buffer length mismatch");
    }
    Ok((n_individuals, n_traits))
}

fn finite_vec(values: &[f64], what: &'static str) -> KernelResult<()> {
    if values.iter().all(|v| v.is_finite()) {
        Ok(())
    } else {
        Err(what)
    }
}

/// Sequence length guard so alignment requests fit the body limit; the
/// kernel's own cell budget still bounds the score matrix.
fn check_align_size(seq_a: &str, seq_b: &str) -> KernelResult<()> {
    if seq_a.chars().count() > MAX_ALIGN_SEQ || seq_b.chars().count() > MAX_ALIGN_SEQ {
        return Err("alignment sequences exceed the length budget");
    }
    Ok(())
}

/// Run the method kernel over validated inputs. Returns canonical result
/// JSON. Errors are kernel messages; the cell maps them to denials.
pub fn run(inputs: &MethodInputs) -> KernelResult<serde_json::Value> {
    match inputs {
        MethodInputs::GrmVanRaden1(input) => {
            let matrix = input.to_matrix()?;
            let grm = crate::kinship::compute_grm_vanraden1(&matrix)?;
            let (n, flat) = (grm.rows(), grm.as_slice());
            let mut diag = 0.0;
            let mut off = 0.0;
            let mut off_n = 0usize;
            for i in 0..n {
                diag += flat[i + i * n];
                for j in (i + 1)..n {
                    off += flat[i + j * n];
                    off_n += 1;
                }
            }
            let result = GrmResult {
                matrix: matrix_view(&grm),
                n_markers_used: matrix.cols(),
                mean_diagonal: diag / n as f64,
                mean_off_diagonal: if off_n > 0 { off / off_n as f64 } else { 0.0 },
            };
            serde_json::to_value(result).map_err(|_| "result encoding failed")
        }
        MethodInputs::Gblup(input) => {
            let matrix = input.genotypes.to_matrix()?;
            if input.phenotypes.len() != matrix.rows() {
                return Err("phenotype count must match sample count");
            }
            finite_vec(&input.phenotypes, "phenotypes must be finite")?;
            let values =
                crate::blup_solver::compute_gblup(&matrix, &input.phenotypes, input.heritability)?;
            serde_json::to_value(GblupResult { values }).map_err(|_| "result encoding failed")
        }
        MethodInputs::Diversity(input) => {
            input.validate()?;
            let metrics = crate::diversity::calculate_diversity(
                &input.genotypes,
                input.n_samples,
                input.n_markers,
            )?;
            serde_json::to_value(metrics).map_err(|_| "result encoding failed")
        }
        MethodInputs::Fst(input) => {
            input.genotypes.validate()?;
            if input.population_ids.len() != input.genotypes.n_samples {
                return Err("one population id is required per sample");
            }
            let result = crate::diversity::calculate_fst(
                &input.genotypes.genotypes,
                &input.population_ids,
                input.genotypes.n_samples,
                input.genotypes.n_markers,
            )?;
            serde_json::to_value(result).map_err(|_| "result encoding failed")
        }
        MethodInputs::Pca(input) => {
            let matrix = input.genotypes.to_matrix()?;
            if matrix.rows() > MAX_PCA_DIM || matrix.cols() > MAX_PCA_DIM {
                return Err("PCA dimensions exceed the budget");
            }
            let pca =
                crate::pca_svd::compute_pca(&matrix, input.components, input.center, input.scale)?;
            let result = PcaResultView {
                scores: matrix_view(&pca.scores),
                loadings: matrix_view(&pca.loadings),
                variance: pca.variance,
                means: pca.means,
                scales: pca.scales,
            };
            serde_json::to_value(result).map_err(|_| "result encoding failed")
        }
        MethodInputs::SelectionRank(input) => {
            check_trait_dims(
                input.trait_values.len(),
                input.n_individuals,
                input.n_traits,
            )?;
            finite_vec(&input.trait_values, "trait values must be finite")?;
            let summary = crate::trait_stats::selection_rank_index(
                &input.trait_values,
                &input.economic_weights,
                input.n_individuals,
                input.n_traits,
            )?;
            serde_json::to_value(summary).map_err(|_| "result encoding failed")
        }
        MethodInputs::LdPair(input) => {
            if input.a.len() != input.b.len() || input.a.is_empty() {
                return Err("LD pair vectors must be non-empty and equally long");
            }
            if input.a.len() > MAX_LD_OBSERVATIONS {
                return Err("LD pair exceeds the observation budget");
            }
            finite_vec(&input.a, "LD inputs must be finite")?;
            finite_vec(&input.b, "LD inputs must be finite")?;
            let r_squared = crate::ld_analysis::compute_r2(&input.a, &input.b)?;
            serde_json::to_value(LdPairResult { r_squared }).map_err(|_| "result encoding failed")
        }
        MethodInputs::LdMatrix(input) => {
            let matrix = input.to_matrix()?;
            if matrix.cols() > MAX_LD_MATRIX_MARKERS {
                return Err("LD matrix markers exceed the budget");
            }
            let ld = crate::ld_analysis::compute_ld_matrix(&matrix)?;
            serde_json::to_value(ld).map_err(|_| "result encoding failed")
        }
        MethodInputs::AlignGlobal(input) => {
            check_align_size(&input.seq_a, &input.seq_b)?;
            let alignment = crate::sequence::needleman_wunsch(
                &input.seq_a,
                &input.seq_b,
                input.match_score,
                input.mismatch_score,
                input.gap_penalty,
            )?;
            serde_json::to_value(alignment).map_err(|_| "result encoding failed")
        }
        MethodInputs::AlignLocal(input) => {
            check_align_size(&input.seq_a, &input.seq_b)?;
            let alignment = crate::sequence::smith_waterman(
                &input.seq_a,
                &input.seq_b,
                input.match_score,
                input.mismatch_score,
                input.gap_penalty,
            )?;
            serde_json::to_value(alignment).map_err(|_| "result encoding failed")
        }
        MethodInputs::MotifScan(input) => {
            if input.genome.chars().count() > MAX_MOTIF_GENOME {
                return Err("genome exceeds the scan budget");
            }
            if input.motif.chars().count() > MAX_MOTIF_LEN {
                return Err("motif exceeds the scan budget");
            }
            let hits = crate::sequence::search_motif(&input.genome, &input.motif)?;
            serde_json::to_value(MotifScanResult { hits }).map_err(|_| "result encoding failed")
        }
        MethodInputs::RemlAi(input) => {
            let n = input.phenotypes.len();
            if n == 0 || n > MAX_REML_OBSERVATIONS {
                return Err("REML observations outside the cell budget");
            }
            finite_vec(&input.phenotypes, "phenotypes must be finite")?;
            if input.fixed_effects.rows != n {
                return Err("fixed-effects rows must match observation count");
            }
            if input.random_effects.rows != n {
                return Err("random-effects rows must match observation count");
            }
            let q = input.random_effects.cols;
            if q == 0 || q > MAX_REML_GROUPS {
                return Err("REML groups outside the cell budget");
            }
            if input.relationship.rows != q || input.relationship.cols != q {
                return Err("relationship matrix must be square over the groups");
            }
            if !(input.init_var_a.is_finite() && input.init_var_a > 0.0)
                || !(input.init_var_e.is_finite() && input.init_var_e > 0.0)
            {
                return Err("initial variances must be finite and positive");
            }
            if !(input.tolerance.is_finite() && input.tolerance > 0.0) {
                return Err("REML tolerance must be finite and positive");
            }
            if input.max_iterations == 0 || input.max_iterations > MAX_REML_ITERATIONS {
                return Err("REML iterations outside the cell budget");
            }
            let x = input.fixed_effects.to_column_major()?;
            let z = input.random_effects.to_column_major()?;
            let a = input.relationship.to_column_major()?;
            let outcome = crate::reml_engine::estimate_constrained(
                &input.phenotypes,
                &x,
                &z,
                &a,
                input.init_var_a,
                input.init_var_e,
                input.tolerance,
                input.max_iterations,
            )?;
            // Boundary optima arrive as exactly 0.0 from the certified
            // constrained solve; interior values pass through untouched.
            // h2 = 0 / ve = 0 is the same established ratio, now exact.
            let result = RemlAiResult {
                var_a: outcome.var_a,
                var_e: outcome.var_e,
                heritability: outcome.var_a / (outcome.var_a + outcome.var_e),
                converged: true,
                iterations: outcome.iterations,
                boundary_solution: outcome.boundary,
                boundary_kkt_score: outcome.kkt_residual,
            };
            serde_json::to_value(result).map_err(|_| "result encoding failed")
        }
        MethodInputs::BlupMme(input) => {
            let n = input.phenotypes.len();
            if n == 0 || n > MAX_BLUP_OBSERVATIONS {
                return Err("BLUP observations outside the cell budget");
            }
            finite_vec(&input.phenotypes, "phenotypes must be finite")?;
            if input.fixed_effects.rows != n {
                return Err("fixed-effects rows must match observation count");
            }
            if input.random_effects.rows != n {
                return Err("random-effects rows must match observation count");
            }
            let p = input.fixed_effects.cols;
            let q = input.random_effects.cols;
            if p == 0 || p > MAX_BLUP_GROUPS {
                return Err("BLUP fixed effects outside the cell budget");
            }
            if q == 0 || q > MAX_BLUP_GROUPS {
                return Err("BLUP groups outside the cell budget");
            }
            if input.relationship_inverse.rows != q || input.relationship_inverse.cols != q {
                return Err("precision matrix must be square over the groups");
            }
            // R = varE * I must stay invertible: a zero residual variance
            // has no Henderson representation and fails explicitly here,
            // never via epsilon substitution.
            if !input.var_e.is_finite() || input.var_e <= 0.0 {
                return Err("residual variance must be finite and positive");
            }
            // Negative additive variance is unrepresentable (the cell never
            // clips); exact zero is the certified boundary state.
            if !input.var_a.is_finite() || input.var_a < 0.0 {
                return Err("additive variance must be finite and non-negative");
            }
            let x = input.fixed_effects.to_column_major()?;
            let z = input.random_effects.to_column_major()?;
            let a_inv = input.relationship_inverse.to_column_major()?;
            // Uniform structural contract: the precision matrix must be
            // valid whether or not the solver below consumes it.
            crate::blup_solver::validate_precision(&a_inv, q)?;
            // The relationship diagonal rides the same order (actual
            // shipped A diagonal, inbreeding-aware): it defines the
            // per-individual genetic-variance denominator. Shape,
            // finiteness, and positivity fail closed here; the kernel
            // re-checks before use.
            if input.a_diagonal.len() != q {
                return Err("relationship diagonal must match the group count");
            }
            finite_vec(&input.a_diagonal, "relationship diagonal must be finite")?;
            if input.a_diagonal.iter().any(|v| *v <= 0.0) {
                return Err("relationship diagonal must be positive");
            }
            if input.var_a == 0.0 {
                // Boundary: G = varA * A = 0, so u_hat = 0 exactly by the
                // closed-form identity (no solver invoked, no epsilon).
                // Beta is the OLS BLUE under V = varE * I; rank-deficient
                // X still fails honestly through the direct solver.
                //
                // PEV is exactly zero here, not a default: the prediction
                // is 0 almost surely while the truth under the fitted
                // degenerate model (varA = 0) is 0 almost surely, so
                // Var(u_hat - u) = 0 by the same closed form. The
                // reliability ratio 0/0 is UNDEFINED, not zero: nulls
                // plus the explicit status, never a fabricated number.
                let beta = crate::blup_solver::ols_fixed_effects(&x, &input.phenotypes)?;
                let result = BlupMmeResult {
                    beta,
                    breeding_values: vec![0.0; q],
                    prediction_error_variance: vec![0.0; q],
                    reliability: vec![None; q],
                    reliability_status: reliability_status::UNDEFINED_ZERO_GENETIC_VARIANCE
                        .to_owned(),
                    boundary_solution: true,
                };
                return serde_json::to_value(result).map_err(|_| "result encoding failed");
            }
            let solved = crate::blup_solver::compute_blup_pev(
                &input.phenotypes,
                &x,
                &z,
                &a_inv,
                &input.a_diagonal,
                input.var_a,
                input.var_e,
            )?;
            let result = BlupMmeResult {
                beta: solved.beta,
                breeding_values: solved.u,
                prediction_error_variance: solved.pev,
                reliability: solved.reliability.into_iter().map(Some).collect(),
                reliability_status: reliability_status::DEFINED.to_owned(),
                boundary_solution: false,
            };
            serde_json::to_value(result).map_err(|_| "result encoding failed")
        }
        MethodInputs::PedigreeRelationship(input) => {
            let n = input.individuals.len();
            if n == 0 || n > MAX_PEDIGREE_INDIVIDUALS {
                return Err("pedigree population outside the cell budget");
            }
            if input.sires.len() != n || input.dams.len() != n {
                return Err("sire and dam lists must match the pedigree population");
            }
            // Identifier rules: non-empty, bounded, unique. Duplicates and
            // malformed ids fail closed here; topology (cycles, order,
            // self-parent, dangling references) fails inside the kernel.
            use std::collections::BTreeSet;
            let mut seen = BTreeSet::new();
            for id in &input.individuals {
                let trimmed = id.trim();
                if trimmed.is_empty() || trimmed.len() > MAX_PEDIGREE_ID_LEN {
                    return Err("pedigree identifiers must be non-empty and bounded");
                }
                if trimmed != id || !seen.insert(id.clone()) {
                    return Err("pedigree individuals must be unique and unpadded");
                }
            }
            let index_of = |id: &Option<String>| -> KernelResult<i32> {
                match id {
                    None => Ok(-1),
                    Some(raw) => {
                        let trimmed = raw.trim();
                        if trimmed.is_empty() || trimmed.len() > MAX_PEDIGREE_ID_LEN {
                            return Err("pedigree identifiers must be non-empty and bounded");
                        }
                        if trimmed != raw {
                            return Err("pedigree identifiers must be unique and unpadded");
                        }
                        input
                            .individuals
                            .iter()
                            .position(|member| member == raw)
                            .map(|pos| pos as i32)
                            .ok_or("sire and dam must be null or name a pedigree member")
                    }
                }
            };
            let mut sire_ids = Vec::with_capacity(n);
            let mut dam_ids = Vec::with_capacity(n);
            for i in 0..n {
                sire_ids.push(index_of(&input.sires[i])?);
                dam_ids.push(index_of(&input.dams[i])?);
            }
            let inverse = crate::pedigree::a_inverse(&sire_ids, &dam_ids)?;
            // The canonical matrix ships alongside the derived inverse so a
            // single pedigree computation defines the relationship model for
            // both downstream consumers (reml-ai takes A, blup-mme takes
            // A^-1). Recomputing the tabular form here is O(n^2) beside the
            // O(n^2) inverse already built; the kernel's single authoritative
            // mathematics is untouched.
            let canonical = crate::pedigree::a_matrix(&sire_ids, &dam_ids)?;
            let result = PedigreeResult {
                relationship: MatrixView {
                    rows: canonical.n,
                    cols: canonical.n,
                    values_row_major: canonical.matrix,
                },
                relationship_inverse: MatrixView {
                    rows: inverse.n,
                    cols: inverse.n,
                    values_row_major: inverse.inverse,
                },
                inbreeding: inverse.inbreeding,
            };
            serde_json::to_value(result).map_err(|_| "result encoding failed")
        }
    }
}

// ---------------------------------------------------------------------------
// Tolerance comparison and digests.
// ---------------------------------------------------------------------------

/// Approximate JSON equality: numbers within relative/absolute tolerance,
/// everything else exact (including shape and nulls).
pub fn json_approx_eq(a: &serde_json::Value, b: &serde_json::Value) -> bool {
    match (a, b) {
        (serde_json::Value::Number(x), serde_json::Value::Number(y)) => {
            let (x, y) = (
                x.as_f64().unwrap_or(f64::NAN),
                y.as_f64().unwrap_or(f64::NAN),
            );
            if x == y {
                return true;
            }
            if !x.is_finite() || !y.is_finite() {
                return false;
            }
            (x - y).abs() <= ABS_TOL + REL_TOL * x.abs().max(y.abs())
        }
        (serde_json::Value::Array(x), serde_json::Value::Array(y)) => {
            x.len() == y.len() && x.iter().zip(y.iter()).all(|(a, b)| json_approx_eq(a, b))
        }
        (serde_json::Value::Object(x), serde_json::Value::Object(y)) => {
            x.len() == y.len()
                && x.iter()
                    .all(|(k, v)| y.get(k).is_some_and(|w| json_approx_eq(v, w)))
        }
        _ => a == b,
    }
}

/// Canonical digest over method, kernel version, and canonical inputs.
/// Field order is fixed by the `MethodInputs` shapes, so client key order
/// cannot change the digest.
pub fn inputs_digest(method: ScientificMethod, inputs: &MethodInputs) -> String {
    let canonical = serde_json::to_string(inputs).unwrap_or_else(|_| "<unencodable>".to_owned());
    let encoding = format!(
        "{}|{}|{canonical}",
        method.as_str(),
        method.kernel_version()
    );
    Sha256::digest(encoding.as_bytes())
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

// ---------------------------------------------------------------------------
// Submit command and stored entry.
// ---------------------------------------------------------------------------

fn parse_optional_text(value: Option<String>, max_len: usize) -> Result<Option<String>, Denial> {
    match value {
        None => Ok(None),
        Some(raw) => {
            let trimmed = raw.trim();
            if trimmed.is_empty() || trimmed.len() > max_len {
                return Err(Denial::InvalidInput);
            }
            Ok(Some(trimmed.to_owned()))
        }
    }
}

fn parse_opaque_refs(value: Vec<String>) -> Result<Vec<String>, Denial> {
    use crate::types::{MAX_SOURCE_REFS, PublicId};
    let refs: Vec<String> = value
        .into_iter()
        .map(|raw| {
            let trimmed = raw.trim();
            if trimmed.is_empty() || trimmed.len() > 128 {
                return Err(Denial::InvalidInput);
            }
            PublicId::parse(trimmed)?;
            Ok(trimmed.to_owned())
        })
        .collect::<Result<_, Denial>>()?;
    if refs.len() > MAX_SOURCE_REFS {
        return Err(Denial::InvalidInput);
    }
    Ok(refs)
}

/// Submit command for the scientific family. Inputs arrive as raw JSON and
/// are validated into typed shapes here — never in SQL, never at read.
/// Kernel execution happens exactly once, in the cell's submit path; parse
/// checks identity (method/tag agreement, code, refs) but never runs the
/// kernel, so validation cannot double-execute.
#[derive(Debug, Clone)]
pub struct ScientificSubmit {
    pub public_id: PublicId,
    pub code: JobCode,
    pub method: ScientificMethod,
    pub inputs: MethodInputs,
    pub source_refs: Vec<String>,
    pub assumptions: Option<String>,
    pub idempotency_key: IdempotencyKey,
}

impl ScientificSubmit {
    pub fn parse(
        public_id: PublicId,
        code: impl AsRef<str>,
        method: impl AsRef<str>,
        inputs: serde_json::Value,
        source_refs: Vec<String>,
        assumptions: Option<String>,
        idempotency_key: IdempotencyKey,
    ) -> Result<Self, Denial> {
        let method = ScientificMethod::parse(method.as_ref()).ok_or(Denial::InvalidInput)?;
        let inputs: MethodInputs =
            serde_json::from_value(inputs).map_err(|_| Denial::InvalidInput)?;
        if inputs.method() != method {
            return Err(Denial::InvalidInput);
        }
        Ok(Self {
            public_id,
            code: JobCode::parse(code)?,
            method,
            inputs,
            source_refs: parse_opaque_refs(source_refs)?,
            assumptions: parse_optional_text(assumptions, 1000)?,
            idempotency_key,
        })
    }

    pub fn assumptions_or_default(&self) -> String {
        self.assumptions.clone().unwrap_or_else(|| {
            format!(
                "{} default assumptions: {} kernel; inputs validated at registration; \
                 float results verify within rel {} abs {}; recompute from stored inputs.",
                self.method.as_str(),
                self.method.kernel_version(),
                REL_TOL,
                ABS_TOL
            )
        })
    }
}

/// One stored scientific job: typed inputs, kernel result, and the
/// provenance to recompute it. No `Eq`: results carry floats.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ScientificEntry {
    pub public_id: PublicId,
    pub tenant_id: bij_kernel::TenantId,
    pub code: JobCode,
    pub method: String,
    pub kernel_version: String,
    pub inputs_digest: String,
    pub inputs: serde_json::Value,
    pub result: serde_json::Value,
    pub source_refs: Vec<String>,
    pub assumptions: String,
    pub tolerance: String,
    pub idempotency_key: IdempotencyKey,
    pub actor_id: String,
    pub schema_version: String,
}

impl ScientificEntry {
    pub fn tolerance_spec() -> String {
        format!("rel {REL_TOL} abs {ABS_TOL}")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn geno_input() -> MethodInputs {
        MethodInputs::GrmVanRaden1(GenotypeMatrixInput {
            genotypes: vec![0, 1, 2, 1, 1, 0, 2, 0, 1],
            n_samples: 3,
            n_markers: 3,
        })
    }

    #[test]
    fn method_vocabulary_is_fixed() {
        assert_eq!(
            ScientificMethod::parse("grm-vanraden1"),
            Some(ScientificMethod::GrmVanRaden1)
        );
        assert_eq!(ScientificMethod::parse("mcmaster-wilhelm"), None);
        assert_eq!(ScientificMethod::parse(""), None);
        assert_eq!(
            ScientificMethod::parse("reml-ai"),
            Some(ScientificMethod::RemlAi)
        );
        assert_eq!(
            ScientificMethod::parse("blup-mme"),
            Some(ScientificMethod::BlupMme)
        );
        assert_eq!(
            ScientificMethod::parse("pedigree-relationship"),
            Some(ScientificMethod::PedigreeRelationship)
        );
        assert_eq!(ScientificMethod::all().len(), 14);
        assert_eq!(ScientificMethod::Gblup.kernel_version(), "blup-1");
        assert_eq!(ScientificMethod::BlupMme.kernel_version(), "blup-1");
        assert_eq!(
            ScientificMethod::PedigreeRelationship.kernel_version(),
            "pedigree-1"
        );
        assert_eq!(ScientificMethod::RemlAi.kernel_version(), "reml-1");
    }

    #[test]
    fn float_text_round_trip_is_exact() {
        // Regression: decimal->f64 parsing must be correctly rounded.
        // "3.9400000000005613" is 10x nearer to ...075 than to the
        // adjacent ...076; a fast-path parser returning ...076 silently
        // forks deterministic intent identity (duplicate jobs for one
        // intent) and shifts served values off their stored bits. The
        // workspace enables serde_json/float_roundtrip to pin this.
        let v: f64 = serde_json::from_str("3.9400000000005613").unwrap();
        assert_eq!(v.to_bits(), 0x400F851EB851F075);
        assert_eq!(serde_json::to_string(&v).unwrap(), "3.9400000000005613");
        let w: f64 = serde_json::from_str("3.9400000000005617").unwrap();
        assert_eq!(w.to_bits(), 0x400F851EB851F076);
        assert_ne!(v, w);
    }

    #[test]
    fn grm_runs_and_digests_are_stable() {
        let inputs = geno_input();
        let first = run(&inputs).unwrap();
        let second = run(&inputs).unwrap();
        assert!(json_approx_eq(&first, &second));
        let d1 = inputs_digest(ScientificMethod::GrmVanRaden1, &inputs);
        let d2 = inputs_digest(ScientificMethod::GrmVanRaden1, &inputs);
        assert_eq!(d1, d2);
        assert_eq!(d1.len(), 64);
        // Result carries the expected shape.
        assert_eq!(first["matrix"]["rows"], 3);
        assert!(first["meanDiagonal"].as_f64().unwrap() > 0.0);
    }

    #[test]
    fn budgets_fail_closed() {
        let big = MethodInputs::GrmVanRaden1(GenotypeMatrixInput {
            genotypes: vec![0; MAX_GENOTYPE_CELLS + 1],
            n_samples: 1,
            n_markers: MAX_GENOTYPE_CELLS + 1,
        });
        assert!(run(&big).is_err());
        let missing = MethodInputs::GrmVanRaden1(GenotypeMatrixInput {
            genotypes: vec![0, -1, 2, 1],
            n_samples: 2,
            n_markers: 2,
        });
        assert!(run(&missing).is_err());
    }

    #[test]
    fn tolerance_band_accepts_float_noise_rejects_drift() {
        let a = serde_json::json!({"v": 1.0, "w": [1.0, 2.0], "s": "x", "n": null});
        let noisy =
            serde_json::json!({"v": 1.0 + 1e-12, "w": [1.0, 2.0 + 1e-13], "s": "x", "n": null});
        assert!(json_approx_eq(&a, &noisy));
        let drifted = serde_json::json!({"v": 1.5, "w": [1.0, 2.0], "s": "x", "n": null});
        assert!(!json_approx_eq(&a, &drifted));
        let misshaped = serde_json::json!({"v": 1.0});
        assert!(!json_approx_eq(&a, &misshaped));
        let nonfinite = serde_json::json!({"v": f64::NAN});
        assert!(!json_approx_eq(&a, &nonfinite));
    }

    #[test]
    fn submit_rejects_method_input_mismatch() {
        let bodies = serde_json::json!({"kind": "grm-vanraden1",
            "genotypes": [0, 1], "nSamples": 1, "nMarkers": 2});
        // Positive control: tagged + flattened JSON parses into typed inputs.
        let parsed: MethodInputs = serde_json::from_value(bodies.clone()).unwrap();
        assert_eq!(parsed.method(), ScientificMethod::GrmVanRaden1);
        // ...but not under a different method name.
        let err = ScientificSubmit::parse(
            PublicId::new_uuid7(),
            "J-1",
            "gblup",
            bodies,
            vec![],
            None,
            IdempotencyKey::parse("sci-test-01").unwrap(),
        );
        assert!(err.is_err());
    }

    #[test]
    fn parse_does_not_execute_the_kernel() {
        // Degenerate GRM (no marker variation) fails at run time, but parse
        // only checks identity — so parse succeeds and run fails. This pins
        // the execute-exactly-once structure: validation never runs kernels.
        let body = serde_json::json!({"kind": "grm-vanraden1",
            "genotypes": [0, 0, 0, 0], "nSamples": 2, "nMarkers": 2});
        let cmd = ScientificSubmit::parse(
            PublicId::new_uuid7(),
            "J-1",
            "grm-vanraden1",
            body,
            vec![],
            None,
            IdempotencyKey::parse("sci-test-02").unwrap(),
        )
        .unwrap();
        assert!(run(&cmd.inputs).is_err());
    }

    #[test]
    fn pca_and_sequence_run_end_to_end() {
        let pca = MethodInputs::Pca(PcaInput {
            genotypes: GenotypeMatrixInput {
                genotypes: vec![0, 1, 2, 1, 2, 0, 1, 0, 2, 2, 1, 0],
                n_samples: 4,
                n_markers: 3,
            },
            components: 2,
            center: true,
            scale: false,
        });
        let out = run(&pca).unwrap();
        assert_eq!(out["scores"]["rows"], 4);
        let aln = MethodInputs::AlignGlobal(AlignInput {
            seq_a: "ACGT".into(),
            seq_b: "AGT".into(),
            match_score: 2,
            mismatch_score: -1,
            gap_penalty: -2,
        });
        let routed = run(&aln).unwrap();
        assert_eq!(routed["score"], 4);
    }

    #[test]
    fn ld_matrix_runs_with_undefined_aware_entries() {
        let ld = MethodInputs::LdMatrix(GenotypeMatrixInput {
            genotypes: vec![0, 1, 2, 1, 2, 0, 2, 0, 1],
            n_samples: 3,
            n_markers: 3,
        });
        let out = run(&ld).unwrap();
        assert_eq!(out["markers"], 3);
        assert_eq!(out["values"].as_array().unwrap().len(), 9);
        // Diagonal of a varying marker is defined (r² with itself, up to
        // float noise — the tolerance band exists for exactly this).
        let diag = out["values"][0].as_f64().unwrap();
        assert!((diag - 1.0).abs() < 1e-9);
    }

    /// Structured REML fixture: 12 observations, 2 one-hot environments,
    /// 3 one-hot genotypes, identity relationship. Phenotypes carry a
    /// strong genotype signal (effects +2/0/-2) plus small hand-listed
    /// noise, so AI-REML must converge to a high heritability. Values are
    /// fixed literals, not generated data.
    fn reml_fixture() -> MethodInputs {
        let phenotypes = vec![
            13.2, 10.9, 9.3, 10.8, 9.1, 6.7, 13.1, 11.2, 8.9, 10.9, 8.8, 7.2,
        ];
        // Row i: environment (i / 3) % 2, one-hot over [e0, e1].
        let fixed_effects = MatrixView {
            rows: 12,
            cols: 2,
            values_row_major: (0..12)
                .flat_map(|i| {
                    if (i / 3) % 2 == 0 {
                        [1.0, 0.0]
                    } else {
                        [0.0, 1.0]
                    }
                })
                .collect(),
        };
        // Row i: genotype i % 3, one-hot over [g0, g1, g2].
        let random_effects = MatrixView {
            rows: 12,
            cols: 3,
            values_row_major: (0..12)
                .flat_map(|i| {
                    let mut row = [0.0, 0.0, 0.0];
                    row[i % 3] = 1.0;
                    row
                })
                .collect(),
        };
        let relationship = MatrixView {
            rows: 3,
            cols: 3,
            values_row_major: vec![1.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0],
        };
        MethodInputs::RemlAi(RemlAiInput {
            phenotypes,
            fixed_effects,
            random_effects,
            relationship,
            init_var_a: 1.0,
            init_var_e: 1.0,
            tolerance: 1e-8,
            max_iterations: 100,
        })
    }

    #[test]
    fn reml_ai_converges_on_structured_data() {
        let inputs = reml_fixture();
        assert_eq!(inputs.method(), ScientificMethod::RemlAi);
        let first = run(&inputs).unwrap();
        let second = run(&inputs).unwrap();
        assert!(json_approx_eq(&first, &second));
        // Strong genotype signal: most phenotypic variance is additive.
        let var_a = first["varA"].as_f64().unwrap();
        let var_e = first["varE"].as_f64().unwrap();
        let h2 = first["heritability"].as_f64().unwrap();
        assert!(var_a > 0.0 && var_e > 0.0);
        assert!(var_a > var_e);
        assert!((h2 - var_a / (var_a + var_e)).abs() < 1e-12);
        assert!(h2 > 0.9 && h2 < 1.0);
        assert_eq!(first["converged"], true);
        // Interior solutions carry no boundary marking.
        assert_eq!(first["boundarySolution"], false);
        assert_eq!(first["boundaryKktScore"], 0.0);
        let iters = first["iterations"].as_u64().unwrap();
        assert!((1..=100).contains(&iters));
        let d1 = inputs_digest(ScientificMethod::RemlAi, &inputs);
        let d2 = inputs_digest(ScientificMethod::RemlAi, &inputs);
        assert_eq!(d1, d2);
        assert_eq!(d1.len(), 64);
    }

    #[test]
    fn reml_ai_rejects_invalid_inputs() {
        // NaN phenotype fails closed.
        let mut nan = reml_fixture();
        if let MethodInputs::RemlAi(ref mut input) = nan {
            input.phenotypes[0] = f64::NAN;
        }
        assert!(run(&nan).is_err());
        // Nonfinite matrix entry fails closed at the boundary conversion.
        let mut inf = reml_fixture();
        if let MethodInputs::RemlAi(ref mut input) = inf {
            input.random_effects.values_row_major[0] = f64::INFINITY;
        }
        assert!(run(&inf).is_err());
        // Design rows must match the observation count.
        let mut short = reml_fixture();
        if let MethodInputs::RemlAi(ref mut input) = short {
            input.fixed_effects.rows = 11;
        }
        assert!(run(&short).is_err());
        // Relationship must be square over the groups.
        let mut rect = reml_fixture();
        if let MethodInputs::RemlAi(ref mut input) = rect {
            input.relationship.cols = 2;
            input.relationship.values_row_major.truncate(6);
        }
        assert!(run(&rect).is_err());
        // Algorithm controls: non-positive inits, tolerance, iterations.
        for tweak in [
            |input: &mut RemlAiInput| input.init_var_a = 0.0,
            |input: &mut RemlAiInput| input.init_var_e = -1.0,
            |input: &mut RemlAiInput| input.tolerance = 0.0,
            |input: &mut RemlAiInput| input.tolerance = f64::NAN,
            |input: &mut RemlAiInput| input.max_iterations = 0,
            |input: &mut RemlAiInput| input.max_iterations = MAX_REML_ITERATIONS + 1,
        ] {
            let mut bad = reml_fixture();
            if let MethodInputs::RemlAi(ref mut input) = bad {
                tweak(input);
            }
            assert!(run(&bad).is_err());
        }
    }

    #[test]
    fn reml_ai_budgets_fail_closed() {
        let mut big = reml_fixture();
        if let MethodInputs::RemlAi(ref mut input) = big {
            input.phenotypes = vec![1.0; MAX_REML_OBSERVATIONS + 1];
        }
        assert!(run(&big).is_err());
        let mut wide = reml_fixture();
        if let MethodInputs::RemlAi(ref mut input) = wide {
            let q = MAX_REML_GROUPS + 1;
            input.random_effects = MatrixView {
                rows: 12,
                cols: q,
                values_row_major: vec![0.0; 12 * q],
            };
        }
        assert!(run(&wide).is_err());
    }

    /// Real repository data: 15 rice grain-yield observations (5 genotypes
    /// x 3 studies) that refused estimation before boundary hardening. Row
    /// r carries genotype r / 3 and study r % 3. ANOVA shows MSgeno < MSerr
    /// (negative unconstrained va from GxE crossover), so the constrained
    /// optimum sits exactly on the varA = 0 wall.
    fn reml_rice_fixture() -> MethodInputs {
        let phenotypes = vec![
            6851.13, 3540.41, 4811.04, 5754.52, 7219.83, 5143.83, 5706.27, 4590.41, 4258.77,
            4729.97, 5018.59, 5048.77, 3766.88, 6717.30, 7193.18,
        ];
        let fixed_effects = MatrixView {
            rows: 15,
            cols: 3,
            values_row_major: (0..15)
                .flat_map(|r| {
                    let mut row = [0.0, 0.0, 0.0];
                    row[r % 3] = 1.0;
                    row
                })
                .collect(),
        };
        let random_effects = MatrixView {
            rows: 15,
            cols: 5,
            values_row_major: (0..15)
                .flat_map(|r| {
                    let mut row = [0.0; 5];
                    row[r / 3] = 1.0;
                    row
                })
                .collect(),
        };
        let relationship = MatrixView {
            rows: 5,
            cols: 5,
            values_row_major: (0..5)
                .flat_map(|i| (0..5).map(move |j| if i == j { 1.0 } else { 0.0 }))
                .collect(),
        };
        let mean = phenotypes.iter().sum::<f64>() / phenotypes.len() as f64;
        let var_p =
            phenotypes.iter().map(|v| (v - mean).powi(2)).sum::<f64>() / phenotypes.len() as f64;
        MethodInputs::RemlAi(RemlAiInput {
            phenotypes,
            fixed_effects,
            random_effects,
            relationship,
            init_var_a: var_p / 2.0,
            init_var_e: var_p / 2.0,
            tolerance: 1e-8,
            max_iterations: 100,
        })
    }

    /// Weak-signal fixture: all three genotype means are exactly 10.0 while
    /// within-genotype noise is large, so between-genotype MS is zero and
    /// the unconstrained optimum is negative. Same 12-observation design
    /// as the interior fixture — only the phenotypes differ.
    fn reml_weak_signal_fixture() -> MethodInputs {
        let phenotypes = vec![
            12.0, 10.2, 8.0, 8.0, 9.8, 12.0, 12.0, 10.2, 8.0, 8.0, 9.8, 12.0,
        ];
        let mut inputs = reml_fixture();
        if let MethodInputs::RemlAi(ref mut input) = inputs {
            input.phenotypes = phenotypes;
            input.init_var_a = 0.5;
            input.init_var_e = 0.5;
        }
        inputs
    }

    fn assert_boundary(out: &serde_json::Value, max_iter: usize) {
        // Exact zero from the certified solve — never a clipped negative.
        assert_eq!(out["varA"], 0.0);
        assert!(out["varE"].as_f64().unwrap() > 0.0);
        assert_eq!(out["heritability"], 0.0);
        assert_eq!(out["converged"], true);
        assert_eq!(out["boundarySolution"], true);
        // KKT direction: non-positive residual means no ascent is
        // available by increasing varA — the boundary certificate.
        assert!(out["boundaryKktScore"].as_f64().unwrap() <= 0.0);
        let iters = out["iterations"].as_u64().unwrap() as usize;
        assert!(iters <= 2 * max_iter);
        // Deterministic: recomputation agrees.
    }

    #[test]
    fn reml_ai_rice_boundary_is_exact_and_certified() {
        let inputs = reml_rice_fixture();
        let first = run(&inputs).unwrap();
        let second = run(&inputs).unwrap();
        assert!(json_approx_eq(&first, &second));
        assert_boundary(&first, 100);
        // Residual variance matches the closed-form answer for va = 0
        // (residual SS after environment means over n - p degrees).
        let var_e = first["varE"].as_f64().unwrap();
        assert!((var_e - 1_644_416.84).abs() < 1.0);
        let d1 = inputs_digest(ScientificMethod::RemlAi, &inputs);
        let d2 = inputs_digest(ScientificMethod::RemlAi, &inputs);
        assert_eq!(d1, d2);
    }

    #[test]
    fn reml_ai_weak_signal_boundary_without_path_pinning() {
        // Zero between-genotype signal must resolve to the boundary state
        // regardless of which optimizer exit (wall or dust) finds it.
        let inputs = reml_weak_signal_fixture();
        let out = run(&inputs).unwrap();
        assert_boundary(&out, 100);
    }

    #[test]
    fn reml_ai_unidentifiable_design_stays_rejected() {
        // Single unreplicated study with A = I: K = ZZ' = I, so
        // V = (varA + varE) * I and the components cannot be separated.
        // This is NON_IDENTIFIABLE_MODEL, not a boundary — it must stay a
        // failure even though boundary machinery now exists.
        let inputs = MethodInputs::RemlAi(RemlAiInput {
            phenotypes: vec![1.0, 2.0, 3.0, 4.0, 5.0],
            fixed_effects: MatrixView {
                rows: 5,
                cols: 1,
                values_row_major: vec![1.0; 5],
            },
            random_effects: MatrixView {
                rows: 5,
                cols: 5,
                values_row_major: (0..5)
                    .flat_map(|i| (0..5).map(move |j| if i == j { 1.0 } else { 0.0 }))
                    .collect(),
            },
            relationship: MatrixView {
                rows: 5,
                cols: 5,
                values_row_major: (0..5)
                    .flat_map(|i| (0..5).map(move |j| if i == j { 1.0 } else { 0.0 }))
                    .collect(),
            },
            init_var_a: 1.0,
            init_var_e: 1.0,
            tolerance: 1e-8,
            max_iterations: 100,
        });
        assert_eq!(
            run(&inputs),
            Err("variance components are not numerically identifiable")
        );
    }

    #[test]
    fn reml_ai_failures_never_become_results() {
        // Rank-deficient fixed effects (duplicated column): the kernel
        // cannot form the projection, so the submission fails instead of
        // storing a spurious estimate.
        let mut rank = reml_fixture();
        if let MethodInputs::RemlAi(ref mut input) = rank {
            input.fixed_effects = MatrixView {
                rows: 12,
                cols: 2,
                values_row_major: vec![1.0; 24],
            };
        }
        assert!(run(&rank).is_err());
        // One iteration with a strict tolerance cannot converge from
        // far-off inits: non-convergence is an error, not a default. This
        // also pins the KKT gate: the fixture carries a strong interior
        // signal, so the boundary recovery must reject it (ascent remains
        // available) and the original failure must survive.
        let mut starved = reml_fixture();
        if let MethodInputs::RemlAi(ref mut input) = starved {
            input.init_var_a = 100.0;
            input.init_var_e = 0.001;
            input.tolerance = 1e-15;
            input.max_iterations = 1;
        }
        assert!(run(&starved).is_err());
        // Method/tag disagreement fails at parse, before any kernel work.
        let body = serde_json::json!({"kind": "gblup",
            "genotypes": [0, 1], "nSamples": 1, "nMarkers": 2,
            "phenotypes": [1.0], "heritability": 0.5});
        let err = ScientificSubmit::parse(
            PublicId::new_uuid7(),
            "REML-TAG-1",
            "reml-ai",
            body,
            vec![],
            None,
            IdempotencyKey::parse("sci-test-reml").unwrap(),
        );
        assert!(err.is_err());
    }
}

#[cfg(test)]
mod blup_mme_tests {
    use super::*;

    /// Shared 12-observation design (same one-hot environments/genotypes as
    /// the REML interior fixture): row i carries environment (i / 3) % 2
    /// and genotype i % 3; relationship precision is identity (A = I, so
    /// A^-1 = I — the no-pedigree policy of the current lineage).
    fn blup_fixture(phenotypes: Vec<f64>, var_a: f64, var_e: f64) -> MethodInputs {
        let fixed = MatrixView {
            rows: 12,
            cols: 2,
            values_row_major: (0..12)
                .flat_map(|i| {
                    if (i / 3) % 2 == 0 {
                        [1.0, 0.0]
                    } else {
                        [0.0, 1.0]
                    }
                })
                .collect(),
        };
        let random = MatrixView {
            rows: 12,
            cols: 3,
            values_row_major: (0..12)
                .flat_map(|i| {
                    let mut row = [0.0, 0.0, 0.0];
                    row[i % 3] = 1.0;
                    row
                })
                .collect(),
        };
        let precision = MatrixView {
            rows: 3,
            cols: 3,
            values_row_major: vec![1.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0],
        };
        MethodInputs::BlupMme(BlupMmeInput {
            phenotypes,
            fixed_effects: fixed,
            random_effects: random,
            relationship_inverse: precision,
            a_diagonal: vec![1.0; 3],
            var_a,
            var_e,
        })
    }

    fn interior_phenotypes() -> Vec<f64> {
        vec![
            13.2, 10.9, 9.3, 10.8, 9.1, 6.7, 13.1, 11.2, 8.9, 10.9, 8.8, 7.2,
        ]
    }

    #[test]
    fn blup_mme_tiny_case_matches_hand_solve() {
        // n=2, intercept-only X, Z=I_2, A^-1=I_2, y=[3,1], va=ve=1.
        // C = [[2,1,1],[1,2,0],[1,0,2]], rhs=[4,3,1] solves by hand to
        // beta=[2.0], u=[0.5,-0.5] (textbook lambda=1 shrinkage of the
        // +-1 deviations). Verifies the assembled blocks, not just code
        // that runs.
        let inputs = MethodInputs::BlupMme(BlupMmeInput {
            phenotypes: vec![3.0, 1.0],
            fixed_effects: MatrixView {
                rows: 2,
                cols: 1,
                values_row_major: vec![1.0, 1.0],
            },
            random_effects: MatrixView {
                rows: 2,
                cols: 2,
                values_row_major: vec![1.0, 0.0, 0.0, 1.0],
            },
            relationship_inverse: MatrixView {
                rows: 2,
                cols: 2,
                values_row_major: vec![1.0, 0.0, 0.0, 1.0],
            },
            a_diagonal: vec![1.0; 2],
            var_a: 1.0,
            var_e: 1.0,
        });
        assert_eq!(inputs.method(), ScientificMethod::BlupMme);
        let out = run(&inputs).unwrap();
        let beta = out["beta"].as_array().unwrap();
        let u = out["breedingValues"].as_array().unwrap();
        assert_eq!(beta.len(), 1);
        assert_eq!(u.len(), 2);
        assert!((beta[0].as_f64().unwrap() - 2.0).abs() < 1e-9);
        assert!((u[0].as_f64().unwrap() - 0.5).abs() < 1e-9);
        assert!((u[1].as_f64().unwrap() + 0.5).abs() < 1e-9);
        assert_eq!(out["boundarySolution"], false);
    }

    #[test]
    fn blup_mme_interior_fixture_recovers_genotype_signal() {
        // Variances are the REML-established estimates for this data
        // (varA ~= 3.94, varE ~= 0.04): the REML -> BLUP parameter flow.
        let inputs = blup_fixture(interior_phenotypes(), 3.94, 0.04);
        let first = run(&inputs).unwrap();
        let second = run(&inputs).unwrap();
        assert!(json_approx_eq(&first, &second));
        let u = first["breedingValues"].as_array().unwrap();
        assert_eq!(u.len(), 3);
        let u: Vec<f64> = u.iter().map(|v| v.as_f64().unwrap()).collect();
        assert!(u.iter().all(|v| v.is_finite()));
        // True effects +2/0/-2 surface in order with correct signs.
        assert!(u[0] > u[1] && u[1] > u[2]);
        assert!(u[0] > 0.0 && u[2] < 0.0);
        let beta = first["beta"].as_array().unwrap();
        assert_eq!(beta.len(), 2);
        assert_eq!(first["boundarySolution"], false);
        let d1 = inputs_digest(ScientificMethod::BlupMme, &inputs);
        assert_eq!(d1.len(), 64);
        assert_eq!(d1, inputs_digest(ScientificMethod::BlupMme, &inputs));
    }

    #[test]
    fn blup_mme_row_order_flows_positionally() {
        // Swapping two phenotype rows (across environments) must change
        // the fixed effects: rows are positional, never re-sorted.
        let inputs = blup_fixture(interior_phenotypes(), 3.94, 0.04);
        let base = run(&inputs).unwrap();
        let mut swapped = interior_phenotypes();
        swapped.swap(0, 3);
        let moved = run(&blup_fixture(swapped, 3.94, 0.04)).unwrap();
        assert_ne!(base["beta"], moved["beta"]);
    }

    #[test]
    fn blup_mme_rejects_invalid_inputs() {
        let mut nan = blup_fixture(interior_phenotypes(), 3.94, 0.04);
        if let MethodInputs::BlupMme(ref mut input) = nan {
            input.phenotypes[0] = f64::NAN;
        }
        assert!(run(&nan).is_err());
        let mut short = blup_fixture(interior_phenotypes(), 3.94, 0.04);
        if let MethodInputs::BlupMme(ref mut input) = short {
            input.fixed_effects.rows = 11;
        }
        assert!(run(&short).is_err());
        let mut rect = blup_fixture(interior_phenotypes(), 3.94, 0.04);
        if let MethodInputs::BlupMme(ref mut input) = rect {
            input.relationship_inverse.cols = 2;
            input.relationship_inverse.values_row_major.truncate(6);
        }
        assert!(run(&rect).is_err());
        // Negative additive variance is unrepresentable (never clipped);
        // zero residual has no Henderson representation (never epsilon).
        for tweak in [
            |input: &mut BlupMmeInput| input.var_a = -0.5,
            |input: &mut BlupMmeInput| input.var_a = f64::NAN,
            |input: &mut BlupMmeInput| input.var_e = 0.0,
            |input: &mut BlupMmeInput| input.var_e = -1.0,
            |input: &mut BlupMmeInput| input.var_e = f64::INFINITY,
        ] {
            let mut bad = blup_fixture(interior_phenotypes(), 3.94, 0.04);
            if let MethodInputs::BlupMme(ref mut input) = bad {
                tweak(input);
            }
            assert!(run(&bad).is_err());
        }
        // Budgets fail closed.
        let mut big = blup_fixture(vec![1.0; MAX_BLUP_OBSERVATIONS + 1], 1.0, 1.0);
        if let MethodInputs::BlupMme(ref mut input) = big {
            input.fixed_effects = MatrixView {
                rows: MAX_BLUP_OBSERVATIONS + 1,
                cols: 1,
                values_row_major: vec![1.0; MAX_BLUP_OBSERVATIONS + 1],
            };
            input.random_effects = MatrixView {
                rows: MAX_BLUP_OBSERVATIONS + 1,
                cols: 1,
                values_row_major: vec![1.0; MAX_BLUP_OBSERVATIONS + 1],
            };
        }
        assert!(run(&big).is_err());
    }

    #[test]
    fn blup_mme_boundary_is_exact_zero_without_solver() {
        // varA = 0 with ve > 0: u is exactly zero by closed form, beta is
        // the OLS BLUE (env means ~10.07/~9.93 on the weak fixture).
        let weak = vec![
            12.0, 10.2, 8.0, 8.0, 9.8, 12.0, 12.0, 10.2, 8.0, 8.0, 9.8, 12.0,
        ];
        let out = run(&blup_fixture(weak, 0.0, 0.5)).unwrap();
        assert_eq!(out["boundarySolution"], true);
        let u = out["breedingValues"].as_array().unwrap();
        assert_eq!(u.len(), 3);
        for v in u {
            assert_eq!(*v, serde_json::json!(0.0));
        }
        let beta = out["beta"].as_array().unwrap();
        assert_eq!(beta.len(), 2);
        let b: Vec<f64> = beta.iter().map(|v| v.as_f64().unwrap()).collect();
        assert!((b[0] - 10.0667).abs() < 1e-3);
        assert!((b[1] - 9.9333).abs() < 1e-3);
        // Uniform structural contract: a malformed precision matrix fails
        // even on the boundary path, which never consumes it.
        let mut bad_a = blup_fixture(interior_phenotypes(), 0.0, 0.5);
        if let MethodInputs::BlupMme(ref mut input) = bad_a {
            input.relationship_inverse.values_row_major = vec![0.0; 9];
        }
        assert!(run(&bad_a).is_err());
    }

    #[test]
    fn blup_mme_degenerate_model_stays_rejected() {
        // Rank-deficient fixed effects (duplicated column): the Henderson
        // system is singular, so the submission fails instead of storing
        // pseudo-inverse fabrications.
        let mut rank = blup_fixture(interior_phenotypes(), 3.94, 0.04);
        if let MethodInputs::BlupMme(ref mut input) = rank {
            input.fixed_effects = MatrixView {
                rows: 12,
                cols: 2,
                values_row_major: vec![1.0; 24],
            };
        }
        assert!(run(&rank).is_err());
        // Method/tag disagreement fails at parse.
        let body = serde_json::json!({"kind": "gblup",
            "genotypes": [0, 1], "nSamples": 1, "nMarkers": 2,
            "phenotypes": [1.0], "heritability": 0.5});
        let err = ScientificSubmit::parse(
            PublicId::new_uuid7(),
            "BLUP-TAG-1",
            "blup-mme",
            body,
            vec![],
            None,
            IdempotencyKey::parse("sci-test-blup").unwrap(),
        );
        assert!(err.is_err());
    }

    fn pev_of(out: &serde_json::Value) -> Vec<f64> {
        out["predictionErrorVariance"]
            .as_array()
            .unwrap()
            .iter()
            .map(|v| v.as_f64().unwrap())
            .collect()
    }

    fn rel_of(out: &serde_json::Value) -> Vec<Option<f64>> {
        out["reliability"]
            .as_array()
            .unwrap()
            .iter()
            .map(|v| v.as_f64())
            .collect()
    }

    #[test]
    fn blup_mme_tiny_case_pev_matches_hand_inverse() {
        // Same hand-solved fixture as the EBV golden (n=2, intercept X,
        // Z=I_2, A^-1=I_2, y=[3,1], va=ve=1): C^-1's random block is
        // [[3/4, ...], [..., 3/4]] by hand (det C = 4, both diagonal
        // cofactors 3), so PEV = [0.75, 0.75] and r = [0.25, 0.25].
        // This pins actual values to an independent reference, not just
        // positivity — and proves fixed-effect uncertainty is included:
        // pretending beta known would give (Z'Z + I)^-1 = 0.5, not 0.75.
        let inputs = MethodInputs::BlupMme(BlupMmeInput {
            phenotypes: vec![3.0, 1.0],
            fixed_effects: MatrixView {
                rows: 2,
                cols: 1,
                values_row_major: vec![1.0, 1.0],
            },
            random_effects: MatrixView {
                rows: 2,
                cols: 2,
                values_row_major: vec![1.0, 0.0, 0.0, 1.0],
            },
            relationship_inverse: MatrixView {
                rows: 2,
                cols: 2,
                values_row_major: vec![1.0, 0.0, 0.0, 1.0],
            },
            a_diagonal: vec![1.0, 1.0],
            var_a: 1.0,
            var_e: 1.0,
        });
        let out = run(&inputs).unwrap();
        let pev = pev_of(&out);
        assert_eq!(pev.len(), 2);
        for value in &pev {
            assert!((value - 0.75).abs() < 1e-9, "PEV = {value}, want 0.75");
        }
        let naive_conditional = 0.5;
        assert!((pev[0] - naive_conditional).abs() > 0.1);
        let rel = rel_of(&out);
        assert_eq!(rel.len(), 2);
        for value in rel.iter().flatten() {
            assert!((value - 0.25).abs() < 1e-9, "r = {value}, want 0.25");
        }
        assert_eq!(out["reliabilityStatus"], "DEFINED");
        assert_eq!(out["boundarySolution"], false);
    }

    #[test]
    fn blup_mme_pev_matches_independent_lu_reference() {
        // Same interior fixture solved two ways: production (one
        // Cholesky + triangular solves) vs an independent reference
        // built here from partial-pivot LU (`solve`) per unit vector.
        // Different factorization, same mathematics — agreement pins the
        // implementation, not the algorithm family.
        use crate::pca_svd::{Matrix, solve as lu_solve};
        let inputs = blup_fixture(interior_phenotypes(), 3.94, 0.04);
        let out = run(&inputs).unwrap();
        let pev = pev_of(&out);
        assert_eq!(pev.len(), 3);
        // Rebuild C independently: X'X/X'Z/Z'Z blocks plus lambda*I.
        let x = Matrix::new(12, 2, {
            let mut data = vec![0.0; 24];
            for i in 0..12 {
                let e = if (i / 3) % 2 == 0 { 0 } else { 1 };
                data[i + e * 12] = 1.0;
            }
            data
        })
        .unwrap();
        let z = Matrix::new(12, 3, {
            let mut data = vec![0.0; 36];
            for i in 0..12 {
                data[i + (i % 3) * 12] = 1.0;
            }
            data
        })
        .unwrap();
        let lambda = 0.04 / 3.94;
        let size = 5;
        let mut c = Matrix::zeros(size, size).unwrap();
        let at = |m: &Matrix, r: usize, c: usize| m.as_slice()[r + c * m.rows()];
        for j in 0..size {
            for i in 0..size {
                let vi = if i < 2 {
                    (0..12).map(|r| at(&x, r, i)).collect::<Vec<_>>()
                } else {
                    (0..12).map(|r| at(&z, r, i - 2)).collect::<Vec<_>>()
                };
                let vj = if j < 2 {
                    (0..12).map(|r| at(&x, r, j)).collect::<Vec<_>>()
                } else {
                    (0..12).map(|r| at(&z, r, j - 2)).collect::<Vec<_>>()
                };
                c[(i, j)] = vi.iter().zip(vj.iter()).map(|(a, b)| a * b).sum();
            }
        }
        for i in 0..3 {
            c[(2 + i, 2 + i)] += lambda;
        }
        for j in 0..3 {
            let mut unit = vec![0.0; size];
            unit[2 + j] = 1.0;
            let col = lu_solve(&c, &unit).unwrap();
            let expected = 0.04 * col[2 + j];
            assert!(
                (pev[j] - expected).abs() < 1e-9,
                "PEV[{j}] = {}, LU reference = {expected}",
                pev[j]
            );
        }
        // Deterministic rerun within the declared band.
        let second = run(&inputs).unwrap();
        assert!(json_approx_eq(&out, &second));
    }

    #[test]
    fn blup_mme_boundary_pev_zero_reliability_undefined() {
        // varA = 0: PEV is exactly zero (prediction and truth both
        // degenerate to zero — a consequence, not a default) while the
        // 0/0 reliability ratio is explicitly undefined: nulls plus the
        // status, never a fabricated 0.0.
        let inputs = MethodInputs::BlupMme(BlupMmeInput {
            phenotypes: vec![3.0, 1.0],
            fixed_effects: MatrixView {
                rows: 2,
                cols: 1,
                values_row_major: vec![1.0, 1.0],
            },
            random_effects: MatrixView {
                rows: 2,
                cols: 2,
                values_row_major: vec![1.0, 0.0, 0.0, 1.0],
            },
            relationship_inverse: MatrixView {
                rows: 2,
                cols: 2,
                values_row_major: vec![1.0, 0.0, 0.0, 1.0],
            },
            a_diagonal: vec![1.0, 1.0],
            var_a: 0.0,
            var_e: 1.0,
        });
        let out = run(&inputs).unwrap();
        assert_eq!(out["boundarySolution"], true);
        assert_eq!(out["breedingValues"], serde_json::json!([0.0, 0.0]));
        assert_eq!(
            out["predictionErrorVariance"],
            serde_json::json!([0.0, 0.0])
        );
        assert_eq!(out["reliability"], serde_json::json!([null, null]));
        assert_eq!(out["reliabilityStatus"], "UNDEFINED_ZERO_GENETIC_VARIANCE");
    }

    #[test]
    fn blup_mme_inbreeding_denominator_uses_a_ii() {
        // Selfing pedigree: offspring A_ii = 1.5. Reliability must be
        // 1 - PEV/(varA * 1.5), provably not 1 - PEV/varA.
        let pedigree = MethodInputs::PedigreeRelationship(PedigreeInput {
            individuals: ["F".into(), "S".into()].to_vec(),
            sires: vec![None, Some("F".to_owned())],
            dams: vec![None, Some("F".to_owned())],
        });
        let job = run(&pedigree).unwrap();
        let a: Vec<f64> = job["relationship"]["valuesRowMajor"]
            .as_array()
            .unwrap()
            .iter()
            .map(|v| v.as_f64().unwrap())
            .collect();
        assert_eq!(a[1 * 2 + 1], 1.5);
        let a_inv: MatrixView = serde_json::from_value(job["relationshipInverse"].clone()).unwrap();
        let a_diag: Vec<f64> = vec![a[0], a[3]];
        let out = run(&MethodInputs::BlupMme(BlupMmeInput {
            phenotypes: vec![4.0, 2.0, 3.0],
            fixed_effects: MatrixView {
                rows: 3,
                cols: 1,
                values_row_major: vec![1.0; 3],
            },
            random_effects: MatrixView {
                rows: 3,
                cols: 2,
                values_row_major: vec![1.0, 0.0, 1.0, 0.0, 0.0, 1.0],
            },
            relationship_inverse: a_inv,
            a_diagonal: a_diag,
            var_a: 2.0,
            var_e: 1.0,
        }))
        .unwrap();
        let pev = pev_of(&out);
        let rel = rel_of(&out);
        assert_eq!(pev.len(), 2);
        // Offspring (index 1): denominator is 2.0 * 1.5 = 3.0.
        let expected = 1.0 - pev[1] / 3.0;
        assert!((rel[1].unwrap() - expected).abs() < 1e-12);
        let wrong = 1.0 - pev[1] / 2.0;
        assert!(
            (rel[1].unwrap() - wrong).abs() > 1e-6,
            "reliability must not use bare varA"
        );
    }

    #[test]
    fn blup_mme_rejects_bad_diagonal_and_domain_violations() {
        // Diagonal length must match the groups.
        let mut short = blup_fixture(interior_phenotypes(), 3.94, 0.04);
        if let MethodInputs::BlupMme(ref mut input) = short {
            input.a_diagonal = vec![1.0, 1.0];
        }
        assert!(run(&short).is_err());
        // Non-finite and non-positive diagonals fail closed.
        for bad in [
            vec![1.0, f64::NAN, 1.0],
            vec![1.0, 0.0, 1.0],
            vec![1.0, -2.0, 1.0],
        ] {
            let mut inputs = blup_fixture(interior_phenotypes(), 3.94, 0.04);
            if let MethodInputs::BlupMme(ref mut input) = inputs {
                input.a_diagonal = bad;
            }
            assert!(run(&inputs).is_err());
        }
        // varE = 0 stays rejected (existing Henderson policy, unchanged).
        let mut zero_e = blup_fixture(interior_phenotypes(), 3.94, 0.04);
        if let MethodInputs::BlupMme(ref mut input) = zero_e {
            input.var_e = 0.0;
        }
        assert!(run(&zero_e).is_err());
    }
}

#[cfg(test)]
mod pedigree_relationship_tests {
    use super::*;

    fn trio() -> MethodInputs {
        MethodInputs::PedigreeRelationship(PedigreeInput {
            individuals: ["P1".into(), "P2".into(), "C".into()].to_vec(),
            sires: [None, None, Some("P1".to_owned())].to_vec(),
            dams: [None, None, Some("P2".to_owned())].to_vec(),
        })
    }

    #[test]
    fn pedigree_trio_inverse_matches_hand_computation() {
        let out = run(&trio()).unwrap();
        let inv = out["relationshipInverse"].as_object().unwrap();
        assert_eq!(inv["rows"], 3);
        assert_eq!(inv["cols"], 3);
        let values: Vec<f64> = inv["valuesRowMajor"]
            .as_array()
            .unwrap()
            .iter()
            .map(|v| v.as_f64().unwrap())
            .collect();
        // Hand-verified Henderson direct inverse for P1, P2 founders + C:
        // [[1.5, 0.5, -1], [0.5, 1.5, -1], [-1, -1, 2]].
        assert_eq!(
            values,
            vec![1.5, 0.5, -1.0, 0.5, 1.5, -1.0, -1.0, -1.0, 2.0]
        );
        let f: Vec<f64> = out["inbreeding"]
            .as_array()
            .unwrap()
            .iter()
            .map(|v| v.as_f64().unwrap())
            .collect();
        assert_eq!(f, vec![0.0, 0.0, 0.0]);
    }

    #[test]
    fn pedigree_results_are_deterministic_and_digested() {
        let first = run(&trio()).unwrap();
        let second = run(&trio()).unwrap();
        assert!(json_approx_eq(&first, &second));
        let d1 = inputs_digest(ScientificMethod::PedigreeRelationship, &trio());
        assert_eq!(d1.len(), 64);
        assert_eq!(
            d1,
            inputs_digest(ScientificMethod::PedigreeRelationship, &trio())
        );
    }

    #[test]
    fn pedigree_rejects_malformed_inputs() {
        // Empty population.
        let empty = MethodInputs::PedigreeRelationship(PedigreeInput {
            individuals: vec![],
            sires: vec![],
            dams: vec![],
        });
        assert!(run(&empty).is_err());
        // Ragged parent lists.
        let ragged = MethodInputs::PedigreeRelationship(PedigreeInput {
            individuals: vec!["A".into()],
            sires: vec![],
            dams: vec![None],
        });
        assert!(run(&ragged).is_err());
        // Duplicate individual.
        let dup = MethodInputs::PedigreeRelationship(PedigreeInput {
            individuals: vec!["A".into(), "A".into()],
            sires: vec![None, None],
            dams: vec![None, None],
        });
        assert!(run(&dup).is_err());
        // Empty and padded identifiers.
        for bad_id in ["".to_owned(), "   ".to_owned(), " A".to_owned()] {
            let bad = MethodInputs::PedigreeRelationship(PedigreeInput {
                individuals: vec![bad_id],
                sires: vec![None],
                dams: vec![None],
            });
            assert!(run(&bad).is_err());
        }
        // Dangling parent reference (not a pedigree member).
        let dangling = MethodInputs::PedigreeRelationship(PedigreeInput {
            individuals: vec!["A".into()],
            sires: vec![Some("GHOST".into())],
            dams: vec![None],
        });
        assert!(run(&dangling).is_err());
        // Self-parent.
        let selfed = MethodInputs::PedigreeRelationship(PedigreeInput {
            individuals: vec!["A".into()],
            sires: vec![Some("A".into())],
            dams: vec![None],
        });
        assert!(run(&selfed).is_err());
        // Cycle A -> B -> A in either order.
        let cycle = MethodInputs::PedigreeRelationship(PedigreeInput {
            individuals: vec!["A".into(), "B".into()],
            sires: vec![Some("B".into()), Some("A".into())],
            dams: vec![None, None],
        });
        assert!(run(&cycle).is_err());
        // Oversized population fails before allocation.
        let big: Vec<String> = (0..=MAX_PEDIGREE_INDIVIDUALS)
            .map(|i| format!("I{i}"))
            .collect();
        let n = big.len();
        let oversized = MethodInputs::PedigreeRelationship(PedigreeInput {
            individuals: big,
            sires: vec![None; n],
            dams: vec![None; n],
        });
        assert!(run(&oversized).is_err());
        // Method/tag disagreement fails at parse.
        let body = serde_json::json!({"kind": "gblup",
            "genotypes": [0, 1], "nSamples": 1, "nMarkers": 2,
            "phenotypes": [1.0], "heritability": 0.5});
        let err = ScientificSubmit::parse(
            PublicId::new_uuid7(),
            "PED-TAG-1",
            "pedigree-relationship",
            body,
            vec![],
            None,
            IdempotencyKey::parse("sci-test-ped").unwrap(),
        );
        assert!(err.is_err());
    }

    #[test]
    fn pedigree_blup_golden_uses_relationships() {
        // Trio pedigree A^-1 over an intercept-only design must move EBVs
        // relative to the identity model: the offspring (phenotype 8.0,
        // above its midparent 5.0) borrows from its parents instead of
        // standing alone. This proves pedigree relationships reach the
        // solver. y is deliberately asymmetric so the two models cannot
        // coincide.
        let y = vec![10.0, 0.0, 8.0];
        let one_hot_x = MatrixView {
            rows: 3,
            cols: 1,
            values_row_major: vec![1.0, 1.0, 1.0],
        };
        let one_hot_z = MatrixView {
            rows: 3,
            cols: 3,
            values_row_major: vec![1.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0],
        };
        let identity = MatrixView {
            rows: 3,
            cols: 3,
            values_row_major: vec![1.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0],
        };
        let blup_with = |a_inv: MatrixView, a_diag: Vec<f64>| {
            run(&MethodInputs::BlupMme(BlupMmeInput {
                phenotypes: y.clone(),
                fixed_effects: one_hot_x.clone(),
                random_effects: one_hot_z.clone(),
                relationship_inverse: a_inv,
                a_diagonal: a_diag,
                var_a: 1.0,
                var_e: 1.0,
            }))
            .unwrap()
        };
        let pedigree_a_inv = run(&trio()).unwrap();
        let ped_view = pedigree_a_inv["relationshipInverse"].clone();
        let ped_matrix: MatrixView = serde_json::from_value(ped_view).unwrap();
        // Founders-only trio: the shipped canonical diagonal is identity.
        let unit3 = vec![1.0; 3];
        let with_pedigree = blup_with(ped_matrix, unit3.clone())["breedingValues"].clone();
        let with_identity = blup_with(identity, unit3)["breedingValues"].clone();
        assert_ne!(with_pedigree, with_identity);
        // Offspring (index 2) sits between its parents under pedigree
        // information sharing, and founders spread narrower than alone.
        let u_ped: Vec<f64> = with_pedigree
            .as_array()
            .unwrap()
            .iter()
            .map(|v| v.as_f64().unwrap())
            .collect();
        let u_ind: Vec<f64> = with_identity
            .as_array()
            .unwrap()
            .iter()
            .map(|v| v.as_f64().unwrap())
            .collect();
        let gap = u_ped
            .iter()
            .zip(u_ind.iter())
            .map(|(a, b)| (a - b).abs())
            .fold(0.0_f64, f64::max);
        assert!(gap > 1e-6);
        assert!(u_ped[0] > u_ped[1]);
        // Offspring pulled toward the family mean under pedigree sharing.
        assert!(u_ped[2] < u_ind[2]);
    }

    #[test]
    fn pedigree_result_carries_canonical_a_for_reml() {
        // The same job that ships the derived inverse must ship the
        // canonical A the inverse was derived from: trio golden
        // [[1,0,.5],[0,1,.5],[.5,.5,1]] row-major.
        let out = run(&trio()).unwrap();
        let a = out["relationship"].as_object().unwrap();
        assert_eq!(a["rows"], 3);
        assert_eq!(a["cols"], 3);
        let values: Vec<f64> = a["valuesRowMajor"]
            .as_array()
            .unwrap()
            .iter()
            .map(|v| v.as_f64().unwrap())
            .collect();
        assert_eq!(values, vec![1.0, 0.0, 0.5, 0.0, 1.0, 0.5, 0.5, 0.5, 1.0]);
        // Same-run consistency: shipped A times shipped A^-1 is identity,
        // so REML (A) and BLUP (A^-1) provably share one relationship
        // model with no second calculation anywhere downstream.
        let inv: Vec<f64> = out["relationshipInverse"]["valuesRowMajor"]
            .as_array()
            .unwrap()
            .iter()
            .map(|v| v.as_f64().unwrap())
            .collect();
        for i in 0..3 {
            for j in 0..3 {
                let mut sum = 0.0;
                for k in 0..3 {
                    sum += values[i * 3 + k] * inv[k * 3 + j];
                }
                let expected = if i == j { 1.0 } else { 0.0 };
                assert!((sum - expected).abs() < 1e-9, "A x A^-1 [{i},{j}] = {sum}");
            }
        }
    }

    #[test]
    fn founders_only_pedigree_ships_identity_a() {
        // Unrelated founders: the shipped canonical A is exactly the
        // identity the no-pedigree policy submits, so the two paths
        // coincide by construction (pinned here, asserted in the REML
        // equivalence test below).
        let founders = MethodInputs::PedigreeRelationship(PedigreeInput {
            individuals: ["F1".into(), "F2".into(), "F3".into()].to_vec(),
            sires: vec![None, None, None],
            dams: vec![None, None, None],
        });
        let out = run(&founders).unwrap();
        let values: Vec<f64> = out["relationship"]["valuesRowMajor"]
            .as_array()
            .unwrap()
            .iter()
            .map(|v| v.as_f64().unwrap())
            .collect();
        assert_eq!(values, vec![1.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0]);
    }

    /// 12-observation REML design mirroring the interior fixture (2 one-hot
    /// environments, 3 one-hot genotypes), parameterized over the q x q
    /// relationship matrix so the same observations run under pedigree A
    /// and under identity.
    fn reml_with_relationship(relationship: Vec<f64>) -> MethodInputs {
        MethodInputs::RemlAi(RemlAiInput {
            phenotypes: vec![
                13.2, 10.9, 9.3, 10.8, 9.1, 6.7, 13.1, 11.2, 8.9, 10.9, 8.8, 7.2,
            ],
            fixed_effects: MatrixView {
                rows: 12,
                cols: 2,
                values_row_major: (0..12)
                    .flat_map(|i| {
                        if (i / 3) % 2 == 0 {
                            [1.0, 0.0]
                        } else {
                            [0.0, 1.0]
                        }
                    })
                    .collect(),
            },
            random_effects: MatrixView {
                rows: 12,
                cols: 3,
                values_row_major: (0..12)
                    .flat_map(|i| {
                        let mut row = [0.0, 0.0, 0.0];
                        row[i % 3] = 1.0;
                        row
                    })
                    .collect(),
            },
            relationship: MatrixView {
                rows: 3,
                cols: 3,
                values_row_major: relationship,
            },
            init_var_a: 1.0,
            init_var_e: 1.0,
            tolerance: 1e-8,
            max_iterations: 100,
        })
    }

    #[test]
    fn pedigree_a_reaches_reml_covariance() {
        // Take A from the pedigree job's own result (by value, the way the
        // orchestration layer will carry it) and prove it changes the REML
        // answer: K = ZAZ' differs from ZIZ', so the estimated components
        // must differ from the identity run. Inspecting input JSON would
        // not prove this; diverging estimates do.
        let out = run(&trio()).unwrap();
        let a: Vec<f64> = out["relationship"]["valuesRowMajor"]
            .as_array()
            .unwrap()
            .iter()
            .map(|v| v.as_f64().unwrap())
            .collect();
        assert_ne!(a, vec![1.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0]);
        let pedigree_run = run(&reml_with_relationship(a)).unwrap();
        let identity_run = run(&reml_with_relationship(vec![
            1.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0,
        ]))
        .unwrap();
        for key in ["varA", "varE", "heritability"] {
            let (p, i) = (
                pedigree_run[key].as_f64().unwrap(),
                identity_run[key].as_f64().unwrap(),
            );
            assert!(p.is_finite() && i.is_finite());
            assert!(
                (p - i).abs() > 1e-6,
                "{key}: pedigree {p} must differ from identity {i}"
            );
        }
    }

    #[test]
    fn founders_pedigree_reml_matches_identity_run() {
        // The no-pedigree equivalence: founders-only A is identity, so a
        // REML run fed from the pedigree job's shipped A reproduces the
        // identity run bit-for-bit (deterministic kernel, same inputs).
        let founders = MethodInputs::PedigreeRelationship(PedigreeInput {
            individuals: ["F1".into(), "F2".into(), "F3".into()].to_vec(),
            sires: vec![None, None, None],
            dams: vec![None, None, None],
        });
        let out = run(&founders).unwrap();
        let a: Vec<f64> = out["relationship"]["valuesRowMajor"]
            .as_array()
            .unwrap()
            .iter()
            .map(|v| v.as_f64().unwrap())
            .collect();
        let from_pedigree = run(&reml_with_relationship(a)).unwrap();
        let from_identity = run(&reml_with_relationship(vec![
            1.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0,
        ]))
        .unwrap();
        assert_eq!(from_pedigree, from_identity);
    }

    #[test]
    fn full_sib_pedigree_feeds_reml_and_blup_from_one_job() {
        // One full-sib job (founders F1,F2 + sibs S1,S2): its shipped A
        // drives a converging REML run and its shipped A^-1 drives a BLUP
        // run — the shared-model regression (§12): two consumers, one
        // authoritative computation, no second relationship calculation.
        let sibs = MethodInputs::PedigreeRelationship(PedigreeInput {
            individuals: ["F1".into(), "F2".into(), "S1".into(), "S2".into()].to_vec(),
            sires: vec![None, None, Some("F1".into()), Some("F1".into())],
            dams: vec![None, None, Some("F2".into()), Some("F2".into())],
        });
        let out = run(&sibs).unwrap();
        let a: Vec<f64> = out["relationship"]["valuesRowMajor"]
            .as_array()
            .unwrap()
            .iter()
            .map(|v| v.as_f64().unwrap())
            .collect();
        // Full sibs share coancestry 0.5 through the founders.
        assert_eq!(a[2 * 4 + 3], 0.5);
        let a4 = MatrixView {
            rows: 4,
            cols: 4,
            values_row_major: a,
        };
        let reml_4 = MethodInputs::RemlAi(RemlAiInput {
            phenotypes: vec![12.0, 8.0, 11.0, 9.0, 12.5, 7.5, 10.5, 9.5],
            fixed_effects: MatrixView {
                rows: 8,
                cols: 1,
                values_row_major: vec![1.0; 8],
            },
            random_effects: MatrixView {
                rows: 8,
                cols: 4,
                values_row_major: (0..8)
                    .flat_map(|i| {
                        let mut row = [0.0; 4];
                        row[i % 4] = 1.0;
                        row
                    })
                    .collect(),
            },
            relationship: a4,
            init_var_a: 1.0,
            init_var_e: 1.0,
            tolerance: 1e-8,
            max_iterations: 100,
        });
        let estimate = run(&reml_4).unwrap();
        assert!(estimate["varA"].as_f64().unwrap() >= 0.0);
        assert!(estimate["varE"].as_f64().unwrap() > 0.0);
        let a_inv: MatrixView = serde_json::from_value(out["relationshipInverse"].clone()).unwrap();
        // The matching canonical diagonal from the same pedigree job:
        // full sibs of unrelated founders carry A_ii = 1.
        let flat_a: Vec<f64> = out["relationship"]["valuesRowMajor"]
            .as_array()
            .unwrap()
            .iter()
            .map(|v| v.as_f64().unwrap())
            .collect();
        let a_diag: Vec<f64> = (0..4).map(|i| flat_a[i * 4 + i]).collect();
        let solved = run(&MethodInputs::BlupMme(BlupMmeInput {
            phenotypes: vec![12.0, 8.0, 11.0, 9.0, 12.5, 7.5, 10.5, 9.5],
            fixed_effects: MatrixView {
                rows: 8,
                cols: 1,
                values_row_major: vec![1.0; 8],
            },
            random_effects: MatrixView {
                rows: 8,
                cols: 4,
                values_row_major: (0..8)
                    .flat_map(|i| {
                        let mut row = [0.0; 4];
                        row[i % 4] = 1.0;
                        row
                    })
                    .collect(),
            },
            relationship_inverse: a_inv,
            a_diagonal: a_diag,
            var_a: estimate["varA"].as_f64().unwrap().max(1e-6),
            var_e: estimate["varE"].as_f64().unwrap(),
        }))
        .unwrap();
        assert_eq!(solved["breedingValues"].as_array().unwrap().len(), 4);
    }

    #[test]
    fn expanded_two_generation_pedigree_feeds_reml_and_blup() {
        // Ancestor closure over two generations (grandparents A,B ->
        // parent P; P,V -> offspring C): the shipped 5x5 A drives REML
        // with zero Z columns for the unobserved grandparents, and the
        // shipped 5x5 A^-1 drives BLUP over the same expanded
        // population. Shared population, shared semantics, one job.
        let pedigree = MethodInputs::PedigreeRelationship(PedigreeInput {
            individuals: ["A".into(), "B".into(), "P".into(), "V".into(), "C".into()].to_vec(),
            sires: vec![None, None, Some("A".into()), None, Some("P".into())],
            dams: vec![None, None, Some("B".into()), None, Some("V".into())],
        });
        let out = run(&pedigree).unwrap();
        let a: Vec<f64> = out["relationship"]["valuesRowMajor"]
            .as_array()
            .unwrap()
            .iter()
            .map(|v| v.as_f64().unwrap())
            .collect();
        // Halving across generations: P relates 0.5 to each grandparent,
        // C relates 0.25 to grandparent A through P.
        assert_eq!(a[2 * 5 + 0], 0.5);
        assert_eq!(a[4 * 5 + 0], 0.25);
        assert_eq!(a[4 * 5 + 2], 0.5);
        // Observations on P, V, C only: grandparents A, B take zero
        // columns (no fabricated observations).
        let z_rows: Vec<f64> = vec![
            0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0,
            0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0,
            1.0, 0.0, 0.0, 0.0, 0.0, 1.0,
        ];
        let y = vec![14.0, 13.8, 14.2, 6.0, 6.2, 10.0, 9.8, 10.2];
        let reml_5 = MethodInputs::RemlAi(RemlAiInput {
            phenotypes: y.clone(),
            fixed_effects: MatrixView {
                rows: 8,
                cols: 1,
                values_row_major: vec![1.0; 8],
            },
            random_effects: MatrixView {
                rows: 8,
                cols: 5,
                values_row_major: z_rows.clone(),
            },
            relationship: MatrixView {
                rows: 5,
                cols: 5,
                values_row_major: a,
            },
            init_var_a: 4.0,
            init_var_e: 2.0,
            tolerance: 1e-8,
            max_iterations: 100,
        });
        let estimate = run(&reml_5).unwrap();
        assert!(estimate["varA"].as_f64().unwrap() >= 0.0);
        assert!(estimate["varE"].as_f64().unwrap() > 0.0);
        let a_inv: MatrixView = serde_json::from_value(out["relationshipInverse"].clone()).unwrap();
        let flat_a: Vec<f64> = out["relationship"]["valuesRowMajor"]
            .as_array()
            .unwrap()
            .iter()
            .map(|v| v.as_f64().unwrap())
            .collect();
        let a_diag: Vec<f64> = (0..5).map(|i| flat_a[i * 5 + i]).collect();
        let solved = run(&MethodInputs::BlupMme(BlupMmeInput {
            phenotypes: y,
            fixed_effects: MatrixView {
                rows: 8,
                cols: 1,
                values_row_major: vec![1.0; 8],
            },
            random_effects: MatrixView {
                rows: 8,
                cols: 5,
                values_row_major: z_rows,
            },
            relationship_inverse: a_inv,
            a_diagonal: a_diag,
            var_a: estimate["varA"].as_f64().unwrap().max(1e-6),
            var_e: estimate["varE"].as_f64().unwrap(),
        }))
        .unwrap();
        let u = solved["breedingValues"].as_array().unwrap();
        assert_eq!(u.len(), 5);
        for value in u {
            assert!(value.as_f64().unwrap().is_finite());
        }
    }

    #[test]
    fn reml_ai_rejects_non_positive_definite_relationship() {
        // Symmetric but indefinite: no Cholesky factor exists, so the
        // submission fails explicitly — never a ridge, never an epsilon,
        // never a silent identity substitution.
        let bad = reml_with_relationship(vec![1.0, 2.0, 2.0, 1.0]);
        assert!(run(&bad).is_err());
        // Dimension mismatch against the q groups fails as well.
        let misshapen = MethodInputs::RemlAi(RemlAiInput {
            phenotypes: vec![1.0, 2.0, 3.0],
            fixed_effects: MatrixView {
                rows: 3,
                cols: 1,
                values_row_major: vec![1.0; 3],
            },
            random_effects: MatrixView {
                rows: 3,
                cols: 2,
                values_row_major: vec![1.0, 0.0, 0.0, 1.0, 1.0, 0.0],
            },
            relationship: MatrixView {
                rows: 3,
                cols: 3,
                values_row_major: vec![1.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0],
            },
            init_var_a: 1.0,
            init_var_e: 1.0,
            tolerance: 1e-8,
            max_iterations: 100,
        });
        assert!(run(&misshapen).is_err());
    }

    #[test]
    fn pedigree_wire_budget_at_max_population() {
        // §6 measurement, pinned: at n = 200 (the population cap) with a
        // deep rotating pedigree (dense fractional A, long identifiers),
        // the submit inputs and the dual-matrix result must each fit the
        // 512KiB boundary body limit. The reml-ai envelope is pinned at a
        // realistic analysis size (64 observations over q = 200 groups);
        // the joint method caps (n = 1000 x q = 200 one-hot Z) exceed the
        // gateway limit with or without pedigree data — a pre-existing
        // budget/body-limit tension owned by the Z block, not by this
        // slice (measured 991,875 bytes with pedigree A; the identity-A
        // baseline differs only in the relationship block, see below).
        const BODY_LIMIT: usize = 512 * 1024;
        let individuals: Vec<String> = (0..MAX_PEDIGREE_INDIVIDUALS)
            .map(|i| format!("GENOTYPE-{i:03}"))
            .collect();
        let mut sires: Vec<Option<String>> = Vec::with_capacity(MAX_PEDIGREE_INDIVIDUALS);
        let mut dams: Vec<Option<String>> = Vec::with_capacity(MAX_PEDIGREE_INDIVIDUALS);
        for i in 0..MAX_PEDIGREE_INDIVIDUALS {
            if i < 10 {
                sires.push(None);
                dams.push(None);
            } else {
                sires.push(Some(individuals[(i - 10) % 10].clone()));
                dams.push(Some(individuals[i - 10].clone()));
            }
        }
        let inputs = MethodInputs::PedigreeRelationship(PedigreeInput {
            individuals: individuals.clone(),
            sires,
            dams,
        });
        let inputs_json = serde_json::to_string(&inputs).unwrap();
        let result = run(&inputs).unwrap();
        let result_json = serde_json::to_string(&result).unwrap();
        eprintln!("pedigree n=200 inputs bytes: {}", inputs_json.len());
        eprintln!(
            "pedigree n=200 dual-matrix result bytes: {}",
            result_json.len()
        );
        assert!(
            inputs_json.len() < BODY_LIMIT,
            "pedigree inputs exceed the body limit"
        );
        assert!(
            result_json.len() < BODY_LIMIT,
            "pedigree result exceeds the body limit"
        );
        // reml-ai submit at a realistic analysis envelope with the shipped
        // A wired in, beside the identity-A baseline: the slice must add
        // no meaningful wire burden (dyadic rationals serialize as
        // compactly as 0.0/1.0).
        let a: Vec<f64> = result["relationship"]["valuesRowMajor"]
            .as_array()
            .unwrap()
            .iter()
            .map(|v| v.as_f64().unwrap())
            .collect();
        assert_eq!(a.len(), MAX_PEDIGREE_INDIVIDUALS * MAX_PEDIGREE_INDIVIDUALS);
        let identity: Vec<f64> = (0..MAX_PEDIGREE_INDIVIDUALS)
            .flat_map(|i| {
                (0..MAX_PEDIGREE_INDIVIDUALS).map(move |j| if i == j { 1.0 } else { 0.0 })
            })
            .collect();
        let reml_envelope = |relationship: Vec<f64>| {
            let (n_obs, q) = (64, MAX_PEDIGREE_INDIVIDUALS);
            serde_json::to_string(&MethodInputs::RemlAi(RemlAiInput {
                phenotypes: vec![10.0; n_obs],
                fixed_effects: MatrixView {
                    rows: n_obs,
                    cols: 2,
                    values_row_major: (0..n_obs)
                        .flat_map(|i| if i % 2 == 0 { [1.0, 0.0] } else { [0.0, 1.0] })
                        .collect(),
                },
                random_effects: MatrixView {
                    rows: n_obs,
                    cols: q,
                    values_row_major: (0..n_obs)
                        .flat_map(|i| {
                            let mut row = vec![0.0; q];
                            row[i % q] = 1.0;
                            row
                        })
                        .collect(),
                },
                relationship: MatrixView {
                    rows: q,
                    cols: q,
                    values_row_major: relationship,
                },
                init_var_a: 1.0,
                init_var_e: 1.0,
                tolerance: 1e-8,
                max_iterations: 100,
            }))
            .unwrap()
        };
        let with_pedigree = reml_envelope(a);
        let with_identity = reml_envelope(identity);
        eprintln!(
            "reml-ai 64x200 submit with pedigree A bytes: {}",
            with_pedigree.len()
        );
        eprintln!(
            "reml-ai 64x200 submit with identity A bytes: {}",
            with_identity.len()
        );
        assert!(
            with_pedigree.len() < BODY_LIMIT,
            "reml-ai envelope exceeds the body limit"
        );
        let delta =
            with_pedigree.len().abs_diff(with_identity.len()) as f64 / with_identity.len() as f64;
        // Deep-chain inbreeding diagonals carry long dyadic expansions, so
        // the pathological case costs ~10%; ordinary pedigrees (short
        // rationals) cost ~nothing. The pin is against wire blowup, not
        // exact parity.
        assert!(
            delta < 0.25,
            "pedigree A adds {delta:.3} wire burden vs identity"
        );
    }
}
