//! Genotype-level random CV1 cross-validation for single-trait GBLUP.
//!
//! This module reuses the existing GBLUP kernel. Each fold independently
//! estimates fixed effects and variance components from training phenotypes
//! only; held-out phenotypes are used exclusively for scoring.

#![allow(missing_docs)]

use crate::gblup::{GblupInput, GblupParams, run_gblup};
use crate::pca_svd::Matrix;

#[derive(Clone, Debug)]
pub struct Cv1Config {
    pub n_folds: usize,
    pub n_repetitions: usize,
    pub seed: u64,
}

impl Default for Cv1Config {
    fn default() -> Self {
        Self {
            n_folds: 5,
            n_repetitions: 10,
            seed: 42,
        }
    }
}

#[derive(Clone, Debug)]
pub struct Cv1Input {
    pub genotype_ids: Vec<String>,
    pub grm: Matrix,
    pub phenotype_genotype_ids: Vec<String>,
    pub phenotype_values: Vec<f64>,
    pub fixed_effects: Vec<Vec<f64>>,
    pub fixed_effect_labels: Vec<String>,
    pub config: Cv1Config,
    pub params: GblupParams,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct CvFoldPrediction {
    pub genotype_id: String,
    pub predicted_breeding_value: f64,
    pub adjusted_phenotype: f64,
    pub pev: f64,
    pub reliability: f64,
    pub accuracy: f64,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct CvMetrics {
    pub predictive_ability: Option<f64>,
    pub calibration_slope: Option<f64>,
    pub calibration_intercept: Option<f64>,
    pub bias: Option<f64>,
    pub rmse: Option<f64>,
    pub mae: Option<f64>,
    pub evaluated_genotypes: usize,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct CvFoldResult {
    pub repetition: usize,
    pub fold: usize,
    pub status: String,
    pub error: Option<String>,
    pub training_genotypes: usize,
    pub validation_genotypes: Vec<String>,
    pub training_observations: usize,
    pub validation_observations: usize,
    pub genomic_variance: Option<f64>,
    pub residual_variance: Option<f64>,
    pub fixed_effects: Option<Vec<f64>>,
    pub fixed_effect_labels: Vec<String>,
    pub iterations: Option<usize>,
    pub converged: Option<bool>,
    pub boundary: Option<bool>,
    pub predictions: Vec<CvFoldPrediction>,
    pub metrics: Option<CvMetrics>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct CvRepetitionResult {
    pub repetition: usize,
    pub folds: Vec<CvFoldResult>,
    pub successful_folds: usize,
    pub failed_folds: usize,
    pub metrics: Option<CvMetrics>,
    pub evaluated_genotypes: usize,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct CvAggregate {
    pub mean_predictive_ability: Option<f64>,
    pub std_predictive_ability: Option<f64>,
    pub mean_calibration_slope: Option<f64>,
    pub std_calibration_slope: Option<f64>,
    pub mean_bias: Option<f64>,
    pub mean_rmse: Option<f64>,
    pub mean_mae: Option<f64>,
    pub successful_folds: usize,
    pub failed_folds: usize,
    pub evaluated_genotypes: usize,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Cv1Result {
    pub n_folds: usize,
    pub n_repetitions: usize,
    pub seed: u64,
    pub result_schema_version: String,
    pub repetitions: Vec<CvRepetitionResult>,
    pub aggregate: CvAggregate,
    // Convenience aliases for common expected keys.
    pub mean_predictive_ability: Option<f64>,
    pub std_predictive_ability: Option<f64>,
    pub predictive_ability: Option<f64>,
    pub calibration_slope: Option<f64>,
    pub bias: Option<f64>,
    pub rmse: Option<f64>,
    pub mae: Option<f64>,
}

use serde::{Deserialize, Serialize};

fn validate(input: &Cv1Input) -> Result<(), String> {
    if input.genotype_ids.is_empty() {
        return Err("genotype_ids must be non-empty".into());
    }
    let q = input.genotype_ids.len();
    let unique: std::collections::HashSet<&str> =
        input.genotype_ids.iter().map(String::as_str).collect();
    if unique.len() != q {
        return Err("genotype_ids must be unique".into());
    }
    for id in &input.genotype_ids {
        if id.trim().is_empty() || id.trim() != id {
            return Err("genotype_ids must be non-empty and trimmed".into());
        }
    }
    if input.grm.rows() != q || input.grm.cols() != q {
        return Err("GRM dimensions must match genotype_ids".into());
    }
    let n = input.phenotype_values.len();
    if n == 0 {
        return Err("at least one phenotype record is required".into());
    }
    if input.phenotype_genotype_ids.len() != n {
        return Err("phenotype_genotype_ids and phenotype_values must have the same length".into());
    }
    if input.fixed_effects.len() != n {
        return Err("fixed_effects row count must match phenotype record count".into());
    }
    let p = input.fixed_effect_labels.len();
    if p == 0 {
        return Err("at least one fixed effect is required".into());
    }
    if input.fixed_effects.iter().any(|row| row.len() != p) {
        return Err("fixed_effects columns must match fixed_effect_labels".into());
    }
    // finite checks
    if input.phenotype_values.iter().any(|v| !v.is_finite()) {
        return Err("phenotype values must be finite".into());
    }
    if input.fixed_effects.iter().flatten().any(|v| !v.is_finite()) {
        return Err("fixed effects must be finite".into());
    }
    if input.grm.as_slice().iter().any(|v| !v.is_finite()) {
        return Err("GRM must be finite".into());
    }
    // genotype ids in GRM
    let genotype_index: std::collections::HashMap<&str, usize> = input
        .genotype_ids
        .iter()
        .enumerate()
        .map(|(i, id)| (id.as_str(), i))
        .collect();
    for gid in &input.phenotype_genotype_ids {
        if !genotype_index.contains_key(gid.as_str()) {
            return Err(format!("unknown genotype reference: {}", gid));
        }
    }
    // distinct phenotyped genotypes
    let phenotyped: std::collections::BTreeSet<String> =
        input.phenotype_genotype_ids.iter().cloned().collect();
    let distinct_count = phenotyped.len();
    if distinct_count < input.config.n_folds {
        return Err("insufficient distinct phenotyped genotypes for requested fold count".into());
    }
    if input.config.n_folds < 2 {
        return Err("at least two folds are required".into());
    }
    if input.config.n_repetitions == 0 {
        return Err("at least one repetition is required".into());
    }
    // params
    if !input.params.init_genomic_variance.is_finite()
        || !input.params.init_residual_variance.is_finite()
        || input.params.init_genomic_variance <= 0.0
        || input.params.init_residual_variance <= 0.0
    {
        return Err("initial variances must be finite and positive".into());
    }
    if !input.params.tolerance.is_finite() || input.params.tolerance <= 0.0 {
        return Err("tolerance must be finite and positive".into());
    }
    if input.params.max_iterations == 0 {
        return Err("max_iterations must be positive".into());
    }
    Ok(())
}

fn seeded_permutation(n: usize, seed: u64) -> Vec<usize> {
    let mut v: Vec<usize> = (0..n).collect();
    let mut state = seed;
    for i in (1..n).rev() {
        state = state.wrapping_add(0x9e3779b97f4a7c15);
        let mut z = state;
        z = (z >> 30) ^ z;
        z = z.wrapping_mul(0xbf58476d1ce4e5b9);
        z = (z >> 27) ^ z;
        z = z.wrapping_mul(0x94d049bb13312d2b);
        let j = (z as usize) % (i + 1);
        v.swap(i, j);
    }
    v
}

fn pearson(xs: &[f64], ys: &[f64]) -> Option<f64> {
    if xs.len() != ys.len() || xs.len() < 2 {
        return None;
    }
    let n = xs.len() as f64;
    let mx = xs.iter().sum::<f64>() / n;
    let my = ys.iter().sum::<f64>() / n;
    let mut sxx = 0.0;
    let mut syy = 0.0;
    let mut sxy = 0.0;
    for i in 0..xs.len() {
        let dx = xs[i] - mx;
        let dy = ys[i] - my;
        sxx += dx * dx;
        syy += dy * dy;
        sxy += dx * dy;
    }
    if sxx <= 0.0 || syy <= 0.0 {
        return None;
    }
    let r = sxy / (sxx.sqrt() * syy.sqrt());
    if !r.is_finite() { None } else { Some(r) }
}

pub fn compute_metrics(pred: &[f64], obs: &[f64]) -> Option<CvMetrics> {
    if pred.is_empty() || pred.len() != obs.len() {
        return None;
    }
    let n = pred.len();
    let r = pearson(pred, obs);
    // calibration slope/intercept: obs = a + b*pred
    let mean_p = pred.iter().sum::<f64>() / n as f64;
    let mean_o = obs.iter().sum::<f64>() / n as f64;
    let mut s_pp = 0.0;
    let mut s_po = 0.0;
    for i in 0..n {
        let dp = pred[i] - mean_p;
        let do_ = obs[i] - mean_o;
        s_pp += dp * dp;
        s_po += dp * do_;
    }
    let slope = if s_pp > 0.0 { Some(s_po / s_pp) } else { None };
    let intercept = slope.map(|b| mean_o - b * mean_p);
    let bias = Some(pred.iter().zip(obs).map(|(p, o)| p - o).sum::<f64>() / n as f64);
    let rmse = Some(
        ((pred
            .iter()
            .zip(obs)
            .map(|(p, o)| (p - o).powi(2))
            .sum::<f64>())
            / n as f64)
            .sqrt(),
    );
    let mae = Some(
        pred.iter()
            .zip(obs)
            .map(|(p, o)| (p - o).abs())
            .sum::<f64>()
            / n as f64,
    );
    Some(CvMetrics {
        predictive_ability: r,
        calibration_slope: slope,
        calibration_intercept: intercept,
        bias,
        rmse,
        mae,
        evaluated_genotypes: n,
    })
}

fn mean_opt(values: &[Option<f64>]) -> Option<f64> {
    let vals: Vec<f64> = values.iter().filter_map(|v| *v).collect();
    if vals.is_empty() {
        None
    } else {
        Some(vals.iter().sum::<f64>() / vals.len() as f64)
    }
}

fn std_opt(values: &[Option<f64>]) -> Option<f64> {
    let vals: Vec<f64> = values.iter().filter_map(|v| *v).collect();
    if vals.len() < 2 {
        return if vals.is_empty() { None } else { Some(0.0) };
    }
    let m = vals.iter().sum::<f64>() / vals.len() as f64;
    let var = vals.iter().map(|v| (v - m).powi(2)).sum::<f64>() / (vals.len() - 1) as f64;
    Some(var.sqrt())
}

pub fn run_cv1(input: Cv1Input) -> Result<Cv1Result, String> {
    validate(&input)?;
    let q = input.genotype_ids.len();
    let genotype_index: std::collections::HashMap<&str, usize> = input
        .genotype_ids
        .iter()
        .enumerate()
        .map(|(i, id)| (id.as_str(), i))
        .collect();

    // distinct phenotyped genotypes sorted for row-order invariance
    let mut phenotyped: Vec<String> = input
        .phenotype_genotype_ids
        .iter()
        .cloned()
        .collect::<std::collections::BTreeSet<_>>()
        .into_iter()
        .collect();
    phenotyped.sort();

    // map genotype -> records indices
    let mut records_by_genotype: std::collections::HashMap<String, Vec<usize>> =
        std::collections::HashMap::new();
    for (i, gid) in input.phenotype_genotype_ids.iter().enumerate() {
        records_by_genotype.entry(gid.clone()).or_default().push(i);
    }

    let mut repetitions: Vec<CvRepetitionResult> = Vec::new();
    let mut all_fold_metrics_pa: Vec<Option<f64>> = Vec::new();
    let mut all_fold_metrics_slope: Vec<Option<f64>> = Vec::new();
    let mut total_success = 0usize;
    let mut total_fail = 0usize;
    let mut total_evaluated = 0usize;

    for rep in 0..input.config.n_repetitions {
        // fold partition
        let perm = seeded_permutation(
            phenotyped.len(),
            input
                .config
                .seed
                .wrapping_add(rep as u64 * 0x517cc1b727220a95),
        );
        let shuffled: Vec<String> = perm.iter().map(|i| phenotyped[*i].clone()).collect();
        let base = shuffled.len() / input.config.n_folds;
        let rem = shuffled.len() % input.config.n_folds;
        let mut folds: Vec<Vec<String>> = Vec::new();
        let mut idx = 0;
        for f in 0..input.config.n_folds {
            let size = base + if f < rem { 1 } else { 0 };
            folds.push(shuffled[idx..idx + size].to_vec());
            idx += size;
        }

        let mut fold_results: Vec<CvFoldResult> = Vec::new();
        let mut rep_predictions: Vec<(f64, f64)> = Vec::new(); // pred, obs adjusted
        let mut rep_success = 0usize;
        let mut rep_fail = 0usize;

        for (fold_idx, validation_genotypes) in folds.iter().enumerate() {
            let val_set: std::collections::HashSet<&str> =
                validation_genotypes.iter().map(String::as_str).collect();
            // training records
            let mut train_indices: Vec<usize> = Vec::new();
            for (i, genotype_id) in input.phenotype_genotype_ids.iter().enumerate() {
                if !val_set.contains(genotype_id.as_str()) {
                    train_indices.push(i);
                }
            }
            let training_obs = train_indices.len();
            let validation_obs: usize = input
                .phenotype_genotype_ids
                .iter()
                .filter(|g| val_set.contains(g.as_str()))
                .count();

            // build training matrices
            let mut y_train = Vec::with_capacity(training_obs);
            let mut x_train_rows = Vec::with_capacity(training_obs);
            let mut z_train_rows = Vec::with_capacity(training_obs);
            for &i in &train_indices {
                y_train.push(input.phenotype_values[i]);
                x_train_rows.push(input.fixed_effects[i].clone());
                let gid = &input.phenotype_genotype_ids[i];
                let gi = genotype_index[gid.as_str()];
                let mut row = vec![0.0; q];
                row[gi] = 1.0;
                z_train_rows.push(row);
            }

            let x_train = match matrix_from_rows(x_train_rows.clone()) {
                Ok(m) => m,
                Err(e) => {
                    // failed fold
                    let fr = CvFoldResult {
                        repetition: rep,
                        fold: fold_idx,
                        status: "failed".into(),
                        error: Some(e.to_string()),
                        training_genotypes: 0,
                        validation_genotypes: validation_genotypes.clone(),
                        training_observations: training_obs,
                        validation_observations: validation_obs,
                        genomic_variance: None,
                        residual_variance: None,
                        fixed_effects: None,
                        fixed_effect_labels: input.fixed_effect_labels.clone(),
                        iterations: None,
                        converged: None,
                        boundary: None,
                        predictions: vec![],
                        metrics: None,
                    };
                    fold_results.push(fr);
                    rep_fail += 1;
                    total_fail += 1;
                    continue;
                }
            };
            let z_train = match matrix_from_rows(z_train_rows.clone()) {
                Ok(m) => m,
                Err(e) => {
                    let fr = CvFoldResult {
                        repetition: rep,
                        fold: fold_idx,
                        status: "failed".into(),
                        error: Some(e.to_string()),
                        training_genotypes: 0,
                        validation_genotypes: validation_genotypes.clone(),
                        training_observations: training_obs,
                        validation_observations: validation_obs,
                        genomic_variance: None,
                        residual_variance: None,
                        fixed_effects: None,
                        fixed_effect_labels: input.fixed_effect_labels.clone(),
                        iterations: None,
                        converged: None,
                        boundary: None,
                        predictions: vec![],
                        metrics: None,
                    };
                    fold_results.push(fr);
                    rep_fail += 1;
                    total_fail += 1;
                    continue;
                }
            };

            let gblup_input = GblupInput {
                genotype_ids: input.genotype_ids.clone(),
                grm: input.grm.clone(),
                y: y_train,
                x: x_train,
                fixed_effect_labels: input.fixed_effect_labels.clone(),
                z: z_train,
                params: input.params.clone(),
            };
            let fit = match run_gblup(gblup_input) {
                Ok(r) => r,
                Err(e) => {
                    let fr = CvFoldResult {
                        repetition: rep,
                        fold: fold_idx,
                        status: "failed".into(),
                        error: Some(e.to_string()),
                        training_genotypes: 0,
                        validation_genotypes: validation_genotypes.clone(),
                        training_observations: training_obs,
                        validation_observations: validation_obs,
                        genomic_variance: None,
                        residual_variance: None,
                        fixed_effects: None,
                        fixed_effect_labels: input.fixed_effect_labels.clone(),
                        iterations: None,
                        converged: None,
                        boundary: None,
                        predictions: vec![],
                        metrics: None,
                    };
                    fold_results.push(fr);
                    rep_fail += 1;
                    total_fail += 1;
                    continue;
                }
            };

            // training genotype count = distinct genotypes with training records
            let training_genotypes: usize = input
                .phenotype_genotype_ids
                .iter()
                .map(|g| g.as_str())
                .filter(|g| !val_set.contains(g))
                .collect::<std::collections::BTreeSet<_>>()
                .len();

            // predictions for validation genotypes
            let mut fold_preds: Vec<CvFoldPrediction> = Vec::new();
            let mut fold_pred_vals: Vec<f64> = Vec::new();
            let mut fold_obs_vals: Vec<f64> = Vec::new();
            for vg in validation_genotypes {
                let gi = genotype_index[vg.as_str()];
                let pred_bv = fit.breeding_values[gi];
                let pev = fit.pev[gi];
                let rel = fit.reliability[gi];
                let acc = fit.accuracy[gi];
                // adjusted phenotype using beta_train
                let recs = &records_by_genotype[vg];
                let mut sum = 0.0;
                let mut cnt = 0usize;
                for &ri in recs {
                    let y = input.phenotype_values[ri];
                    let xrow = &input.fixed_effects[ri];
                    let mut xb = 0.0;
                    for j in 0..input.fixed_effect_labels.len() {
                        xb += xrow[j] * fit.fixed_effects[j];
                    }
                    sum += y - xb;
                    cnt += 1;
                }
                let adj = if cnt > 0 { sum / cnt as f64 } else { 0.0 };
                fold_preds.push(CvFoldPrediction {
                    genotype_id: vg.clone(),
                    predicted_breeding_value: pred_bv,
                    adjusted_phenotype: adj,
                    pev,
                    reliability: rel,
                    accuracy: acc,
                });
                fold_pred_vals.push(pred_bv);
                fold_obs_vals.push(adj);
                rep_predictions.push((pred_bv, adj));
            }

            let metrics = compute_metrics(&fold_pred_vals, &fold_obs_vals);

            let fr = CvFoldResult {
                repetition: rep,
                fold: fold_idx,
                status: "succeeded".into(),
                error: None,
                training_genotypes,
                validation_genotypes: validation_genotypes.clone(),
                training_observations: training_obs,
                validation_observations: validation_obs,
                genomic_variance: Some(fit.genomic_variance),
                residual_variance: Some(fit.residual_variance),
                fixed_effects: Some(fit.fixed_effects.clone()),
                fixed_effect_labels: input.fixed_effect_labels.clone(),
                iterations: Some(fit.iterations),
                converged: Some(fit.converged),
                boundary: Some(fit.boundary),
                predictions: fold_preds,
                metrics: metrics.clone(),
            };
            if let Some(m) = &metrics {
                all_fold_metrics_pa.push(m.predictive_ability);
                all_fold_metrics_slope.push(m.calibration_slope);
            }
            fold_results.push(fr);
            rep_success += 1;
            total_success += 1;
        }

        // repetition-level metrics using all out-of-fold predictions
        let rep_preds: Vec<f64> = rep_predictions.iter().map(|p| p.0).collect();
        let rep_obs: Vec<f64> = rep_predictions.iter().map(|p| p.1).collect();
        let rep_metrics = compute_metrics(&rep_preds, &rep_obs);
        let rep_evaluated = rep_preds.len();
        total_evaluated += rep_evaluated;

        repetitions.push(CvRepetitionResult {
            repetition: rep,
            folds: fold_results,
            successful_folds: rep_success,
            failed_folds: rep_fail,
            metrics: rep_metrics,
            evaluated_genotypes: rep_evaluated,
        });
    }

    // aggregate across repetitions
    let rep_pas: Vec<Option<f64>> = repetitions
        .iter()
        .map(|r| r.metrics.as_ref().and_then(|m| m.predictive_ability))
        .collect();
    let rep_slopes: Vec<Option<f64>> = repetitions
        .iter()
        .map(|r| r.metrics.as_ref().and_then(|m| m.calibration_slope))
        .collect();
    let rep_biases: Vec<Option<f64>> = repetitions
        .iter()
        .map(|r| r.metrics.as_ref().and_then(|m| m.bias))
        .collect();
    let rep_rmses: Vec<Option<f64>> = repetitions
        .iter()
        .map(|r| r.metrics.as_ref().and_then(|m| m.rmse))
        .collect();
    let rep_maes: Vec<Option<f64>> = repetitions
        .iter()
        .map(|r| r.metrics.as_ref().and_then(|m| m.mae))
        .collect();

    let agg_pa = mean_opt(&rep_pas);
    let agg = CvAggregate {
        mean_predictive_ability: agg_pa,
        std_predictive_ability: std_opt(&rep_pas),
        mean_calibration_slope: mean_opt(&rep_slopes),
        std_calibration_slope: std_opt(&rep_slopes),
        mean_bias: mean_opt(&rep_biases),
        mean_rmse: mean_opt(&rep_rmses),
        mean_mae: mean_opt(&rep_maes),
        successful_folds: total_success,
        failed_folds: total_fail,
        evaluated_genotypes: total_evaluated / input.config.n_repetitions.max(1),
    };

    let result = Cv1Result {
        n_folds: input.config.n_folds,
        n_repetitions: input.config.n_repetitions,
        seed: input.config.seed,
        result_schema_version: "1.0.0".into(),
        repetitions,
        aggregate: agg.clone(),
        mean_predictive_ability: agg.mean_predictive_ability,
        std_predictive_ability: agg.std_predictive_ability,
        predictive_ability: agg.mean_predictive_ability,
        calibration_slope: agg.mean_calibration_slope,
        bias: agg.mean_bias,
        rmse: agg.mean_rmse,
        mae: agg.mean_mae,
    };
    Ok(result)
}

fn matrix_from_rows(rows: Vec<Vec<f64>>) -> Result<Matrix, String> {
    if rows.is_empty() {
        return Err("empty matrix".into());
    }
    let r = rows.len();
    let c = rows[0].len();
    if c == 0 || rows.iter().any(|row| row.len() != c) {
        return Err("ragged matrix".into());
    }
    let mut data = vec![0.0; r * c];
    for i in 0..r {
        for j in 0..c {
            if !rows[i][j].is_finite() {
                return Err("non-finite value".into());
            }
            data[i + j * r] = rows[i][j];
        }
    }
    Matrix::new(r, c, data).map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pca_svd::Matrix;

    fn from_rows(rows: &[&[f64]]) -> Matrix {
        let r = rows.len();
        let c = rows[0].len();
        let mut data = vec![0.0; r * c];
        for i in 0..r {
            for j in 0..c {
                data[i + j * r] = rows[i][j];
            }
        }
        Matrix::new(r, c, data).unwrap()
    }

    fn base_input() -> Cv1Input {
        Cv1Input {
            genotype_ids: vec!["g0".into(), "g1".into(), "g2".into()],
            grm: from_rows(&[&[1.0, 0.2, 0.1], &[0.2, 1.0, 0.3], &[0.1, 0.3, 1.0]]),
            phenotype_genotype_ids: vec![
                "g0".into(),
                "g0".into(),
                "g1".into(),
                "g1".into(),
                "g2".into(),
            ],
            phenotype_values: vec![1.0, 1.5, 3.0, 3.5, 2.0],
            fixed_effects: vec![vec![1.0], vec![1.0], vec![1.0], vec![1.0], vec![1.0]],
            fixed_effect_labels: vec!["intercept".into()],
            config: Cv1Config {
                n_folds: 3,
                n_repetitions: 2,
                seed: 7,
            },
            params: GblupParams::default(),
        }
    }

    #[test]
    fn leakage_invariance() {
        let input = base_input();
        let r1 = run_cv1(input.clone()).unwrap();
        let fold0_vals: Vec<String> = r1.repetitions[0].folds[0].validation_genotypes.clone();
        let mut input2 = input.clone();
        for (i, gid) in input.phenotype_genotype_ids.iter().enumerate() {
            if fold0_vals.contains(gid) {
                input2.phenotype_values[i] = input.phenotype_values[i] + 100.0;
            }
        }
        let r2 = run_cv1(input2).unwrap();
        let a = &r1.repetitions[0].folds[0];
        let b = &r2.repetitions[0].folds[0];
        assert_eq!(a.status, "succeeded");
        assert_eq!(b.status, "succeeded");
        assert!((a.genomic_variance.unwrap() - b.genomic_variance.unwrap()).abs() < 1e-12);
        assert!(
            (a.fixed_effects.as_ref().unwrap()[0] - b.fixed_effects.as_ref().unwrap()[0]).abs()
                < 1e-12
        );
        for (pa, pb) in a.predictions.iter().zip(b.predictions.iter()) {
            assert!((pa.predicted_breeding_value - pb.predicted_breeding_value).abs() < 1e-12);
            assert!((pa.pev - pb.pev).abs() < 1e-12);
            assert!((pa.reliability - pb.reliability).abs() < 1e-12);
        }
        assert_ne!(
            a.predictions[0].adjusted_phenotype,
            b.predictions[0].adjusted_phenotype
        );
    }

    #[test]
    fn reproducible() {
        let input = base_input();
        let r1 = run_cv1(input.clone()).unwrap();
        let r2 = run_cv1(input).unwrap();
        assert_eq!(
            r1.aggregate.mean_predictive_ability,
            r2.aggregate.mean_predictive_ability
        );
    }

    #[test]
    fn row_order_invariance() {
        let input = base_input();
        let mut input2 = input.clone();
        // reverse phenotype rows
        let mut idx: Vec<usize> = (0..input.phenotype_genotype_ids.len()).collect();
        idx.reverse();
        input2.phenotype_genotype_ids = idx
            .iter()
            .map(|i| input.phenotype_genotype_ids[*i].clone())
            .collect();
        input2.phenotype_values = idx.iter().map(|i| input.phenotype_values[*i]).collect();
        input2.fixed_effects = idx
            .iter()
            .map(|i| input.fixed_effects[*i].clone())
            .collect();
        let r1 = run_cv1(input).unwrap();
        let r2 = run_cv1(input2).unwrap();
        let a = r1.aggregate.mean_predictive_ability.unwrap();
        let b = r2.aggregate.mean_predictive_ability.unwrap();
        assert!((a - b).abs() < 1e-9);
    }
}
