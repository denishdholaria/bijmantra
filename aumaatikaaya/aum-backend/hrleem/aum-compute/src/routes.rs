#![allow(missing_docs)]
use crate::pca_svd::Matrix;
use axum::routing::post;
use axum::{Json, Router};
use serde::{Deserialize, Serialize};
use serde_json;

#[derive(Deserialize)]
pub struct MeanRequest {
    pub values: Vec<f64>,
}

#[derive(Serialize)]
pub struct MeanResponse {
    pub mean: f64,
    pub count: usize,
}

#[derive(Clone)]
pub struct AppState;

pub fn routes(_state: AppState) -> Router {
    Router::new()
        .route("/compute/mean", post(mean))
        .route("/compute/sandbox-status", post(sandbox_status))
        .route("/compute/ld", post(ld))
        .route("/compute/population", post(population))
        // GBLUP is exposed through the tenant-owned scientific run API in aum-genx.
        .route("/compute/mixed-model", post(mixed_model))
        .route("/compute/stability/ammi", post(stability_ammi))
        .route("/compute/selection-index", post(selection_index))
        .route("/compute/trial-design", post(trial_design))
        .route("/compute/trial-network", post(trial_network))
}

async fn sandbox_status() -> Json<serde_json::Value> {
    let runner = aum_sandbox::SandboxRunner::default();
    match runner.run("echo", &["sandbox-ready"]).await {
        Ok(result) => Json(serde_json::json!({
            "status": if result.timed_out { "timeout" } else { "ok" },
            "stdout": result.stdout.trim(),
            "exit_code": result.exit_code,
        })),
        Err(error) => Json(serde_json::json!({ "status": "error", "error": error.to_string() })),
    }
}

async fn mean(Json(req): Json<MeanRequest>) -> Json<MeanResponse> {
    let count = req.values.len();
    let mean = if count == 0 {
        0.0
    } else {
        req.values.iter().sum::<f64>() / count as f64
    };
    Json(MeanResponse { mean, count })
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

fn matrix_to_rows(m: &Matrix) -> Vec<Vec<f64>> {
    (0..m.rows())
        .map(|i| (0..m.cols()).map(|j| m[(i, j)]).collect())
        .collect()
}

// --- LD ---
#[derive(Deserialize)]
struct LdRequest {
    a: Vec<f64>,
    b: Vec<f64>,
}
#[derive(Serialize)]
struct LdResponse {
    r2: Option<f64>,
}
async fn ld(Json(req): Json<LdRequest>) -> Result<Json<LdResponse>, axum::http::StatusCode> {
    let r2 = crate::ld_analysis::compute_r2(&req.a, &req.b)
        .map_err(|_| axum::http::StatusCode::BAD_REQUEST)?;
    Ok(Json(LdResponse { r2 }))
}

// --- Mixed model ---
#[derive(Deserialize)]
struct MixedModelRequest {
    y: Vec<f64>,
    x: Vec<Vec<f64>>,
    z: Vec<Vec<f64>>,
    a: Vec<Vec<f64>>,
    var_a: Option<f64>,
    var_e: Option<f64>,
    tol: Option<f64>,
    max_iter: Option<usize>,
}
#[derive(Serialize)]
struct MixedModelResponse {
    var_a: f64,
    var_e: f64,
    iterations: usize,
}
async fn mixed_model(
    Json(req): Json<MixedModelRequest>,
) -> Result<Json<MixedModelResponse>, axum::http::StatusCode> {
    let x = matrix_from_rows(req.x).map_err(|_| axum::http::StatusCode::BAD_REQUEST)?;
    let z = matrix_from_rows(req.z).map_err(|_| axum::http::StatusCode::BAD_REQUEST)?;
    let a = matrix_from_rows(req.a).map_err(|_| axum::http::StatusCode::BAD_REQUEST)?;
    let mut va = req.var_a.unwrap_or(1.0);
    let mut ve = req.var_e.unwrap_or(1.0);
    let tol = req.tol.unwrap_or(1e-8);
    let max_iter = req.max_iter.unwrap_or(100);
    let iters = crate::reml_engine::estimate_variance_components(
        &req.y, &x, &z, &a, &mut va, &mut ve, tol, max_iter,
    )
    .map_err(|_| axum::http::StatusCode::BAD_REQUEST)?;
    Ok(Json(MixedModelResponse {
        var_a: va,
        var_e: ve,
        iterations: iters,
    }))
}

// --- Stability AMMI ---
#[derive(Deserialize)]
struct AmmiRequest {
    y: Vec<Vec<f64>>,
    k: usize,
}
#[derive(Serialize)]
struct AmmiResponse {
    grand_mean: f64,
    g_effects: Vec<f64>,
    e_effects: Vec<f64>,
    g_scores: Vec<Vec<f64>>,
    e_scores: Vec<Vec<f64>>,
    eigenvalues: Vec<f64>,
}
async fn stability_ammi(
    Json(req): Json<AmmiRequest>,
) -> Result<Json<AmmiResponse>, axum::http::StatusCode> {
    let m = matrix_from_rows(req.y).map_err(|_| axum::http::StatusCode::BAD_REQUEST)?;
    let res = crate::gxe_analysis::ammi_analysis(&m, req.k)
        .map_err(|_| axum::http::StatusCode::BAD_REQUEST)?;
    Ok(Json(AmmiResponse {
        grand_mean: res.grand_mean,
        g_effects: res.g_effects,
        e_effects: res.e_effects,
        g_scores: matrix_to_rows(&res.g_scores),
        e_scores: matrix_to_rows(&res.e_scores),
        eigenvalues: res.eigenvalues,
    }))
}

// --- Selection index ---
#[derive(Deserialize)]
struct SelectionIndexRequest {
    p: Vec<Vec<f64>>,
    g: Vec<Vec<f64>>,
    a: Vec<f64>,
    method: Option<String>,
    desired_gains: Option<Vec<f64>>,
}
#[derive(Serialize)]
struct SelectionIndexResponse {
    coefficients: Vec<f64>,
}
async fn selection_index(
    Json(req): Json<SelectionIndexRequest>,
) -> Result<Json<SelectionIndexResponse>, axum::http::StatusCode> {
    let p = matrix_from_rows(req.p).map_err(|_| axum::http::StatusCode::BAD_REQUEST)?;
    let g = matrix_from_rows(req.g).map_err(|_| axum::http::StatusCode::BAD_REQUEST)?;
    let coeffs = match req.method.as_deref().unwrap_or("smith-hazel") {
        "desired-gains" => {
            let dg = req
                .desired_gains
                .ok_or(axum::http::StatusCode::BAD_REQUEST)?;
            crate::selection_index::desired_gains_index(&p, &g, &dg)
        }
        _ => crate::selection_index::smith_hazel_index(&p, &g, &req.a),
    }
    .map_err(|_| axum::http::StatusCode::BAD_REQUEST)?;
    Ok(Json(SelectionIndexResponse {
        coefficients: coeffs,
    }))
}

// --- Trial design ---
#[derive(Deserialize)]
struct TrialDesignRequest {
    treatments: usize,
    reps: usize,
    #[allow(dead_code)]
    design: Option<String>,
}
#[derive(Serialize)]
struct TrialDesignResponse {
    layout: Vec<Vec<usize>>,
}
async fn trial_design(
    Json(req): Json<TrialDesignRequest>,
) -> Result<Json<TrialDesignResponse>, axum::http::StatusCode> {
    if req.treatments == 0 || req.reps == 0 {
        return Err(axum::http::StatusCode::BAD_REQUEST);
    }
    let mut layout = Vec::with_capacity(req.reps);
    for r in 0..req.reps {
        let mut row: Vec<usize> = (0..req.treatments).collect();
        // simple deterministic rotation
        row.rotate_left(r % req.treatments);
        layout.push(row);
    }
    Ok(Json(TrialDesignResponse { layout }))
}

// --- Trial network ---
#[derive(Deserialize)]
struct TrialNetworkRequest {
    trials: Vec<Vec<f64>>,
}
#[derive(Serialize)]
struct TrialNetworkResponse {
    trial_means: Vec<f64>,
    grand_mean: f64,
}
async fn trial_network(
    Json(req): Json<TrialNetworkRequest>,
) -> Result<Json<TrialNetworkResponse>, axum::http::StatusCode> {
    if req.trials.is_empty() {
        return Err(axum::http::StatusCode::BAD_REQUEST);
    }
    let mut trial_means = Vec::new();
    for t in &req.trials {
        if t.is_empty() {
            return Err(axum::http::StatusCode::BAD_REQUEST);
        }
        trial_means.push(t.iter().sum::<f64>() / t.len() as f64);
    }
    let grand_mean = trial_means.iter().sum::<f64>() / trial_means.len() as f64;
    Ok(Json(TrialNetworkResponse {
        trial_means,
        grand_mean,
    }))
}

// Exploratory in-session computation. No registration or saved-run claim.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct PopulationInput {
    dosages: Vec<Vec<i32>>,
    groups: Option<Vec<i32>>,
}
fn population_result(input: PopulationInput) -> Result<serde_json::Value, &'static str> {
    use crate::{
        diversity,
        pca_svd::{PcaCentering, PcaScaling, compute_pca},
    };
    let n = input.dosages.len();
    let markers = input.dosages.first().map_or(0, Vec::len);
    if !(3..=128).contains(&n)
        || !(2..=128).contains(&markers)
        || input
            .dosages
            .iter()
            .any(|r| r.len() != markers || r.iter().any(|x| !(0..=2).contains(x)))
    {
        return Err("Supply 3–128 samples and 2–128 complete diploid dosage columns (0, 1 or 2).");
    }
    let flat: Vec<_> = input.dosages.iter().flatten().copied().collect();
    let metrics = diversity::calculate_diversity(&flat, n, markers)?;
    let fst = input
        .groups
        .map(|labels| diversity::calculate_fst(&flat, &labels, n, markers).map(|result| result.fst))
        .transpose()?;
    let distances = diversity::genetic_distance(&flat, n, markers)?.distance_matrix;
    let matrix = matrix_from_rows(
        input
            .dosages
            .into_iter()
            .map(|row| row.into_iter().map(f64::from).collect())
            .collect(),
    )
    .map_err(|_| "Invalid dosage matrix")?;
    let variable = (0..markers)
        .filter(|&j| (1..n).any(|i| matrix[(i, j)] != matrix[(0, j)]))
        .count();
    let pca = if variable == 0 {
        None
    } else {
        let fit = compute_pca(&matrix, 2, PcaCentering::Centered, PcaScaling::Scaled)?;
        Some(serde_json::json!({"scores":matrix_to_rows(&fit.scores),"variance":fit.variance}))
    };
    Ok(serde_json::json!({"metrics":metrics,"fst":fst,"distances":distances,"pca":pca}))
}

async fn population(
    Json(input): Json<PopulationInput>,
) -> Result<Json<serde_json::Value>, (axum::http::StatusCode, &'static str)> {
    use axum::http::StatusCode;
    tokio::task::spawn_blocking(move || population_result(input))
        .await
        .map_err(|_| {
            (
                StatusCode::INTERNAL_SERVER_ERROR,
                "Population analysis failed",
            )
        })?
        .map(Json)
        .map_err(|message| (StatusCode::BAD_REQUEST, message))
}

#[cfg(test)]
mod population_tests {
    use super::*;
    #[test]
    fn only_observed_dosages_and_measured_statistics() {
        let result = population_result(PopulationInput {
            dosages: vec![vec![0, 0], vec![0, 2], vec![2, 0], vec![2, 2]],
            groups: Some(vec![0, 0, 1, 1]),
        })
        .unwrap();
        assert_eq!(result["metrics"]["expected_heterozygosity"], 0.5);
        assert_eq!(result["distances"][3], 1.0);
        assert_eq!(result["fst"], 0.5);
        assert_eq!(result["pca"]["scores"].as_array().unwrap().len(), 4);
        assert!(result.get("fis").is_none());
        for rows in [
            vec![vec![0, 0]; 3],
            vec![vec![0, 1], vec![1], vec![2, 2]],
            vec![vec![-1, 1]; 3],
            vec![vec![3, 1]; 3],
            vec![vec![0, 1]; 129],
        ] {
            assert!(
                population_result(PopulationInput {
                    dosages: rows,
                    groups: None
                })
                .is_err()
            );
        }
    }
}
