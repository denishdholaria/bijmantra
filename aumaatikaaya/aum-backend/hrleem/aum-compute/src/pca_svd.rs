//! PCA, thin SVD, and shared dense-matrix utilities.

#![allow(missing_docs)]
//!
//! Storage: column-major, matching Fortran.
//! Dependencies: standard library only.
//!
//! Differences from the Fortran implementation:
//! - Uses a one-sided Jacobi SVD instead of LAPACK DGESVD.
//! - truncated_svd computes a thin SVD and truncates it. It is deterministic,
//!   but is NOT a scalable randomized SVD. n_iter is retained for API intent.
//! - Uncentered scaling uses the original sum-of-squares convention.
//! - Zero-variance PCA returns an error instead of NaN variance ratios.
//!
//! For large production workloads, replace the backend with tested
//! BLAS/LAPACK bindings while preserving the matrix storage contract.

use std::ops::{Index, IndexMut};

pub type Result<T> = std::result::Result<T, &'static str>;

#[derive(Clone, Debug)]
pub struct Matrix {
    rows: usize,
    cols: usize,
    data: Vec<f64>,
}

impl Matrix {
    pub fn new(rows: usize, cols: usize, data: Vec<f64>) -> Result<Self> {
        if rows == 0 || cols == 0 {
            return Err("matrix dimensions must be positive");
        }
        if rows.checked_mul(cols) != Some(data.len()) {
            return Err("matrix storage length mismatch");
        }
        if !data.iter().all(|v| v.is_finite()) {
            return Err("matrix contains nonfinite values");
        }
        Ok(Self { rows, cols, data })
    }

    pub fn zeros(rows: usize, cols: usize) -> Result<Self> {
        if rows == 0 || cols == 0 {
            return Err("matrix dimensions must be positive");
        }
        let len = rows.checked_mul(cols).ok_or("matrix size overflow")?;
        let mut data = Vec::new();
        data.try_reserve_exact(len)
            .map_err(|_| "allocation failed")?;
        data.resize(len, 0.0);
        Ok(Self { rows, cols, data })
    }

    pub fn identity(n: usize) -> Result<Self> {
        let mut out = Self::zeros(n, n)?;
        for i in 0..n {
            out[(i, i)] = 1.0;
        }
        Ok(out)
    }

    pub fn rows(&self) -> usize {
        self.rows
    }
    pub fn cols(&self) -> usize {
        self.cols
    }
    pub fn as_slice(&self) -> &[f64] {
        &self.data
    }

    pub fn transpose(&self) -> Result<Self> {
        let mut out = Self::zeros(self.cols, self.rows)?;
        for j in 0..self.cols {
            for i in 0..self.rows {
                out[(j, i)] = self[(i, j)];
            }
        }
        Ok(out)
    }

    pub fn mul(&self, other: &Self) -> Result<Self> {
        if self.cols != other.rows {
            return Err("matrix multiplication dimensions mismatch");
        }
        let mut out = Self::zeros(self.rows, other.cols)?;
        for j in 0..other.cols {
            for k in 0..self.cols {
                let b = other[(k, j)];
                for i in 0..self.rows {
                    out[(i, j)] += self[(i, k)] * b;
                }
            }
        }
        ensure_finite(out.as_slice())?;
        Ok(out)
    }

    pub fn mv(&self, x: &[f64]) -> Result<Vec<f64>> {
        if x.len() != self.cols {
            return Err("matrix-vector dimensions mismatch");
        }
        ensure_finite(x)?;
        let mut out = vec![0.0; self.rows];
        for j in 0..self.cols {
            for i in 0..self.rows {
                out[i] += self[(i, j)] * x[j];
            }
        }
        ensure_finite(&out)?;
        Ok(out)
    }

    pub fn scale(&self, factor: f64) -> Result<Self> {
        Self::new(
            self.rows,
            self.cols,
            self.data.iter().map(|x| factor * x).collect(),
        )
    }

    pub fn add_scaled(&self, other: &Self, factor: f64) -> Result<Self> {
        if (self.rows, self.cols) != (other.rows, other.cols) {
            return Err("matrix dimensions mismatch");
        }
        Self::new(
            self.rows,
            self.cols,
            self.data
                .iter()
                .zip(&other.data)
                .map(|(a, b)| a + factor * b)
                .collect(),
        )
    }

    pub fn trace(&self) -> Result<f64> {
        if self.rows != self.cols {
            return Err("trace requires a square matrix");
        }
        Ok((0..self.rows).map(|i| self[(i, i)]).sum())
    }
}

impl Index<(usize, usize)> for Matrix {
    type Output = f64;

    fn index(&self, (i, j): (usize, usize)) -> &Self::Output {
        assert!(i < self.rows && j < self.cols);
        &self.data[i + j * self.rows]
    }
}

impl IndexMut<(usize, usize)> for Matrix {
    fn index_mut(&mut self, (i, j): (usize, usize)) -> &mut Self::Output {
        assert!(i < self.rows && j < self.cols);
        &mut self.data[i + j * self.rows]
    }
}

pub(crate) fn ensure_finite(x: &[f64]) -> Result<()> {
    if x.iter().all(|v| v.is_finite()) {
        Ok(())
    } else {
        Err("nonfinite numerical value")
    }
}

pub(crate) fn dot(a: &[f64], b: &[f64]) -> f64 {
    assert_eq!(a.len(), b.len());
    a.iter().zip(b).map(|(x, y)| x * y).sum()
}

pub(crate) fn norm(x: &[f64]) -> f64 {
    x.iter().fold(0.0_f64, |a, &b| a.hypot(b))
}

pub(crate) fn check_symmetric(a: &Matrix) -> Result<()> {
    if a.rows != a.cols {
        return Err("matrix must be square");
    }
    ensure_finite(a.as_slice())?;
    let scale = a.as_slice().iter().fold(0.0_f64, |s, x| s.max(x.abs()));
    for j in 0..a.cols {
        for i in 0..j {
            if (a[(i, j)] - a[(j, i)]).abs() > 1.0e-10 * scale.max(f64::MIN_POSITIVE) {
                return Err("matrix must be symmetric");
            }
        }
    }
    Ok(())
}

/// Partial-pivoting Gaussian elimination. Does not explicitly invert A.
pub(crate) fn solve(a: &Matrix, rhs: &[f64]) -> Result<Vec<f64>> {
    if a.rows != a.cols || rhs.len() != a.rows {
        return Err("linear solve dimensions mismatch");
    }
    ensure_finite(a.as_slice())?;
    ensure_finite(rhs)?;
    let n = a.rows;
    let mut a = a.clone();
    let mut b = rhs.to_vec();
    let scale = a.as_slice().iter().fold(0.0_f64, |s, x| s.max(x.abs()));
    if scale == 0.0 {
        return Err("singular matrix");
    }
    let threshold = f64::EPSILON * n as f64 * scale;

    for k in 0..n {
        let pivot = (k..n)
            .max_by(|&i, &j| a[(i, k)].abs().total_cmp(&a[(j, k)].abs()))
            .ok_or("empty pivot range")?;

        if a[(pivot, k)].abs() <= threshold {
            return Err("singular or numerically ill-conditioned matrix");
        }

        if pivot != k {
            for j in 0..n {
                let temp = a[(k, j)];
                a[(k, j)] = a[(pivot, j)];
                a[(pivot, j)] = temp;
            }
            b.swap(k, pivot);
        }

        for i in k + 1..n {
            let factor = a[(i, k)] / a[(k, k)];
            a[(i, k)] = 0.0;
            for j in k + 1..n {
                a[(i, j)] -= factor * a[(k, j)];
            }
            b[i] -= factor * b[k];
        }
    }

    let mut x = vec![0.0; n];
    for i in (0..n).rev() {
        let tail: f64 = (i + 1..n).map(|j| a[(i, j)] * x[j]).sum();
        x[i] = (b[i] - tail) / a[(i, i)];
    }
    ensure_finite(&x)?;
    Ok(x)
}

pub(crate) fn cholesky(a: &Matrix) -> Result<Matrix> {
    check_symmetric(a)?;
    let n = a.rows;
    let mut l = Matrix::zeros(n, n)?;

    for i in 0..n {
        for j in 0..=i {
            let sum: f64 = (0..j).map(|k| l[(i, k)] * l[(j, k)]).sum();
            let value = a[(i, j)] - sum;
            if i == j {
                if !value.is_finite() || value <= 0.0 {
                    return Err("matrix is not numerically positive definite");
                }
                l[(i, j)] = value.sqrt();
            } else {
                l[(i, j)] = value / l[(j, j)];
            }
        }
    }
    ensure_finite(l.as_slice())?;
    Ok(l)
}

pub(crate) fn chol_solve(l: &Matrix, rhs: &[f64]) -> Result<Vec<f64>> {
    let n = l.rows;
    if l.cols != n || rhs.len() != n {
        return Err("Cholesky solve dimensions mismatch");
    }
    let mut x = rhs.to_vec();
    for i in 0..n {
        let sum: f64 = (0..i).map(|j| l[(i, j)] * x[j]).sum();
        x[i] = (x[i] - sum) / l[(i, i)];
    }
    for i in (0..n).rev() {
        let sum: f64 = (i + 1..n).map(|j| l[(j, i)] * x[j]).sum();
        x[i] = (x[i] - sum) / l[(i, i)];
    }
    ensure_finite(&x)?;
    Ok(x)
}

/// Returns inverse and log determinant of an SPD matrix.
pub(crate) fn spd_inverse_logdet(a: &Matrix) -> Result<(Matrix, f64)> {
    let l = cholesky(a)?;
    let n = a.rows;
    let mut inverse = Matrix::zeros(n, n)?;
    for j in 0..n {
        let mut unit = vec![0.0; n];
        unit[j] = 1.0;
        let col = chol_solve(&l, &unit)?;
        for i in 0..n {
            inverse[(i, j)] = col[i];
        }
    }
    // Remove tiny asymmetries from independent triangular solves.
    for j in 0..n {
        for i in 0..j {
            let mean = 0.5 * (inverse[(i, j)] + inverse[(j, i)]);
            inverse[(i, j)] = mean;
            inverse[(j, i)] = mean;
        }
    }
    let logdet = 2.0 * (0..n).map(|i| l[(i, i)].ln()).sum::<f64>();
    Ok((inverse, logdet))
}

#[derive(Clone, Debug)]
pub struct SvdResult {
    pub u: Matrix,
    pub s: Vec<f64>,
    pub vt: Matrix,
}

/// Thin SVD: A = U diag(s) VT, with descending singular values.
pub fn compute_svd(a: &Matrix) -> Result<SvdResult> {
    ensure_finite(a.as_slice())?;
    let (m, n) = (a.rows, a.cols);

    if m < n {
        let transposed = compute_svd(&a.transpose()?)?;
        return Ok(SvdResult {
            u: transposed.vt.transpose()?,
            s: transposed.s,
            vt: transposed.u.transpose()?,
        });
    }

    let scale = a.as_slice().iter().fold(0.0_f64, |s, x| s.max(x.abs()));
    if scale == 0.0 {
        let mut u = Matrix::zeros(m, n)?;
        for i in 0..n {
            u[(i, i)] = 1.0;
        }
        return Ok(SvdResult {
            u,
            s: vec![0.0; n],
            vt: Matrix::identity(n)?,
        });
    }

    // Elementwise division avoids overflow in 1 / scale for subnormal scale.
    let mut b = Matrix::new(m, n, a.as_slice().iter().map(|x| x / scale).collect())?;
    let mut v = Matrix::identity(n)?;
    let mut converged = false;

    for _ in 0..100 {
        let mut changed = false;
        for p in 0..n {
            for q in p + 1..n {
                let aa: f64 = (0..m).map(|i| b[(i, p)].powi(2)).sum();
                let bb: f64 = (0..m).map(|i| b[(i, q)].powi(2)).sum();
                let ab: f64 = (0..m).map(|i| b[(i, p)] * b[(i, q)]).sum();
                if aa == 0.0 || bb == 0.0 || ab.abs() <= 1.0e-13 * aa.sqrt() * bb.sqrt() {
                    continue;
                }
                changed = true;
                let zeta = (bb - aa) / (2.0 * ab);
                let sign = if zeta >= 0.0 { 1.0 } else { -1.0 };
                let t = sign / (zeta.abs() + zeta.hypot(1.0));
                let c = 1.0 / (1.0 + t * t).sqrt();
                let s = c * t;

                for i in 0..m {
                    let x = b[(i, p)];
                    let y = b[(i, q)];
                    b[(i, p)] = c * x - s * y;
                    b[(i, q)] = s * x + c * y;
                }
                for i in 0..n {
                    let x = v[(i, p)];
                    let y = v[(i, q)];
                    v[(i, p)] = c * x - s * y;
                    v[(i, q)] = s * x + c * y;
                }
            }
        }
        if !changed {
            converged = true;
            break;
        }
    }
    if !converged {
        return Err("Jacobi SVD did not converge");
    }

    let lengths: Vec<f64> = (0..n)
        .map(|j| (0..m).fold(0.0_f64, |s, i| s.hypot(b[(i, j)])))
        .collect();
    let mut order: Vec<usize> = (0..n).collect();
    order.sort_by(|&i, &j| lengths[j].total_cmp(&lengths[i]));

    let mut u = Matrix::zeros(m, n)?;
    let mut vt = Matrix::zeros(n, n)?;
    let mut singular = vec![0.0; n];
    let cutoff = lengths[order[0]] * f64::EPSILON * m.max(n) as f64;

    for (j, &source) in order.iter().enumerate() {
        for i in 0..n {
            vt[(j, i)] = v[(i, source)];
        }
        if lengths[source] > cutoff {
            singular[j] = lengths[source] * scale;
            for i in 0..m {
                u[(i, j)] = b[(i, source)] / lengths[source];
            }
        } else {
            // Complete a numerical null-space basis by reorthogonalization.
            let mut found = false;
            for axis in 0..m {
                let mut candidate = vec![0.0; m];
                candidate[axis] = 1.0;
                for _ in 0..2 {
                    for previous in 0..j {
                        let projection: f64 = (0..m).map(|i| candidate[i] * u[(i, previous)]).sum();
                        for i in 0..m {
                            candidate[i] -= projection * u[(i, previous)];
                        }
                    }
                }
                let length = norm(&candidate);
                if length > 1.0e-8 {
                    for i in 0..m {
                        u[(i, j)] = candidate[i] / length;
                    }
                    found = true;
                    break;
                }
            }
            if !found {
                return Err("unable to complete SVD basis");
            }
        }
    }
    ensure_finite(&singular)?;
    Ok(SvdResult { u, s: singular, vt })
}

pub fn truncated_svd(a: &Matrix, k: usize, _n_iter: usize) -> Result<SvdResult> {
    if k == 0 || k > a.rows.min(a.cols) {
        return Err("invalid number of singular components");
    }
    let full = compute_svd(a)?;
    let mut u = Matrix::zeros(a.rows, k)?;
    let mut vt = Matrix::zeros(k, a.cols)?;
    for j in 0..k {
        for i in 0..a.rows {
            u[(i, j)] = full.u[(i, j)];
        }
        for i in 0..a.cols {
            vt[(j, i)] = full.vt[(j, i)];
        }
    }
    Ok(SvdResult {
        u,
        s: full.s[..k].to_vec(),
        vt,
    })
}

#[derive(Clone, Debug)]
pub struct PcaResult {
    pub scores: Matrix,
    pub loadings: Matrix,
    /// Fractions of total squared singular values, not covariance eigenvalues.
    pub variance: Vec<f64>,
    pub means: Vec<f64>,
    pub scales: Vec<f64>,
}

/// Controls whether columns are centered before PCA.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PcaCentering {
    Centered,
    Raw,
}

/// Controls whether columns are scaled to unit variance before PCA.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PcaScaling {
    Scaled,
    Unscaled,
}

pub fn compute_pca(
    x: &Matrix,
    k: usize,
    centering: PcaCentering,
    scaling: PcaScaling,
) -> Result<PcaResult> {
    let center = centering == PcaCentering::Centered;
    let scale = scaling == PcaScaling::Scaled;
    let (n, p) = (x.rows, x.cols);
    if k == 0 || k > n.min(p) || (scale && n < 2) {
        return Err("invalid PCA dimensions");
    }
    let mut work = x.clone();
    let mut means = vec![0.0; p];
    let mut scales = vec![1.0; p];

    for j in 0..p {
        if center {
            means[j] = (0..n).map(|i| x[(i, j)]).sum::<f64>() / n as f64;
            for i in 0..n {
                work[(i, j)] -= means[j];
            }
        }
        if scale {
            let column: Vec<f64> = (0..n).map(|i| work[(i, j)]).collect();
            let std = norm(&column) / ((n - 1) as f64).sqrt();
            if std > 0.0 {
                scales[j] = std;
                for i in 0..n {
                    work[(i, j)] /= std;
                }
            }
        }
    }

    let svd = compute_svd(&work)?;
    let largest = svd.s[0];
    if largest == 0.0 {
        return Err("PCA variance is undefined for a zero matrix");
    }
    let total: f64 = svd.s.iter().map(|s| (s / largest).powi(2)).sum();
    let mut scores = Matrix::zeros(n, k)?;
    let mut loadings = Matrix::zeros(p, k)?;
    let mut variance = vec![0.0; k];

    for j in 0..k {
        variance[j] = (svd.s[j] / largest).powi(2) / total;
        for i in 0..n {
            scores[(i, j)] = svd.u[(i, j)] * svd.s[j];
        }
        for i in 0..p {
            loadings[(i, j)] = svd.vt[(j, i)];
        }
    }
    ensure_finite(scores.as_slice())?;
    Ok(PcaResult {
        scores,
        loadings,
        variance,
        means,
        scales,
    })
}
