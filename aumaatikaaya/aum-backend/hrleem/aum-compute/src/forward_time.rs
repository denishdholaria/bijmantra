//! Forward-in-time (rolling-origin) validation for single-trait GBLUP.
//!
//! Reuses the existing GBLUP kernel. For each target breeding cycle, fixed
//! effects and variance components are estimated from phenotype observations
//! whose authoritative availability timestamp precedes the prediction cutoff.
//! Target-cycle phenotypes are used only for post-prediction evaluation.

#![allow(missing_docs)]

use crate::cross_validation::{CvFoldPrediction, CvMetrics, compute_metrics};
use crate::gblup::{GblupInput, GblupParams, GblupResult, run_gblup};
use crate::pca_svd::Matrix;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeSet, HashMap};

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ForwardTimeCycle {
    pub cycle_id: String,
    pub prediction_cutoff: i64,
    pub temporal_source: String,
}

#[derive(Clone, Debug, Serialize, Deserialize, Default)]
pub struct ForwardTimeConfig {
    pub min_historical_observations: usize,
    pub min_historical_genotypes: usize,
}

impl ForwardTimeConfig {
    pub fn normalized(&self) -> Self {
        Self {
            min_historical_observations: if self.min_historical_observations == 0 {
                4
            } else {
                self.min_historical_observations
            },
            min_historical_genotypes: if self.min_historical_genotypes == 0 {
                2
            } else {
                self.min_historical_genotypes
            },
        }
    }
}

#[derive(Clone, Debug)]
pub struct ForwardTimeInput {
    pub genotype_ids: Vec<String>,
    pub grm: Matrix,
    pub phenotype_genotype_ids: Vec<String>,
    pub phenotype_values: Vec<f64>,
    pub fixed_effects: Vec<Vec<f64>>,
    pub fixed_effect_labels: Vec<String>,
    pub phenotype_cycle_ids: Vec<String>,
    pub phenotype_availability: Vec<i64>,
    pub cycles: Vec<ForwardTimeCycle>,
    pub target_cycles: Option<Vec<String>>,
    /// Optional availability timestamp for the GRM/marker data. When provided,
    /// it must precede every target prediction cutoff; otherwise the affected
    /// evaluation is rejected.
    pub grm_availability_cutoff: Option<i64>,
    pub grm_temporal_source: Option<String>,
    pub config: Option<ForwardTimeConfig>,
    pub params: GblupParams,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ForwardTimeOverlapSummary {
    pub previously_phenotyped_genotypes: usize,
    pub unphenotyped_candidate_genotypes: usize,
    pub evaluated_previously_phenotyped: usize,
    pub evaluated_unphenotyped_candidates: usize,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ForwardTimeWindowResult {
    pub target_cycle: String,
    pub prediction_cutoff: i64,
    pub temporal_source: String,
    pub status: String,
    pub error: Option<String>,
    pub training_cycles: Vec<String>,
    pub historical_training_genotypes: usize,
    pub historical_training_observations: usize,
    pub future_prediction_genotypes: usize,
    pub future_candidate_genotypes: usize,
    pub genomic_variance: Option<f64>,
    pub residual_variance: Option<f64>,
    pub fixed_effects: Option<Vec<f64>>,
    pub fixed_effect_labels: Vec<String>,
    pub iterations: Option<usize>,
    pub converged: Option<bool>,
    pub boundary: Option<bool>,
    pub predictions: Vec<CvFoldPrediction>,
    pub overlap_summary: ForwardTimeOverlapSummary,
    pub metrics: Option<CvMetrics>,
    pub previously_phenotyped_metrics: Option<CvMetrics>,
    pub unphenotyped_candidate_metrics: Option<CvMetrics>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ForwardTimeResult {
    pub result_schema_version: String,
    pub cycles: Vec<String>,
    pub target_cycles: Vec<String>,
    pub windows: Vec<ForwardTimeWindowResult>,
    pub successful_windows: usize,
    pub failed_windows: usize,
    pub evaluated_windows: usize,
    pub pooled_metrics: Option<CvMetrics>,
    pub mean_predictive_ability: Option<f64>,
    pub std_predictive_ability: Option<f64>,
    pub mean_calibration_slope: Option<f64>,
    pub mean_bias: Option<f64>,
    pub mean_rmse: Option<f64>,
    pub mean_mae: Option<f64>,
}

fn validate(input: &ForwardTimeInput) -> Result<(), String> {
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
    if input.phenotype_genotype_ids.len() != n
        || input.fixed_effects.len() != n
        || input.phenotype_cycle_ids.len() != n
        || input.phenotype_availability.len() != n
    {
        return Err("phenotype arrays must have equal length".into());
    }
    let p = input.fixed_effect_labels.len();
    if p == 0 {
        return Err("at least one fixed effect is required".into());
    }
    if input.fixed_effects.iter().any(|row| row.len() != p) {
        return Err("fixed_effects columns must match fixed_effect_labels".into());
    }
    if input.phenotype_values.iter().any(|v| !v.is_finite()) {
        return Err("phenotype values must be finite".into());
    }
    if input.fixed_effects.iter().flatten().any(|v| !v.is_finite()) {
        return Err("fixed effects must be finite".into());
    }
    if input.grm.as_slice().iter().any(|v| !v.is_finite()) {
        return Err("GRM must be finite".into());
    }

    let genotype_index: HashMap<&str, usize> = input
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
    for cid in &input.phenotype_cycle_ids {
        if cid.trim().is_empty() || cid.trim() != cid {
            return Err("phenotype cycle identifiers must be non-empty and trimmed".into());
        }
    }
    // cycles
    if input.cycles.is_empty() {
        return Err("at least one breeding cycle is required".into());
    }
    let mut cycle_ids: Vec<String> = Vec::new();
    let mut prev_cutoff: Option<i64> = None;
    for c in &input.cycles {
        if c.cycle_id.trim().is_empty() || c.cycle_id.trim() != c.cycle_id {
            return Err("cycle identifiers must be non-empty and trimmed".into());
        }
        if c.temporal_source.trim().is_empty() {
            return Err("cycle temporal_source must be non-empty".into());
        }
        if cycle_ids.contains(&c.cycle_id) {
            return Err("duplicate cycle identifier".into());
        }
        cycle_ids.push(c.cycle_id.clone());
        if prev_cutoff.is_some_and(|prev| c.prediction_cutoff <= prev) {
            return Err("cycle prediction_cutoffs must be strictly increasing".into());
        }
        prev_cutoff = Some(c.prediction_cutoff);
    }
    // phenotype cycle ids known
    for cid in &input.phenotype_cycle_ids {
        if !cycle_ids.contains(cid) {
            return Err(format!("unknown breeding-cycle identifier: {}", cid));
        }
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
    // target cycles
    if let Some(targets) = &input.target_cycles {
        for t in targets {
            if !cycle_ids.contains(t) {
                return Err(format!("unknown target cycle: {}", t));
            }
        }
    }
    if let Some(source) = &input.grm_temporal_source
        && source.trim().is_empty()
    {
        return Err("grm_temporal_source must be non-empty".into());
    }
    if let Some(grm_cutoff) = input.grm_availability_cutoff {
        let target_list: Vec<String> = match &input.target_cycles {
            Some(t) => t.clone(),
            None => cycle_ids.iter().skip(1).cloned().collect(),
        };
        let min_target_cutoff = input
            .cycles
            .iter()
            .filter(|c| target_list.contains(&c.cycle_id))
            .map(|c| c.prediction_cutoff)
            .min();
        if min_target_cutoff.is_some_and(|min_cutoff| grm_cutoff > min_cutoff) {
            return Err("GRM availability cutoff must precede target prediction cutoff".into());
        }
    }
    Ok(())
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

pub fn run_forward_time(input: ForwardTimeInput) -> Result<ForwardTimeResult, String> {
    validate(&input)?;
    let q = input.genotype_ids.len();
    let n = input.phenotype_values.len();
    let genotype_index: HashMap<&str, usize> = input
        .genotype_ids
        .iter()
        .enumerate()
        .map(|(i, id)| (id.as_str(), i))
        .collect();

    let cfg = input.config.clone().unwrap_or_default().normalized();
    let cycles_sorted = {
        let mut v = input.cycles.clone();
        v.sort_by_key(|c| c.prediction_cutoff);
        v
    };
    // map phenotype record -> cycle
    // future cycle ids for a given target index
    let target_list: Vec<String> = match &input.target_cycles {
        Some(t) => t.clone(),
        None => cycles_sorted
            .iter()
            .skip(1)
            .map(|c| c.cycle_id.clone())
            .collect(),
    };

    // records by genotype
    let mut records_by_genotype: HashMap<String, Vec<usize>> = HashMap::new();
    for (i, gid) in input.phenotype_genotype_ids.iter().enumerate() {
        records_by_genotype.entry(gid.clone()).or_default().push(i);
    }

    let mut windows: Vec<ForwardTimeWindowResult> = Vec::new();
    let mut total_success = 0usize;
    let mut total_fail = 0usize;
    let mut all_pairs: Vec<(f64, f64)> = Vec::new();
    let mut window_pas: Vec<Option<f64>> = Vec::new();
    let mut window_slopes: Vec<Option<f64>> = Vec::new();
    let mut window_biases: Vec<Option<f64>> = Vec::new();
    let mut window_rmses: Vec<Option<f64>> = Vec::new();
    let mut window_maes: Vec<Option<f64>> = Vec::new();

    for (ti, target_cycle_id) in cycles_sorted.iter().map(|c| c.cycle_id.clone()).enumerate() {
        if !target_list.contains(&target_cycle_id) {
            continue;
        }
        // need at least one prior cycle
        if ti == 0 {
            // no historical training possible; record failed window
            let c = &cycles_sorted[ti];
            windows.push(ForwardTimeWindowResult {
                target_cycle: target_cycle_id.clone(),
                prediction_cutoff: c.prediction_cutoff,
                temporal_source: c.temporal_source.clone(),
                status: "failed".into(),
                error: Some("target cycle has no preceding historical cycle".into()),
                training_cycles: vec![],
                historical_training_genotypes: 0,
                historical_training_observations: 0,
                future_prediction_genotypes: 0,
                future_candidate_genotypes: 0,
                genomic_variance: None,
                residual_variance: None,
                fixed_effects: None,
                fixed_effect_labels: input.fixed_effect_labels.clone(),
                iterations: None,
                converged: None,
                boundary: None,
                predictions: vec![],
                overlap_summary: ForwardTimeOverlapSummary {
                    previously_phenotyped_genotypes: 0,
                    unphenotyped_candidate_genotypes: 0,
                    evaluated_previously_phenotyped: 0,
                    evaluated_unphenotyped_candidates: 0,
                },
                metrics: None,
                previously_phenotyped_metrics: None,
                unphenotyped_candidate_metrics: None,
            });
            total_fail += 1;
            continue;
        }
        let target_cycle_spec = &cycles_sorted[ti];
        let cutoff = target_cycle_spec.prediction_cutoff;
        let future_cycle_ids: BTreeSet<String> = cycles_sorted[ti..]
            .iter()
            .map(|c| c.cycle_id.clone())
            .collect();
        let training_cycle_ids: Vec<String> = cycles_sorted[..ti]
            .iter()
            .map(|c| c.cycle_id.clone())
            .collect();

        // historical training records
        let mut train_indices: Vec<usize> = Vec::new();
        for i in 0..n {
            let cid = &input.phenotype_cycle_ids[i];
            let avail = input.phenotype_availability[i];
            if future_cycle_ids.contains(cid) {
                continue;
            }
            if avail >= cutoff {
                continue;
            }
            train_indices.push(i);
        }
        // Canonicalise record order for numerical determinism; model estimates
        // are mathematically order-invariant but floating-point summation and
        // REML iteration paths can differ otherwise.
        train_indices.sort_by(|&a, &b| {
            input.phenotype_genotype_ids[a]
                .cmp(&input.phenotype_genotype_ids[b])
                .then(input.phenotype_availability[a].cmp(&input.phenotype_availability[b]))
                .then(a.cmp(&b))
        });

        // target future records
        let target_record_indices: Vec<usize> = (0..n)
            .filter(|&i| input.phenotype_cycle_ids[i] == target_cycle_id)
            .collect();

        // distinct training genotypes
        let training_genotypes_set: BTreeSet<String> = train_indices
            .iter()
            .map(|&i| input.phenotype_genotype_ids[i].clone())
            .collect();
        let historical_training_observations = train_indices.len();
        let historical_training_genotypes = training_genotypes_set.len();

        // evaluated target genotypes
        let evaluated_genotypes: Vec<String> = {
            let s: BTreeSet<String> = target_record_indices
                .iter()
                .map(|&i| input.phenotype_genotype_ids[i].clone())
                .collect();
            let mut v: Vec<String> = s.into_iter().collect();
            v.sort();
            v
        };

        // candidate counts in GRM based on historical training availability before cutoff
        let previously_phenotyped_grm: usize = input
            .genotype_ids
            .iter()
            .filter(|g| {
                // has at least one training record
                train_indices
                    .iter()
                    .any(|&i| input.phenotype_genotype_ids[i] == **g)
            })
            .count();
        let unphenotyped_grm = q - previously_phenotyped_grm;

        // overlap classification for evaluated genotypes
        let is_prev_phenotyped = |g: &str| -> bool {
            train_indices
                .iter()
                .any(|&i| input.phenotype_genotype_ids[i] == g)
        };

        // check min
        if historical_training_observations < cfg.min_historical_observations {
            // fail window
            let wr = ForwardTimeWindowResult {
                target_cycle: target_cycle_id.clone(),
                prediction_cutoff: cutoff,
                temporal_source: target_cycle_spec.temporal_source.clone(),
                status: "failed".into(),
                error: Some("insufficient historical training observations".into()),
                training_cycles: training_cycle_ids.clone(),
                historical_training_genotypes,
                historical_training_observations,
                future_prediction_genotypes: evaluated_genotypes.len(),
                future_candidate_genotypes: unphenotyped_grm,
                genomic_variance: None,
                residual_variance: None,
                fixed_effects: None,
                fixed_effect_labels: input.fixed_effect_labels.clone(),
                iterations: None,
                converged: None,
                boundary: None,
                predictions: vec![],
                overlap_summary: ForwardTimeOverlapSummary {
                    previously_phenotyped_genotypes: previously_phenotyped_grm,
                    unphenotyped_candidate_genotypes: unphenotyped_grm,
                    evaluated_previously_phenotyped: 0,
                    evaluated_unphenotyped_candidates: 0,
                },
                metrics: None,
                previously_phenotyped_metrics: None,
                unphenotyped_candidate_metrics: None,
            };
            windows.push(wr);
            total_fail += 1;
            continue;
        }
        if historical_training_genotypes < cfg.min_historical_genotypes {
            let wr = ForwardTimeWindowResult {
                target_cycle: target_cycle_id.clone(),
                prediction_cutoff: cutoff,
                temporal_source: target_cycle_spec.temporal_source.clone(),
                status: "failed".into(),
                error: Some("insufficient historical genotype diversity".into()),
                training_cycles: training_cycle_ids.clone(),
                historical_training_genotypes,
                historical_training_observations,
                future_prediction_genotypes: evaluated_genotypes.len(),
                future_candidate_genotypes: unphenotyped_grm,
                genomic_variance: None,
                residual_variance: None,
                fixed_effects: None,
                fixed_effect_labels: input.fixed_effect_labels.clone(),
                iterations: None,
                converged: None,
                boundary: None,
                predictions: vec![],
                overlap_summary: ForwardTimeOverlapSummary {
                    previously_phenotyped_genotypes: previously_phenotyped_grm,
                    unphenotyped_candidate_genotypes: unphenotyped_grm,
                    evaluated_previously_phenotyped: 0,
                    evaluated_unphenotyped_candidates: 0,
                },
                metrics: None,
                previously_phenotyped_metrics: None,
                unphenotyped_candidate_metrics: None,
            };
            windows.push(wr);
            total_fail += 1;
            continue;
        }

        // build training matrices
        let mut y_train = Vec::with_capacity(historical_training_observations);
        let mut x_train_rows = Vec::with_capacity(historical_training_observations);
        let mut z_train_rows = Vec::with_capacity(historical_training_observations);
        let mut build_err: Option<String> = None;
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
                build_err = Some(e);
                Matrix::new(0, 0, vec![]).unwrap()
            }
        };
        let z_train = if build_err.is_none() {
            match matrix_from_rows(z_train_rows.clone()) {
                Ok(m) => m,
                Err(e) => {
                    build_err = Some(e);
                    Matrix::new(0, 0, vec![]).unwrap()
                }
            }
        } else {
            Matrix::new(0, 0, vec![]).unwrap()
        };

        if let Some(e) = build_err {
            let wr = ForwardTimeWindowResult {
                target_cycle: target_cycle_id.clone(),
                prediction_cutoff: cutoff,
                temporal_source: target_cycle_spec.temporal_source.clone(),
                status: "failed".into(),
                error: Some(e),
                training_cycles: training_cycle_ids.clone(),
                historical_training_genotypes,
                historical_training_observations,
                future_prediction_genotypes: evaluated_genotypes.len(),
                future_candidate_genotypes: unphenotyped_grm,
                genomic_variance: None,
                residual_variance: None,
                fixed_effects: None,
                fixed_effect_labels: input.fixed_effect_labels.clone(),
                iterations: None,
                converged: None,
                boundary: None,
                predictions: vec![],
                overlap_summary: ForwardTimeOverlapSummary {
                    previously_phenotyped_genotypes: previously_phenotyped_grm,
                    unphenotyped_candidate_genotypes: unphenotyped_grm,
                    evaluated_previously_phenotyped: 0,
                    evaluated_unphenotyped_candidates: 0,
                },
                metrics: None,
                previously_phenotyped_metrics: None,
                unphenotyped_candidate_metrics: None,
            };
            windows.push(wr);
            total_fail += 1;
            continue;
        }

        let gblup_input = GblupInput {
            genotype_ids: input.genotype_ids.clone(),
            grm: input.grm.clone(),
            y: y_train,
            x: x_train,
            fixed_effect_labels: input.fixed_effect_labels.clone(),
            z: z_train,
            params: input.params.clone(),
        };
        let fit: GblupResult = match run_gblup(gblup_input) {
            Ok(r) => r,
            Err(e) => {
                let wr = ForwardTimeWindowResult {
                    target_cycle: target_cycle_id.clone(),
                    prediction_cutoff: cutoff,
                    temporal_source: target_cycle_spec.temporal_source.clone(),
                    status: "failed".into(),
                    error: Some(e.to_string()),
                    training_cycles: training_cycle_ids.clone(),
                    historical_training_genotypes,
                    historical_training_observations,
                    future_prediction_genotypes: evaluated_genotypes.len(),
                    future_candidate_genotypes: unphenotyped_grm,
                    genomic_variance: None,
                    residual_variance: None,
                    fixed_effects: None,
                    fixed_effect_labels: input.fixed_effect_labels.clone(),
                    iterations: None,
                    converged: None,
                    boundary: None,
                    predictions: vec![],
                    overlap_summary: ForwardTimeOverlapSummary {
                        previously_phenotyped_genotypes: previously_phenotyped_grm,
                        unphenotyped_candidate_genotypes: unphenotyped_grm,
                        evaluated_previously_phenotyped: 0,
                        evaluated_unphenotyped_candidates: 0,
                    },
                    metrics: None,
                    previously_phenotyped_metrics: None,
                    unphenotyped_candidate_metrics: None,
                };
                windows.push(wr);
                total_fail += 1;
                continue;
            }
        };

        // predictions for evaluated target genotypes
        let mut fold_preds: Vec<CvFoldPrediction> = Vec::new();
        let mut pooled_pred_vals: Vec<f64> = Vec::new();
        let mut pooled_obs_vals: Vec<f64> = Vec::new();
        let mut prev_pred_vals: Vec<f64> = Vec::new();
        let mut prev_obs_vals: Vec<f64> = Vec::new();
        let mut unph_pred_vals: Vec<f64> = Vec::new();
        let mut unph_obs_vals: Vec<f64> = Vec::new();
        let mut evaluated_prev = 0usize;
        let mut evaluated_unph = 0usize;

        for vg in &evaluated_genotypes {
            let gi = genotype_index[vg.as_str()];
            let pred_bv = fit.breeding_values[gi];
            let pev = fit.pev[gi];
            let rel = fit.reliability[gi];
            let acc = fit.accuracy[gi];

            // adjusted phenotype from target records of vg
            let recs = records_by_genotype.get(vg).cloned().unwrap_or_default();
            let target_recs: Vec<usize> = recs
                .into_iter()
                .filter(|&ri| input.phenotype_cycle_ids[ri] == target_cycle_id)
                .collect();
            // if none, skip evaluation
            let cnt = target_recs.len();
            let mut sum = 0.0;
            for &ri in &target_recs {
                let y = input.phenotype_values[ri];
                let xrow = &input.fixed_effects[ri];
                let mut xb = 0.0;
                for j in 0..input.fixed_effect_labels.len() {
                    xb += xrow[j] * fit.fixed_effects[j];
                }
                sum += y - xb;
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

            if cnt > 0 {
                pooled_pred_vals.push(pred_bv);
                pooled_obs_vals.push(adj);
                all_pairs.push((pred_bv, adj));
                if is_prev_phenotyped(vg) {
                    prev_pred_vals.push(pred_bv);
                    prev_obs_vals.push(adj);
                    evaluated_prev += 1;
                } else {
                    unph_pred_vals.push(pred_bv);
                    unph_obs_vals.push(adj);
                    evaluated_unph += 1;
                }
            }
        }

        let metrics = compute_metrics(&pooled_pred_vals, &pooled_obs_vals);
        let prev_metrics = compute_metrics(&prev_pred_vals, &prev_obs_vals);
        let unph_metrics = compute_metrics(&unph_pred_vals, &unph_obs_vals);

        if let Some(m) = &metrics {
            window_pas.push(m.predictive_ability);
            window_slopes.push(m.calibration_slope);
            window_biases.push(m.bias);
            window_rmses.push(m.rmse);
            window_maes.push(m.mae);
        } else {
            window_pas.push(None);
            window_slopes.push(None);
            window_biases.push(None);
            window_rmses.push(None);
            window_maes.push(None);
        }

        let wr = ForwardTimeWindowResult {
            target_cycle: target_cycle_id.clone(),
            prediction_cutoff: cutoff,
            temporal_source: target_cycle_spec.temporal_source.clone(),
            status: "succeeded".into(),
            error: None,
            training_cycles: training_cycle_ids.clone(),
            historical_training_genotypes,
            historical_training_observations,
            future_prediction_genotypes: evaluated_genotypes.len(),
            future_candidate_genotypes: unphenotyped_grm,
            genomic_variance: Some(fit.genomic_variance),
            residual_variance: Some(fit.residual_variance),
            fixed_effects: Some(fit.fixed_effects.clone()),
            fixed_effect_labels: input.fixed_effect_labels.clone(),
            iterations: Some(fit.iterations),
            converged: Some(fit.converged),
            boundary: Some(fit.boundary),
            predictions: fold_preds,
            overlap_summary: ForwardTimeOverlapSummary {
                previously_phenotyped_genotypes: previously_phenotyped_grm,
                unphenotyped_candidate_genotypes: unphenotyped_grm,
                evaluated_previously_phenotyped: evaluated_prev,
                evaluated_unphenotyped_candidates: evaluated_unph,
            },
            metrics,
            previously_phenotyped_metrics: prev_metrics,
            unphenotyped_candidate_metrics: unph_metrics,
        };
        windows.push(wr);
        total_success += 1;
    }

    // pooled overall
    let pooled_preds: Vec<f64> = all_pairs.iter().map(|p| p.0).collect();
    let pooled_obs: Vec<f64> = all_pairs.iter().map(|p| p.1).collect();
    let pooled_metrics = compute_metrics(&pooled_preds, &pooled_obs);

    let result = ForwardTimeResult {
        result_schema_version: "1.0.0".into(),
        cycles: cycles_sorted.iter().map(|c| c.cycle_id.clone()).collect(),
        target_cycles: target_list.clone(),
        windows,
        successful_windows: total_success,
        failed_windows: total_fail,
        evaluated_windows: total_success + total_fail,
        pooled_metrics,
        mean_predictive_ability: mean_opt(&window_pas),
        std_predictive_ability: std_opt(&window_pas),
        mean_calibration_slope: mean_opt(&window_slopes),
        mean_bias: mean_opt(&window_biases),
        mean_rmse: mean_opt(&window_rmses),
        mean_mae: mean_opt(&window_maes),
    };
    Ok(result)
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

    fn base_input() -> ForwardTimeInput {
        // 3 cycles; genotypes g0,g1 in cycle0; g2 new in cycle1; etc.
        ForwardTimeInput {
            genotype_ids: vec!["g0".into(), "g1".into(), "g2".into(), "g3".into()],
            grm: from_rows(&[
                &[1.0, 0.2, 0.1, 0.05],
                &[0.2, 1.0, 0.3, 0.1],
                &[0.1, 0.3, 1.0, 0.2],
                &[0.05, 0.1, 0.2, 1.0],
            ]),
            phenotype_genotype_ids: vec![
                "g0".into(),
                "g0".into(),
                "g1".into(),
                "g1".into(),
                "g0".into(),
                "g2".into(),
                "g1".into(),
                "g3".into(),
            ],
            phenotype_values: vec![1.0, 1.5, 3.0, 3.5, 2.0, 2.2, 4.0, 4.2],
            fixed_effects: vec![vec![1.0]; 8],
            fixed_effect_labels: vec!["intercept".into()],
            phenotype_cycle_ids: vec![
                "C0".into(),
                "C0".into(),
                "C0".into(),
                "C0".into(),
                "C1".into(),
                "C1".into(),
                "C2".into(),
                "C2".into(),
            ],
            phenotype_availability: vec![10, 10, 10, 10, 20, 20, 30, 30],
            cycles: vec![
                ForwardTimeCycle {
                    cycle_id: "C0".into(),
                    prediction_cutoff: 15,
                    temporal_source: "test".into(),
                },
                ForwardTimeCycle {
                    cycle_id: "C1".into(),
                    prediction_cutoff: 25,
                    temporal_source: "test".into(),
                },
                ForwardTimeCycle {
                    cycle_id: "C2".into(),
                    prediction_cutoff: 35,
                    temporal_source: "test".into(),
                },
            ],
            target_cycles: None,
            grm_availability_cutoff: None,
            grm_temporal_source: None,
            config: None,
            params: GblupParams::default(),
        }
    }

    #[test]
    fn rolling_origin_runs() {
        let input = base_input();
        let res = run_forward_time(input).unwrap();
        // targets C1, C2
        assert_eq!(res.target_cycles, vec!["C1".to_string(), "C2".to_string()]);
        assert_eq!(res.successful_windows, 2);
        assert!(res.windows[0].metrics.is_some());
    }

    #[test]
    fn leakage_invariance() {
        let input = base_input();
        let r1 = run_forward_time(input.clone()).unwrap();
        let mut input2 = input.clone();
        // change future C2 phenotypes
        for (i, cid) in input.phenotype_cycle_ids.iter().enumerate() {
            if cid == "C2" {
                input2.phenotype_values[i] += 100.0;
            }
        }
        let r2 = run_forward_time(input2).unwrap();
        // C1 window should be identical
        let a = r1.windows.iter().find(|w| w.target_cycle == "C1").unwrap();
        let b = r2.windows.iter().find(|w| w.target_cycle == "C1").unwrap();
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
        // C2 metrics may change
        let c1 = r1.windows.iter().find(|w| w.target_cycle == "C2").unwrap();
        let c2 = r2.windows.iter().find(|w| w.target_cycle == "C2").unwrap();
        // model estimates for C2 use training before C2, which includes C1; changing C2 phenotypes doesn't affect C2 training, so estimates identical too
        assert!((c1.genomic_variance.unwrap() - c2.genomic_variance.unwrap()).abs() < 1e-12);
        // adjusted phenotypes change
        assert_ne!(
            c1.predictions[0].adjusted_phenotype,
            c2.predictions[0].adjusted_phenotype
        );
    }

    #[test]
    fn future_records_excluded_by_availability() {
        let mut input = base_input();
        // mark a C0 record as available after cutoff (should be excluded from C1 training)
        input.phenotype_availability[0] = 100;
        let res = run_forward_time(input).unwrap();
        let w = res.windows.iter().find(|w| w.target_cycle == "C1").unwrap();
        // training observations should be 7 (8-1)
        assert_eq!(w.historical_training_observations, 3);
    }

    #[test]
    fn invalid_chronology_fails() {
        let mut input = base_input();
        input.cycles[1].prediction_cutoff = 5; // not increasing
        assert!(run_forward_time(input).is_err());
    }

    #[test]
    fn unknown_cycle_fails() {
        let mut input = base_input();
        input.phenotype_cycle_ids[0] = "ZZ".into();
        assert!(run_forward_time(input).is_err());
    }

    #[test]
    fn row_order_invariance() {
        let input = base_input();
        let mut input2 = input.clone();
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
        input2.phenotype_cycle_ids = idx
            .iter()
            .map(|i| input.phenotype_cycle_ids[*i].clone())
            .collect();
        input2.phenotype_availability = idx
            .iter()
            .map(|i| input.phenotype_availability[*i])
            .collect();
        let r1 = run_forward_time(input).unwrap();
        let r2 = run_forward_time(input2).unwrap();
        assert_eq!(r1.successful_windows, r2.successful_windows);
        let a = r1.windows[0]
            .metrics
            .as_ref()
            .unwrap()
            .predictive_ability
            .unwrap();
        let b = r2.windows[0]
            .metrics
            .as_ref()
            .unwrap()
            .predictive_ability
            .unwrap();
        assert!((a - b).abs() < 1e-9);
    }

    #[test]
    fn reproducible() {
        let input = base_input();
        let r1 = run_forward_time(input.clone()).unwrap();
        let r2 = run_forward_time(input).unwrap();
        assert_eq!(r1.mean_predictive_ability, r2.mean_predictive_ability);
    }

    #[test]
    fn grm_availability_after_cutoff_rejected() {
        let mut input = base_input();
        input.grm_availability_cutoff = Some(100);
        assert!(run_forward_time(input).is_err());
    }
}
