//! Selection indices and expected response.

#![allow(missing_docs)]
//!
//! Corrections:
//! - Desired-gains coefficients solve G*b = d, giving responses proportional
//!   to d. The source's P^-1*G*d treats d as economic weights instead.
//! - P is retained in the desired-gains interface for compatibility of intent
//!   and covariance validation; it does not determine the coefficient
//!   direction when all traits have specified desired gains.
//! - Solves systems rather than explicitly forming inverses.
//!
//! No restricted-selection-index function existed in the supplied source.

use crate::pca_svd::{Matrix, Result, check_symmetric, chol_solve, cholesky, dot, ensure_finite};

fn validate(p: &Matrix, g: &Matrix, vector: &[f64]) -> Result<()> {
    let t = p.rows();
    if p.cols() != t || g.rows() != t || g.cols() != t || vector.len() != t {
        return Err("selection-index dimensions mismatch");
    }
    ensure_finite(vector)?;
    check_symmetric(g)?;
    cholesky(p)?;
    Ok(())
}

pub fn smith_hazel_index(p: &Matrix, g: &Matrix, a: &[f64]) -> Result<Vec<f64>> {
    validate(p, g, a)?;
    let ga = g.mv(a)?;
    chol_solve(&cholesky(p)?, &ga)
}

pub fn desired_gains_index(p: &Matrix, g: &Matrix, desired_gains: &[f64]) -> Result<Vec<f64>> {
    validate(p, g, desired_gains)?;
    // Strict SPD requirement: singular G requires a generalized inverse
    // and an explicit feasibility policy, which this implementation omits.
    chol_solve(&cholesky(g)?, desired_gains)
}

#[derive(Clone, Debug)]
pub struct SelectionResponse {
    pub response: Vec<f64>,
    pub accuracy: f64,
}

pub fn compute_selection_response(
    b: &[f64],
    p: &Matrix,
    g: &Matrix,
    a: &[f64],
    intensity: f64,
) -> Result<SelectionResponse> {
    validate(p, g, a)?;
    if b.len() != a.len() || !intensity.is_finite() || intensity < 0.0 {
        return Err("invalid index coefficients or selection intensity");
    }
    ensure_finite(b)?;
    let pb = p.mv(b)?;
    let ga = g.mv(a)?;
    let gb = g.mv(b)?;
    let var_i = dot(b, &pb);
    let var_a = dot(a, &ga);
    let covariance = dot(b, &ga);

    ensure_finite(&[var_i, var_a, covariance])?;
    if var_i <= 0.0 || var_a <= 0.0 {
        return Err("index or aggregate genetic variance is nonpositive");
    }

    let sigma_i = var_i.sqrt();
    let accuracy = (covariance / sigma_i) / var_a.sqrt();
    if !accuracy.is_finite() || accuracy.abs() > 1.0 + 1.0e-8 {
        return Err("inconsistent covariance inputs produce invalid accuracy");
    }
    let response: Vec<f64> = gb.iter().map(|x| intensity * x / sigma_i).collect();
    ensure_finite(&response)?;

    Ok(SelectionResponse {
        response,
        accuracy: accuracy.clamp(-1.0, 1.0),
    })
}
