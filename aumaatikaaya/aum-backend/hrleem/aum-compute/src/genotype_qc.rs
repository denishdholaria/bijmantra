//! Genotype quality-control kernels.

#![allow(missing_docs)]
//!
//! ## Purpose
//! Marker-level QC over integer dosage matrices: allele frequencies with
//! heterozygosity and missingness, MAF filtering, mean imputation, and a
//! chi-square Hardy-Weinberg check. This is the preprocessing front door the
//! relationship-matrix kernels assume: `kinship` requires finite dosages in
//! `[0, 2]` with missing values already imputed.
//!
//! ## Input contract
//! - Row-major `i32` buffer, `n_samples` rows by `n_markers` columns.
//! - Dosages `0` (AA), `1` (AB), `2` (BB); `-1` means missing. Any other
//!   negative value is also treated as missing; values above `2` are
//!   rejected.
//! - Buffer length must equal `n_samples * n_markers` (checked); both
//!   dimensions must be positive.
//!
//! ## Non-responsibilities
//! LD statistics (see `ld_analysis`, whose `Option`-based undefined handling
//! supersedes the prototype's fabricated zeros), relationship matrices (see
//! `kinship`), persistence, and tenancy.
//!
//! ## Provenance
//! Adapted from the `rust/` browser prototype (`rust/src/genomics.rs`, now
//! git history): `JsValue` shells removed, panics on short buffers replaced
//! with `Err`, all-missing markers impute to the documented `1.0` fallback.
//! No algorithmic changes beyond total input validation.

use crate::pca_svd::Result;
use serde::{Deserialize, Serialize};

/// Validate a row-major genotype buffer. Returns `(n_samples, n_markers)`.
fn check_layout(
    genotypes_len: usize,
    n_samples: usize,
    n_markers: usize,
) -> Result<(usize, usize)> {
    if n_samples == 0 || n_markers == 0 {
        return Err("genotype dimensions must be positive");
    }
    let expected = n_samples
        .checked_mul(n_markers)
        .ok_or("genotype dimensions overflow")?;
    if genotypes_len != expected {
        return Err("genotype buffer length mismatch");
    }
    Ok((n_samples, n_markers))
}

/// Dosage is usable when it is a valid observation: 0, 1, or 2.
fn valid_dosage(value: i32) -> Result<f64> {
    if (0..=2).contains(&value) {
        Ok(value as f64)
    } else if value < 0 {
        Err("missing")
    } else {
        Err("dosage out of range")
    }
}

/// Per-marker allele statistics.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct AlleleFrequencies {
    pub minor_allele_freq: Vec<f64>,
    pub major_allele_freq: Vec<f64>,
    pub heterozygosity: Vec<f64>,
    pub missing_rate: Vec<f64>,
}

/// Allele frequencies, observed heterozygosity, and missing rate per marker.
///
/// Markers with no valid observations report `0.0` frequency and
/// heterozygosity with a `1.0` missing rate.
pub fn allele_frequencies(
    genotypes: &[i32],
    n_samples: usize,
    n_markers: usize,
) -> Result<AlleleFrequencies> {
    let (n_samples, n_markers) = check_layout(genotypes.len(), n_samples, n_markers)?;
    let mut minor_allele_freq = Vec::with_capacity(n_markers);
    let mut heterozygosity = Vec::with_capacity(n_markers);
    let mut missing_rate = Vec::with_capacity(n_markers);

    for j in 0..n_markers {
        let mut sum = 0.0;
        let mut het = 0usize;
        let mut valid = 0usize;
        for i in 0..n_samples {
            match valid_dosage(genotypes[i * n_markers + j]) {
                Ok(dosage) => {
                    sum += dosage;
                    if genotypes[i * n_markers + j] == 1 {
                        het += 1;
                    }
                    valid += 1;
                }
                Err("missing") => {}
                Err(_) => return Err("dosages must be 0, 1, 2, or missing"),
            }
        }
        if valid > 0 {
            let freq = sum / (2.0 * valid as f64);
            minor_allele_freq.push(freq.min(1.0 - freq));
            heterozygosity.push(het as f64 / valid as f64);
        } else {
            minor_allele_freq.push(0.0);
            heterozygosity.push(0.0);
        }
        missing_rate.push((n_samples - valid) as f64 / n_samples as f64);
    }

    let major_allele_freq = minor_allele_freq.iter().map(|f| 1.0 - f).collect();
    Ok(AlleleFrequencies {
        minor_allele_freq,
        major_allele_freq,
        heterozygosity,
        missing_rate,
    })
}

/// Indices of markers whose minor allele frequency meets `min_maf`.
///
/// `min_maf` must be finite. Markers with no valid observations never pass.
pub fn filter_by_maf(
    genotypes: &[i32],
    n_samples: usize,
    n_markers: usize,
    min_maf: f64,
) -> Result<Vec<usize>> {
    if !min_maf.is_finite() {
        return Err("MAF threshold must be finite");
    }
    let (n_samples, n_markers) = check_layout(genotypes.len(), n_samples, n_markers)?;
    let mut passing = Vec::new();
    for j in 0..n_markers {
        let mut sum = 0.0;
        let mut count = 0usize;
        for i in 0..n_samples {
            match valid_dosage(genotypes[i * n_markers + j]) {
                Ok(dosage) => {
                    sum += dosage;
                    count += 1;
                }
                Err("missing") => {}
                Err(_) => return Err("dosages must be 0, 1, 2, or missing"),
            }
        }
        if count > 0 {
            let freq = sum / (2.0 * count as f64);
            if freq.min(1.0 - freq) >= min_maf {
                passing.push(j);
            }
        }
    }
    Ok(passing)
}

/// Mean-impute missing dosages; returns a row-major `f64` buffer.
///
/// Observed values are preserved exactly. A marker with no valid
/// observations imputes to the documented `1.0` fallback.
#[allow(clippy::needless_range_loop)]
pub fn impute_missing_mean(
    genotypes: &[i32],
    n_samples: usize,
    n_markers: usize,
) -> Result<Vec<f64>> {
    let (n_samples, n_markers) = check_layout(genotypes.len(), n_samples, n_markers)?;
    let mut means = vec![0.0; n_markers];
    let mut counts = vec![0usize; n_markers];
    for i in 0..n_samples {
        for j in 0..n_markers {
            match valid_dosage(genotypes[i * n_markers + j]) {
                Ok(dosage) => {
                    means[j] += dosage;
                    counts[j] += 1;
                }
                Err("missing") => {}
                Err(_) => return Err("dosages must be 0, 1, 2, or missing"),
            }
        }
    }
    for (j, count) in counts.iter().enumerate() {
        means[j] = if *count > 0 {
            means[j] / *count as f64
        } else {
            1.0
        };
    }
    let mut imputed = vec![0.0; n_samples * n_markers];
    for i in 0..n_samples {
        for j in 0..n_markers {
            let idx = i * n_markers + j;
            imputed[idx] = match valid_dosage(genotypes[idx]) {
                Ok(dosage) => dosage,
                Err("missing") => means[j],
                Err(_) => return Err("dosages must be 0, 1, 2, or missing"),
            };
        }
    }
    Ok(imputed)
}

/// Chi-square Hardy-Weinberg result for one marker.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct HweResult {
    pub chi_squared: f64,
    pub p_value: f64,
    pub observed_het: f64,
    pub expected_het: f64,
    pub in_equilibrium: bool,
}

/// Hardy-Weinberg chi-square test over one marker's dosages.
///
/// The p-value is the closed-form `exp(-chi2 / 2)` approximation for one
/// degree of freedom, not a library CDF. Negative values other than `-1`
/// are treated as missing. Empty input is an error, never vacuous
/// equilibrium.
pub fn test_hwe(genotypes: &[i32]) -> Result<HweResult> {
    if genotypes.is_empty() {
        return Err("HWE test requires at least one observation");
    }
    let mut n_aa = 0usize;
    let mut n_ab = 0usize;
    let mut n_bb = 0usize;
    for &g in genotypes {
        match g {
            0 => n_aa += 1,
            1 => n_ab += 1,
            2 => n_bb += 1,
            _ => {}
        }
    }
    let n = (n_aa + n_ab + n_bb) as f64;
    if n < 1.0 {
        return Err("HWE test requires at least one valid observation");
    }
    let p = (2.0 * n_aa as f64 + n_ab as f64) / (2.0 * n);
    let q = 1.0 - p;
    let term = |observed: f64, expected: f64| {
        if expected > 0.0 {
            (observed - expected) * (observed - expected) / expected
        } else {
            0.0
        }
    };
    let chi_squared = term(n_aa as f64, p * p * n)
        + term(n_ab as f64, 2.0 * p * q * n)
        + term(n_bb as f64, q * q * n);
    let p_value = (-chi_squared / 2.0).exp();
    Ok(HweResult {
        chi_squared,
        p_value,
        observed_het: n_ab as f64 / n,
        expected_het: 2.0 * p * q,
        in_equilibrium: p_value > 0.05,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 4 samples x 3 markers, row-major; -1 is missing.
    fn fixture() -> Vec<i32> {
        vec![
            0, 1, 2, //
            1, 1, -1, //
            2, 0, 2, //
            1, 2, 0, //
        ]
    }

    #[test]
    fn allele_frequencies_hand_computed() {
        let f = allele_frequencies(&fixture(), 4, 3).unwrap();
        // Marker 0: dosages 0,1,2,1 -> freq 0.5 -> MAF 0.5, het 0.5, missing 0.
        assert!((f.minor_allele_freq[0] - 0.5).abs() < 1e-12);
        assert!((f.major_allele_freq[0] - 0.5).abs() < 1e-12);
        assert!((f.heterozygosity[0] - 0.5).abs() < 1e-12);
        assert_eq!(f.missing_rate[0], 0.0);
        // Marker 2: dosages 2,missing,2,0 -> freq (2+2+0)/6 = 2/3 -> MAF 1/3.
        assert!((f.minor_allele_freq[2] - 1.0 / 3.0).abs() < 1e-12);
        assert!((f.missing_rate[2] - 0.25).abs() < 1e-12);
        // MAF + major == 1 everywhere.
        for (a, b) in f.minor_allele_freq.iter().zip(&f.major_allele_freq) {
            assert!((a + b - 1.0).abs() < 1e-12);
            assert!((0.0..=0.5).contains(a));
        }
    }

    #[test]
    fn buffer_mismatch_is_rejected() {
        assert!(allele_frequencies(&[0, 1, 2], 2, 2).is_err());
        assert!(allele_frequencies(&[], 0, 3).is_err());
        assert!(filter_by_maf(&fixture(), 4, 3, f64::NAN).is_err());
        assert!(impute_missing_mean(&fixture(), 4, 2).is_err());
    }

    #[test]
    fn out_of_range_dosage_is_rejected() {
        assert!(allele_frequencies(&[0, 1, 2, 3], 2, 2).is_err());
    }

    #[test]
    fn maf_filter_keeps_expected_markers() {
        // Marker MAFs: 0.5, 0.5, 1/3.
        assert_eq!(filter_by_maf(&fixture(), 4, 3, 0.4).unwrap(), vec![0, 1]);
        assert_eq!(
            filter_by_maf(&fixture(), 4, 3, 0.51).unwrap(),
            Vec::<usize>::new()
        );
        assert_eq!(filter_by_maf(&fixture(), 4, 3, 0.0).unwrap(), vec![0, 1, 2]);
    }

    #[test]
    fn imputation_preserves_observed_and_fills_means() {
        let out = impute_missing_mean(&fixture(), 4, 3).unwrap();
        // Observed values pass through exactly.
        assert_eq!(out[0], 0.0);
        assert_eq!(out[2], 2.0);
        // Missing marker-2 value imputes to the observed mean (2+2+0)/3.
        assert!((out[3 + 2] - 4.0 / 3.0).abs() < 1e-12);
        assert!(out.iter().all(|v| v.is_finite()));
    }

    #[test]
    fn hwe_perfect_equilibrium_has_zero_chi_squared() {
        // p = q = 0.5 exactly: 1 AA, 2 AB, 1 BB.
        let r = test_hwe(&[0, 1, 1, 2]).unwrap();
        assert!(r.chi_squared.abs() < 1e-12);
        assert!(r.in_equilibrium);
        assert!((r.expected_het - 0.5).abs() < 1e-12);
    }

    #[test]
    fn hwe_empty_is_rejected() {
        assert!(test_hwe(&[]).is_err());
        assert!(test_hwe(&[-1, -1]).is_err());
    }
}
