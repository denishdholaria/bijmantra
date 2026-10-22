//! Descriptive trait-statistic kernels.
//!
//! ## Purpose
//! Simple, auditable summaries over individual-by-trait tables: an
//! economic-weight rank index with selection differential, pairwise trait
//! correlations, and a GRM-regression heritability heuristic. These answer
//! "what does this trial look like" without invoking the MME/REML solvers
//! in `blup_solver` and `reml_engine`, which remain canonical for
//! publication-grade estimation.
//!
//! ## Input contract
//! - Row-major `f64` tables, `n_individuals` rows by `n_traits` columns;
//!   `NaN` marks a missing observation and is skipped pairwise.
//! - Buffer lengths are checked against `n_individuals * n_traits`
//!   (checked multiplication); empty tables are rejected.
//! - The heritability GRM must hold exactly `n * n` entries.
//!
//! ## Correction vs the prototype
//! The `rust/` prototype (`rust/src/statistics.rs`, now git history)
//! normalized covariances by the raw pair count while normalizing variances
//! by `(count - 1)`, so perfectly correlated traits scored `(n - 1) / n`
//! instead of `1.0`. Here covariances use pairwise-complete `(k - 1)`
//! normalization matching the variance convention, yielding true Pearson
//! correlations; means stay over all present observations per trait and are
//! documented as such. The economic-weight index keeps the prototype's
//! assumed heritability (`0.3`) and top-decile rule as explicit constants,
//! and the heritability heuristic keeps its regression form and `0.3`
//! fallback — both are screening tools, not estimators.
//!
//! ## Non-responsibilities
//! MME/REML estimation (see `blup_solver`, `reml_engine`), persistence, and
//! tenancy.

use crate::pca_svd::Result;
use serde::{Deserialize, Serialize};

/// Assumed heritability in the rank-index response estimate (prototype
/// screening constant, not an estimate).
pub const ASSUMED_HERITABILITY: f64 = 0.3;
/// Top fraction of the ranking forming the selected group.
pub const SELECTED_FRACTION: f64 = 0.1;

fn check_table(values_len: usize, n_individuals: usize, n_traits: usize) -> Result<(usize, usize)> {
    if n_individuals == 0 || n_traits == 0 {
        return Err("trait table dimensions must be positive");
    }
    let expected = n_individuals
        .checked_mul(n_traits)
        .ok_or("trait table dimensions overflow")?;
    if values_len != expected {
        return Err("trait table buffer length mismatch");
    }
    Ok((n_individuals, n_traits))
}

/// Rank-index summary for one economic-weight vector.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct SelectionSummary {
    pub index_values: Vec<f64>,
    /// Individual indices sorted best-first (stable over ties).
    pub rankings: Vec<usize>,
    pub selection_differential: f64,
    pub expected_response: f64,
}

/// Economic-weight index `I = sum(w * x)` per individual with ranking and
/// the top-decile selection differential.
///
/// `economic_weights` must hold one finite weight per trait. NaN trait
/// values are skipped per cell.
pub fn selection_rank_index(
    trait_values: &[f64],
    economic_weights: &[f64],
    n_individuals: usize,
    n_traits: usize,
) -> Result<SelectionSummary> {
    let (n_individuals, n_traits) = check_table(trait_values.len(), n_individuals, n_traits)?;
    if economic_weights.len() != n_traits || !economic_weights.iter().all(|w| w.is_finite()) {
        return Err("one finite economic weight is required per trait");
    }
    let mut index_values = vec![0.0; n_individuals];
    for i in 0..n_individuals {
        let mut idx = 0.0;
        for t in 0..n_traits {
            let val = trait_values[i * n_traits + t];
            if !val.is_nan() {
                idx += economic_weights[t] * val;
            }
        }
        if !idx.is_finite() {
            return Err("index accumulation overflow");
        }
        index_values[i] = idx;
    }
    let mut rankings: Vec<usize> = (0..n_individuals).collect();
    rankings.sort_by(|&a, &b| {
        index_values[b]
            .partial_cmp(&index_values[a])
            .unwrap_or(std::cmp::Ordering::Equal)
    });
    let n_selected = ((n_individuals as f64 * SELECTED_FRACTION).ceil() as usize).max(1);
    let mean_all = index_values.iter().sum::<f64>() / n_individuals as f64;
    let mean_selected: f64 = rankings
        .iter()
        .take(n_selected)
        .map(|&i| index_values[i])
        .sum::<f64>()
        / n_selected as f64;
    if !mean_all.is_finite() || !mean_selected.is_finite() {
        return Err("selection summary overflow");
    }
    let selection_differential = mean_selected - mean_all;
    Ok(SelectionSummary {
        index_values,
        rankings,
        selection_differential,
        expected_response: selection_differential * ASSUMED_HERITABILITY,
    })
}

/// Pairwise trait correlations with means and variances.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct TraitCorrelations {
    pub correlation_matrix: Vec<f64>,
    pub n_traits: usize,
    pub trait_means: Vec<f64>,
    pub trait_variances: Vec<f64>,
}

/// Pearson correlations over pairwise-complete observations.
///
/// Means run over all present observations per trait; each covariance uses
/// its pairwise-complete `(k - 1)` denominator, matching the variance
/// convention (this is the documented correction vs the prototype).
/// Undefined pairs record `0.0`; the diagonal is always `1.0`.
pub fn trait_correlations(
    trait_values: &[f64],
    n_individuals: usize,
    n_traits: usize,
) -> Result<TraitCorrelations> {
    let (n_individuals, n_traits) = check_table(trait_values.len(), n_individuals, n_traits)?;
    let mut means = vec![0.0; n_traits];
    let mut counts = vec![0usize; n_traits];
    for i in 0..n_individuals {
        for t in 0..n_traits {
            let val = trait_values[i * n_traits + t];
            if !val.is_nan() {
                means[t] += val;
                counts[t] += 1;
            }
        }
    }
    for t in 0..n_traits {
        if counts[t] == 0 {
            return Err("trait has no observations");
        }
        means[t] /= counts[t] as f64;
        if !means[t].is_finite() {
            return Err("trait mean overflow");
        }
    }
    let mut variances = vec![0.0; n_traits];
    for i in 0..n_individuals {
        for t in 0..n_traits {
            let val = trait_values[i * n_traits + t];
            if !val.is_nan() {
                let d = val - means[t];
                variances[t] += d * d;
            }
        }
    }
    for t in 0..n_traits {
        if counts[t] > 1 {
            variances[t] /= (counts[t] - 1) as f64;
        }
        if !variances[t].is_finite() {
            return Err("trait variance overflow");
        }
    }
    let mut matrix = vec![0.0; n_traits * n_traits];
    for t1 in 0..n_traits {
        matrix[t1 * n_traits + t1] = 1.0;
        for t2 in (t1 + 1)..n_traits {
            let mut cov = 0.0;
            let mut pairs = 0usize;
            for i in 0..n_individuals {
                let v1 = trait_values[i * n_traits + t1];
                let v2 = trait_values[i * n_traits + t2];
                if !v1.is_nan() && !v2.is_nan() {
                    cov += (v1 - means[t1]) * (v2 - means[t2]);
                    pairs += 1;
                }
            }
            let corr = if pairs > 1 {
                cov /= (pairs - 1) as f64;
                let denom = (variances[t1] * variances[t2]).sqrt();
                if denom > 0.0 {
                    (cov / denom).clamp(-1.0, 1.0)
                } else {
                    0.0
                }
            } else {
                0.0
            };
            matrix[t1 * n_traits + t2] = corr;
            matrix[t2 * n_traits + t1] = corr;
        }
    }
    Ok(TraitCorrelations {
        correlation_matrix: matrix,
        n_traits,
        trait_means: means,
        trait_variances: variances,
    })
}

/// GRM-regression heritability heuristic.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct HeritabilityEstimate {
    pub heritability: f64,
    pub genetic_variance: f64,
    pub environmental_variance: f64,
    pub phenotypic_variance: f64,
    pub standard_error: f64,
}

/// Rough heritability from the regression of pairwise phenotypic products
/// on GRM entries, clamped to `[0, 1]`.
///
/// This is a screening heuristic: with no usable GRM signal it falls back
/// to the documented `0.3` default, and the standard error is an
/// approximation. Prefer `reml_engine` for estimation.
pub fn heritability_heuristic(
    phenotypes: &[f64],
    grm: &[f64],
    n_individuals: usize,
) -> Result<HeritabilityEstimate> {
    if n_individuals == 0 {
        return Err("heritability needs at least one individual");
    }
    if phenotypes.len() != n_individuals {
        return Err("phenotype buffer length mismatch");
    }
    let expected = n_individuals
        .checked_mul(n_individuals)
        .ok_or("GRM dimensions overflow")?;
    if grm.len() != expected {
        return Err("GRM buffer length mismatch");
    }
    let mut sum = 0.0;
    let mut sum2 = 0.0;
    let mut count = 0usize;
    for &p in phenotypes {
        if !p.is_nan() {
            sum += p;
            sum2 += p * p;
            count += 1;
        }
    }
    let mean = if count > 0 { sum / count as f64 } else { 0.0 };
    let phenotypic_variance = if count > 1 {
        (sum2 - sum * sum / count as f64) / (count - 1) as f64
    } else {
        1.0
    };
    if !phenotypic_variance.is_finite() || phenotypic_variance < 0.0 {
        return Err("phenotypic variance overflow");
    }
    let mut cov_sum = 0.0;
    let mut grm_var = 0.0;
    let mut pairs = 0usize;
    for i in 0..n_individuals {
        if phenotypes[i].is_nan() {
            continue;
        }
        for j in (i + 1)..n_individuals {
            if phenotypes[j].is_nan() {
                continue;
            }
            let g = grm[i * n_individuals + j];
            if !g.is_finite() {
                return Err("GRM contains non-finite values");
            }
            cov_sum += (phenotypes[i] - mean) * (phenotypes[j] - mean) * g;
            grm_var += g * g;
            pairs += 1;
        }
    }
    let genetic_variance = if grm_var > 0.0 && pairs > 0 {
        (cov_sum / grm_var).clamp(0.0, phenotypic_variance)
    } else {
        phenotypic_variance * ASSUMED_HERITABILITY
    };
    let environmental_variance = (phenotypic_variance - genetic_variance).max(0.0);
    let heritability = if phenotypic_variance > 0.0 {
        (genetic_variance / phenotypic_variance).clamp(0.0, 1.0)
    } else {
        0.0
    };
    Ok(HeritabilityEstimate {
        heritability,
        genetic_variance,
        environmental_variance,
        phenotypic_variance,
        standard_error: (2.0 * (1.0 - heritability).powi(2) / count.max(1) as f64).sqrt(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rank_index_orders_and_differentiates() {
        // One trait, values 10..=100: top decile is {100}, mean 55.
        let values: Vec<f64> = (1..=10).map(|v| v as f64 * 10.0).collect();
        let r = selection_rank_index(&values, &[1.0], 10, 1).unwrap();
        assert_eq!(r.rankings[0], 9);
        assert!((r.selection_differential - 45.0).abs() < 1e-12);
        assert!((r.expected_response - 45.0 * ASSUMED_HERITABILITY).abs() < 1e-12);
        // Rankings are a permutation.
        let mut sorted = r.rankings.clone();
        sorted.sort_unstable();
        assert_eq!(sorted, (0..10).collect::<Vec<_>>());
    }

    #[test]
    fn rank_index_rejects_bad_inputs() {
        let values = vec![1.0, 2.0];
        assert!(selection_rank_index(&values, &[1.0, 1.0], 1, 1).is_err());
        assert!(selection_rank_index(&values, &[f64::NAN], 2, 1).is_err());
        assert!(selection_rank_index(&[], &[], 0, 0).is_err());
    }

    #[test]
    // Matrix coordinates are written as `i * n + j` so the assertion reads as
    // a row/column pair rather than a bare offset.
    #[allow(clippy::erasing_op)]
    fn perfect_linear_traits_correlate_at_one() {
        // The prototype scored 0.75 here; pairwise (k-1) gives 1.0.
        let t1 = vec![1.0, 2.0, 3.0, 4.0];
        let t2: Vec<f64> = t1.iter().map(|v| 2.0 * v).collect();
        let flat: Vec<f64> = t1
            .iter()
            .zip(t2.iter())
            .flat_map(|(&a, &b)| [a, b])
            .collect();
        let r = trait_correlations(&flat, 4, 2).unwrap();
        assert!((r.correlation_matrix[0 * 2 + 1] - 1.0).abs() < 1e-12);
        assert_eq!(r.correlation_matrix[0], 1.0);
        assert_eq!(r.correlation_matrix[3], 1.0);
        assert!((r.trait_means[0] - 2.5).abs() < 1e-12);
    }

    #[test]
    // Matrix coordinates are written as `i * n + j` so the assertion reads as
    // a row/column pair rather than a bare offset.
    #[allow(clippy::erasing_op)]
    fn correlations_are_symmetric_and_clamped() {
        let flat = vec![
            1.0,
            5.0, //
            2.0,
            f64::NAN, //
            3.0,
            7.0, //
            4.0,
            6.0, //
        ];
        let r = trait_correlations(&flat, 4, 2).unwrap();
        assert_eq!(
            r.correlation_matrix[0 * 2 + 1],
            r.correlation_matrix[1 * 2 + 0]
        );
        assert!((-1.0..=1.0).contains(&r.correlation_matrix[1]));
    }

    #[test]
    fn heritability_stays_in_bounds_with_documented_fallback() {
        // Identity GRM carries no signal -> 0.3 fallback on the variance.
        let phen = vec![10.0, 12.0, 11.0, 13.0];
        let grm = vec![0.0; 16];
        let h = heritability_heuristic(&phen, &grm, 4).unwrap();
        assert!((0.0..=1.0).contains(&h.heritability));
        assert!(h.standard_error >= 0.0);
        assert!(
            (h.genetic_variance + h.environmental_variance - h.phenotypic_variance).abs() < 1e-9
        );
        // Buffer mismatches rejected.
        assert!(heritability_heuristic(&phen, &[1.0; 9], 4).is_err());
        assert!(heritability_heuristic(&[1.0, 2.0], &[1.0; 4], 3).is_err());
    }
}
