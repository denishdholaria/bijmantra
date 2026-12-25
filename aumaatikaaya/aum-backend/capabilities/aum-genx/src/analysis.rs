//! Tenant-owned synchronous scientific analysis lifecycle. The capability owns
//! run contracts, provenance, persistence boundary, and API behavior; numerical
//! kernels remain in `aum-compute`.

#![allow(missing_docs)]
use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::time::{SystemTime, UNIX_EPOCH};
use utoipa::ToSchema;

use async_trait::async_trait;
use aum_contracts::{ContractError, Result};
use aum_gateway::AuthenticatedUser;
use axum::extract::{DefaultBodyLimit, Path, State};
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use axum::{Json, Router};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use sha2::{Digest, Sha256};
use uuid::Uuid;

pub const GRM_METHOD_ID: &str = "bijmantra.genomics.grm.vanraden1";
pub const GRM_METHOD_VERSION: &str = "1.0.0";
pub const GBLUP_METHOD_ID: &str = "bijmantra.genomics.gblup.single_trait";
pub const GBLUP_METHOD_VERSION: &str = "1.0.0";
pub const GBLUP_CV_METHOD_ID: &str = "bijmantra.genomics.gblup.cv1";
pub const GBLUP_CV_METHOD_VERSION: &str = "1.0.0";
pub const GBLUP_LFO_METHOD_ID: &str = "bijmantra.genomics.gblup.lfo";
pub const GBLUP_LFO_METHOD_VERSION: &str = "1.0.0";
pub const GBLUP_FORWARD_TIME_METHOD_ID: &str = "bijmantra.genomics.gblup.forward_time";
pub const GBLUP_FORWARD_TIME_METHOD_VERSION: &str = "1.0.0";
pub const GBLUP_MULTI_ENV_METHOD_ID: &str = "bijmantra.genomics.gblup.multi_environment";
pub const GBLUP_MULTI_ENV_METHOD_VERSION: &str = "1.0.0";
const RUN_PERMISSION: &str = "compute:analysis:run";
const READ_PERMISSION: &str = "compute:analysis:read";

// Service bounds for synchronous dense computation, not scientific limits.
const MAX_INDIVIDUALS: usize = 200;
const MAX_MARKERS: usize = 50_000;
const MAX_DOSAGES: usize = 250_000;
const MAX_MULTIPLICATION_TERMS: usize = 50_000_000;

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq, ToSchema)]
#[serde(rename_all = "snake_case")]
#[non_exhaustive]
pub enum AnalysisRunStatus {
    Running,
    Succeeded,
    Failed,
}

impl AnalysisRunStatus {
    pub(crate) fn parse(value: &str) -> Result<Self> {
        match value {
            "running" => Ok(Self::Running),
            "succeeded" => Ok(Self::Succeeded),
            "failed" => Ok(Self::Failed),
            _ => Err(ContractError::Internal(
                "invalid persisted analysis status".into(),
            )),
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize, ToSchema)]
pub struct AnalysisRunEvent {
    pub id: Uuid,
    pub actor_subject: String,
    pub event_type: String,
    pub details: Value,
    pub created_at: i64,
}

#[derive(Clone, Debug, Serialize, Deserialize, ToSchema)]
pub struct AnalysisRun {
    pub id: Uuid,
    pub tenant_id: Uuid,
    pub actor_subject: String,
    pub method_id: String,
    pub method_version: String,
    pub implementation_version: String,
    /// SHA-256 over compact serde_json serialization of the submitted input.
    /// Legacy rows created before digest tracking may not have a digest.
    pub input_sha256: Option<String>,
    pub status: AnalysisRunStatus,
    pub input: Value,
    pub result: Option<Value>,
    pub error: Option<String>,
    pub submitted_at: i64,
    pub completed_at: Option<i64>,
    pub events: Vec<AnalysisRunEvent>,
}

#[async_trait]
pub trait AnalysisRunStore: Send + Sync {
    async fn submit(
        &self,
        tenant_id: Uuid,
        actor_subject: String,
        method_id: String,
        method_version: String,
        implementation_version: String,
        input: Value,
    ) -> Result<AnalysisRun>;
    async fn succeed(&self, tenant_id: Uuid, id: Uuid, result: Value) -> Result<AnalysisRun>;
    async fn fail(&self, tenant_id: Uuid, id: Uuid, error: String) -> Result<AnalysisRun>;
    async fn get(&self, tenant_id: Uuid, id: Uuid) -> Result<AnalysisRun>;
}

/// Explicitly non-production adapter for local/test composition.
#[derive(Clone, Default)]
pub struct InMemoryAnalysisRunStore {
    runs: Arc<Mutex<HashMap<Uuid, AnalysisRun>>>,
}

impl InMemoryAnalysisRunStore {
    pub fn new() -> Self {
        Self::default()
    }
}

#[async_trait]
impl AnalysisRunStore for InMemoryAnalysisRunStore {
    async fn submit(
        &self,
        tenant_id: Uuid,
        actor_subject: String,
        method_id: String,
        method_version: String,
        implementation_version: String,
        input: Value,
    ) -> Result<AnalysisRun> {
        let now = now_micros();
        let input_sha256 = hash_input(&input)?;
        let run = AnalysisRun {
            id: Uuid::now_v7(),
            tenant_id,
            actor_subject: actor_subject.clone(),
            method_id,
            method_version,
            implementation_version,
            input_sha256: Some(input_sha256.clone()),
            status: AnalysisRunStatus::Running,
            input,
            result: None,
            error: None,
            submitted_at: now,
            completed_at: None,
            events: vec![AnalysisRunEvent {
                id: Uuid::now_v7(),
                actor_subject,
                event_type: "submitted".into(),
                details: serde_json::json!({"input_sha256": input_sha256}),
                created_at: now,
            }],
        };
        self.runs.lock().unwrap().insert(run.id, run.clone());
        Ok(run)
    }

    async fn succeed(&self, tenant_id: Uuid, id: Uuid, result: Value) -> Result<AnalysisRun> {
        let mut runs = self.runs.lock().unwrap();
        let run = runs
            .get_mut(&id)
            .filter(|run| run.tenant_id == tenant_id)
            .ok_or(ContractError::NotFound)?;
        ensure_running(run)?;
        let now = now_micros();
        run.status = AnalysisRunStatus::Succeeded;
        run.result = Some(result);
        run.completed_at = Some(now);
        run.events.push(AnalysisRunEvent {
            id: Uuid::now_v7(),
            actor_subject: run.actor_subject.clone(),
            event_type: "succeeded".into(),
            details: serde_json::json!({"result_persisted": true}),
            created_at: now,
        });
        Ok(run.clone())
    }

    async fn fail(&self, tenant_id: Uuid, id: Uuid, error: String) -> Result<AnalysisRun> {
        let mut runs = self.runs.lock().unwrap();
        let run = runs
            .get_mut(&id)
            .filter(|run| run.tenant_id == tenant_id)
            .ok_or(ContractError::NotFound)?;
        ensure_running(run)?;
        let now = now_micros();
        run.status = AnalysisRunStatus::Failed;
        run.error = Some(error.clone());
        run.completed_at = Some(now);
        run.events.push(AnalysisRunEvent {
            id: Uuid::now_v7(),
            actor_subject: run.actor_subject.clone(),
            event_type: "failed".into(),
            details: serde_json::json!({"error": error}),
            created_at: now,
        });
        Ok(run.clone())
    }

    async fn get(&self, tenant_id: Uuid, id: Uuid) -> Result<AnalysisRun> {
        self.runs
            .lock()
            .unwrap()
            .get(&id)
            .filter(|run| run.tenant_id == tenant_id)
            .cloned()
            .ok_or(ContractError::NotFound)
    }
}

#[derive(Clone)]
struct ApiState {
    store: Arc<dyn AnalysisRunStore>,
}

pub fn routes(store: Arc<dyn AnalysisRunStore>) -> Router {
    Router::new()
        .route("/compute/grm", post(submit_grm))
        .route("/compute/gblup", post(submit_gblup))
        .route("/compute/gblup-cv", post(submit_gblup_cv))
        .route("/compute/gblup/cv", post(submit_gblup_cv))
        .route("/compute/cv1", post(submit_gblup_cv))
        .route("/compute/cross-validation", post(submit_gblup_cv))
        .route("/compute/gblup-lfo", post(submit_gblup_lfo))
        .route("/compute/gblup/lfo", post(submit_gblup_lfo))
        .route("/compute/lfo", post(submit_gblup_lfo))
        .route("/compute/leave-family-out", post(submit_gblup_lfo))
        .route(
            "/compute/gblup-forward-time",
            post(submit_gblup_forward_time),
        )
        .route(
            "/compute/gblup/forward-time",
            post(submit_gblup_forward_time),
        )
        .route("/compute/forward-time", post(submit_gblup_forward_time))
        .route(
            "/compute/gblup-multi-environment",
            post(submit_gblup_multi_environment),
        )
        .route(
            "/compute/gblup/multi-environment",
            post(submit_gblup_multi_environment),
        )
        .route("/compute/runs/{id}", get(get_run))
        .layer(DefaultBodyLimit::max(8 * 1024 * 1024))
        .with_state(ApiState { store })
}

#[derive(Clone, Debug, Serialize, Deserialize, ToSchema)]
pub struct GrmRequest {
    /// Individual-major allele dosages: rows are individuals, columns are markers.
    pub individual_ids: Vec<String>,
    pub marker_ids: Vec<String>,
    pub genotypes: Vec<Vec<f64>>,
}

#[derive(Clone, Debug, Serialize, Deserialize, ToSchema)]
pub struct GrmResult {
    /// Identity and ordering for the corresponding matrix axes.
    pub individual_ids: Vec<String>,
    pub marker_ids: Vec<String>,
    pub individual_count: usize,
    pub marker_count: usize,
    /// Rows and columns follow input individual order.
    pub matrix: Vec<Vec<f64>>,
}

#[utoipa::path(
    post,
    path = "/compute/grm",
    request_body = GrmRequest,
    responses(
        (status = 201, description = "Completed analysis run", body = AnalysisRun),
        (status = 400, description = "Invalid input"),
        (status = 403, description = "Missing tenant or permission"),
        (status = 422, description = "Scientific computation rejected input", body = ApiErrorBody)
    )
)]
async fn submit_grm(
    State(state): State<ApiState>,
    user: AuthenticatedUser,
    Json(request): Json<GrmRequest>,
) -> std::result::Result<(StatusCode, Json<AnalysisRun>), ApiError> {
    let tenant_id = authorized_tenant(&user, RUN_PERMISSION)?;
    let matrix = matrix_from_request(&request).map_err(ApiError::bad_request)?;
    let input = serde_json::to_value(&request)
        .map_err(|_| ApiError::internal("could not encode analysis input"))?;
    let implementation_version = format!("aum-compute/{}", aum_compute::VERSION);
    let run = state
        .store
        .submit(
            tenant_id,
            user.subject,
            GRM_METHOD_ID.into(),
            GRM_METHOD_VERSION.into(),
            implementation_version,
            input,
        )
        .await
        .map_err(ApiError::from_contract)?;
    let run_id = run.id;

    let computation =
        tokio::task::spawn_blocking(move || aum_compute::kinship::compute_grm_vanraden1(&matrix))
            .await;
    let computed = match computation {
        Ok(computed) => computed,
        Err(_) => {
            let message = "analysis worker failed".to_string();
            state
                .store
                .fail(tenant_id, run_id, message.clone())
                .await
                .map_err(ApiError::from_contract)?;
            return Err(ApiError::internal(message));
        }
    };

    match computed {
        Ok(matrix) => {
            let individual_count = matrix.rows();
            let marker_count = request.genotypes[0].len();
            let output = (0..individual_count)
                .map(|i| (0..individual_count).map(|j| matrix[(i, j)]).collect())
                .collect();
            let result = serde_json::to_value(GrmResult {
                individual_ids: request.individual_ids.clone(),
                marker_ids: request.marker_ids.clone(),
                individual_count,
                marker_count,
                matrix: output,
            })
            .map_err(|_| ApiError::internal("could not encode analysis result"))?;
            let completed = state
                .store
                .succeed(tenant_id, run_id, result)
                .await
                .map_err(ApiError::from_contract)?;
            Ok((StatusCode::CREATED, Json(completed)))
        }
        Err(error) => {
            let message = error.to_string();
            let failed = state
                .store
                .fail(tenant_id, run_id, message.clone())
                .await
                .map_err(ApiError::from_contract)?;
            Err(ApiError::unprocessable(message, failed.id))
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize, ToSchema)]
pub struct GblupRequest {
    pub genotype_ids: Vec<String>,
    pub grm: Vec<Vec<f64>>,
    pub phenotype_genotype_ids: Vec<String>,
    pub phenotype_values: Vec<f64>,
    pub fixed_effects: Vec<Vec<f64>>,
    pub fixed_effect_labels: Vec<String>,
    pub init_genomic_variance: Option<f64>,
    pub init_residual_variance: Option<f64>,
    pub tolerance: Option<f64>,
    pub max_iterations: Option<usize>,
}

#[derive(Clone, Debug, Serialize, Deserialize, ToSchema)]
pub struct GblupResult {
    pub genotype_ids: Vec<String>,
    pub fixed_effect_labels: Vec<String>,
    pub fixed_effects: Vec<f64>,
    pub genomic_variance: f64,
    pub residual_variance: f64,
    pub variance_ratio: f64,
    pub restricted_log_likelihood: f64,
    pub iterations: usize,
    pub converged: bool,
    pub boundary: bool,
    pub kkt_residual: f64,
    pub breeding_values: Vec<f64>,
    pub pev: Vec<f64>,
    pub reliability: Vec<f64>,
    pub accuracy: Vec<f64>,
    pub grm_diagonal: Vec<f64>,
    pub prior_genetic_variance: Vec<f64>,
}

#[utoipa::path(
    post,
    path = "/compute/gblup",
    request_body = GblupRequest,
    responses(
        (status = 201, description = "Completed analysis run", body = AnalysisRun),
        (status = 400, description = "Invalid input"),
        (status = 403, description = "Missing tenant or permission"),
        (status = 422, description = "Scientific computation rejected input", body = ApiErrorBody)
    )
)]
async fn submit_gblup(
    State(state): State<ApiState>,
    user: AuthenticatedUser,
    Json(request): Json<GblupRequest>,
) -> std::result::Result<(StatusCode, Json<AnalysisRun>), ApiError> {
    let tenant_id = authorized_tenant(&user, RUN_PERMISSION)?;

    if request.genotype_ids.is_empty() {
        return Err(ApiError::bad_request("genotype_ids must be non-empty"));
    }
    let q = request.genotype_ids.len();
    let unique: std::collections::HashSet<&str> =
        request.genotype_ids.iter().map(String::as_str).collect();
    if unique.len() != q {
        return Err(ApiError::bad_request("genotype_ids must be unique"));
    }
    if request.grm.len() != q || request.grm.iter().any(|row| row.len() != q) {
        return Err(ApiError::bad_request("grm must be q x q"));
    }
    if request.phenotype_genotype_ids.len() != request.phenotype_values.len() {
        return Err(ApiError::bad_request(
            "phenotype_genotype_ids and phenotype_values must have the same length",
        ));
    }
    let n = request.phenotype_values.len();
    if n == 0 {
        return Err(ApiError::bad_request(
            "at least one phenotype record is required",
        ));
    }
    if request.fixed_effects.len() != n {
        return Err(ApiError::bad_request(
            "fixed_effects row count must match phenotype record count",
        ));
    }
    let p = request.fixed_effect_labels.len();
    if p == 0 {
        return Err(ApiError::bad_request(
            "at least one fixed effect is required",
        ));
    }
    if request.fixed_effects.iter().any(|row| row.len() != p) {
        return Err(ApiError::bad_request(
            "fixed_effects columns must match fixed_effect_labels",
        ));
    }
    if request.phenotype_values.iter().any(|v| !v.is_finite())
        || request.grm.iter().flatten().any(|v| !v.is_finite())
        || request
            .fixed_effects
            .iter()
            .flatten()
            .any(|v| !v.is_finite())
    {
        return Err(ApiError::bad_request("all numeric inputs must be finite"));
    }

    let mut genotype_index: std::collections::HashMap<&str, usize> =
        std::collections::HashMap::new();
    for (idx, id) in request.genotype_ids.iter().enumerate() {
        genotype_index.insert(id.as_str(), idx);
    }
    let mut z_rows: Vec<Vec<f64>> = Vec::with_capacity(n);
    for gid in &request.phenotype_genotype_ids {
        let idx = match genotype_index.get(gid.as_str()) {
            Some(i) => *i,
            None => {
                return Err(ApiError::bad_request(format!(
                    "unknown genotype reference: {}",
                    gid
                )));
            }
        };
        let mut row = vec![0.0; q];
        row[idx] = 1.0;
        z_rows.push(row);
    }

    let grm_matrix = matrix_from_rows(request.grm.clone()).map_err(ApiError::bad_request)?;
    let x_matrix =
        matrix_from_rows(request.fixed_effects.clone()).map_err(ApiError::bad_request)?;
    let z_matrix = matrix_from_rows(z_rows).map_err(ApiError::bad_request)?;

    let params = aum_compute::gblup::GblupParams {
        init_genomic_variance: request.init_genomic_variance.unwrap_or(1.0),
        init_residual_variance: request.init_residual_variance.unwrap_or(1.0),
        tolerance: request.tolerance.unwrap_or(1.0e-8),
        max_iterations: request.max_iterations.unwrap_or(100),
    };

    let input_value = serde_json::to_value(&request)
        .map_err(|_| ApiError::internal("could not encode analysis input"))?;
    let implementation_version = format!("aum-compute/{}", aum_compute::VERSION);
    let run = state
        .store
        .submit(
            tenant_id,
            user.subject,
            GBLUP_METHOD_ID.into(),
            GBLUP_METHOD_VERSION.into(),
            implementation_version,
            input_value,
        )
        .await
        .map_err(ApiError::from_contract)?;
    let run_id = run.id;

    let computation = tokio::task::spawn_blocking(move || {
        let model_input = aum_compute::gblup::GblupInput {
            genotype_ids: request.genotype_ids.clone(),
            grm: grm_matrix,
            y: request.phenotype_values.clone(),
            x: x_matrix,
            fixed_effect_labels: request.fixed_effect_labels.clone(),
            z: z_matrix,
            params,
        };
        aum_compute::gblup::run_gblup(model_input)
    })
    .await;

    let computed = match computation {
        Ok(computed) => computed,
        Err(_) => {
            let message = "analysis worker failed".to_string();
            state
                .store
                .fail(tenant_id, run_id, message.clone())
                .await
                .map_err(ApiError::from_contract)?;
            return Err(ApiError::internal(message));
        }
    };

    match computed {
        Ok(result) => {
            let output = serde_json::to_value(GblupResult {
                genotype_ids: result.genotype_ids,
                fixed_effect_labels: result.fixed_effect_labels,
                fixed_effects: result.fixed_effects,
                genomic_variance: result.genomic_variance,
                residual_variance: result.residual_variance,
                variance_ratio: result.variance_ratio,
                restricted_log_likelihood: result.restricted_log_likelihood,
                iterations: result.iterations,
                converged: result.converged,
                boundary: result.boundary,
                kkt_residual: result.kkt_residual,
                breeding_values: result.breeding_values,
                pev: result.pev,
                reliability: result.reliability,
                accuracy: result.accuracy,
                grm_diagonal: result.grm_diagonal,
                prior_genetic_variance: result.prior_genetic_variance,
            })
            .map_err(|_| ApiError::internal("could not encode analysis result"))?;
            let completed = state
                .store
                .succeed(tenant_id, run_id, output)
                .await
                .map_err(ApiError::from_contract)?;
            Ok((StatusCode::CREATED, Json(completed)))
        }
        Err(error) => {
            let message = error.to_string();
            state
                .store
                .fail(tenant_id, run_id, message.clone())
                .await
                .map_err(ApiError::from_contract)?;
            Err(ApiError::unprocessable(message, run_id))
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize, ToSchema)]
pub struct MultiEnvGblupRequest {
    pub genotype_ids: Vec<String>,
    pub environment_ids: Vec<String>,
    pub grm: Vec<Vec<f64>>,
    pub phenotype_genotype_ids: Vec<String>,
    pub phenotype_environment_ids: Vec<String>,
    pub phenotype_values: Vec<f64>,
    pub fixed_effects: Vec<Vec<f64>>,
    pub fixed_effect_labels: Vec<String>,
    pub init_genomic_variance: Option<f64>,
    pub init_interaction_variance: Option<f64>,
    pub init_residual_variance: Option<f64>,
    pub tolerance: Option<f64>,
    pub max_iterations: Option<usize>,
}

#[derive(Clone, Debug, Serialize, Deserialize, ToSchema)]
pub struct MultiEnvGblupResult {
    pub genotype_ids: Vec<String>,
    pub environment_ids: Vec<String>,
    pub fixed_effect_labels: Vec<String>,
    pub fixed_effects: Vec<f64>,
    pub genomic_variance: f64,
    pub interaction_variance: f64,
    pub residual_variance: f64,
    pub restricted_log_likelihood: f64,
    pub iterations: usize,
    pub converged: bool,
    pub boundary: bool,
    pub kkt_residual: f64,
    pub main_effects: Vec<f64>,
    pub interaction_effects: Vec<f64>,
    pub combined_predictions: Vec<Vec<f64>>,
    pub pev: Vec<Vec<f64>>,
    pub reliability: Vec<Vec<f64>>,
    pub grm_diagonal: Vec<f64>,
    pub prior_genetic_variance: Vec<f64>,
}

#[derive(Clone, Debug, Serialize, Deserialize, ToSchema)]
pub struct GblupCvRequest {
    #[serde(alias = "n_folds", alias = "k", alias = "folds")]
    pub folds: Option<usize>,
    #[serde(
        alias = "n_repeats",
        alias = "repetitions",
        alias = "n_repetitions",
        alias = "repeats"
    )]
    pub repetitions: Option<usize>,
    #[serde(alias = "random_seed", alias = "seed")]
    pub seed: Option<u64>,
    pub genotype_ids: Vec<String>,
    pub grm: Vec<Vec<f64>>,
    pub phenotype_genotype_ids: Vec<String>,
    pub phenotype_values: Vec<f64>,
    pub fixed_effects: Vec<Vec<f64>>,
    pub fixed_effect_labels: Vec<String>,
    pub init_genomic_variance: Option<f64>,
    pub init_residual_variance: Option<f64>,
    pub tolerance: Option<f64>,
    pub max_iterations: Option<usize>,
}
#[derive(Clone, Debug, Serialize, Deserialize, ToSchema)]
pub struct ForwardTimeCycleRequest {
    pub cycle_id: String,
    pub prediction_cutoff: i64,
    #[serde(default)]
    pub temporal_source: Option<String>,
}

#[derive(Clone, Debug, Serialize, Deserialize, ToSchema)]
pub struct GblupForwardTimeRequest {
    pub genotype_ids: Vec<String>,
    pub grm: Vec<Vec<f64>>,
    pub phenotype_genotype_ids: Vec<String>,
    pub phenotype_values: Vec<f64>,
    pub fixed_effects: Vec<Vec<f64>>,
    pub fixed_effect_labels: Vec<String>,
    pub phenotype_cycle_ids: Vec<String>,
    pub phenotype_availability: Vec<i64>,
    pub cycles: Vec<ForwardTimeCycleRequest>,
    #[serde(default)]
    pub target_cycles: Option<Vec<String>>,
    #[serde(default)]
    pub grm_availability_cutoff: Option<i64>,
    #[serde(default)]
    pub grm_temporal_source: Option<String>,
    #[serde(default)]
    pub min_historical_observations: Option<usize>,
    #[serde(default)]
    pub min_historical_genotypes: Option<usize>,
    pub init_genomic_variance: Option<f64>,
    pub init_residual_variance: Option<f64>,
    pub tolerance: Option<f64>,
    pub max_iterations: Option<usize>,
}

#[derive(Clone, Debug, Serialize, Deserialize, ToSchema)]
pub struct GblupLfoRequest {
    pub genotype_ids: Vec<String>,
    pub grm: Vec<Vec<f64>>,
    pub phenotype_genotype_ids: Vec<String>,
    pub phenotype_values: Vec<f64>,
    pub fixed_effects: Vec<Vec<f64>>,
    pub fixed_effect_labels: Vec<String>,
    pub genotype_family_ids: Vec<String>,
    #[serde(default)]
    pub family_assignment_source: Option<String>,
    #[serde(default)]
    pub sire_ids: Option<Vec<Option<String>>>,
    #[serde(default)]
    pub dam_ids: Option<Vec<Option<String>>>,
    #[serde(default)]
    pub min_family_size: Option<usize>,
    pub init_genomic_variance: Option<f64>,
    pub init_residual_variance: Option<f64>,
    pub tolerance: Option<f64>,
    pub max_iterations: Option<usize>,
}

#[utoipa::path(
    post,
    path = "/compute/gblup-multi-environment",
    request_body = MultiEnvGblupRequest,
    responses(
        (status = 201, description = "Completed analysis run", body = AnalysisRun),
        (status = 400, description = "Invalid input"),
        (status = 403, description = "Missing tenant or permission"),
        (status = 422, description = "Scientific computation rejected input", body = ApiErrorBody)
    )
)]
async fn submit_gblup_multi_environment(
    State(state): State<ApiState>,
    user: AuthenticatedUser,
    Json(request): Json<MultiEnvGblupRequest>,
) -> std::result::Result<(StatusCode, Json<AnalysisRun>), ApiError> {
    let tenant_id = authorized_tenant(&user, RUN_PERMISSION)?;

    if request.genotype_ids.is_empty() {
        return Err(ApiError::bad_request("genotype_ids must be non-empty"));
    }
    let q = request.genotype_ids.len();
    let unique: std::collections::HashSet<&str> =
        request.genotype_ids.iter().map(String::as_str).collect();
    if unique.len() != q {
        return Err(ApiError::bad_request("genotype_ids must be unique"));
    }
    if request.environment_ids.len() < 2 {
        return Err(ApiError::bad_request(
            "at least two environments are required",
        ));
    }
    let e = request.environment_ids.len();
    let env_unique: std::collections::HashSet<&str> =
        request.environment_ids.iter().map(String::as_str).collect();
    if env_unique.len() != e {
        return Err(ApiError::bad_request("environment_ids must be unique"));
    }
    if request.grm.len() != q || request.grm.iter().any(|row| row.len() != q) {
        return Err(ApiError::bad_request("grm must be q x q"));
    }
    if request.phenotype_genotype_ids.len() != request.phenotype_values.len()
        || request.phenotype_environment_ids.len() != request.phenotype_values.len()
    {
        return Err(ApiError::bad_request(
            "phenotype arrays must have the same length",
        ));
    }
    let n = request.phenotype_values.len();
    if n == 0 {
        return Err(ApiError::bad_request(
            "at least one phenotype record is required",
        ));
    }
    if request.fixed_effects.len() != n {
        return Err(ApiError::bad_request(
            "fixed_effects row count must match phenotype record count",
        ));
    }
    let p = request.fixed_effect_labels.len();
    if p == 0 {
        return Err(ApiError::bad_request(
            "at least one fixed effect is required",
        ));
    }
    if request.fixed_effects.iter().any(|row| row.len() != p) {
        return Err(ApiError::bad_request(
            "fixed_effects columns must match fixed_effect_labels",
        ));
    }
    if request.phenotype_values.iter().any(|v| !v.is_finite())
        || request.grm.iter().flatten().any(|v| !v.is_finite())
        || request
            .fixed_effects
            .iter()
            .flatten()
            .any(|v| !v.is_finite())
    {
        return Err(ApiError::bad_request("all numeric inputs must be finite"));
    }

    // env index mapping
    let mut env_index_map: std::collections::HashMap<&str, usize> =
        std::collections::HashMap::new();
    for (idx, id) in request.environment_ids.iter().enumerate() {
        env_index_map.insert(id.as_str(), idx);
    }
    let mut env_index: Vec<usize> = Vec::with_capacity(n);
    for eid in &request.phenotype_environment_ids {
        match env_index_map.get(eid.as_str()) {
            Some(i) => env_index.push(*i),
            None => {
                return Err(ApiError::bad_request(format!(
                    "unknown environment reference: {}",
                    eid
                )));
            }
        }
    }

    let mut genotype_index: std::collections::HashMap<&str, usize> =
        std::collections::HashMap::new();
    for (idx, id) in request.genotype_ids.iter().enumerate() {
        genotype_index.insert(id.as_str(), idx);
    }
    let mut z_rows: Vec<Vec<f64>> = Vec::with_capacity(n);
    for gid in &request.phenotype_genotype_ids {
        let idx = match genotype_index.get(gid.as_str()) {
            Some(i) => *i,
            None => {
                return Err(ApiError::bad_request(format!(
                    "unknown genotype reference: {}",
                    gid
                )));
            }
        };
        let mut row = vec![0.0; q];
        row[idx] = 1.0;
        z_rows.push(row);
    }

    let grm_matrix = matrix_from_rows(request.grm.clone()).map_err(ApiError::bad_request)?;
    let x_matrix =
        matrix_from_rows(request.fixed_effects.clone()).map_err(ApiError::bad_request)?;
    let z_matrix = matrix_from_rows(z_rows).map_err(ApiError::bad_request)?;

    let params = aum_compute::gblup_multi_environment::MultiEnvParams {
        init_genomic_variance: request.init_genomic_variance.unwrap_or(1.0),
        init_interaction_variance: request.init_interaction_variance.unwrap_or(1.0),
        init_residual_variance: request.init_residual_variance.unwrap_or(1.0),
        tolerance: request.tolerance.unwrap_or(1.0e-8),
        max_iterations: request.max_iterations.unwrap_or(100),
    };

    let input_value = serde_json::to_value(&request)
        .map_err(|_| ApiError::internal("could not encode analysis input"))?;
    let implementation_version = format!("aum-compute/{}", aum_compute::VERSION);
    let run = state
        .store
        .submit(
            tenant_id,
            user.subject,
            GBLUP_MULTI_ENV_METHOD_ID.into(),
            GBLUP_MULTI_ENV_METHOD_VERSION.into(),
            implementation_version,
            input_value,
        )
        .await
        .map_err(ApiError::from_contract)?;
    let run_id = run.id;

    let computation = tokio::task::spawn_blocking(move || {
        let model_input = aum_compute::gblup_multi_environment::MultiEnvGblupInput {
            genotype_ids: request.genotype_ids.clone(),
            environment_ids: request.environment_ids.clone(),
            grm: grm_matrix,
            y: request.phenotype_values.clone(),
            x: x_matrix,
            fixed_effect_labels: request.fixed_effect_labels.clone(),
            z_g: z_matrix,
            env_index,
            params,
        };
        aum_compute::gblup_multi_environment::run_multi_env_gblup(model_input)
    })
    .await;

    let computed = match computation {
        Ok(computed) => computed,
        Err(_) => {
            let message = "analysis worker failed".to_string();
            state
                .store
                .fail(tenant_id, run_id, message.clone())
                .await
                .map_err(ApiError::from_contract)?;
            return Err(ApiError::internal(message));
        }
    };

    match computed {
        Ok(result) => {
            let output = serde_json::to_value(MultiEnvGblupResult {
                genotype_ids: result.genotype_ids,
                environment_ids: result.environment_ids,
                fixed_effect_labels: result.fixed_effect_labels,
                fixed_effects: result.fixed_effects,
                genomic_variance: result.genomic_variance,
                interaction_variance: result.interaction_variance,
                residual_variance: result.residual_variance,
                restricted_log_likelihood: result.restricted_log_likelihood,
                iterations: result.iterations,
                converged: result.converged,
                boundary: result.boundary,
                kkt_residual: result.kkt_residual,
                main_effects: result.main_effects,
                interaction_effects: result.interaction_effects,
                combined_predictions: result.combined_predictions,
                pev: result.pev,
                reliability: result.reliability,
                grm_diagonal: result.grm_diagonal,
                prior_genetic_variance: result.prior_genetic_variance,
            })
            .map_err(|_| ApiError::internal("could not encode analysis result"))?;
            let completed = state
                .store
                .succeed(tenant_id, run_id, output)
                .await
                .map_err(ApiError::from_contract)?;
            Ok((StatusCode::CREATED, Json(completed)))
        }
        Err(error) => {
            let message = error.to_string();
            state
                .store
                .fail(tenant_id, run_id, message.clone())
                .await
                .map_err(ApiError::from_contract)?;
            Err(ApiError::unprocessable(message, run_id))
        }
    }
}

async fn submit_gblup_cv(
    State(state): State<ApiState>,
    user: AuthenticatedUser,
    Json(request): Json<GblupCvRequest>,
) -> std::result::Result<(StatusCode, Json<AnalysisRun>), ApiError> {
    let tenant_id = authorized_tenant(&user, RUN_PERMISSION)?;

    if request.genotype_ids.is_empty() {
        return Err(ApiError::bad_request("genotype_ids must be non-empty"));
    }
    let q = request.genotype_ids.len();
    let unique: std::collections::HashSet<&str> =
        request.genotype_ids.iter().map(String::as_str).collect();
    if unique.len() != q {
        return Err(ApiError::bad_request("genotype_ids must be unique"));
    }
    if request.grm.len() != q || request.grm.iter().any(|row| row.len() != q) {
        return Err(ApiError::bad_request("grm must be q x q"));
    }
    if request.phenotype_genotype_ids.len() != request.phenotype_values.len() {
        return Err(ApiError::bad_request(
            "phenotype_genotype_ids and phenotype_values must have the same length",
        ));
    }
    let n = request.phenotype_values.len();
    if n == 0 {
        return Err(ApiError::bad_request(
            "at least one phenotype record is required",
        ));
    }
    if request.fixed_effects.len() != n {
        return Err(ApiError::bad_request(
            "fixed_effects row count must match phenotype record count",
        ));
    }
    let p = request.fixed_effect_labels.len();
    if p == 0 {
        return Err(ApiError::bad_request(
            "at least one fixed effect is required",
        ));
    }
    if request.fixed_effects.iter().any(|row| row.len() != p) {
        return Err(ApiError::bad_request(
            "fixed_effects columns must match fixed_effect_labels",
        ));
    }
    if request.phenotype_values.iter().any(|v| !v.is_finite())
        || request.grm.iter().flatten().any(|v| !v.is_finite())
        || request
            .fixed_effects
            .iter()
            .flatten()
            .any(|v| !v.is_finite())
    {
        return Err(ApiError::bad_request("all numeric inputs must be finite"));
    }

    let mut genotype_index: std::collections::HashMap<&str, usize> =
        std::collections::HashMap::new();
    for (idx, id) in request.genotype_ids.iter().enumerate() {
        genotype_index.insert(id.as_str(), idx);
    }
    for gid in &request.phenotype_genotype_ids {
        if !genotype_index.contains_key(gid.as_str()) {
            return Err(ApiError::bad_request(format!(
                "unknown genotype reference: {}",
                gid
            )));
        }
    }

    let grm_matrix = matrix_from_rows(request.grm.clone()).map_err(ApiError::bad_request)?;
    let params = aum_compute::gblup::GblupParams {
        init_genomic_variance: request.init_genomic_variance.unwrap_or(1.0),
        init_residual_variance: request.init_residual_variance.unwrap_or(1.0),
        tolerance: request.tolerance.unwrap_or(1.0e-8),
        max_iterations: request.max_iterations.unwrap_or(100),
    };

    let config = aum_compute::Cv1Config {
        n_folds: request.folds.unwrap_or(5),
        n_repetitions: request.repetitions.unwrap_or(10),
        seed: request.seed.unwrap_or(42),
    };

    let cv_input = aum_compute::Cv1Input {
        genotype_ids: request.genotype_ids.clone(),
        grm: grm_matrix,
        phenotype_genotype_ids: request.phenotype_genotype_ids.clone(),
        phenotype_values: request.phenotype_values.clone(),
        fixed_effects: request.fixed_effects.clone(),
        fixed_effect_labels: request.fixed_effect_labels.clone(),
        config,
        params,
    };

    let input_value = serde_json::to_value(&request)
        .map_err(|_| ApiError::internal("could not encode analysis input"))?;
    let implementation_version = format!("aum-compute/{}", aum_compute::VERSION);
    let run = state
        .store
        .submit(
            tenant_id,
            user.subject,
            GBLUP_CV_METHOD_ID.into(),
            GBLUP_CV_METHOD_VERSION.into(),
            implementation_version,
            input_value,
        )
        .await
        .map_err(ApiError::from_contract)?;
    let run_id = run.id;

    let computation = tokio::task::spawn_blocking(move || aum_compute::run_cv1(cv_input)).await;
    let computed = match computation {
        Ok(computed) => computed,
        Err(_) => {
            let message = "analysis worker failed".to_string();
            state
                .store
                .fail(tenant_id, run_id, message.clone())
                .await
                .map_err(ApiError::from_contract)?;
            return Err(ApiError::internal(message));
        }
    };

    match computed {
        Ok(result) => {
            let output = serde_json::to_value(result)
                .map_err(|_| ApiError::internal("could not encode analysis result"))?;
            let completed = state
                .store
                .succeed(tenant_id, run_id, output)
                .await
                .map_err(ApiError::from_contract)?;
            Ok((StatusCode::CREATED, Json(completed)))
        }
        Err(error) => {
            let message = error;
            state
                .store
                .fail(tenant_id, run_id, message.clone())
                .await
                .map_err(ApiError::from_contract)?;
            Err(ApiError::unprocessable(message, run_id))
        }
    }
}

async fn submit_gblup_lfo(
    State(state): State<ApiState>,
    user: AuthenticatedUser,
    Json(request): Json<GblupLfoRequest>,
) -> std::result::Result<(StatusCode, Json<AnalysisRun>), ApiError> {
    let tenant_id = authorized_tenant(&user, RUN_PERMISSION)?;

    if request.genotype_ids.is_empty() {
        return Err(ApiError::bad_request("genotype_ids must be non-empty"));
    }
    let q = request.genotype_ids.len();
    let unique: std::collections::HashSet<&str> =
        request.genotype_ids.iter().map(String::as_str).collect();
    if unique.len() != q {
        return Err(ApiError::bad_request("genotype_ids must be unique"));
    }
    if request.grm.len() != q || request.grm.iter().any(|row| row.len() != q) {
        return Err(ApiError::bad_request("grm must be q x q"));
    }
    if request.phenotype_genotype_ids.len() != request.phenotype_values.len() {
        return Err(ApiError::bad_request(
            "phenotype_genotype_ids and phenotype_values must have the same length",
        ));
    }
    let n = request.phenotype_values.len();
    if n == 0 {
        return Err(ApiError::bad_request(
            "at least one phenotype record is required",
        ));
    }
    if request.fixed_effects.len() != n {
        return Err(ApiError::bad_request(
            "fixed_effects row count must match phenotype record count",
        ));
    }
    let p = request.fixed_effect_labels.len();
    if p == 0 {
        return Err(ApiError::bad_request(
            "at least one fixed effect is required",
        ));
    }
    if request.fixed_effects.iter().any(|row| row.len() != p) {
        return Err(ApiError::bad_request(
            "fixed_effects columns must match fixed_effect_labels",
        ));
    }
    if request.genotype_family_ids.len() != q {
        return Err(ApiError::bad_request(
            "genotype_family_ids must align with genotype_ids",
        ));
    }
    if request.phenotype_values.iter().any(|v| !v.is_finite())
        || request.grm.iter().flatten().any(|v| !v.is_finite())
        || request
            .fixed_effects
            .iter()
            .flatten()
            .any(|v| !v.is_finite())
    {
        return Err(ApiError::bad_request("all numeric inputs must be finite"));
    }
    let mut genotype_index: std::collections::HashMap<&str, usize> =
        std::collections::HashMap::new();
    for (idx, id) in request.genotype_ids.iter().enumerate() {
        genotype_index.insert(id.as_str(), idx);
    }
    for gid in &request.phenotype_genotype_ids {
        if !genotype_index.contains_key(gid.as_str()) {
            return Err(ApiError::bad_request(format!(
                "unknown genotype reference: {}",
                gid
            )));
        }
    }
    if let Some(sires) = &request.sire_ids
        && sires.len() != q
    {
        return Err(ApiError::bad_request(
            "sire_ids must align with genotype_ids",
        ));
    }
    if let Some(dams) = &request.dam_ids
        && dams.len() != q
    {
        return Err(ApiError::bad_request(
            "dam_ids must align with genotype_ids",
        ));
    }
    if request.sire_ids.is_some() != request.dam_ids.is_some() {
        return Err(ApiError::bad_request(
            "sire_ids and dam_ids must both be provided or both omitted",
        ));
    }

    let grm_matrix = matrix_from_rows(request.grm.clone()).map_err(ApiError::bad_request)?;
    let params = aum_compute::gblup::GblupParams {
        init_genomic_variance: request.init_genomic_variance.unwrap_or(1.0),
        init_residual_variance: request.init_residual_variance.unwrap_or(1.0),
        tolerance: request.tolerance.unwrap_or(1.0e-8),
        max_iterations: request.max_iterations.unwrap_or(100),
    };
    let source = request
        .family_assignment_source
        .clone()
        .unwrap_or_else(|| "caller_provided".to_string());

    let lfo_input = aum_compute::LfoInput {
        genotype_ids: request.genotype_ids.clone(),
        grm: grm_matrix,
        phenotype_genotype_ids: request.phenotype_genotype_ids.clone(),
        phenotype_values: request.phenotype_values.clone(),
        fixed_effects: request.fixed_effects.clone(),
        fixed_effect_labels: request.fixed_effect_labels.clone(),
        genotype_family_ids: request.genotype_family_ids.clone(),
        family_assignment_source: source,
        sire_ids: request.sire_ids.clone(),
        dam_ids: request.dam_ids.clone(),
        min_family_size: request.min_family_size.unwrap_or(1),
        config: Some(aum_compute::LfoConfig {
            min_family_size: request.min_family_size.unwrap_or(1),
        }),
        params,
    };

    let input_value = serde_json::to_value(&request)
        .map_err(|_| ApiError::internal("could not encode analysis input"))?;
    let implementation_version = format!("aum-compute/{}", aum_compute::VERSION);
    let run = state
        .store
        .submit(
            tenant_id,
            user.subject,
            GBLUP_LFO_METHOD_ID.into(),
            GBLUP_LFO_METHOD_VERSION.into(),
            implementation_version,
            input_value,
        )
        .await
        .map_err(ApiError::from_contract)?;
    let run_id = run.id;

    let computation = tokio::task::spawn_blocking(move || aum_compute::run_lfo(lfo_input)).await;
    let computed = match computation {
        Ok(c) => c,
        Err(_) => {
            let message = "analysis worker failed".to_string();
            state
                .store
                .fail(tenant_id, run_id, message.clone())
                .await
                .map_err(ApiError::from_contract)?;
            return Err(ApiError::internal(message));
        }
    };

    match computed {
        Ok(result) => {
            let output = serde_json::to_value(result)
                .map_err(|_| ApiError::internal("could not encode analysis result"))?;
            let completed = state
                .store
                .succeed(tenant_id, run_id, output)
                .await
                .map_err(ApiError::from_contract)?;
            Ok((StatusCode::CREATED, Json(completed)))
        }
        Err(error) => {
            let message = error;
            state
                .store
                .fail(tenant_id, run_id, message.clone())
                .await
                .map_err(ApiError::from_contract)?;
            Err(ApiError::unprocessable(message, run_id))
        }
    }
}

async fn submit_gblup_forward_time(
    State(state): State<ApiState>,
    user: AuthenticatedUser,
    Json(request): Json<GblupForwardTimeRequest>,
) -> std::result::Result<(StatusCode, Json<AnalysisRun>), ApiError> {
    let tenant_id = authorized_tenant(&user, RUN_PERMISSION)?;

    if request.genotype_ids.is_empty() {
        return Err(ApiError::bad_request("genotype_ids must be non-empty"));
    }
    let q = request.genotype_ids.len();
    let unique: std::collections::HashSet<&str> =
        request.genotype_ids.iter().map(String::as_str).collect();
    if unique.len() != q {
        return Err(ApiError::bad_request("genotype_ids must be unique"));
    }
    if request.grm.len() != q || request.grm.iter().any(|row| row.len() != q) {
        return Err(ApiError::bad_request("grm must be q x q"));
    }
    if request.phenotype_genotype_ids.len() != request.phenotype_values.len()
        || request.phenotype_genotype_ids.len() != request.phenotype_cycle_ids.len()
        || request.phenotype_genotype_ids.len() != request.phenotype_availability.len()
    {
        return Err(ApiError::bad_request(
            "phenotype arrays must have equal length",
        ));
    }
    let n = request.phenotype_values.len();
    if n == 0 {
        return Err(ApiError::bad_request(
            "at least one phenotype record is required",
        ));
    }
    if request.fixed_effects.len() != n {
        return Err(ApiError::bad_request(
            "fixed_effects row count must match phenotype record count",
        ));
    }
    let p = request.fixed_effect_labels.len();
    if p == 0 {
        return Err(ApiError::bad_request(
            "at least one fixed effect is required",
        ));
    }
    if request.fixed_effects.iter().any(|row| row.len() != p) {
        return Err(ApiError::bad_request(
            "fixed_effects columns must match fixed_effect_labels",
        ));
    }
    if request.phenotype_values.iter().any(|v| !v.is_finite())
        || request.grm.iter().flatten().any(|v| !v.is_finite())
        || request
            .fixed_effects
            .iter()
            .flatten()
            .any(|v| !v.is_finite())
    {
        return Err(ApiError::bad_request("all numeric inputs must be finite"));
    }
    let mut genotype_index: std::collections::HashMap<&str, usize> =
        std::collections::HashMap::new();
    for (idx, id) in request.genotype_ids.iter().enumerate() {
        genotype_index.insert(id.as_str(), idx);
    }
    for gid in &request.phenotype_genotype_ids {
        if !genotype_index.contains_key(gid.as_str()) {
            return Err(ApiError::bad_request(format!(
                "unknown genotype reference: {}",
                gid
            )));
        }
    }
    if request.cycles.is_empty() {
        return Err(ApiError::bad_request(
            "at least one breeding cycle is required",
        ));
    }

    let grm_matrix = matrix_from_rows(request.grm.clone()).map_err(ApiError::bad_request)?;
    let params = aum_compute::gblup::GblupParams {
        init_genomic_variance: request.init_genomic_variance.unwrap_or(1.0),
        init_residual_variance: request.init_residual_variance.unwrap_or(1.0),
        tolerance: request.tolerance.unwrap_or(1.0e-8),
        max_iterations: request.max_iterations.unwrap_or(100),
    };

    let cycles: Vec<aum_compute::ForwardTimeCycle> = request
        .cycles
        .iter()
        .map(|c| aum_compute::ForwardTimeCycle {
            cycle_id: c.cycle_id.clone(),
            prediction_cutoff: c.prediction_cutoff,
            temporal_source: c
                .temporal_source
                .clone()
                .unwrap_or_else(|| "caller_provided".to_string()),
        })
        .collect();

    let cfg = aum_compute::ForwardTimeConfig {
        min_historical_observations: request.min_historical_observations.unwrap_or(0),
        min_historical_genotypes: request.min_historical_genotypes.unwrap_or(0),
    };

    let ft_input = aum_compute::ForwardTimeInput {
        genotype_ids: request.genotype_ids.clone(),
        grm: grm_matrix,
        phenotype_genotype_ids: request.phenotype_genotype_ids.clone(),
        phenotype_values: request.phenotype_values.clone(),
        fixed_effects: request.fixed_effects.clone(),
        fixed_effect_labels: request.fixed_effect_labels.clone(),
        phenotype_cycle_ids: request.phenotype_cycle_ids.clone(),
        phenotype_availability: request.phenotype_availability.clone(),
        cycles,
        target_cycles: request.target_cycles.clone(),
        grm_availability_cutoff: request.grm_availability_cutoff,
        grm_temporal_source: request.grm_temporal_source.clone(),
        config: Some(cfg),
        params,
    };

    let input_value = serde_json::to_value(&request)
        .map_err(|_| ApiError::internal("could not encode analysis input"))?;
    let implementation_version = format!("aum-compute/{}", aum_compute::VERSION);
    let run = state
        .store
        .submit(
            tenant_id,
            user.subject,
            GBLUP_FORWARD_TIME_METHOD_ID.into(),
            GBLUP_FORWARD_TIME_METHOD_VERSION.into(),
            implementation_version,
            input_value,
        )
        .await
        .map_err(ApiError::from_contract)?;
    let run_id = run.id;

    let computation =
        tokio::task::spawn_blocking(move || aum_compute::run_forward_time(ft_input)).await;
    let computed = match computation {
        Ok(c) => c,
        Err(_) => {
            let message = "analysis worker failed".to_string();
            state
                .store
                .fail(tenant_id, run_id, message.clone())
                .await
                .map_err(ApiError::from_contract)?;
            return Err(ApiError::internal(message));
        }
    };

    match computed {
        Ok(result) => {
            let output = serde_json::to_value(result)
                .map_err(|_| ApiError::internal("could not encode analysis result"))?;
            let completed = state
                .store
                .succeed(tenant_id, run_id, output)
                .await
                .map_err(ApiError::from_contract)?;
            Ok((StatusCode::CREATED, Json(completed)))
        }
        Err(error) => {
            let message = error;
            state
                .store
                .fail(tenant_id, run_id, message.clone())
                .await
                .map_err(ApiError::from_contract)?;
            Err(ApiError::unprocessable(message, run_id))
        }
    }
}

#[utoipa::path(
    get,
    path = "/compute/runs/{id}",
    params(("id" = Uuid, Path)),
    responses(
        (status = 200, description = "Tenant-owned analysis run", body = AnalysisRun),
        (status = 403, description = "Missing tenant or permission"),
        (status = 404, description = "Run not found in this tenant")
    )
)]
async fn get_run(
    State(state): State<ApiState>,
    user: AuthenticatedUser,
    Path(id): Path<Uuid>,
) -> std::result::Result<Json<AnalysisRun>, ApiError> {
    let tenant_id = authorized_tenant(&user, READ_PERMISSION)?;
    state
        .store
        .get(tenant_id, id)
        .await
        .map(Json)
        .map_err(ApiError::from_contract)
}

fn authorized_tenant(
    user: &AuthenticatedUser,
    permission: &str,
) -> std::result::Result<Uuid, ApiError> {
    if !user.permissions.iter().any(|granted| granted == permission) {
        return Err(ApiError::forbidden());
    }
    user.tenant_id.ok_or_else(ApiError::forbidden)
}

fn matrix_from_request(
    request: &GrmRequest,
) -> std::result::Result<aum_compute::Matrix, &'static str> {
    let individuals = request.genotypes.len();
    if !(2..=MAX_INDIVIDUALS).contains(&individuals) {
        return Err("genotypes must contain between 2 and 200 individuals");
    }
    validate_ids(&request.individual_ids, individuals, "individual")?;
    let markers = request.genotypes[0].len();
    if markers == 0 || markers > MAX_MARKERS {
        return Err("genotypes must contain between 1 and 50000 markers");
    }
    validate_ids(&request.marker_ids, markers, "marker")?;
    if request.genotypes.iter().any(|row| row.len() != markers) {
        return Err("genotype rows must have the same marker count");
    }
    let dosage_count = individuals
        .checked_mul(markers)
        .ok_or("genotype dimensions overflow")?;
    if dosage_count > MAX_DOSAGES {
        return Err("genotype matrix exceeds the synchronous dosage limit");
    }
    let terms = individuals
        .checked_mul(individuals)
        .and_then(|value| value.checked_mul(markers))
        .ok_or("genotype dimensions overflow")?;
    if terms > MAX_MULTIPLICATION_TERMS {
        return Err("genotype matrix exceeds the synchronous computation limit");
    }
    if request
        .genotypes
        .iter()
        .flatten()
        .any(|value| !value.is_finite() || !(0.0..=2.0).contains(value))
    {
        return Err(
            "genotype dosages must be finite values in [0, 2]; missing values are unsupported",
        );
    }
    let column_major = (0..markers)
        .flat_map(|marker| request.genotypes.iter().map(move |row| row[marker]))
        .collect();
    aum_compute::Matrix::new(individuals, markers, column_major)
}

fn validate_ids(
    ids: &[String],
    expected: usize,
    kind: &'static str,
) -> std::result::Result<(), &'static str> {
    if ids.len() != expected {
        return Err(match kind {
            "individual" => "individual_ids count must match genotype rows",
            _ => "marker_ids count must match genotype columns",
        });
    }
    if ids.iter().any(|id| id.trim().is_empty() || id.trim() != id) {
        return Err(match kind {
            "individual" => "individual_ids must be non-empty and have no surrounding whitespace",
            _ => "marker_ids must be non-empty and have no surrounding whitespace",
        });
    }
    let unique: std::collections::HashSet<&str> = ids.iter().map(String::as_str).collect();
    if unique.len() != ids.len() {
        return Err(match kind {
            "individual" => "individual_ids must be unique",
            _ => "marker_ids must be unique",
        });
    }
    Ok(())
}

fn matrix_from_rows(rows: Vec<Vec<f64>>) -> std::result::Result<aum_compute::Matrix, String> {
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
    aum_compute::Matrix::new(r, c, data).map_err(|e| e.to_string())
}

fn ensure_running(run: &AnalysisRun) -> Result<()> {
    if run.status != AnalysisRunStatus::Running {
        return Err(ContractError::Conflict(
            "analysis run is no longer running".into(),
        ));
    }
    Ok(())
}

fn now_micros() -> i64 {
    let micros = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_micros();
    i64::try_from(micros).unwrap_or(i64::MAX)
}

pub(crate) fn hash_input(input: &Value) -> Result<String> {
    let serialized = serde_json::to_vec(input).map_err(|error| {
        ContractError::Internal(format!("could not serialize analysis input: {error}"))
    })?;
    Ok(Sha256::digest(serialized)
        .iter()
        .map(|b| format!("{:02x}", b))
        .collect())
}

#[derive(Serialize, ToSchema)]
struct ApiErrorBody {
    error: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    run_id: Option<Uuid>,
}

struct ApiError {
    status: StatusCode,
    message: String,
    run_id: Option<Uuid>,
}

impl ApiError {
    fn bad_request(message: impl Into<String>) -> Self {
        Self {
            status: StatusCode::BAD_REQUEST,
            message: message.into(),
            run_id: None,
        }
    }
    fn forbidden() -> Self {
        Self {
            status: StatusCode::FORBIDDEN,
            message: "tenant and required analysis permission are required".into(),
            run_id: None,
        }
    }
    fn internal(message: impl Into<String>) -> Self {
        Self {
            status: StatusCode::INTERNAL_SERVER_ERROR,
            message: message.into(),
            run_id: None,
        }
    }
    fn unprocessable(message: String, run_id: Uuid) -> Self {
        Self {
            status: StatusCode::UNPROCESSABLE_ENTITY,
            message,
            run_id: Some(run_id),
        }
    }
    fn from_contract(error: ContractError) -> Self {
        match error {
            ContractError::NotFound => Self {
                status: StatusCode::NOT_FOUND,
                message: "analysis run not found".into(),
                run_id: None,
            },
            ContractError::Invalid(message) => Self::bad_request(message),
            ContractError::Conflict(message) => Self {
                status: StatusCode::CONFLICT,
                message,
                run_id: None,
            },
            ContractError::Internal(_) => Self::internal("analysis storage operation failed"),
        }
    }
}

impl IntoResponse for ApiError {
    fn into_response(self) -> Response {
        (
            self.status,
            Json(ApiErrorBody {
                error: self.message,
                run_id: self.run_id,
            }),
        )
            .into_response()
    }
}

#[derive(utoipa::OpenApi)]
#[openapi(
    paths(submit_grm, submit_gblup, submit_gblup_multi_environment, get_run),
    components(schemas(
        AnalysisRun,
        AnalysisRunEvent,
        AnalysisRunStatus,
        GrmRequest,
        GrmResult,
        GblupRequest,
        GblupResult,
        MultiEnvGblupRequest,
        MultiEnvGblupResult,
        ApiErrorBody
    ))
)]
pub struct AnalysisApiDoc;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn vanraden1_matches_the_independent_hand_calculation() {
        let input = GrmRequest {
            individual_ids: vec!["line-1".into(), "line-2".into(), "line-3".into()],
            marker_ids: vec!["marker-1".into()],
            genotypes: vec![vec![0.0], vec![1.0], vec![2.0]],
        };
        let actual =
            aum_compute::kinship::compute_grm_vanraden1(&matrix_from_request(&input).unwrap())
                .unwrap();
        let expected = [[2.0, 0.0, -2.0], [0.0, 0.0, 0.0], [-2.0, 0.0, 2.0]];
        for i in 0..3 {
            for j in 0..3 {
                assert!((actual[(i, j)] - expected[i][j]).abs() <= 1e-12);
            }
        }
    }

    #[test]
    fn input_digest_is_sha256_of_compact_json_serialization() {
        assert_eq!(
            hash_input(&serde_json::json!({"a": 1})).unwrap(),
            "015abd7f5cc57a2dd94b7590f04ad8084273905ee33ec5cebeae62276a97f862"
        );
    }

    #[test]
    fn request_contract_rejects_ragged_missing_out_of_range_and_oversized_data() {
        assert!(
            matrix_from_request(&GrmRequest {
                individual_ids: vec!["a".into(), "b".into()],
                marker_ids: vec!["m".into()],
                genotypes: vec![vec![0.0], vec![]]
            })
            .is_err()
        );
        assert!(
            matrix_from_request(&GrmRequest {
                individual_ids: vec!["a".into(), "b".into()],
                marker_ids: vec!["m".into()],
                genotypes: vec![vec![0.0], vec![2.01]]
            })
            .is_err()
        );
        assert!(
            matrix_from_request(&GrmRequest {
                individual_ids: vec!["a".into(), "b".into()],
                marker_ids: vec!["m".into()],
                genotypes: vec![vec![0.0], vec![f64::NAN]]
            })
            .is_err()
        );
        assert!(
            matrix_from_request(&GrmRequest {
                individual_ids: vec!["a".into()],
                marker_ids: vec!["m".into()],
                genotypes: vec![vec![0.0]]
            })
            .is_err()
        );
        assert!(
            matrix_from_request(&GrmRequest {
                individual_ids: vec!["same".into(), "same".into()],
                marker_ids: vec!["m".into()],
                genotypes: vec![vec![0.0], vec![2.0]],
            })
            .is_err()
        );
    }

    #[tokio::test]
    async fn tenant_scope_and_terminal_transitions_are_enforced() {
        let store = InMemoryAnalysisRunStore::new();
        let tenant_a = Uuid::now_v7();
        let tenant_b = Uuid::now_v7();
        let run = store
            .submit(
                tenant_a,
                "actor-a".into(),
                GRM_METHOD_ID.into(),
                GRM_METHOD_VERSION.into(),
                "aum-compute/test".into(),
                serde_json::json!({"genotypes": [[0.0], [2.0]]}),
            )
            .await
            .unwrap();
        assert!(matches!(
            store.get(tenant_b, run.id).await,
            Err(ContractError::NotFound)
        ));
        let done = store
            .succeed(
                tenant_a,
                run.id,
                serde_json::json!({"matrix": [[2.0, -2.0], [-2.0, 2.0]]}),
            )
            .await
            .unwrap();
        assert_eq!(done.status, AnalysisRunStatus::Succeeded);
        assert_eq!(run.input_sha256.as_deref().unwrap().len(), 64);
        assert_eq!(done.input_sha256, run.input_sha256);
        assert_eq!(
            done.events[0].details["input_sha256"],
            run.input_sha256.unwrap()
        );
        assert_eq!(done.events.len(), 2);
        assert!(matches!(
            store.fail(tenant_a, run.id, "late failure".into()).await,
            Err(ContractError::Conflict(_))
        ));
    }

    #[tokio::test]
    async fn failed_scientific_input_is_retained_without_fabricated_result() {
        let store = InMemoryAnalysisRunStore::new();
        let tenant = Uuid::now_v7();
        let input = GrmRequest {
            individual_ids: vec!["line-1".into(), "line-2".into()],
            marker_ids: vec!["marker-1".into()],
            genotypes: vec![vec![0.0], vec![0.0]],
        };
        let run = store
            .submit(
                tenant,
                "actor".into(),
                GRM_METHOD_ID.into(),
                GRM_METHOD_VERSION.into(),
                "aum-compute/test".into(),
                serde_json::to_value(&input).unwrap(),
            )
            .await
            .unwrap();
        let error =
            aum_compute::kinship::compute_grm_vanraden1(&matrix_from_request(&input).unwrap())
                .unwrap_err();
        let failed = store.fail(tenant, run.id, error.into()).await.unwrap();
        assert_eq!(failed.status, AnalysisRunStatus::Failed);
        assert!(failed.result.is_none());
        assert_eq!(failed.events.last().unwrap().event_type, "failed");
    }

    #[tokio::test]
    async fn submission_requires_tenant_and_run_permission() {
        let state = State(ApiState {
            store: Arc::new(InMemoryAnalysisRunStore::new()),
        });
        let denied = AuthenticatedUser {
            subject: "no-permission".into(),
            email: String::new(),
            issuer: "test".into(),
            tenant_claim: String::new(),
            tenant_id: Some(Uuid::now_v7()),
            permissions: vec![],
            is_admin: false,
        };
        let error = submit_grm(
            state.clone(),
            denied,
            Json(GrmRequest {
                individual_ids: vec!["line-1".into(), "line-2".into()],
                marker_ids: vec!["marker-1".into()],
                genotypes: vec![vec![0.0], vec![2.0]],
            }),
        )
        .await
        .unwrap_err();
        assert_eq!(error.status, StatusCode::FORBIDDEN);
        let no_tenant = AuthenticatedUser {
            subject: "no-tenant".into(),
            email: String::new(),
            issuer: "test".into(),
            tenant_claim: String::new(),
            tenant_id: None,
            permissions: vec![RUN_PERMISSION.into()],
            is_admin: false,
        };
        let error = submit_grm(
            state,
            no_tenant,
            Json(GrmRequest {
                individual_ids: vec!["line-1".into(), "line-2".into()],
                marker_ids: vec!["marker-1".into()],
                genotypes: vec![vec![0.0], vec![2.0]],
            }),
        )
        .await
        .unwrap_err();
        assert_eq!(error.status, StatusCode::FORBIDDEN);
    }
}
