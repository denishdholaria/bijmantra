//! Single-trait GBLUP with REML variance-component estimation.
//!
//! This module implements the model `y = X beta + Z u + e`, with
//! `u ~ N(0, G sigma_g^2)` and `e ~ N(0, I sigma_e^2)`, where `G` is an
//! existing VanRaden Method 1 genomic relationship matrix. Variance
//! components are estimated with the existing REML engine. Predictions use
//! the genomic covariance directly and never explicitly invert `G`.
//!
//! Numerical policy:
//! - `V = Z G Z' sigma_g^2 + I sigma_e^2` is factorised with Cholesky.
//! - Linear systems are solved with triangular substitution.
//! - No arbitrary variance ratio or regularisation constant is substituted
//!   when convergence or identifiability checks fail; the computation returns
//!   an explicit error.
//! - Prediction reliability/accuracy are reported as PEV-based model reliability.

#![allow(missing_docs)]

use crate::methods::{ABS_TOL, REL_TOL};
use crate::pca_svd::{
    Matrix, Result, check_symmetric, chol_solve, cholesky, dot, ensure_finite, solve,
};
use crate::reml_engine::{self, ConstrainedEstimate};

/// Convergence and model controls.
#[derive(Clone, Debug)]
pub struct GblupParams {
    /// Initial genomic variance (must be finite and positive).
    pub init_genomic_variance: f64,
    /// Initial residual variance (must be finite and positive).
    pub init_residual_variance: f64,
    /// Scaled-score convergence tolerance.
    pub tolerance: f64,
    /// Maximum REML iterations.
    pub max_iterations: usize,
}

impl Default for GblupParams {
    fn default() -> Self {
        Self {
            init_genomic_variance: 1.0,
            init_residual_variance: 1.0,
            tolerance: 1.0e-8,
            max_iterations: 100,
        }
    }
}

/// Validated single-trait GBLUP input.
#[derive(Clone, Debug)]
pub struct GblupInput {
    /// Genotype identifiers in GRM row/column order.
    pub genotype_ids: Vec<String>,
    /// VanRaden Method 1 genomic relationship matrix (q x q).
    pub grm: Matrix,
    /// Observed phenotype vector (length n).
    pub y: Vec<f64>,
    /// Fixed-effect design matrix (n x p), full column rank.
    pub x: Matrix,
    /// Fixed-effect column labels (length p).
    pub fixed_effect_labels: Vec<String>,
    /// Genotype incidence matrix mapping records to genotypes (n x q).
    pub z: Matrix,
    /// Controls.
    pub params: GblupParams,
}

/// Single-trait GBLUP result.
#[derive(Clone, Debug)]
pub struct GblupResult {
    /// Fixed-effect estimates in label order.
    pub fixed_effects: Vec<f64>,
    /// Fixed-effect labels.
    pub fixed_effect_labels: Vec<String>,
    /// Genomic variance estimate (sigma_g^2).
    pub genomic_variance: f64,
    /// Residual variance estimate (sigma_e^2).
    pub residual_variance: f64,
    /// Residual-to-genomic variance ratio (sigma_e^2 / sigma_g^2).
    pub variance_ratio: f64,
    /// Restricted log-likelihood at the estimate.
    pub restricted_log_likelihood: f64,
    /// Number of REML iterations performed.
    pub iterations: usize,
    /// Whether REML converged.
    pub converged: bool,
    /// Whether the optimum lies on the var_a = 0 boundary.
    pub boundary: bool,
    /// Boundary KKT residual (0 for interior solutions).
    pub kkt_residual: f64,
    /// Genomic estimated breeding values in genotype-id order.
    pub breeding_values: Vec<f64>,
    /// Prediction error variance of each genomic random effect, genotype-id order.
    pub pev: Vec<f64>,
    /// PEV-based model reliability of each genotype, genotype-id order.
    pub reliability: Vec<f64>,
    /// Accuracy (square root of reliability) of each genotype, genotype-id order.
    pub accuracy: Vec<f64>,
    /// Diagonal of the genomic relationship matrix used for reliability.
    pub grm_diagonal: Vec<f64>,
    /// Prior genetic variance \(G_{ii}\\sigma_g^2\) used for reliability.
    pub prior_genetic_variance: Vec<f64>,
    /// Genotype identifiers in result order.
    pub genotype_ids: Vec<String>,
}

fn validate_ids(ids: &[String]) -> Result<()> {
    if ids.is_empty() {
        return Err("genotype_ids must be non-empty");
    }
    for id in ids {
        if id.trim().is_empty() || id.trim() != id {
            return Err("genotype_ids must be non-empty and have no surrounding whitespace");
        }
    }
    let unique: std::collections::HashSet<&str> = ids.iter().map(String::as_str).collect();
    if unique.len() != ids.len() {
        return Err("genotype_ids must be unique");
    }
    Ok(())
}

fn validate_input(input: &GblupInput) -> Result<()> {
    validate_ids(&input.genotype_ids)?;
    let q = input.genotype_ids.len();
    if input.grm.rows() != q || input.grm.cols() != q {
        return Err("GRM dimensions must match genotype_ids");
    }
    check_symmetric(&input.grm)?;
    // Positive definiteness is required by the REML engine.
    crate::pca_svd::cholesky(&input.grm)?;

    let n = input.y.len();
    if n == 0 {
        return Err("at least one phenotype observation is required");
    }
    ensure_finite(&input.y)?;
    if input.x.rows() != n {
        return Err("design matrix row count must match phenotype count");
    }
    let p = input.x.cols();
    if input.fixed_effect_labels.len() != p {
        return Err("fixed_effect_labels count must match design columns");
    }
    for label in &input.fixed_effect_labels {
        if label.trim().is_empty() || label.trim() != label {
            return Err("fixed_effect_labels must be non-empty and trimmed");
        }
    }
    let unique_labels: std::collections::HashSet<&str> = input
        .fixed_effect_labels
        .iter()
        .map(String::as_str)
        .collect();
    if unique_labels.len() != input.fixed_effect_labels.len() {
        return Err("fixed_effect_labels must be unique");
    }
    ensure_finite(input.x.as_slice())?;
    if input.z.rows() != n || input.z.cols() != q {
        return Err("incidence matrix dimensions must be n x q");
    }
    ensure_finite(input.z.as_slice())?;
    // Incidence matrix: each record maps to exactly one genotype.
    for i in 0..n {
        let mut row_sum = 0.0;
        for j in 0..q {
            let value = input.z[(i, j)];
            if value != 0.0 && value != 1.0 {
                return Err("incidence matrix entries must be 0 or 1");
            }
            row_sum += value;
        }
        if (row_sum - 1.0).abs() > 1.0e-12 {
            return Err("each phenotype record must map to exactly one genotype");
        }
    }

    // Full column rank fixed-effect design.
    let xt = input.x.transpose()?;
    let xtx = xt.mul(&input.x)?;
    crate::pca_svd::cholesky(&xtx).map_err(|_| "fixed-effect design matrix is rank deficient")?;

    if n <= p {
        return Err("insufficient observations for the fixed-effect model");
    }

    // Controls.
    if !input.params.init_genomic_variance.is_finite()
        || !input.params.init_residual_variance.is_finite()
        || input.params.init_genomic_variance <= 0.0
        || input.params.init_residual_variance <= 0.0
    {
        return Err("initial variances must be finite and positive");
    }
    if !input.params.tolerance.is_finite() || input.params.tolerance <= 0.0 {
        return Err("tolerance must be finite and positive");
    }
    if input.params.max_iterations == 0 {
        return Err("max_iterations must be positive");
    }

    Ok(())
}

/// Run single-trait GBLUP.
pub fn run_gblup(input: GblupInput) -> Result<GblupResult> {
    validate_input(&input)?;

    let n = input.y.len();
    let q = input.genotype_ids.len();
    let p = input.x.cols();

    let estimate: ConstrainedEstimate = reml_engine::estimate_constrained(
        &input.y,
        &input.x,
        &input.z,
        &input.grm,
        input.params.init_genomic_variance,
        input.params.init_residual_variance,
        input.params.tolerance,
        input.params.max_iterations,
    )?;

    let va = estimate.var_a;
    let ve = estimate.var_e;

    // Build V = Z G Z' va + I ve.
    let zgz = input.z.mul(&input.grm)?.mul(&input.z.transpose()?)?;
    let mut v = zgz.scale(va)?;
    for i in 0..n {
        v[(i, i)] += ve;
    }
    let v_chol = cholesky(&v)?;

    // Fixed effects beta = (X' V^-1 X)^-1 X' V^-1 y.
    let vinv_y = chol_solve(&v_chol, &input.y)?;
    // V^-1 X columns.
    let mut xtv = crate::pca_svd::Matrix::zeros(p, n)?;
    for j in 0..p {
        // column j of X
        let mut col = vec![0.0; n];
        for i in 0..n {
            col[i] = input.x[(i, j)];
        }
        let solved = chol_solve(&v_chol, &col)?;
        for i in 0..n {
            xtv[(j, i)] = solved[i];
        }
    }
    // X' (V^-1 X): p x p
    let mut xtvx = crate::pca_svd::Matrix::zeros(p, p)?;
    for a in 0..p {
        for b in 0..p {
            let mut sum = 0.0;
            for i in 0..n {
                sum += input.x[(i, a)] * xtv[(b, i)];
            }
            xtvx[(a, b)] = sum;
        }
    }
    let mut xtvy = vec![0.0; p];
    for j in 0..p {
        let mut sum = 0.0;
        for i in 0..n {
            sum += input.x[(i, j)] * vinv_y[i];
        }
        xtvy[j] = sum;
    }
    let beta = solve(&xtvx, &xtvy)?;

    // Restricted log-likelihood.
    let logdet_v = 2.0 * (0..n).map(|i| v_chol[(i, i)].ln()).sum::<f64>();
    let xtvx_chol = cholesky(&xtvx)?;
    let logdet_fixed = 2.0 * (0..p).map(|i| xtvx_chol[(i, i)].ln()).sum::<f64>();
    let quad_y: f64 = dot(&input.y, &vinv_y);
    let ypy = quad_y - dot(&xtvy, &beta);
    let restricted_log_likelihood = -0.5 * (logdet_v + logdet_fixed + ypy);

    // Breeding values u = va * G * Z' * V^-1 (y - X beta).
    let mut residual = input.y.clone();
    for i in 0..n {
        let mut xb = 0.0;
        for j in 0..p {
            xb += input.x[(i, j)] * beta[j];
        }
        residual[i] -= xb;
    }
    let w = chol_solve(&v_chol, &residual)?;
    // z' w : length q
    let mut ztw = vec![0.0; q];
    for j in 0..q {
        let mut sum = 0.0;
        for i in 0..n {
            sum += input.z[(i, j)] * w[i];
        }
        ztw[j] = sum;
    }
    let gz = input.grm.mv(&ztw)?;
    let breeding_values: Vec<f64> = gz.iter().map(|v| va * v).collect();

    // Boundary handling for reliability denominator.
    if !va.is_finite() || va <= 0.0 {
        return Err("genomic variance estimated at a boundary where reliability is undefined");
    }
    if !ve.is_finite() || ve <= 0.0 {
        return Err("residual variance must be finite and positive");
    }

    // V^{-1} Z (n x q), used to form V^{-1} v_i without repeated solves.
    let mut vinv_z = crate::pca_svd::Matrix::zeros(n, q)?;
    for j in 0..q {
        let mut col = vec![0.0; n];
        for i in 0..n {
            col[i] = input.z[(i, j)];
        }
        let solved = chol_solve(&v_chol, &col)?;
        for i in 0..n {
            vinv_z[(i, j)] = solved[i];
        }
    }

    // X' V^{-1} X inverse (p x p).
    let mut xtvx_inv = crate::pca_svd::Matrix::zeros(p, p)?;
    let xtvx_chol = cholesky(&xtvx)?;
    for j in 0..p {
        let mut unit = vec![0.0; p];
        unit[j] = 1.0;
        let col = chol_solve(&xtvx_chol, &unit)?;
        for i in 0..p {
            xtvx_inv[(i, j)] = col[i];
        }
    }

    let mut pev = vec![0.0; q];
    let mut grm_diagonal = vec![0.0; q];
    let mut prior_genetic_variance = vec![0.0; q];
    for j in 0..q {
        grm_diagonal[j] = input.grm[(j, j)];
        if !grm_diagonal[j].is_finite() || grm_diagonal[j] <= 0.0 {
            return Err("GRM diagonal must be finite and positive");
        }
        prior_genetic_variance[j] = va * grm_diagonal[j];
        if !prior_genetic_variance[j].is_finite() || prior_genetic_variance[j] <= 0.0 {
            return Err("prior genetic variance must be finite and positive");
        }

        // v_i = Z G_{:,j} (length n).
        let mut v_vec = vec![0.0; n];
        for i in 0..n {
            let mut sum = 0.0;
            for k in 0..q {
                sum += input.z[(i, k)] * input.grm[(k, j)];
            }
            v_vec[i] = sum;
        }
        // t_i = V^{-1} v_i = V^{-1} Z G_{:,j} = vinv_z @ G_{:,j}.
        let mut t_vec = vec![0.0; n];
        for i in 0..n {
            let mut sum = 0.0;
            for k in 0..q {
                sum += vinv_z[(i, k)] * input.grm[(k, j)];
            }
            t_vec[i] = sum;
        }
        let term2 = dot(&v_vec, &t_vec);
        // w_i = X' t_i (length p).
        let mut w_vec = vec![0.0; p];
        for col in 0..p {
            let mut sum = 0.0;
            for i in 0..n {
                sum += input.x[(i, col)] * t_vec[i];
            }
            w_vec[col] = sum;
        }
        // term3 = w_i' xtvx_inv w_i.
        let mut term3 = 0.0;
        for a in 0..p {
            for b in 0..p {
                term3 += w_vec[a] * xtvx_inv[(a, b)] * w_vec[b];
            }
        }

        let value = va * grm_diagonal[j] - va * va * term2 + va * va * term3;
        pev[j] = value;
    }

    ensure_finite(&pev)?;
    // Snap small negative floating-point excursions to zero; larger values
    // indicate a genuine numerical failure.
    let scale_pev = pev.iter().fold(0.0_f64, |m, v| m.max(v.abs()));
    let floor_pev = -(ABS_TOL + REL_TOL * scale_pev);
    for value in pev.iter_mut() {
        if *value < 0.0 {
            if *value < floor_pev {
                return Err("prediction-error variance not numerically non-negative");
            }
            *value = 0.0;
        }
    }

    // Reliability.
    let mut reliability = vec![0.0; q];
    for j in 0..q {
        let value = 1.0 - pev[j] / prior_genetic_variance[j];
        if !value.is_finite() {
            return Err("reliability is not finite");
        }
        if value < 0.0 {
            if value < -(ABS_TOL + REL_TOL) {
                return Err("reliability outside model domain");
            }
            reliability[j] = 0.0;
        } else if value > 1.0 {
            if value > 1.0 + ABS_TOL + REL_TOL {
                return Err("reliability outside model domain");
            }
            reliability[j] = 1.0;
        } else {
            reliability[j] = value;
        }
    }
    let accuracy: Vec<f64> = reliability.iter().map(|r| r.sqrt()).collect();

    if !restricted_log_likelihood.is_finite()
        || !beta.iter().all(|v| v.is_finite())
        || !breeding_values.iter().all(|v| v.is_finite())
        || !pev.iter().all(|v| v.is_finite())
        || !reliability.iter().all(|v| v.is_finite())
        || !accuracy.iter().all(|v| v.is_finite())
    {
        return Err("nonfinite GBLUP result");
    }

    let variance_ratio = if va > 0.0 { ve / va } else { f64::INFINITY };

    Ok(GblupResult {
        fixed_effects: beta,
        fixed_effect_labels: input.fixed_effect_labels.clone(),
        genomic_variance: va,
        residual_variance: ve,
        variance_ratio,
        restricted_log_likelihood,
        iterations: estimate.iterations,
        converged: true,
        boundary: estimate.boundary,
        kkt_residual: estimate.kkt_residual,
        breeding_values,
        pev,
        reliability,
        accuracy,
        grm_diagonal,
        prior_genetic_variance,
        genotype_ids: input.genotype_ids.clone(),
    })
}

/// Re-export cross-validation API for compatibility with `aum_compute::gblup::*`.
pub use crate::cross_validation::*;

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pca_svd::Matrix;

    fn from_rows(rows: &[&[f64]]) -> Matrix {
        let r = rows.len();
        let c = rows[0].len();
        let mut data = vec![0.0; r * c];
        for i in 0..r {
            for j in 0..c {
                data[i + j * r] = rows[i][j];
            }
        }
        Matrix::new(r, c, data).unwrap()
    }

    #[test]
    fn nonfinite_rejected() {
        let input = GblupInput {
            genotype_ids: vec!["g0".into(), "g1".into()],
            grm: from_rows(&[&[1.0, 0.0], &[0.0, 1.0]]),
            y: vec![f64::NAN, 2.0],
            x: from_rows(&[&[1.0], &[1.0]]),
            fixed_effect_labels: vec!["intercept".into()],
            z: from_rows(&[&[1.0, 0.0], &[0.0, 1.0]]),
            params: GblupParams::default(),
        };
        assert!(run_gblup(input).is_err());
    }

    #[test]
    fn rank_deficient_design_rejected() {
        let input = GblupInput {
            genotype_ids: vec!["g0".into(), "g1".into()],
            grm: from_rows(&[&[1.0, 0.0], &[0.0, 1.0]]),
            y: vec![1.0, 2.0, 3.0, 4.0],
            x: from_rows(&[&[1.0, 2.0], &[1.0, 2.0], &[1.0, 2.0], &[1.0, 2.0]]),
            fixed_effect_labels: vec!["a".into(), "b".into()],
            z: from_rows(&[&[1.0, 0.0], &[1.0, 0.0], &[0.0, 1.0], &[0.0, 1.0]]),
            params: GblupParams::default(),
        };
        assert!(run_gblup(input).is_err());
    }

    #[test]
    fn incidence_row_sum_rejected() {
        let input = GblupInput {
            genotype_ids: vec!["g0".into(), "g1".into()],
            grm: from_rows(&[&[1.0, 0.0], &[0.0, 1.0]]),
            y: vec![1.0, 2.0],
            x: from_rows(&[&[1.0], &[1.0]]),
            fixed_effect_labels: vec!["intercept".into()],
            z: from_rows(&[&[1.0, 1.0], &[0.0, 1.0]]),
            params: GblupParams::default(),
        };
        assert!(run_gblup(input).is_err());
    }

    #[test]
    fn incidence_entry_invalid_rejected() {
        let input = GblupInput {
            genotype_ids: vec!["g0".into(), "g1".into()],
            grm: from_rows(&[&[1.0, 0.0], &[0.0, 1.0]]),
            y: vec![1.0, 2.0],
            x: from_rows(&[&[1.0], &[1.0]]),
            fixed_effect_labels: vec!["intercept".into()],
            z: from_rows(&[&[0.5, 0.5], &[0.0, 1.0]]),
            params: GblupParams::default(),
        };
        assert!(run_gblup(input).is_err());
    }

    #[test]
    fn grm_symmetry_rejected() {
        let input = GblupInput {
            genotype_ids: vec!["g0".into(), "g1".into()],
            grm: from_rows(&[&[1.0, 0.2], &[0.3, 1.0]]),
            y: vec![1.0, 2.0],
            x: from_rows(&[&[1.0], &[1.0]]),
            fixed_effect_labels: vec!["intercept".into()],
            z: from_rows(&[&[1.0, 0.0], &[0.0, 1.0]]),
            params: GblupParams::default(),
        };
        assert!(run_gblup(input).is_err());
    }

    #[test]
    fn ai_and_em_agree_on_simple_case() {
        let grm = from_rows(&[&[1.0, 0.2], &[0.2, 1.0]]);
        let y = vec![1.0, 1.5, 3.0, 3.5];
        let x = from_rows(&[&[1.0], &[1.0], &[1.0], &[1.0]]);
        let z = from_rows(&[&[1.0, 0.0], &[1.0, 0.0], &[0.0, 1.0], &[0.0, 1.0]]);
        let input = GblupInput {
            genotype_ids: vec!["g0".into(), "g1".into()],
            grm: grm.clone(),
            y: y.clone(),
            x: x.clone(),
            fixed_effect_labels: vec!["intercept".into()],
            z: z.clone(),
            params: GblupParams {
                init_genomic_variance: 0.5,
                init_residual_variance: 0.5,
                tolerance: 1.0e-10,
                max_iterations: 500,
            },
        };
        let ai = run_gblup(input).unwrap();

        let mut va = 0.5;
        let mut ve = 0.5;
        let _ = crate::reml_engine::em_reml(&y, &x, &z, &grm, &mut va, &mut ve, 5000);
        assert!(
            (ai.genomic_variance - va).abs() < 1.0e-5,
            "va ai={} em={}",
            ai.genomic_variance,
            va
        );
        assert!(
            (ai.residual_variance - ve).abs() < 1.0e-5,
            "ve ai={} em={}",
            ai.residual_variance,
            ve
        );
    }

    #[test]
    fn permutation_invariance() {
        let grm = from_rows(&[&[1.0, 0.2], &[0.2, 1.0]]);
        let y = vec![1.0, 1.5, 3.0, 3.5];
        let x = from_rows(&[&[1.0], &[1.0], &[1.0], &[1.0]]);
        let z = from_rows(&[&[1.0, 0.0], &[1.0, 0.0], &[0.0, 1.0], &[0.0, 1.0]]);
        let base = run_gblup(GblupInput {
            genotype_ids: vec!["g0".into(), "g1".into()],
            grm: grm.clone(),
            y: y.clone(),
            x: x.clone(),
            fixed_effect_labels: vec!["intercept".into()],
            z: z.clone(),
            params: GblupParams::default(),
        })
        .unwrap();

        let grm_p = from_rows(&[&[1.0, 0.2], &[0.2, 1.0]]);
        let z_p = from_rows(&[&[0.0, 1.0], &[0.0, 1.0], &[1.0, 0.0], &[1.0, 0.0]]);
        let perm = run_gblup(GblupInput {
            genotype_ids: vec!["g1".into(), "g0".into()],
            grm: grm_p,
            y: y.clone(),
            x: x.clone(),
            fixed_effect_labels: vec!["intercept".into()],
            z: z_p,
            params: GblupParams::default(),
        })
        .unwrap();
        assert!((perm.genomic_variance - base.genomic_variance).abs() < 1e-9);
        assert!((perm.residual_variance - base.residual_variance).abs() < 1e-9);
        assert!((perm.breeding_values[0] - base.breeding_values[1]).abs() < 1e-9);
        assert!((perm.breeding_values[1] - base.breeding_values[0]).abs() < 1e-9);
    }

    #[test]
    fn multiple_fixed_effects() {
        let grm = from_rows(&[&[1.0, 0.2], &[0.2, 1.0]]);
        let y = vec![1.2, 2.1, 3.9, 5.0];
        let x = from_rows(&[&[1.0, 0.0], &[1.0, 1.0], &[1.0, 0.0], &[1.0, 1.0]]);
        let z = from_rows(&[&[1.0, 0.0], &[1.0, 0.0], &[0.0, 1.0], &[0.0, 1.0]]);
        let res = run_gblup(GblupInput {
            genotype_ids: vec!["g0".into(), "g1".into()],
            grm,
            y,
            x,
            fixed_effect_labels: vec!["intercept".into(), "trt".into()],
            z,
            params: GblupParams::default(),
        });
        let res = res.unwrap();
        assert_eq!(res.fixed_effects.len(), 2);
        assert!(res.fixed_effects.iter().all(|v| v.is_finite()));
    }

    /// Independent numerical reference fixture.
    ///
    /// Reference method: EM REML (independent score-based iterations) for
    /// variance components, followed by Henderson mixed-model equations solved
    /// with Cholesky factorisation for fixed effects and breeding values.
    /// Input: 2 genotypes, GRM [[1,0.2],[0.2,1]], 4 records
    /// (two per genotype), phenotypes [1.0,1.5,3.0,3.5], intercept fixed effect.
    /// Expected values below are the converged EM/Cholesky reference.
    #[test]
    fn independent_reference_fixture() {
        let res = run_gblup(GblupInput {
            genotype_ids: vec!["g0".into(), "g1".into()],
            grm: from_rows(&[&[1.0, 0.2], &[0.2, 1.0]]),
            y: vec![1.0, 1.5, 3.0, 3.5],
            x: from_rows(&[&[1.0], &[1.0], &[1.0], &[1.0]]),
            fixed_effect_labels: vec!["intercept".into()],
            z: from_rows(&[&[1.0, 0.0], &[1.0, 0.0], &[0.0, 1.0], &[0.0, 1.0]]),
            params: GblupParams {
                tolerance: 1.0e-12,
                max_iterations: 1000,
                ..Default::default()
            },
        })
        .unwrap();
        assert!((res.genomic_variance - 2.421875).abs() < 1.0e-9);
        assert!((res.residual_variance - 0.125).abs() < 1.0e-9);
        assert!((res.fixed_effects[0] - 2.25).abs() < 1.0e-9);
        assert!((res.breeding_values[0] + 0.96875).abs() < 1.0e-9);
        assert!((res.breeding_values[1] - 0.96875).abs() < 1.0e-9);
        assert!((res.restricted_log_likelihood + 0.8068528194400548).abs() < 1.0e-9);
        assert!(res.converged);
        assert!(!res.boundary);
    }

    /// Additional independent numerical reference fixture: multiple fixed effects.
    #[test]
    fn independent_reference_fixture_multiple_fixed_effects() {
        let res = run_gblup(GblupInput {
            genotype_ids: vec!["g0".into(), "g1".into()],
            grm: from_rows(&[&[1.0, 0.2], &[0.2, 1.0]]),
            y: vec![1.2, 2.1, 3.9, 5.0],
            x: from_rows(&[&[1.0, 0.0], &[1.0, 1.0], &[1.0, 0.0], &[1.0, 1.0]]),
            fixed_effect_labels: vec!["intercept".into(), "trt".into()],
            z: from_rows(&[&[1.0, 0.0], &[1.0, 0.0], &[0.0, 1.0], &[0.0, 1.0]]),
            params: GblupParams {
                tolerance: 1.0e-12,
                max_iterations: 1000,
                ..Default::default()
            },
        })
        .unwrap();
        assert!((res.genomic_variance - 4.89375).abs() < 1e-9);
        assert!((res.residual_variance - 0.01).abs() < 1e-9);
        assert!((res.fixed_effects[0] - 2.55).abs() < 1e-9);
        assert!((res.fixed_effects[1] - 1.0).abs() < 1e-9);
        assert!((res.breeding_values[0] + 1.3982142857142843).abs() < 1e-9);
        assert!((res.breeding_values[1] - 1.3982142857142843).abs() < 1e-9);
        assert!(res.converged);
    }

    /// Independent PEV reference via mixed-model equations.
    fn independent_pev_reference(
        genotype_ids: &[String],
        grm: &Matrix,
        y: &[f64],
        x: &Matrix,
        z: &Matrix,
        va: f64,
        ve: f64,
    ) -> Vec<f64> {
        let q = genotype_ids.len();
        let n = y.len();
        let p = x.cols();
        // G inverse.
        let (g_inv, _) = crate::pca_svd::spd_inverse_logdet(grm).unwrap();
        let lambda = ve / va;
        let mut c = Matrix::zeros(p + q, p + q).unwrap();
        // X'X, X'Z, Z'X, Z'Z
        for i in 0..(p + q) {
            for j in 0..(p + q) {
                let mut sum = 0.0;
                for r in 0..n {
                    let xi = if i < p { x[(r, i)] } else { z[(r, i - p)] };
                    let xj = if j < p { x[(r, j)] } else { z[(r, j - p)] };
                    sum += xi * xj;
                }
                c[(i, j)] = sum;
            }
        }
        for i in 0..q {
            for j in 0..q {
                c[(p + i, p + j)] += lambda * g_inv[(i, j)];
            }
        }
        let (cinv, _) = crate::pca_svd::spd_inverse_logdet(&c).unwrap();
        let mut out = vec![0.0; q];
        for j in 0..q {
            out[j] = ve * cinv[(p + j, p + j)];
        }
        out
    }

    #[test]
    fn pev_matches_independent_mme_reference() {
        let grm = from_rows(&[&[1.0, 0.2], &[0.2, 1.0]]);
        let y = vec![1.0, 1.5, 3.0, 3.5];
        let x = from_rows(&[&[1.0], &[1.0], &[1.0], &[1.0]]);
        let z = from_rows(&[&[1.0, 0.0], &[1.0, 0.0], &[0.0, 1.0], &[0.0, 1.0]]);
        let input = GblupInput {
            genotype_ids: vec!["g0".into(), "g1".into()],
            grm: grm.clone(),
            y: y.clone(),
            x: x.clone(),
            fixed_effect_labels: vec!["intercept".into()],
            z: z.clone(),
            params: GblupParams {
                tolerance: 1.0e-12,
                max_iterations: 1000,
                ..Default::default()
            },
        };
        let res = run_gblup(input).unwrap();
        let expected = independent_pev_reference(
            &["g0".into(), "g1".into()],
            &grm,
            &y,
            &x,
            &z,
            res.genomic_variance,
            res.residual_variance,
        );
        for i in 0..2 {
            assert!(
                (res.pev[i] - expected[i]).abs() < 1.0e-9,
                "pev[{}]: got {} expected {}",
                i,
                res.pev[i],
                expected[i]
            );
            let prior = res.prior_genetic_variance[i];
            let rel = 1.0 - res.pev[i] / prior;
            assert!((res.reliability[i] - rel).abs() < 1.0e-12);
            assert!((res.accuracy[i] - rel.sqrt()).abs() < 1.0e-12);
        }
    }

    #[test]
    fn pev_fixed_effect_adjustment() {
        // Compare PEV with fixed effects estimated vs. a model with no
        // fixed-effect uncertainty is not directly; instead verify that
        // adding a covariate changes PEV (fixed-effect adjustment present).
        let grm = from_rows(&[&[1.0, 0.2], &[0.2, 1.0]]);
        let y = vec![1.2, 2.1, 3.9, 5.0];
        let x = from_rows(&[&[1.0, 0.0], &[1.0, 1.0], &[1.0, 0.0], &[1.0, 1.0]]);
        let z = from_rows(&[&[1.0, 0.0], &[1.0, 0.0], &[0.0, 1.0], &[0.0, 1.0]]);
        let input = GblupInput {
            genotype_ids: vec!["g0".into(), "g1".into()],
            grm: grm.clone(),
            y: y.clone(),
            x: x.clone(),
            fixed_effect_labels: vec!["intercept".into(), "trt".into()],
            z: z.clone(),
            params: GblupParams {
                tolerance: 1.0e-12,
                max_iterations: 1000,
                ..Default::default()
            },
        };
        let res = run_gblup(input).unwrap();
        let expected = independent_pev_reference(
            &["g0".into(), "g1".into()],
            &grm,
            &y,
            &x,
            &z,
            res.genomic_variance,
            res.residual_variance,
        );
        for i in 0..2 {
            assert!((res.pev[i] - expected[i]).abs() < 1.0e-9);
        }
    }

    #[test]
    fn pev_unphenotyped_genotype() {
        let grm = from_rows(&[&[1.0, 0.3, 0.1], &[0.3, 1.0, 0.2], &[0.1, 0.2, 1.0]]);
        let y = vec![1.0, 1.5, 3.0, 3.5];
        let x = from_rows(&[&[1.0], &[1.0], &[1.0], &[1.0]]);
        let z = from_rows(&[
            &[1.0, 0.0, 0.0],
            &[1.0, 0.0, 0.0],
            &[0.0, 1.0, 0.0],
            &[0.0, 1.0, 0.0],
        ]);
        let input = GblupInput {
            genotype_ids: vec!["g0".into(), "g1".into(), "g2".into()],
            grm: grm.clone(),
            y: y.clone(),
            x: x.clone(),
            fixed_effect_labels: vec!["intercept".into()],
            z: z.clone(),
            params: GblupParams::default(),
        };
        let res = run_gblup(input).unwrap();
        assert_eq!(res.pev.len(), 3);
        assert_eq!(res.reliability.len(), 3);
        // unphenotyped genotype has lower reliability than phenotyped? Not necessarily,
        // but PEV finite.
        assert!(res.pev.iter().all(|v| v.is_finite()));
        let expected = independent_pev_reference(
            &["g0".into(), "g1".into(), "g2".into()],
            &grm,
            &y,
            &x,
            &z,
            res.genomic_variance,
            res.residual_variance,
        );
        for i in 0..3 {
            assert!((res.pev[i] - expected[i]).abs() < 1.0e-9);
        }
    }

    #[test]
    fn pev_permutation_invariance() {
        let grm = from_rows(&[&[1.0, 0.2], &[0.2, 1.0]]);
        let y = vec![1.0, 1.5, 3.0, 3.5];
        let x = from_rows(&[&[1.0], &[1.0], &[1.0], &[1.0]]);
        let z = from_rows(&[&[1.0, 0.0], &[1.0, 0.0], &[0.0, 1.0], &[0.0, 1.0]]);
        let base = run_gblup(GblupInput {
            genotype_ids: vec!["g0".into(), "g1".into()],
            grm: grm.clone(),
            y: y.clone(),
            x: x.clone(),
            fixed_effect_labels: vec!["intercept".into()],
            z: z.clone(),
            params: GblupParams::default(),
        })
        .unwrap();
        let grm_p = from_rows(&[&[1.0, 0.2], &[0.2, 1.0]]);
        let z_p = from_rows(&[&[0.0, 1.0], &[0.0, 1.0], &[1.0, 0.0], &[1.0, 0.0]]);
        let perm = run_gblup(GblupInput {
            genotype_ids: vec!["g1".into(), "g0".into()],
            grm: grm_p,
            y: y.clone(),
            x: x.clone(),
            fixed_effect_labels: vec!["intercept".into()],
            z: z_p,
            params: GblupParams::default(),
        })
        .unwrap();
        assert!((perm.pev[0] - base.pev[1]).abs() < 1e-9);
        assert!((perm.pev[1] - base.pev[0]).abs() < 1e-9);
        assert!((perm.reliability[0] - base.reliability[1]).abs() < 1e-9);
    }

    #[test]
    fn pev_repeated_records() {
        let grm = from_rows(&[&[1.0, 0.1], &[0.1, 1.0]]);
        let y = vec![10.0, 10.2, 10.1, 20.0, 19.8];
        let x = from_rows(&[&[1.0], &[1.0], &[1.0], &[1.0], &[1.0]]);
        let z = from_rows(&[
            &[1.0, 0.0],
            &[1.0, 0.0],
            &[1.0, 0.0],
            &[0.0, 1.0],
            &[0.0, 1.0],
        ]);
        let input = GblupInput {
            genotype_ids: vec!["g0".into(), "g1".into()],
            grm: grm.clone(),
            y: y.clone(),
            x: x.clone(),
            fixed_effect_labels: vec!["intercept".into()],
            z: z.clone(),
            params: GblupParams::default(),
        };
        let res = run_gblup(input).unwrap();
        let expected = independent_pev_reference(
            &["g0".into(), "g1".into()],
            &grm,
            &y,
            &x,
            &z,
            res.genomic_variance,
            res.residual_variance,
        );
        for i in 0..2 {
            assert!((res.pev[i] - expected[i]).abs() < 1.0e-9);
        }
    }

    #[test]
    fn pev_grm_diagonal_and_prior() {
        let grm = from_rows(&[&[1.2, 0.2], &[0.2, 0.8]]);
        let y = vec![1.0, 1.5, 3.0, 3.5];
        let x = from_rows(&[&[1.0], &[1.0], &[1.0], &[1.0]]);
        let z = from_rows(&[&[1.0, 0.0], &[1.0, 0.0], &[0.0, 1.0], &[0.0, 1.0]]);
        let res = run_gblup(GblupInput {
            genotype_ids: vec!["g0".into(), "g1".into()],
            grm: grm.clone(),
            y,
            x,
            fixed_effect_labels: vec!["intercept".into()],
            z,
            params: GblupParams::default(),
        })
        .unwrap();
        assert!((res.grm_diagonal[0] - 1.2).abs() < 1e-12);
        assert!((res.grm_diagonal[1] - 0.8).abs() < 1e-12);
        assert!((res.prior_genetic_variance[0] - res.genomic_variance * 1.2).abs() < 1e-12);
    }

    #[test]
    fn pev_unphenotyped_related() {
        // related unphenotyped genotype should have finite PEV/reliability
        let y = vec![1.0, 2.0, 1.2, 2.1];
        let x = from_rows(&[&[1.0], &[1.0], &[1.0], &[1.0]]);
        let input = GblupInput {
            genotype_ids: vec!["g0".into(), "g1".into(), "g2".into()],
            // extend GRM to 3 with third related to both
            grm: from_rows(&[&[1.0, 0.5, 0.4], &[0.5, 1.0, 0.3], &[0.4, 0.3, 1.0]]),
            y,
            x,
            fixed_effect_labels: vec!["intercept".into()],
            z: from_rows(&[
                &[1.0, 0.0, 0.0],
                &[0.0, 1.0, 0.0],
                &[1.0, 0.0, 0.0],
                &[0.0, 1.0, 0.0],
            ]),
            params: GblupParams::default(),
        };
        let res = run_gblup(input).unwrap();
        assert_eq!(res.pev.len(), 3);
        assert!(res.pev.iter().all(|v| v.is_finite()));
        assert!(res.reliability.iter().all(|v| (0.0..=1.0).contains(v)));
    }

    #[test]
    fn repeated_records_work() {
        let grm = from_rows(&[&[1.0, 0.1], &[0.1, 1.0]]);
        let y = vec![10.0, 10.2, 10.1, 20.0, 19.8];
        let x = from_rows(&[&[1.0], &[1.0], &[1.0], &[1.0], &[1.0]]);
        let z = from_rows(&[
            &[1.0, 0.0],
            &[1.0, 0.0],
            &[1.0, 0.0],
            &[0.0, 1.0],
            &[0.0, 1.0],
        ]);
        let res = run_gblup(GblupInput {
            genotype_ids: vec!["g0".into(), "g1".into()],
            grm,
            y,
            x,
            fixed_effect_labels: vec!["intercept".into()],
            z,
            params: GblupParams::default(),
        })
        .unwrap();
        assert_eq!(res.breeding_values.len(), 2);
        // g1 should have higher breeding value
        assert!(res.breeding_values[1] > res.breeding_values[0]);
    }
}
