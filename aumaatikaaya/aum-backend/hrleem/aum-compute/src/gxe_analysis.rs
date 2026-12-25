//! AMMI, GGE, and Finlay-Wilkinson analysis.

#![allow(missing_docs)]
//!
//! Input is a complete genotype-by-environment table of comparable means.
//! Missing/unbalanced trials require an appropriate modeling step first.
//! Squared singular values are returned as in the Fortran source.
//! Undefined regressions return errors rather than an arbitrary slope of 1.

use crate::pca_svd::{Matrix, Result, compute_svd, ensure_finite};

#[derive(Clone, Debug)]
pub struct AmmiResult {
    pub g_effects: Vec<f64>,
    pub e_effects: Vec<f64>,
    pub g_scores: Matrix,
    pub e_scores: Matrix,
    pub eigenvalues: Vec<f64>,
    pub grand_mean: f64,
}

#[derive(Clone, Copy, Debug)]
#[non_exhaustive]
pub enum GgeScaling {
    Symmetric,
    Genotype,
    Environment,
}

#[derive(Clone, Debug)]
pub struct GgeResult {
    pub g_scores: Matrix,
    pub e_scores: Matrix,
    pub eigenvalues: Vec<f64>,
}

#[derive(Clone, Debug)]
pub struct FinlayWilkinsonResult {
    pub means: Vec<f64>,
    pub slopes: Vec<f64>,
    /// None when the genotype response has zero variance.
    pub r_squared: Vec<Option<f64>>,
    pub env_index: Vec<f64>,
}

pub(crate) fn table_means(y: &Matrix) -> Result<(Vec<f64>, Vec<f64>, f64)> {
    ensure_finite(y.as_slice())?;
    let (g, e) = (y.rows(), y.cols());
    let rows: Vec<f64> = (0..g)
        .map(|i| (0..e).map(|j| y[(i, j)]).sum::<f64>() / e as f64)
        .collect();
    let columns: Vec<f64> = (0..e)
        .map(|j| (0..g).map(|i| y[(i, j)]).sum::<f64>() / g as f64)
        .collect();
    let grand = rows.iter().sum::<f64>() / g as f64;
    ensure_finite(&rows)?;
    ensure_finite(&columns)?;
    ensure_finite(&[grand])?;
    Ok((rows, columns, grand))
}

fn scores(centered: &Matrix, k: usize, scaling: GgeScaling) -> Result<GgeResult> {
    if k == 0 || k > centered.rows().min(centered.cols()) {
        return Err("invalid number of interaction axes");
    }
    let svd = compute_svd(centered)?;
    let mut gs = Matrix::zeros(centered.rows(), k)?;
    let mut es = Matrix::zeros(centered.cols(), k)?;
    let mut eigenvalues = vec![0.0; k];

    for axis in 0..k {
        let (sg, se) = match scaling {
            GgeScaling::Symmetric => (svd.s[axis].sqrt(), svd.s[axis].sqrt()),
            GgeScaling::Genotype => (svd.s[axis], 1.0),
            GgeScaling::Environment => (1.0, svd.s[axis]),
        };
        for i in 0..centered.rows() {
            gs[(i, axis)] = svd.u[(i, axis)] * sg;
        }
        for j in 0..centered.cols() {
            es[(j, axis)] = svd.vt[(axis, j)] * se;
        }
        eigenvalues[axis] = svd.s[axis].powi(2);
    }
    ensure_finite(&eigenvalues)?;
    Ok(GgeResult {
        g_scores: gs,
        e_scores: es,
        eigenvalues,
    })
}

pub fn ammi_analysis(y: &Matrix, k: usize) -> Result<AmmiResult> {
    let (g, e) = (y.rows(), y.cols());
    if g < 2 || e < 2 || k == 0 || k > (g - 1).min(e - 1) {
        return Err("AMMI axes exceed the double-centered rank bound");
    }
    let (rows, columns, grand_mean) = table_means(y)?;
    let g_effects: Vec<f64> = rows.iter().map(|x| x - grand_mean).collect();
    let e_effects: Vec<f64> = columns.iter().map(|x| x - grand_mean).collect();
    let mut ge = Matrix::zeros(g, e)?;

    for j in 0..e {
        for i in 0..g {
            ge[(i, j)] = y[(i, j)] - rows[i] - columns[j] + grand_mean;
        }
    }

    let result = scores(&ge, k, GgeScaling::Symmetric)?;
    Ok(AmmiResult {
        g_effects,
        e_effects,
        g_scores: result.g_scores,
        e_scores: result.e_scores,
        eigenvalues: result.eigenvalues,
        grand_mean,
    })
}

pub fn gge_biplot(y: &Matrix, k: usize, scaling: GgeScaling) -> Result<GgeResult> {
    let (g, e) = (y.rows(), y.cols());
    if g < 2 || k == 0 || k > (g - 1).min(e) {
        return Err("GGE axes exceed the centered rank bound");
    }
    let (_, columns, _) = table_means(y)?;
    let mut centered = y.clone();
    for j in 0..e {
        for i in 0..g {
            centered[(i, j)] -= columns[j];
        }
    }
    scores(&centered, k, scaling)
}

pub fn finlay_wilkinson(y: &Matrix) -> Result<FinlayWilkinsonResult> {
    let (g, e) = (y.rows(), y.cols());
    if e < 2 {
        return Err("regression requires at least two environments");
    }
    let (means, columns, grand) = table_means(y)?;
    let env_index: Vec<f64> = columns.iter().map(|x| x - grand).collect();
    let mean_x = env_index.iter().sum::<f64>() / e as f64;
    let centered_x: Vec<f64> = env_index.iter().map(|x| x - mean_x).collect();
    let ss_x: f64 = centered_x.iter().map(|x| x * x).sum();
    if !ss_x.is_finite() || ss_x <= 0.0 {
        return Err("environment index has no usable variation");
    }

    let mut slopes = vec![0.0; g];
    let mut r_squared = vec![None; g];

    for i in 0..g {
        let ss_y: f64 = (0..e).map(|j| (y[(i, j)] - means[i]).powi(2)).sum();
        let ss_xy: f64 = (0..e).map(|j| centered_x[j] * (y[(i, j)] - means[i])).sum();
        ensure_finite(&[ss_y, ss_xy])?;
        slopes[i] = ss_xy / ss_x;
        if ss_y > 0.0 {
            let correlation = (ss_xy / ss_x.sqrt()) / ss_y.sqrt();
            r_squared[i] = Some((correlation * correlation).clamp(0.0, 1.0));
        }
    }
    ensure_finite(&slopes)?;
    Ok(FinlayWilkinsonResult {
        means,
        slopes,
        r_squared,
        env_index,
    })
}
