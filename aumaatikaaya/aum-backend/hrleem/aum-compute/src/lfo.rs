//! Family-aware Leave-Family-Out (LFO) validation for single-trait GBLUP.
//!
//! This module reuses the existing GBLUP kernel. Each held-out family is
//! excluded from phenotypic training; fixed effects and variance components
//! are re-estimated from training phenotypes only. Family identity is supplied
//! explicitly by the caller and is never inferred from genomic similarity.

#![allow(missing_docs)]

use crate::cross_validation::{CvFoldPrediction, CvMetrics, compute_metrics};
use crate::gblup::{GblupInput, GblupParams, run_gblup};
use crate::pca_svd::Matrix;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet, HashMap};

#[derive(Clone, Debug, Serialize, Deserialize, Default)]
pub struct LfoConfig {
    pub min_family_size: usize,
}

impl LfoConfig {
    pub fn normalized(&self) -> Self {
        Self {
            min_family_size: if self.min_family_size == 0 {
                1
            } else {
                self.min_family_size
            },
        }
    }
}

#[derive(Clone, Debug)]
pub struct LfoInput {
    pub genotype_ids: Vec<String>,
    pub grm: Matrix,
    pub phenotype_genotype_ids: Vec<String>,
    pub phenotype_values: Vec<f64>,
    pub fixed_effects: Vec<Vec<f64>>,
    pub fixed_effect_labels: Vec<String>,
    pub genotype_family_ids: Vec<String>,
    pub family_assignment_source: String,
    pub sire_ids: Option<Vec<Option<String>>>,
    pub dam_ids: Option<Vec<Option<String>>>,
    pub min_family_size: usize,
    pub config: Option<LfoConfig>,
    pub params: GblupParams,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct LfoRelationshipContext {
    pub validation_genotypes: usize,
    pub training_genotypes: usize,
    pub training_to_validation_grm_mean: Option<f64>,
    pub training_to_validation_grm_min: Option<f64>,
    pub training_to_validation_grm_max: Option<f64>,
    pub pedigree_parents_provided: bool,
    pub shared_sire_training_families: Vec<String>,
    pub shared_dam_training_families: Vec<String>,
    pub full_sib_training_families: Vec<String>,
    pub half_sib_training_families: Vec<String>,
    pub no_shared_known_parent_training_families: Vec<String>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct LfoFoldResult {
    pub family_id: String,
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
    pub relationship_context: LfoRelationshipContext,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct LfoResult {
    pub family_assignment_source: String,
    pub result_schema_version: String,
    pub min_family_size: usize,
    pub folds: Vec<LfoFoldResult>,
    pub successful_families: usize,
    pub failed_families: usize,
    pub evaluated_families: usize,
    pub evaluated_genotypes: usize,
    pub pooled_metrics: Option<CvMetrics>,
    pub equal_family_weighted_metrics: Option<CvMetrics>,
    pub mean_predictive_ability: Option<f64>,
    pub std_predictive_ability: Option<f64>,
    pub predictive_ability: Option<f64>,
    pub calibration_slope: Option<f64>,
    pub bias: Option<f64>,
    pub rmse: Option<f64>,
    pub mae: Option<f64>,
}

fn min_family_size(input: &LfoInput) -> usize {
    let cfg = input
        .config
        .as_ref()
        .map(|c| c.normalized().min_family_size)
        .unwrap_or(0);
    if cfg > 0 {
        cfg
    } else if input.min_family_size == 0 {
        1
    } else {
        input.min_family_size
    }
}

fn validate(input: &LfoInput) -> Result<(), String> {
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
    if input.phenotype_values.iter().any(|v| !v.is_finite()) {
        return Err("phenotype values must be finite".into());
    }
    if input.fixed_effects.iter().flatten().any(|v| !v.is_finite()) {
        return Err("fixed effects must be finite".into());
    }
    if input.grm.as_slice().iter().any(|v| !v.is_finite()) {
        return Err("GRM must be finite".into());
    }
    if input.genotype_family_ids.len() != q {
        return Err("genotype_family_ids must align with genotype_ids".into());
    }
    for fid in &input.genotype_family_ids {
        if fid.trim().is_empty() || fid.trim() != fid {
            return Err("family identifiers must be non-empty and trimmed".into());
        }
    }
    if input.family_assignment_source.trim().is_empty() {
        return Err("family_assignment_source must be non-empty".into());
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
    if let Some(sires) = &input.sire_ids
        && sires.len() != q
    {
        return Err("sire_ids must align with genotype_ids".into());
    }
    if let Some(dams) = &input.dam_ids
        && dams.len() != q
    {
        return Err("dam_ids must align with genotype_ids".into());
    }
    if input.sire_ids.is_some() != input.dam_ids.is_some() {
        return Err("sire_ids and dam_ids must both be provided or both omitted".into());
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
    if min_family_size(input) == 0 {
        return Err("min_family_size must be positive".into());
    }
    Ok(())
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

pub fn run_lfo(input: LfoInput) -> Result<LfoResult, String> {
    validate(&input)?;
    let q = input.genotype_ids.len();
    let genotype_index: HashMap<&str, usize> = input
        .genotype_ids
        .iter()
        .enumerate()
        .map(|(i, id)| (id.as_str(), i))
        .collect();

    // map genotype -> family
    let genotype_family: HashMap<String, String> = input
        .genotype_ids
        .iter()
        .enumerate()
        .map(|(i, id)| (id.clone(), input.genotype_family_ids[i].clone()))
        .collect();

    // phenotyped genotypes per family
    let mut records_by_genotype: HashMap<String, Vec<usize>> = HashMap::new();
    for (i, gid) in input.phenotype_genotype_ids.iter().enumerate() {
        records_by_genotype.entry(gid.clone()).or_default().push(i);
    }

    let mut families_of_phenotyped: BTreeSet<String> = BTreeSet::new();
    for gid in input.phenotype_genotype_ids.iter() {
        if let Some(f) = genotype_family.get(gid) {
            families_of_phenotyped.insert(f.clone());
        }
    }

    // eligible families: distinct phenotyped genotypes count >= min size
    let min_size = min_family_size(&input);
    let mut eligible_families: Vec<String> = Vec::new();
    for fam in &families_of_phenotyped {
        let distinct: BTreeSet<String> = input
            .phenotype_genotype_ids
            .iter()
            .filter(|g| genotype_family.get(*g) == Some(fam))
            .cloned()
            .collect();
        if distinct.len() >= min_size {
            eligible_families.push(fam.clone());
        }
    }
    eligible_families.sort();
    if eligible_families.len() < 2 {
        return Err("at least two eligible families are required".into());
    }

    // family -> genotypes (all scored members)
    let mut family_genotypes: BTreeMap<String, Vec<String>> = BTreeMap::new();
    for (i, gid) in input.genotype_ids.iter().enumerate() {
        family_genotypes
            .entry(input.genotype_family_ids[i].clone())
            .or_default()
            .push(gid.clone());
    }
    // sort genotype lists for determinism
    for v in family_genotypes.values_mut() {
        v.sort();
    }

    // parent info per genotype
    let sire_of: Option<Vec<Option<String>>> = input.sire_ids.clone();
    let dam_of: Option<Vec<Option<String>>> = input.dam_ids.clone();

    // family -> set of sires/dams (authoritative if provided)
    let family_sires = |fam: &str| -> BTreeSet<String> {
        let mut out = BTreeSet::new();
        if let Some(sires) = &sire_of {
            for gid in family_genotypes.get(fam).cloned().unwrap_or_default() {
                let gi = genotype_index[gid.as_str()];
                if let Some(s) = &sires[gi] {
                    out.insert(s.clone());
                }
            }
        }
        out
    };
    let family_dams = |fam: &str| -> BTreeSet<String> {
        let mut out = BTreeSet::new();
        if let Some(dams) = &dam_of {
            for gid in family_genotypes.get(fam).cloned().unwrap_or_default() {
                let gi = genotype_index[gid.as_str()];
                if let Some(d) = &dams[gi] {
                    out.insert(d.clone());
                }
            }
        }
        out
    };

    let parents_provided = sire_of.is_some();

    let mut folds: Vec<LfoFoldResult> = Vec::new();
    let mut total_success = 0usize;
    let mut total_fail = 0usize;
    let mut all_holdout_pairs: Vec<(f64, f64)> = Vec::new(); // pred, obs adjusted
    let mut family_pa_values: Vec<Option<f64>> = Vec::new();
    let mut family_slope_values: Vec<Option<f64>> = Vec::new();
    let mut family_bias_values: Vec<Option<f64>> = Vec::new();
    let mut family_rmse_values: Vec<Option<f64>> = Vec::new();
    let mut family_mae_values: Vec<Option<f64>> = Vec::new();
    let mut total_evaluated_genotypes = 0usize;

    for fam in &eligible_families {
        let val_genotypes = family_genotypes.get(fam).cloned().unwrap_or_default();

        // training records: all records whose genotype family != fam
        let mut train_indices: Vec<usize> = Vec::new();
        for (i, gid) in input.phenotype_genotype_ids.iter().enumerate() {
            let f = genotype_family.get(gid).cloned().unwrap_or_default();
            if f != *fam {
                train_indices.push(i);
            }
        }
        let training_obs = train_indices.len();
        let validation_obs: usize = input
            .phenotype_genotype_ids
            .iter()
            .filter(|g| genotype_family.get(*g) == Some(fam))
            .count();

        // build matrices
        let mut y_train = Vec::with_capacity(training_obs);
        let mut x_train_rows = Vec::with_capacity(training_obs);
        let mut z_train_rows = Vec::with_capacity(training_obs);
        let mut train_build_err: Option<String> = None;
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
            Ok(m) => Some(m),
            Err(e) => {
                train_build_err = Some(e);
                None
            }
        };
        let z_train = if train_build_err.is_none() {
            match matrix_from_rows(z_train_rows.clone()) {
                Ok(m) => Some(m),
                Err(e) => {
                    train_build_err = Some(e);
                    None
                }
            }
        } else {
            None
        };

        // relationship context
        let training_genotypes_set: BTreeSet<String> = input
            .phenotype_genotype_ids
            .iter()
            .filter(|g| genotype_family.get(*g).map(|f| f != fam).unwrap_or(true))
            .cloned()
            .collect();
        let training_genotypes_count = training_genotypes_set.len();

        // GRM summary between val and training genotypes
        let mut vals: Vec<f64> = Vec::new();
        for vg in &val_genotypes {
            let vi = genotype_index[vg.as_str()];
            for tg in &training_genotypes_set {
                let ti = genotype_index[tg.as_str()];
                vals.push(input.grm[(vi, ti)]);
            }
        }
        let (gmean, gmin, gmax) = if vals.is_empty() {
            (None, None, None)
        } else {
            let m = vals.iter().sum::<f64>() / vals.len() as f64;
            let mn = vals.iter().cloned().fold(f64::INFINITY, f64::min);
            let mx = vals.iter().cloned().fold(f64::NEG_INFINITY, f64::max);
            (Some(m), Some(mn), Some(mx))
        };

        // parent-based classification
        let val_sires = family_sires(fam);
        let val_dams = family_dams(fam);
        let mut shared_sire: Vec<String> = Vec::new();
        let mut shared_dam: Vec<String> = Vec::new();
        let mut full_sib: Vec<String> = Vec::new();
        let mut half_sib: Vec<String> = Vec::new();
        let mut no_shared: Vec<String> = Vec::new();
        if parents_provided {
            for other in &eligible_families {
                if other == fam {
                    continue;
                }
                let o_sires = family_sires(other);
                let o_dams = family_dams(other);
                let share_sire = !val_sires.is_empty()
                    && !o_sires.is_empty()
                    && !val_sires.is_disjoint(&o_sires);
                let share_dam =
                    !val_dams.is_empty() && !o_dams.is_empty() && !val_dams.is_disjoint(&o_dams);
                if share_sire {
                    shared_sire.push(other.clone());
                }
                if share_dam {
                    shared_dam.push(other.clone());
                }
                if share_sire && share_dam {
                    full_sib.push(other.clone());
                } else if share_sire || share_dam {
                    half_sib.push(other.clone());
                } else {
                    no_shared.push(other.clone());
                }
            }
            shared_sire.sort();
            shared_dam.sort();
            full_sib.sort();
            half_sib.sort();
            no_shared.sort();
        }

        let rel_ctx = LfoRelationshipContext {
            validation_genotypes: val_genotypes.len(),
            training_genotypes: training_genotypes_count,
            training_to_validation_grm_mean: gmean,
            training_to_validation_grm_min: gmin,
            training_to_validation_grm_max: gmax,
            pedigree_parents_provided: parents_provided,
            shared_sire_training_families: shared_sire,
            shared_dam_training_families: shared_dam,
            full_sib_training_families: full_sib,
            half_sib_training_families: half_sib,
            no_shared_known_parent_training_families: no_shared,
        };

        // if build error, record failed fold
        if let Some(e) = train_build_err {
            let fr = LfoFoldResult {
                family_id: fam.clone(),
                status: "failed".into(),
                error: Some(e),
                training_genotypes: 0,
                validation_genotypes: val_genotypes.clone(),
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
                relationship_context: rel_ctx,
            };
            folds.push(fr);
            total_fail += 1;
            family_pa_values.push(None);
            family_slope_values.push(None);
            family_bias_values.push(None);
            family_rmse_values.push(None);
            family_mae_values.push(None);
            continue;
        }
        let x_train = x_train.unwrap();
        let z_train = z_train.unwrap();

        let gblup_input = GblupInput {
            genotype_ids: input.genotype_ids.clone(),
            grm: input.grm.clone(),
            y: y_train.clone(),
            x: x_train,
            fixed_effect_labels: input.fixed_effect_labels.clone(),
            z: z_train,
            params: input.params.clone(),
        };
        let fit = match run_gblup(gblup_input) {
            Ok(r) => r,
            Err(e) => {
                let fr = LfoFoldResult {
                    family_id: fam.clone(),
                    status: "failed".into(),
                    error: Some(e.to_string()),
                    training_genotypes: training_genotypes_count,
                    validation_genotypes: val_genotypes.clone(),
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
                    relationship_context: rel_ctx,
                };
                folds.push(fr);
                total_fail += 1;
                family_pa_values.push(None);
                family_slope_values.push(None);
                family_bias_values.push(None);
                family_rmse_values.push(None);
                family_mae_values.push(None);
                continue;
            }
        };

        // predictions for validation genotypes
        let mut fold_preds: Vec<CvFoldPrediction> = Vec::new();
        let mut fold_pred_vals: Vec<f64> = Vec::new();
        let mut fold_obs_vals: Vec<f64> = Vec::new();
        for vg in &val_genotypes {
            let gi = genotype_index[vg.as_str()];
            let pred_bv = fit.breeding_values[gi];
            let pev = fit.pev[gi];
            let rel = fit.reliability[gi];
            let acc = fit.accuracy[gi];
            let recs = records_by_genotype.get(vg).cloned().unwrap_or_default();
            let mut sum = 0.0;
            let mut cnt = 0usize;
            for &ri in &recs {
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
            if cnt > 0 {
                fold_pred_vals.push(pred_bv);
                fold_obs_vals.push(adj);
                all_holdout_pairs.push((pred_bv, adj));
                total_evaluated_genotypes += 1;
            }
        }

        let metrics = compute_metrics(&fold_pred_vals, &fold_obs_vals);
        if let Some(m) = &metrics {
            family_pa_values.push(m.predictive_ability);
            family_slope_values.push(m.calibration_slope);
            family_bias_values.push(m.bias);
            family_rmse_values.push(m.rmse);
            family_mae_values.push(m.mae);
        } else {
            family_pa_values.push(None);
            family_slope_values.push(None);
            family_bias_values.push(None);
            family_rmse_values.push(None);
            family_mae_values.push(None);
        }

        let training_genotypes = training_genotypes_count;
        let fr = LfoFoldResult {
            family_id: fam.clone(),
            status: "succeeded".into(),
            error: None,
            training_genotypes,
            validation_genotypes: val_genotypes.clone(),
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
            relationship_context: rel_ctx,
        };
        folds.push(fr);
        total_success += 1;
    }

    // pooled metrics
    let pooled_preds: Vec<f64> = all_holdout_pairs.iter().map(|p| p.0).collect();
    let pooled_obs: Vec<f64> = all_holdout_pairs.iter().map(|p| p.1).collect();
    let pooled_metrics = compute_metrics(&pooled_preds, &pooled_obs);

    // equal-family-weighted metrics: average per-family metric scalars
    let eq_pa = mean_opt(&family_pa_values);
    let eq_slope = mean_opt(&family_slope_values);
    let eq_bias = mean_opt(&family_bias_values);
    let eq_rmse = mean_opt(&family_rmse_values);
    let eq_mae = mean_opt(&family_mae_values);
    let eq_metrics = Some(CvMetrics {
        predictive_ability: eq_pa,
        calibration_slope: eq_slope,
        calibration_intercept: None,
        bias: eq_bias,
        rmse: eq_rmse,
        mae: eq_mae,
        evaluated_genotypes: total_evaluated_genotypes,
    });
    // if no successful families, set None
    let eq_metrics = if total_success == 0 { None } else { eq_metrics };

    let rep_pas: Vec<Option<f64>> = family_pa_values.clone();
    let agg_pa = mean_opt(&rep_pas);
    let agg_std = std_opt(&rep_pas);

    let result = LfoResult {
        family_assignment_source: input.family_assignment_source.clone(),
        result_schema_version: "1.0.0".into(),
        min_family_size: min_size,
        folds,
        successful_families: total_success,
        failed_families: total_fail,
        evaluated_families: total_success + total_fail,
        evaluated_genotypes: total_evaluated_genotypes,
        pooled_metrics: pooled_metrics.clone(),
        equal_family_weighted_metrics: eq_metrics,
        mean_predictive_ability: agg_pa,
        std_predictive_ability: agg_std,
        predictive_ability: pooled_metrics.as_ref().and_then(|m| m.predictive_ability),
        calibration_slope: pooled_metrics.as_ref().and_then(|m| m.calibration_slope),
        bias: pooled_metrics.as_ref().and_then(|m| m.bias),
        rmse: pooled_metrics.as_ref().and_then(|m| m.rmse),
        mae: pooled_metrics.as_ref().and_then(|m| m.mae),
    };
    Ok(result)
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

    fn base_input() -> LfoInput {
        LfoInput {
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
                "g2".into(),
                "g2".into(),
                "g3".into(),
            ],
            phenotype_values: vec![1.0, 1.5, 3.0, 3.5, 2.0, 2.2, 4.0],
            fixed_effects: vec![
                vec![1.0],
                vec![1.0],
                vec![1.0],
                vec![1.0],
                vec![1.0],
                vec![1.0],
                vec![1.0],
            ],
            fixed_effect_labels: vec!["intercept".into()],
            genotype_family_ids: vec!["FamA".into(), "FamA".into(), "FamB".into(), "FamB".into()],
            family_assignment_source: "test".into(),
            sire_ids: None,
            dam_ids: None,
            min_family_size: 1,
            config: None,
            params: GblupParams::default(),
        }
    }

    #[test]
    fn basic_runs() {
        let input = base_input();
        let res = run_lfo(input).unwrap();
        assert_eq!(res.successful_families, 2);
        assert!(res.pooled_metrics.is_some());
    }

    #[test]
    fn leakage_invariance() {
        let input = base_input();
        let r1 = run_lfo(input.clone()).unwrap();
        let mut input2 = input.clone();
        for (i, gid) in input.phenotype_genotype_ids.iter().enumerate() {
            let gi = input.genotype_ids.iter().position(|g| g == gid).unwrap();
            if input.genotype_family_ids[gi] == "FamA" {
                input2.phenotype_values[i] += 100.0;
            }
        }
        let r2 = run_lfo(input2).unwrap();
        let a = r1.folds.iter().find(|f| f.family_id == "FamA").unwrap();
        let b = r2.folds.iter().find(|f| f.family_id == "FamA").unwrap();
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
    }

    #[test]
    fn reproducible() {
        let input = base_input();
        let r1 = run_lfo(input.clone()).unwrap();
        let r2 = run_lfo(input).unwrap();
        assert_eq!(r1.mean_predictive_ability, r2.mean_predictive_ability);
    }

    #[test]
    fn missing_family_assignment_rejected() {
        let mut input = base_input();
        input.genotype_family_ids = vec!["FamA".into(), "FamB".into()];
        assert!(run_lfo(input).is_err());
    }

    #[test]
    fn insufficient_families_rejected() {
        let mut input = base_input();
        input.genotype_family_ids = vec!["FamA".into(), "FamA".into(), "FamA".into()];
        assert!(run_lfo(input).is_err());
    }

    #[test]
    fn parent_context() {
        let input = LfoInput {
            genotype_ids: vec!["g0".into(), "g1".into(), "g2".into()],
            grm: from_rows(&[&[1.0, 0.2, 0.1], &[0.2, 1.0, 0.3], &[0.1, 0.3, 1.0]]),
            phenotype_genotype_ids: vec!["g0".into(), "g1".into(), "g2".into()],
            phenotype_values: vec![1.0, 2.0, 3.0],
            fixed_effects: vec![vec![1.0], vec![1.0], vec![1.0]],
            fixed_effect_labels: vec!["intercept".into()],
            genotype_family_ids: vec!["FamA".into(), "FamB".into(), "FamC".into()],
            family_assignment_source: "test".into(),
            sire_ids: Some(vec![
                Some("s1".into()),
                Some("s1".into()),
                Some("s2".into()),
            ]),
            dam_ids: Some(vec![
                Some("d1".into()),
                Some("d2".into()),
                Some("d3".into()),
            ]),
            min_family_size: 1,
            config: None,
            params: GblupParams::default(),
        };
        let res = run_lfo(input).unwrap();
        let fam_b = res.folds.iter().find(|f| f.family_id == "FamB").unwrap();
        assert!(fam_b.relationship_context.pedigree_parents_provided);
        assert!(
            fam_b
                .relationship_context
                .shared_sire_training_families
                .contains(&"FamA".to_string())
        );
    }
}
