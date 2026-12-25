//! BLUP, GBLUP, and preconditioned conjugate gradients.

#![allow(missing_docs)]
//!
//! BLUP assumes independent residual errors with common variance.
//! GBLUP includes an intercept and uses Z = I.
//!
//! Differences from the Fortran code:
//! - GBLUP solves through V = G + lambda*I rather than explicitly inverting G.
//! - The original 0.001 genomic diagonal ridge is retained.
//!   This changes the covariance model, not just arithmetic stability.
//! - PCG uses tol * max(||rhs||, 1) and returns zero iterations if the
//!   supplied initial solution already satisfies that criterion.
//! - Matrix dimensions are inferred from Matrix rather than repeated.

use crate::kinship::compute_grm_vanraden1;
use crate::pca_svd::{
    Matrix, Result, check_symmetric, chol_solve, cholesky, dot, ensure_finite, norm, solve,
};
use serde::Serialize;

/// Henderson MME solution with prediction-error variances: `beta`
/// (fixed effects), `u` (the EBVs), `pev`, the diagonal of the
/// random-effect block of the inverse MME coefficient matrix scaled by
/// the residual variance, and `reliability` per individual.
/// Ordering matches `u` (random-effect column j ↔ `pev[j]` ↔
/// `breeding_values[j]` downstream).
#[derive(Clone, Debug, Serialize)]
pub struct BlupPevResult {
    pub beta: Vec<f64>,
    pub u: Vec<f64>,
    pub pev: Vec<f64>,
    pub reliability: Vec<f64>,
}

/// Interior Henderson solve with PEV and reliability over
/// `y = Xb + Zu + e`, `u ~ N(0, varA * A)`, `e ~ N(0, varE * I)`.
/// Returns the fixed effects, the EBVs, the prediction-error diagonal,
/// and the per-individual reliability `1 - PEV_i / (varA * A_ii)`.
///
/// `a_diag` is the relationship-matrix diagonal over the same order
/// (the actual shipped `A` diagonal — inbreeding-aware, since
/// `A_ii = 1 + F_i`): the genetic-variance denominator is per
/// individual, never a bare `varA`. Entries must be finite and
/// positive; the MME coefficient matrix must be numerically positive
/// definite (its Cholesky failure is an explicit invalid-model error,
/// never a silent fallback).
pub fn compute_blup_pev(
    y: &[f64],
    x: &Matrix,
    z: &Matrix,
    a_inv: &Matrix,
    a_diag: &[f64],
    var_a: f64,
    var_e: f64,
) -> Result<BlupPevResult> {
    let q = z.cols();
    if a_diag.len() != q {
        return Err("relationship diagonal must match the group count");
    }
    for value in a_diag.iter() {
        if !value.is_finite() || *value <= 0.0 {
            return Err("relationship diagonal must be finite and positive");
        }
    }
    let (c, rhs) = assemble_mme(y, x, z, a_inv, var_a, var_e)?;
    let p = x.cols();
    let solution = solve(&c, &rhs)?;
    let pev = pev_diagonal(&c, p, q, var_e)?;
    let reliability = reliability_from_pev(&pev, a_diag, var_a)?;
    Ok(BlupPevResult {
        beta: solution[..p].to_vec(),
        u: solution[p..].to_vec(),
        pev,
        reliability,
    })
}

/// Diagonal of the random-effect block of the inverse MME coefficient
/// matrix, scaled by the residual variance: `PEV_j = varE * (C^-1)_{p+j}`.
///
/// Numerics: one Cholesky factorization of the assembled SPD system,
/// then one triangular solve per random-effect unit vector — the
/// diagonal only, never a full inverse, never a second factorization
/// per column. Because the solve runs against the FULL (p+q) system,
/// fixed-effect estimation uncertainty is included by construction (a
/// conditional `(Z'Z + λA⁻¹)^-1` form would pretend β known and give a
/// different, smaller answer — pinned by test).
///
/// Validity: every entry must be finite and non-negative. A negative
/// within the method tolerance band is floating-point dust on a
/// positive-definite inverse and snaps to zero; anything larger is an
/// explicit error, never clipped silently.
pub fn pev_diagonal(c: &Matrix, p: usize, q: usize, var_e: f64) -> Result<Vec<f64>> {
    use crate::methods::{ABS_TOL, REL_TOL};
    let size = p.checked_add(q).ok_or("dimension overflow")?;
    if c.rows() != size || c.cols() != size {
        return Err("MME dimensions mismatch");
    }
    if !var_e.is_finite() || var_e <= 0.0 {
        return Err("residual variance must be finite and positive");
    }
    let factor = cholesky(c)?;
    let mut pev = Vec::with_capacity(q);
    for j in 0..q {
        let mut unit = vec![0.0; size];
        unit[p + j] = 1.0;
        let column = chol_solve(&factor, &unit)?;
        pev.push(var_e * column[p + j]);
    }
    ensure_finite(&pev)?;
    let scale = pev.iter().fold(0.0_f64, |m, v| m.max(v.abs()));
    let floor = -(ABS_TOL + REL_TOL * scale);
    for value in pev.iter_mut() {
        if *value < 0.0 {
            if *value < floor {
                return Err("prediction-error variance not numerically positive");
            }
            *value = 0.0;
        }
    }
    Ok(pev)
}

/// Reliability from the PEV diagonal: `r_i = 1 - PEV_i / (varA * A_ii)`.
/// The denominator is the individual's own genetic variance under the
/// shipped relationship model — inbreeding-aware via `A_ii`, never a
/// bare `varA`. Values inside [0, 1] pass through exactly; excursions
/// within the method tolerance band snap to the edge (floating-point
/// dust); anything beyond fails explicitly instead of being clipped.
pub fn reliability_from_pev(pev: &[f64], a_diag: &[f64], var_a: f64) -> Result<Vec<f64>> {
    use crate::methods::{ABS_TOL, REL_TOL};
    if pev.len() != a_diag.len() {
        return Err("PEV and relationship diagonal lengths disagree");
    }
    if !var_a.is_finite() || var_a <= 0.0 {
        return Err("additive variance must be finite and positive");
    }
    let mut out = Vec::with_capacity(pev.len());
    for (pev_i, a_ii) in pev.iter().zip(a_diag.iter()) {
        if !pev_i.is_finite() || !a_ii.is_finite() || *a_ii <= 0.0 {
            return Err("PEV reliability inputs must be finite with positive A_ii");
        }
        let value = 1.0 - pev_i / (var_a * a_ii);
        if !value.is_finite() {
            return Err("reliability is not finite");
        }
        if value < 0.0 {
            if value < -(ABS_TOL + REL_TOL) {
                return Err("reliability outside model domain");
            }
            out.push(0.0);
        } else if value > 1.0 {
            if value > 1.0 + ABS_TOL + REL_TOL {
                return Err("reliability outside model domain");
            }
            out.push(1.0);
        } else {
            out.push(value);
        }
    }
    Ok(out)
}

/// Validate a relationship precision matrix for q groups: square,
/// symmetric, and positive-definite. Shared by the interior solve and the
/// boundary branch so both paths enforce the same structural contract on
/// model structure that the solver does not consume.
pub fn validate_precision(a_inv: &Matrix, q: usize) -> Result<()> {
    if a_inv.rows() != q || a_inv.cols() != q {
        return Err("BLUP dimensions mismatch");
    }
    check_symmetric(a_inv)?;
    // Require a valid positive-definite precision matrix.
    cholesky(a_inv)?;
    Ok(())
}

/// Assemble the Henderson MME system `C [beta; u] = rhs` for
/// `y = Xb + Zu + e`, `u ~ N(0, varA * A)`, `e ~ N(0, varE * I)`:
/// `C = [[X'X, X'Z], [Z'X, Z'Z + lambda * A^-1]]` with
/// `lambda = varE / varA`. Shared verbatim by the EBV solve and the
/// PEV diagonal so both consume the identical coefficient system.
fn assemble_mme(
    y: &[f64],
    x: &Matrix,
    z: &Matrix,
    a_inv: &Matrix,
    var_a: f64,
    var_e: f64,
) -> Result<(Matrix, Vec<f64>)> {
    let (n, p, q) = (x.rows(), x.cols(), z.cols());
    if y.len() != n || z.rows() != n || a_inv.rows() != q || a_inv.cols() != q {
        return Err("BLUP dimensions mismatch");
    }
    if !var_a.is_finite() || !var_e.is_finite() || var_a <= 0.0 || var_e <= 0.0 {
        return Err("variances must be finite and positive");
    }
    ensure_finite(y)?;
    validate_precision(a_inv, q)?;

    let lambda = var_e / var_a;
    if !lambda.is_finite() {
        return Err("variance ratio overflow");
    }
    let size = p.checked_add(q).ok_or("dimension overflow")?;
    let mut c = Matrix::zeros(size, size)?;
    let mut rhs = vec![0.0; size];

    let design = |row: usize, col: usize| {
        if col < p {
            x[(row, col)]
        } else {
            z[(row, col - p)]
        }
    };

    for j in 0..size {
        rhs[j] = (0..n).map(|i| design(i, j) * y[i]).sum();
        for i in 0..size {
            c[(i, j)] = (0..n).map(|r| design(r, i) * design(r, j)).sum();
        }
    }
    for j in 0..q {
        for i in 0..q {
            c[(p + i, p + j)] += lambda * a_inv[(i, j)];
        }
    }
    Ok((c, rhs))
}

pub fn compute_gblup(genotypes: &Matrix, phenotypes: &[f64], h2: f64) -> Result<Vec<f64>> {
    let n = genotypes.rows();
    if phenotypes.len() != n {
        return Err("GBLUP dimensions mismatch");
    }
    ensure_finite(phenotypes)?;
    if !h2.is_finite() || h2 <= 0.0 || h2 >= 1.0 {
        return Err("heritability must lie strictly between 0 and 1");
    }

    let mut g = compute_grm_vanraden1(genotypes)?;
    for i in 0..n {
        g[(i, i)] += 0.001;
    }

    let lambda = (1.0 - h2) / h2;
    let mut v = g.clone();
    for i in 0..n {
        v[(i, i)] += lambda;
    }
    let l = cholesky(&v)?;
    let ones = vec![1.0; n];
    let vi_y = chol_solve(&l, phenotypes)?;
    let vi_one = chol_solve(&l, &ones)?;
    let denominator = dot(&ones, &vi_one);
    if denominator <= 0.0 || !denominator.is_finite() {
        return Err("invalid intercept information");
    }
    let mean = dot(&ones, &vi_y) / denominator;
    let residual: Vec<f64> = phenotypes.iter().map(|y| y - mean).collect();
    let weights = chol_solve(&l, &residual)?;
    g.mv(&weights)
}

/// Ordinary least-squares fixed effects: beta = (X'X)^-1 X'y. This is the
/// BLUE under V = varE * I, i.e. exactly the fixed-effect solution of the
/// mixed model at the varA = 0 boundary. Rank-deficient X fails honestly
/// through the direct solver instead of producing a spurious BLUE.
pub fn ols_fixed_effects(x: &Matrix, y: &[f64]) -> Result<Vec<f64>> {
    let (n, p) = (x.rows(), x.cols());
    if y.len() != n {
        return Err("BLUP dimensions mismatch");
    }
    ensure_finite(y)?;
    let xt = x.transpose()?;
    let xtx = xt.mul(x)?;
    let mut xty = vec![0.0; p];
    for j in 0..p {
        xty[j] = (0..n).map(|i| x[(i, j)] * y[i]).sum();
    }
    solve(&xtx, &xty)
}

/// Jacobi-preconditioned conjugate gradients.
/// The caller must supply an SPD coefficient matrix.
/// The supplied solution is updated in place, including on nonconvergence.
pub fn solve_mme(
    c: &Matrix,
    rhs: &[f64],
    solution: &mut [f64],
    tol: f64,
    max_iter: usize,
) -> Result<usize> {
    check_symmetric(c)?;
    let n = c.rows();
    if rhs.len() != n || solution.len() != n {
        return Err("PCG dimensions mismatch");
    }
    if !tol.is_finite() || tol <= 0.0 || max_iter == 0 {
        return Err("invalid PCG controls");
    }
    ensure_finite(rhs)?;
    ensure_finite(solution)?;

    let mut inverse_diagonal = vec![0.0; n];
    for i in 0..n {
        if c[(i, i)] <= 0.0 {
            return Err("PCG requires positive diagonal entries");
        }
        inverse_diagonal[i] = 1.0 / c[(i, i)];
    }
    ensure_finite(&inverse_diagonal)?;

    let cx = c.mv(solution)?;
    let mut r: Vec<f64> = rhs.iter().zip(cx).map(|(b, ax)| b - ax).collect();
    let target = tol * norm(rhs).max(1.0);
    if !target.is_finite() {
        return Err("PCG tolerance overflow");
    }
    if norm(&r) <= target {
        return Ok(0);
    }

    let mut z: Vec<f64> = r
        .iter()
        .zip(&inverse_diagonal)
        .map(|(r, m)| r * m)
        .collect();
    let mut p = z.clone();
    let mut rz = dot(&r, &z);

    for iteration in 1..=max_iter {
        if !rz.is_finite() || rz <= 0.0 {
            return Err("PCG preconditioner breakdown");
        }
        let ap = c.mv(&p)?;
        let pap = dot(&p, &ap);
        if !pap.is_finite() || pap <= 0.0 {
            return Err("PCG nonpositive curvature");
        }
        let alpha = rz / pap;

        for i in 0..n {
            solution[i] += alpha * p[i];
            r[i] -= alpha * ap[i];
        }
        ensure_finite(solution)?;
        ensure_finite(&r)?;

        if norm(&r) <= target {
            // Verify against the true residual before reporting success.
            let ax = c.mv(solution)?;
            for i in 0..n {
                r[i] = rhs[i] - ax[i];
            }
            if norm(&r) <= target {
                return Ok(iteration);
            }
            // Restart after replacing the recursively updated residual.
            for i in 0..n {
                z[i] = inverse_diagonal[i] * r[i];
            }
            p.clone_from(&z);
            rz = dot(&r, &z);
            continue;
        }

        for i in 0..n {
            z[i] = inverse_diagonal[i] * r[i];
        }
        let next_rz = dot(&r, &z);
        if !next_rz.is_finite() || next_rz <= 0.0 {
            return Err("PCG residual breakdown");
        }
        let beta = next_rz / rz;
        for i in 0..n {
            p[i] = z[i] + beta * p[i];
        }
        rz = next_rz;
    }
    Err("PCG did not converge")
}
