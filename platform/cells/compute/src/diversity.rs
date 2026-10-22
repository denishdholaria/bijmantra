//! Population-diversity kernels.
//!
//! ## Purpose
//! Descriptive population genetics over integer dosage matrices: per-marker
//! diversity indices averaged over informative markers
//! (`calculate_diversity`), Nei's Gst-style fixation index across labelled
//! subpopulations (`calculate_fst`), and Modified Rogers pairwise distances
//! (`genetic_distance`).
//!
//! ## Input contract
//! - Row-major `i32` buffers, `n_samples` by `n_markers`; dosages `0`, `1`,
//!   `2`, negatives are missing, values above `2` are rejected. Buffer
//!   lengths are checked; empty inputs are errors.
//! - `calculate_fst` additionally takes one population id per sample; ids
//!   are opaque labels with no required range.
//!
//! ## Limitations (inherited from the prototype, documented here)
//! - `FstResult.fis` is not computed (`0.0` placeholder) and `fit` repeats
//!   `fst`; per-marker Fst values are the informative output.
//! - Diversity averages run over informative markers only (biallelic with at
//!   least two observations); with none, there is no evidence to average,
//!   so the call errors instead of reporting zeros.
//!
//! ## Provenance
//! Adapted from the `rust/` browser prototype (`rust/src/population.rs`,
//! now git history): `JsValue` shells removed, the `HashMap` lookup
//! `.unwrap()` replaced with `Err`, empty-input zero structs replaced with
//! errors. PCA and AMMI from the same source file are deliberately not
//! ported — the housed `pca_svd` and `gxe_analysis` modules supersede them.
//!
//! ## Non-responsibilities
//! Relationship matrices (see `kinship`, `pedigree`, `ibs`), ordination
//! (see `pca_svd`), persistence, and tenancy.

use crate::pca_svd::Result;
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};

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

fn check_dosage(value: i32) -> Result<Option<i32>> {
    if (0..=2).contains(&value) {
        Ok(Some(value))
    } else if value < 0 {
        Ok(None)
    } else {
        Err("dosages must be 0, 1, 2, or missing")
    }
}

/// Diversity indices averaged over informative markers.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct DiversityMetrics {
    pub shannon_index: f64,
    pub simpson_index: f64,
    pub nei_diversity: f64,
    pub observed_heterozygosity: f64,
    pub expected_heterozygosity: f64,
    pub inbreeding_coefficient: f64,
    pub effective_alleles: f64,
}

/// Shannon/Simpson/Nei diversity, heterozygosities, `F = 1 - Ho/He`
/// clamped to `[-1, 1]`, and effective allele count.
pub fn calculate_diversity(
    genotypes: &[i32],
    n_samples: usize,
    n_markers: usize,
) -> Result<DiversityMetrics> {
    let (n_samples, n_markers) = check_layout(genotypes.len(), n_samples, n_markers)?;
    let mut total_ho = 0.0;
    let mut total_he = 0.0;
    let mut total_shannon = 0.0;
    let mut total_simpson = 0.0;
    let mut total_nei = 0.0;
    let mut valid_markers = 0usize;

    for j in 0..n_markers {
        let mut n_aa = 0usize;
        let mut n_ab = 0usize;
        let mut n_bb = 0usize;
        for i in 0..n_samples {
            match check_dosage(genotypes[i * n_markers + j])? {
                Some(0) => n_aa += 1,
                Some(1) => n_ab += 1,
                Some(2) => n_bb += 1,
                _ => {}
            }
        }
        let n = (n_aa + n_ab + n_bb) as f64;
        if n < 2.0 {
            continue;
        }
        let p = (2.0 * n_aa as f64 + n_ab as f64) / (2.0 * n);
        let q = 1.0 - p;
        if p <= 0.0 || p >= 1.0 {
            continue;
        }
        let ho = n_ab as f64 / n;
        let he = 2.0 * p * q;
        total_ho += ho;
        total_he += he;
        total_shannon += -(p * p.ln() + q * q.ln());
        total_simpson += 1.0 - (p * p + q * q);
        total_nei += he * n / (n - 1.0);
        valid_markers += 1;
    }
    if valid_markers == 0 {
        return Err("no informative markers for diversity metrics");
    }
    let k = valid_markers as f64;
    let ho = total_ho / k;
    let he = total_he / k;
    Ok(DiversityMetrics {
        shannon_index: total_shannon / k,
        simpson_index: total_simpson / k,
        nei_diversity: total_nei / k,
        observed_heterozygosity: ho,
        expected_heterozygosity: he,
        inbreeding_coefficient: (if he > 0.0 { 1.0 - ho / he } else { 0.0 }).clamp(-1.0, 1.0),
        effective_alleles: if he < 1.0 { 1.0 / (1.0 - he) } else { 2.0 },
    })
}

/// Fixation indices across labelled subpopulations.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct FstResult {
    pub fst: f64,
    /// Not computed by this kernel; always `0.0` (see module docs).
    pub fis: f64,
    /// Repeats `fst` in this implementation (see module docs).
    pub fit: f64,
    pub per_marker_fst: Vec<f64>,
}

/// Nei's Gst-style Fst: `(Ht - Hs) / Ht` over markers informative in at
/// least two subpopulations, clamped to `[0, 1]`.
///
/// Requires at least two distinct population labels; fewer is undefined,
/// not zero.
pub fn calculate_fst(
    genotypes: &[i32],
    population_ids: &[i32],
    n_samples: usize,
    n_markers: usize,
) -> Result<FstResult> {
    let (n_samples, n_markers) = check_layout(genotypes.len(), n_samples, n_markers)?;
    if population_ids.len() != n_samples {
        return Err("one population id is required per sample");
    }
    let unique: HashSet<i32> = population_ids.iter().cloned().collect();
    let mut pops: Vec<i32> = unique.into_iter().collect();
    pops.sort_unstable();
    if pops.len() < 2 {
        return Err("Fst requires at least two subpopulations");
    }
    let index: HashMap<i32, usize> = pops.iter().enumerate().map(|(i, &id)| (id, i)).collect();
    let n_pops = pops.len();

    let mut per_marker_fst = Vec::new();
    let mut total_hs = 0.0;
    let mut total_ht = 0.0;
    for j in 0..n_markers {
        let mut freqs = vec![0.0; n_pops];
        let mut counts = vec![0usize; n_pops];
        for i in 0..n_samples {
            match check_dosage(genotypes[i * n_markers + j])? {
                Some(dosage) => {
                    let k = *index
                        .get(&population_ids[i])
                        .ok_or("population index mismatch")?;
                    freqs[k] += dosage as f64;
                    counts[k] += 1;
                }
                None => {}
            }
        }
        let mut valid_pops = 0usize;
        for k in 0..n_pops {
            if counts[k] > 0 {
                freqs[k] /= 2.0 * counts[k] as f64;
                valid_pops += 1;
            }
        }
        if valid_pops < 2 {
            continue;
        }
        let mut hs = 0.0;
        let mut total_n = 0usize;
        let mut p_total = 0.0;
        for k in 0..n_pops {
            if counts[k] > 0 {
                let p = freqs[k];
                hs += 2.0 * p * (1.0 - p) * counts[k] as f64;
                p_total += p * counts[k] as f64;
                total_n += counts[k];
            }
        }
        hs /= total_n as f64;
        p_total /= total_n as f64;
        let ht = 2.0 * p_total * (1.0 - p_total);
        if ht > 0.0 {
            per_marker_fst.push(((ht - hs) / ht).clamp(0.0, 1.0));
        }
        total_hs += hs;
        total_ht += ht;
    }
    let fst = if total_ht > 0.0 {
        ((total_ht - total_hs) / total_ht).clamp(0.0, 1.0)
    } else {
        0.0
    };
    Ok(FstResult {
        fst,
        fis: 0.0,
        fit: fst,
        per_marker_fst,
    })
}

/// Pairwise distance matrix, row-major `n` by `n`.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct GeneticDistance {
    pub distance_matrix: Vec<f64>,
    pub n_samples: usize,
    pub method: String,
}

/// Modified Rogers distance: `1 - mean(1 - |g1 - g2| / 2)` over comparable
/// markers, symmetric with a zero diagonal. Pairs with no comparable
/// markers record the maximum distance `1.0` (documented placeholder).
pub fn genetic_distance(
    genotypes: &[i32],
    n_samples: usize,
    n_markers: usize,
) -> Result<GeneticDistance> {
    let (n_samples, n_markers) = check_layout(genotypes.len(), n_samples, n_markers)?;
    let mut matrix = vec![0.0; n_samples * n_samples];
    for i in 0..n_samples {
        for j in (i + 1)..n_samples {
            let mut shared = 0.0;
            let mut total = 0usize;
            for k in 0..n_markers {
                match (
                    check_dosage(genotypes[i * n_markers + k])?,
                    check_dosage(genotypes[j * n_markers + k])?,
                ) {
                    (Some(g1), Some(g2)) => {
                        shared += 1.0 - (g1 - g2).abs() as f64 / 2.0;
                        total += 1;
                    }
                    _ => {}
                }
            }
            let dist = if total > 0 {
                1.0 - shared / total as f64
            } else {
                1.0
            };
            matrix[i * n_samples + j] = dist;
            matrix[j * n_samples + i] = dist;
        }
    }
    Ok(GeneticDistance {
        distance_matrix: matrix,
        n_samples,
        method: "Modified Rogers".to_string(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn diversity_bounds_and_inbreeding() {
        // Two markers, fully informative biallelic data.
        let g = vec![
            0, 0, //
            1, 1, //
            2, 1, //
            1, 2, //
        ];
        let d = calculate_diversity(&g, 4, 2).unwrap();
        assert!((0.0..=1.0).contains(&d.observed_heterozygosity));
        assert!((0.0..=1.0).contains(&d.expected_heterozygosity));
        assert!((-1.0..=1.0).contains(&d.inbreeding_coefficient));
        assert!(d.shannon_index >= 0.0);
        assert!((0.0..=1.0).contains(&d.simpson_index));
        assert!(d.effective_alleles >= 1.0);
    }

    #[test]
    fn diversity_without_informative_markers_is_rejected() {
        // Monomorphic + empty: nothing to average.
        assert!(calculate_diversity(&[0, 0, 0, 0], 2, 2).is_err());
        assert!(calculate_diversity(&[-1, -1], 1, 2).is_err());
    }

    #[test]
    fn fst_identical_pops_is_zero_and_single_pop_rejected() {
        // Two identically-distributed subpopulations -> no differentiation.
        let g = vec![
            0, 1, //
            2, 1, //
            0, 1, //
            2, 1, //
        ];
        let ids = vec![0, 0, 1, 1];
        let r = calculate_fst(&g, &ids, 4, 2).unwrap();
        assert!(r.fst.abs() < 1e-12);
        assert!(r.per_marker_fst.iter().all(|&v| (0.0..=1.0).contains(&v)));
        assert!(calculate_fst(&g, &[0, 0, 0, 0], 4, 2).is_err());
        assert!(calculate_fst(&g, &[0, 0, 0], 4, 2).is_err());
    }

    #[test]
    // `0 * n + k` and `i * n + i` are written out so the assertion reads as
    // matrix coordinates rather than a bare offset. The zero factor is
    // deliberate notation, not dead arithmetic.
    #[allow(clippy::erasing_op)]
    fn distance_zero_diag_symmetric_and_ranged() {
        let g = vec![
            0, 2, //
            0, 2, //
            2, 0, //
        ];
        let d = genetic_distance(&g, 3, 2).unwrap();
        assert_eq!(d.method, "Modified Rogers");
        for i in 0..3 {
            assert_eq!(d.distance_matrix[i * 3 + i], 0.0);
            for j in 0..3 {
                assert_eq!(d.distance_matrix[i * 3 + j], d.distance_matrix[j * 3 + i]);
                assert!((0.0..=1.0).contains(&d.distance_matrix[i * 3 + j]));
            }
        }
        // Identical rows have zero distance; opposite rows distance 1.
        assert_eq!(d.distance_matrix[0 * 3 + 1], 0.0);
        assert_eq!(d.distance_matrix[0 * 3 + 2], 1.0);
    }
}
