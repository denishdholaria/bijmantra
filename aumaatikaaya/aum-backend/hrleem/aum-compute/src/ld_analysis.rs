//! LD statistics and physical-distance binning.

#![allow(missing_docs)]
//!
//! Negative finite genotype values indicate missing observations.
//! Nonfinite values and values greater than 2 are rejected.
//! r2 accepts dosages; D' requires discrete 0/1/2 calls.
//!
//! Differences from the Fortran source:
//! - Undefined pairwise statistics use Option rather than fabricated zero.
//! - D' uses haplotype EM under random union of haplotypes.
//! - Multiple EM starting points reduce sensitivity to initialization.
//!   Phasing may remain nonidentifiable for some datasets.
//! - LD matrices use Option entries, including undefined diagonals.
//! - LD decay excludes undefined pairs and returns counts.
//! - Call ld_decay separately per chromosome; positions alone do not encode
//!   chromosome identity.
//! - No internal OpenMP/threading equivalent is enabled.

use crate::pca_svd::{Matrix, Result};
use serde::Serialize;

fn valid_pairs(a: &[f64], b: &[f64], discrete: bool) -> Result<Vec<(f64, f64)>> {
    if a.len() != b.len() {
        return Err("marker lengths differ");
    }
    let mut pairs = Vec::new();
    for (&x, &y) in a.iter().zip(b) {
        for value in [x, y] {
            if !value.is_finite() || value > 2.0 {
                return Err("invalid marker value");
            }
            if discrete && value >= 0.0 && value != value.round() {
                return Err("D-prime requires discrete genotype calls");
            }
        }
        if x >= 0.0 && y >= 0.0 {
            pairs.push((x, y));
        }
    }
    Ok(pairs)
}

pub fn compute_r2(a: &[f64], b: &[f64]) -> Result<Option<f64>> {
    let pairs = valid_pairs(a, b, false)?;
    if pairs.len() < 2 {
        return Ok(None);
    }
    let n = pairs.len() as f64;
    let mx = pairs.iter().map(|p| p.0).sum::<f64>() / n;
    let my = pairs.iter().map(|p| p.1).sum::<f64>() / n;
    let vx: f64 = pairs.iter().map(|p| (p.0 - mx).powi(2)).sum();
    let vy: f64 = pairs.iter().map(|p| (p.1 - my).powi(2)).sum();
    if vx == 0.0 || vy == 0.0 {
        return Ok(None);
    }
    let covariance: f64 = pairs.iter().map(|p| (p.0 - mx) * (p.1 - my)).sum();
    let correlation = (covariance / vx.sqrt()) / vy.sqrt();
    Ok(Some((correlation * correlation).clamp(0.0, 1.0)))
}

// Haplotype order: 00, 01, 10, 11, where digits indicate counted alleles.
fn genotype(h1: usize, h2: usize) -> (usize, usize) {
    ((h1 >> 1) + (h2 >> 1), (h1 & 1) + (h2 & 1))
}

fn em_haplotypes(
    counts: &[[usize; 3]; 3],
    n: usize,
    mut frequencies: [f64; 4],
) -> Option<([f64; 4], f64)> {
    for _ in 0..20_000 {
        let mut expected = [0.0; 4];
        for (gx, row) in counts.iter().enumerate() {
            for (gy, &count) in row.iter().enumerate() {
                if count == 0 {
                    continue;
                }
                let mut denominator = 0.0;
                for h1 in 0..4 {
                    for h2 in 0..4 {
                        if genotype(h1, h2) == (gx, gy) {
                            denominator += frequencies[h1] * frequencies[h2];
                        }
                    }
                }
                if denominator <= 0.0 {
                    return None;
                }
                for h1 in 0..4 {
                    for h2 in 0..4 {
                        if genotype(h1, h2) == (gx, gy) {
                            let weight =
                                count as f64 * frequencies[h1] * frequencies[h2] / denominator;
                            expected[h1] += weight;
                            expected[h2] += weight;
                        }
                    }
                }
            }
        }
        let mut next = [0.0; 4];
        let mut change = 0.0_f64;
        for h in 0..4 {
            next[h] = expected[h] / (2.0 * n as f64);
            change = change.max((next[h] - frequencies[h]).abs());
        }
        frequencies = next;
        if change < 1.0e-12 {
            let mut likelihood = 0.0;
            for (gx, row) in counts.iter().enumerate() {
                for (gy, &count) in row.iter().enumerate() {
                    if count == 0 {
                        continue;
                    }
                    let mut probability = 0.0;
                    for h1 in 0..4 {
                        for h2 in 0..4 {
                            if genotype(h1, h2) == (gx, gy) {
                                probability += frequencies[h1] * frequencies[h2];
                            }
                        }
                    }
                    if probability <= 0.0 {
                        return None;
                    }
                    likelihood += count as f64 * probability.ln();
                }
            }
            return Some((frequencies, likelihood));
        }
    }
    None
}

/// Returns absolute D', matching the sign convention of the Fortran function.
pub fn compute_dprime(a: &[f64], b: &[f64]) -> Result<Option<f64>> {
    let pairs = valid_pairs(a, b, true)?;
    if pairs.len() < 2 {
        return Ok(None);
    }
    let n = pairs.len();
    let px = pairs.iter().map(|p| p.0).sum::<f64>() / (2.0 * n as f64);
    let py = pairs.iter().map(|p| p.1).sum::<f64>() / (2.0 * n as f64);
    if px == 0.0 || px == 1.0 || py == 0.0 || py == 1.0 {
        return Ok(None);
    }

    let mut counts = [[0_usize; 3]; 3];
    for (x, y) in pairs {
        counts[x as usize][y as usize] += 1;
    }

    let lower = -(px * py).min((1.0 - px) * (1.0 - py));
    let upper = (px * (1.0 - py)).min((1.0 - px) * py);
    let mut best: Option<([f64; 4], f64)> = None;

    for d in [0.0, 0.9 * lower, 0.9 * upper] {
        let start = [
            (1.0 - px) * (1.0 - py) + d,
            (1.0 - px) * py - d,
            px * (1.0 - py) - d,
            px * py + d,
        ];
        if let Some(candidate) = em_haplotypes(&counts, n, start)
            && best.as_ref().is_none_or(|b| candidate.1 > b.1)
        {
            best = Some(candidate);
        }
    }
    let (frequencies, _) = best.ok_or("haplotype EM did not converge")?;
    let d = frequencies[3] - px * py;
    let denominator = if d >= 0.0 { upper } else { -lower };
    Ok(Some((d.abs() / denominator).clamp(0.0, 1.0)))
}

#[derive(Clone, Debug, Serialize)]
pub struct LdMatrix {
    pub markers: usize,
    /// Column-major entries. None means statistically undefined.
    pub values: Vec<Option<f64>>,
}

pub fn compute_ld_matrix(genotypes: &Matrix) -> Result<LdMatrix> {
    let (n, m) = (genotypes.rows(), genotypes.cols());
    let size = m.checked_mul(m).ok_or("LD matrix size overflow")?;
    let mut values = vec![None; size];
    let columns: Vec<&[f64]> = (0..m)
        .map(|j| &genotypes.as_slice()[j * n..(j + 1) * n])
        .collect();

    for j in 0..m {
        for i in 0..=j {
            let value = compute_r2(columns[i], columns[j])?;
            values[i + j * m] = value;
            values[j + i * m] = value;
        }
    }
    Ok(LdMatrix { markers: m, values })
}

#[derive(Clone, Debug, Serialize)]
pub struct LdDecay {
    pub distances: Vec<f64>,
    pub mean_r2: Vec<Option<f64>>,
    pub counts: Vec<usize>,
}

pub fn ld_decay(
    genotypes: &Matrix,
    positions: &[f64],
    n_bins: usize,
    max_dist: f64,
) -> Result<LdDecay> {
    let (n, m) = (genotypes.rows(), genotypes.cols());
    if positions.len() != m
        || !positions.iter().all(|x| x.is_finite())
        || n_bins == 0
        || !max_dist.is_finite()
        || max_dist <= 0.0
    {
        return Err("invalid LD decay inputs");
    }
    // Validate even if no pair falls inside the distance window.
    if !genotypes
        .as_slice()
        .iter()
        .all(|x| x.is_finite() && *x <= 2.0)
    {
        return Err("invalid genotype value");
    }

    let width = max_dist / n_bins as f64;
    if width == 0.0 {
        return Err("distance-bin width underflow");
    }
    let distances = (0..n_bins).map(|i| (i as f64 + 0.5) * width).collect();
    let mut sums = vec![0.0; n_bins];
    let mut counts = vec![0_usize; n_bins];

    for j in 1..m {
        for i in 0..j {
            let distance = (positions[j] - positions[i]).abs();
            if distance > max_dist {
                continue;
            }
            let a = &genotypes.as_slice()[i * n..(i + 1) * n];
            let b = &genotypes.as_slice()[j * n..(j + 1) * n];
            if let Some(r2) = compute_r2(a, b)? {
                let bin = ((distance / width).floor() as usize).min(n_bins - 1);
                sums[bin] += r2;
                counts[bin] = counts[bin].checked_add(1).ok_or("LD pair count overflow")?;
            }
        }
    }
    let mean_r2 = sums
        .iter()
        .zip(&counts)
        .map(|(sum, &count)| {
            if count == 0 {
                None
            } else {
                Some(sum / count as f64)
            }
        })
        .collect();
    Ok(LdDecay {
        distances,
        mean_r2,
        counts,
    })
}
