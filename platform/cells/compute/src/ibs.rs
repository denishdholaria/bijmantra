//! Identity-by-state (IBS) similarity kernels.
//!
//! ## Purpose
//! Model-free pairwise similarity over integer dosages: the per-pair IBS
//! kinship coefficient and the full IBS matrix. Complements `kinship` (which
//! owns model-based VanRaden/dominance/epistatic relationship matrices) for
//! quick similarity screening without allele-frequency estimation.
//!
//! ## Input contract
//! - Dosages `0`, `1`, `2`; any negative value is missing and its pairs are
//!   skipped. Values above `2` are rejected.
//! - Per-marker IBS alleles: identical homozygotes share 2, any pair
//!   involving a heterozygote shares 1, opposite homozygotes share 0. The
//!   coefficient normalizes by twice the comparable-marker count, so it lies
//!   in `[0, 1]`.
//! - Buffers are row-major `n_samples` by `n_markers`; lengths are checked.
//!
//! ## Provenance
//! Adapted from the `rust/` browser prototype (`rust/src/matrix.rs`, now git
//! history): `JsValue` shells removed, short/ragged buffers and a
//! zero-comparable-markers pair return `Err` instead of panicking or
//! fabricating `0.0` relatedness.
//!
//! ## Non-responsibilities
//! Allele-frequency-based relationships (see `kinship`), persistence, and
//! tenancy.

use crate::pca_svd::Result;
use serde::{Deserialize, Serialize};

/// Shared IBS alleles for one comparable marker pair (0, 1, or 2).
fn ibs_alleles(g1: i32, g2: i32) -> f64 {
    match (g1, g2) {
        (0, 0) | (2, 2) => 2.0,
        (0, 2) | (2, 0) => 0.0,
        _ => 1.0,
    }
}

fn check_dosage(value: i32) -> Result<Option<f64>> {
    if (0..=2).contains(&value) {
        Ok(Some(value as f64))
    } else if value < 0 {
        Ok(None)
    } else {
        Err("dosages must be 0, 1, 2, or missing")
    }
}

/// IBS kinship coefficient between two individuals' dosage vectors.
///
/// Errors on unequal lengths and when the pair shares no comparable
/// markers — `0.0` would fabricate unrelatedness without evidence.
pub fn pairwise_ibs_kinship(geno1: &[i32], geno2: &[i32]) -> Result<f64> {
    if geno1.len() != geno2.len() {
        return Err("dosage vectors must have equal length");
    }
    let mut sum = 0.0;
    let mut valid = 0usize;
    for (&g1, &g2) in geno1.iter().zip(geno2.iter()) {
        match (check_dosage(g1)?, check_dosage(g2)?) {
            (Some(_), Some(_)) => {
                sum += ibs_alleles(g1, g2);
                valid += 1;
            }
            _ => {}
        }
    }
    if valid == 0 {
        return Err("pair shares no comparable markers");
    }
    Ok(sum / (2.0 * valid as f64))
}

/// Full IBS similarity matrix, row-major `n` by `n`.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct IbsMatrix {
    pub matrix: Vec<f64>,
    pub n_samples: usize,
}

/// IBS matrix with `1.0` self-similarity and symmetric entries.
///
/// Pairs with no comparable markers record `0.0` (documented placeholder,
/// not evidence of unrelatedness) so the matrix stays total; use
/// [`pairwise_ibs_kinship`] when the distinction matters.
pub fn ibs_matrix(genotypes: &[i32], n_samples: usize, n_markers: usize) -> Result<IbsMatrix> {
    if n_samples == 0 || n_markers == 0 {
        return Err("genotype dimensions must be positive");
    }
    let expected = n_samples
        .checked_mul(n_markers)
        .ok_or("genotype dimensions overflow")?;
    if genotypes.len() != expected {
        return Err("genotype buffer length mismatch");
    }
    let mut matrix = vec![0.0; n_samples * n_samples];
    for i in 0..n_samples {
        matrix[i * n_samples + i] = 1.0;
        for j in (i + 1)..n_samples {
            let mut sum = 0.0;
            let mut count = 0usize;
            for k in 0..n_markers {
                let g1 = genotypes[i * n_markers + k];
                let g2 = genotypes[j * n_markers + k];
                match (check_dosage(g1)?, check_dosage(g2)?) {
                    (Some(_), Some(_)) => {
                        sum += ibs_alleles(g1, g2);
                        count += 1;
                    }
                    _ => {}
                }
            }
            let value = if count > 0 {
                sum / (2.0 * count as f64)
            } else {
                0.0
            };
            matrix[i * n_samples + j] = value;
            matrix[j * n_samples + i] = value;
        }
    }
    Ok(IbsMatrix { matrix, n_samples })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn identical_and_opposite_pairs() {
        // Identical homozygotes: 2 alleles each marker -> 1.0.
        assert_eq!(pairwise_ibs_kinship(&[0, 0, 2], &[0, 0, 2]).unwrap(), 1.0);
        // Opposite homozygotes share nothing.
        assert_eq!(pairwise_ibs_kinship(&[0, 0], &[2, 2]).unwrap(), 0.0);
        // Heterozygote involvement shares exactly half.
        assert_eq!(pairwise_ibs_kinship(&[0], &[1]).unwrap(), 0.5);
    }

    #[test]
    fn missing_markers_are_skipped() {
        // Only the first marker compares: (0,0) -> 2 alleles / 2 = 1.0.
        assert_eq!(pairwise_ibs_kinship(&[0, -1], &[0, 2]).unwrap(), 1.0);
    }

    #[test]
    fn empty_comparison_is_rejected() {
        assert!(pairwise_ibs_kinship(&[-1], &[-1]).is_err());
        assert!(pairwise_ibs_kinship(&[0, 1], &[0]).is_err());
        assert!(pairwise_ibs_kinship(&[0, 3], &[0, 1]).is_err());
    }

    #[test]
    // Matrix coordinates are written as `i * n + j` so the assertion reads as
    // a row/column pair rather than a bare offset.
    #[allow(clippy::erasing_op)]
    fn matrix_self_symmetric_and_ranged() {
        let g = vec![
            0, 1, //
            1, 1, //
            2, 0, //
        ];
        let m = ibs_matrix(&g, 3, 2).unwrap();
        for i in 0..3 {
            assert_eq!(m.matrix[i * 3 + i], 1.0);
            for j in 0..3 {
                assert_eq!(m.matrix[i * 3 + j], m.matrix[j * 3 + i]);
                assert!((0.0..=1.0).contains(&m.matrix[i * 3 + j]));
            }
        }
        // Rows 0 and 1 share (0,1)->1 and (1,1)->1: 2 alleles / 4 = 0.5.
        assert!((m.matrix[0 * 3 + 1] - 0.5).abs() < 1e-12);
    }
}
