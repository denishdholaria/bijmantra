//! Compute capability: BLUP, kinship, PCA, LD, and statistical kernels.
//!
//! Owner: BijMantra contributors.

#![warn(missing_docs)]
/// blup_solver module.
pub mod blup_solver;
/// cross_validation module.
pub mod cross_validation;
/// forward-in-time validation module.
pub mod forward_time;
/// family-aware Leave-Family-Out validation module.
pub mod lfo;
/// alias modules for compatibility.
pub mod family_validation {
    pub use crate::lfo::*;
}
/// Leave-family-out validation under the GBLUP compatibility path.
pub mod gblup_lfo {
    pub use crate::lfo::*;
}
/// Leave-family-out validation under the scenario compatibility path.
pub mod leave_family_out {
    pub use crate::lfo::*;
}
/// diversity module.
pub mod diversity;
/// gblup module.
pub mod gblup;
/// multi-environment gblup module.
pub mod gblup_multi_environment;
/// Alias modules for compatibility.
pub mod cv {
    pub use crate::cross_validation::*;
}
/// Cross-validation under the GBLUP compatibility path.
pub mod gblup_cv {
    pub use crate::cross_validation::*;
}
/// Re-export cross-validation API at crate root.
pub use cross_validation::*;
/// Re-export forward-time API at crate root.
pub use forward_time::*;
/// Re-export LFO API at crate root.
pub use lfo::*;
/// Compatibility alias.
pub type GblupForwardTimeInput = forward_time::ForwardTimeInput;
/// Run genomic prediction validation using only earlier breeding cycles for training.
pub fn run_gblup_forward_time(
    input: forward_time::ForwardTimeInput,
) -> Result<forward_time::ForwardTimeResult, String> {
    forward_time::run_forward_time(input)
}
/// GBLUP compatibility name for leave-family-out input.
pub type GblupLfoInput = lfo::LfoInput;
/// Family-aware validation input for the leave-family-out scenario.
pub type FamilyAwareValidationInput = lfo::LfoInput;
/// Leave-family-out compatibility input.
pub type LeaveFamilyOutInput = lfo::LfoInput;
/// Run leave-family-out genomic prediction validation.
pub fn run_gblup_lfo(input: lfo::LfoInput) -> Result<lfo::LfoResult, String> {
    lfo::run_lfo(input)
}
/// Run the leave-family-out scenario through the family-validation alias.
pub fn run_family_validation(input: lfo::LfoInput) -> Result<lfo::LfoResult, String> {
    lfo::run_lfo(input)
}
/// Run the leave-family-out scenario through its compatibility entry point.
pub fn run_leave_family_out(input: lfo::LfoInput) -> Result<lfo::LfoResult, String> {
    lfo::run_lfo(input)
}
/// genotype_qc module.
pub mod genotype_qc;
/// gxe_analysis module.
pub mod gxe_analysis;
/// ibs module.
pub mod ibs;
/// kinship module.
pub mod kinship;
/// ld_analysis module.
pub mod ld_analysis;
/// methods module.
pub mod methods;
/// pca_svd module.
pub mod pca_svd;
/// pedigree module.
pub mod pedigree;
/// reml_engine module.
pub mod reml_engine;
/// routes module.
pub mod routes;
/// selection_index module.
pub mod selection_index;
/// sequence module.
pub mod sequence;
/// stability_analysis module.
pub mod stability_analysis;
/// trait_stats module.
pub mod trait_stats;

/// Re-export of Matrix type.
pub use pca_svd::Matrix;
/// Re-export of app state and routes.
pub use routes::{AppState, routes};

/// Version of the numerical kernel crate recorded in persisted analysis provenance.
pub const VERSION: &str = env!("CARGO_PKG_VERSION");
