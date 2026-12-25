//! Genomic relationship matrices.

#![allow(missing_docs)]
//!
//! Missing values must be imputed before calling these routines.
//! Additive GRMs accept finite dosages in [0, 2].
//! Dominance requires discrete 0/1/2 genotypes.
//!
//! Differences from the Fortran code:
//! - Rejects datasets without informative markers.
//! - VanRaden 2 normalizes by retained informative markers.
//! - compute_grm_yang preserves the original standardized cross-product
//!   behavior. It does NOT implement a separate adjusted diagonal estimator.
//! - All methods estimate allele frequencies from the supplied samples.

use crate::pca_svd::{Matrix, Result, check_symmetric};

const HET_EPS: f64 = 1.0e-10;

pub(crate) fn allele_frequencies(genotypes: &Matrix) -> Result<Vec<f64>> {
    if !genotypes
        .as_slice()
        .iter()
        .all(|x| x.is_finite() && *x >= 0.0 && *x <= 2.0)
    {
        return Err("genotypes must be finite dosages in [0, 2]");
    }

    let n = genotypes.rows();
    Ok((0..genotypes.cols())
        .map(|j| (0..n).map(|i| genotypes[(i, j)]).sum::<f64>() / (2.0 * n as f64))
        .collect())
}

pub fn compute_grm_vanraden1(genotypes: &Matrix) -> Result<Matrix> {
    let p = allele_frequencies(genotypes)?;
    let (n, m) = (genotypes.rows(), genotypes.cols());
    let denominator: f64 = p.iter().map(|p| 2.0 * p * (1.0 - p)).sum();

    if denominator <= HET_EPS {
        return Err("no informative marker variation");
    }

    let mut z = Matrix::zeros(n, m)?;
    for j in 0..m {
        for i in 0..n {
            z[(i, j)] = genotypes[(i, j)] - 2.0 * p[j];
        }
    }
    z.mul(&z.transpose()?)?.scale(1.0 / denominator)
}

pub fn compute_grm_vanraden2(genotypes: &Matrix) -> Result<Matrix> {
    let p = allele_frequencies(genotypes)?;
    let (n, m) = (genotypes.rows(), genotypes.cols());
    let mut z = Matrix::zeros(n, m)?;
    let mut retained = 0;

    for j in 0..m {
        let heterozygosity = 2.0 * p[j] * (1.0 - p[j]);
        if heterozygosity <= HET_EPS {
            continue;
        }
        retained += 1;
        for i in 0..n {
            z[(i, j)] = (genotypes[(i, j)] - 2.0 * p[j]) / heterozygosity.sqrt();
        }
    }
    if retained == 0 {
        return Err("no informative markers");
    }
    z.mul(&z.transpose()?)?.scale(1.0 / retained as f64)
}

/// Standardized marker cross-product with informative-marker normalization.
pub fn compute_grm_yang(genotypes: &Matrix) -> Result<Matrix> {
    compute_grm_vanraden2(genotypes)
}

pub fn compute_dominance_matrix(genotypes: &Matrix) -> Result<Matrix> {
    let p = allele_frequencies(genotypes)?;
    if !genotypes
        .as_slice()
        .iter()
        .all(|&x| x == 0.0 || x == 1.0 || x == 2.0)
    {
        return Err("dominance requires discrete 0/1/2 genotypes");
    }

    let (n, m) = (genotypes.rows(), genotypes.cols());
    let mut w = Matrix::zeros(n, m)?;
    let mut denominator = 0.0;

    for j in 0..m {
        let q = 1.0 - p[j];
        let het = 2.0 * p[j] * q;
        if het <= HET_EPS {
            continue;
        }
        denominator += het * het;

        for i in 0..n {
            w[(i, j)] = match genotypes[(i, j)] as u8 {
                0 => -2.0 * p[j] * p[j],
                1 => het,
                2 => -2.0 * q * q,
                _ => unreachable!(),
            };
        }
    }
    if denominator <= HET_EPS {
        return Err("no informative dominance variation");
    }
    w.mul(&w.transpose()?)?.scale(1.0 / denominator)
}

pub fn compute_epistatic_matrix(g: &Matrix) -> Result<Matrix> {
    check_symmetric(g)?;
    Matrix::new(
        g.rows(),
        g.cols(),
        g.as_slice().iter().map(|x| x * x).collect(),
    )
}
