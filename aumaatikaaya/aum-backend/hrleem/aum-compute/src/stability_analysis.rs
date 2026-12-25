//! Yield stability statistics for a complete genotype-environment table.

#![allow(missing_docs)]
//!
//! Notes:
//! - Eberhart-Russell s2di is the unadjusted regression deviation mean square.
//!   The classic error-adjusted statistic additionally requires experimental
//!   error variance and replication information absent from the source API.
//! - Shukla's coefficient is corrected.
//! - Negative Shukla estimates are retained, not silently truncated.
//! - Undefined regressions return an error rather than slope = 1.

use crate::gxe_analysis::{finlay_wilkinson, table_means};
use crate::pca_svd::{Matrix, Result, ensure_finite};

#[derive(Clone, Debug)]
pub struct EberhartRussellResult {
    pub means: Vec<f64>,
    pub bi: Vec<f64>,
    pub s2di: Vec<f64>,
}

pub fn eberhart_russell(y: &Matrix) -> Result<EberhartRussellResult> {
    let (g, e) = (y.rows(), y.cols());
    if e <= 2 {
        return Err("Eberhart-Russell requires at least three environments");
    }
    let regression = finlay_wilkinson(y)?;
    let mean_index = regression.env_index.iter().sum::<f64>() / e as f64;
    let mut s2di = vec![0.0; g];

    for i in 0..g {
        let residual_sum: f64 = (0..e)
            .map(|j| {
                let predicted = regression.means[i]
                    + regression.slopes[i] * (regression.env_index[j] - mean_index);
                (y[(i, j)] - predicted).powi(2)
            })
            .sum();
        s2di[i] = residual_sum / (e - 2) as f64;
    }
    ensure_finite(&s2di)?;
    Ok(EberhartRussellResult {
        means: regression.means,
        bi: regression.slopes,
        s2di,
    })
}

pub fn wricke_ecovalence(y: &Matrix) -> Result<Vec<f64>> {
    let (g, e) = (y.rows(), y.cols());
    if g < 2 || e < 2 {
        return Err("ecovalence requires at least two genotypes and environments");
    }
    let (rows, columns, grand) = table_means(y)?;
    let result: Vec<f64> = (0..g)
        .map(|i| {
            (0..e)
                .map(|j| (y[(i, j)] - rows[i] - columns[j] + grand).powi(2))
                .sum()
        })
        .collect();
    ensure_finite(&result)?;
    Ok(result)
}

pub fn shukla_stability(y: &Matrix) -> Result<Vec<f64>> {
    let (g, e) = (y.rows(), y.cols());
    if g <= 2 || e <= 1 {
        return Err("Shukla stability requires g > 2 and e > 1");
    }
    let w = wricke_ecovalence(y)?;
    let sum_w: f64 = w.iter().sum();
    let denominator = (g - 1) as f64 * (g - 2) as f64 * (e - 1) as f64;

    let result: Vec<f64> = w
        .iter()
        .map(|wi| (g as f64 * (g - 1) as f64 * wi - sum_w) / denominator)
        .collect();
    ensure_finite(&result)?;
    Ok(result)
}
