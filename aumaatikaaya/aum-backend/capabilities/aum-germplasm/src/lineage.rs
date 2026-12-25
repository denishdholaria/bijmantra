use aum_contracts::ContractError;
use aum_gateway::{AuthenticatedUser, HttpError};
use axum::extract::{Path, State};
use axum::http::StatusCode;
use axum::routing::{get, post};
use axum::{Json, Router};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::{AppState, PgGermplasmStore};

#[derive(Deserialize, Serialize)]
pub(crate) struct Actor {
    pub(crate) issuer: String,
    pub(crate) subject: String,
    pub(crate) email: String,
}

#[derive(Deserialize)]
pub(crate) struct PlanInput {
    pub(crate) request_id: Uuid,
    pub(crate) crossing_project_id: Uuid,
    pub(crate) parent1_id: Uuid,
    pub(crate) parent2_id: Uuid,
    pub(crate) method: String,
}

#[derive(Deserialize)]
pub(crate) struct ExecutionInput {
    pub(crate) request_id: Uuid,
    pub(crate) name: String,
    pub(crate) offspring_number: String,
    pub(crate) offspring_name: Option<String>,
}

#[derive(Deserialize)]
pub(crate) struct CorrectionInput {
    pub(crate) request_id: Uuid,
    pub(crate) expected_revision: i32,
    pub(crate) parent1_id: Uuid,
    pub(crate) parent2_id: Uuid,
    pub(crate) reason: String,
}

#[derive(Deserialize, Serialize)]
pub(crate) struct Plan {
    pub(crate) id: Uuid,
    pub(crate) crossing_project_id: Uuid,
    pub(crate) project_name: String,
    pub(crate) program_id: Uuid,
    pub(crate) parent1_id: Uuid,
    pub(crate) parent2_id: Uuid,
    pub(crate) method: String,
    pub(crate) created_by: Actor,
    pub(crate) created_at_ms: i64,
    pub(crate) execution: Option<Execution>,
}

#[derive(Deserialize, Serialize)]
pub(crate) struct Execution {
    pub(crate) cross_id: Uuid,
    pub(crate) pedigree_id: Uuid,
    pub(crate) offspring_id: Uuid,
    pub(crate) name: String,
    pub(crate) offspring_number: String,
    pub(crate) offspring_name: Option<String>,
    pub(crate) current_parent1_id: Uuid,
    pub(crate) current_parent2_id: Uuid,
    pub(crate) revision: i32,
    pub(crate) actor: Actor,
    pub(crate) executed_at_ms: i64,
}

#[derive(Deserialize, Serialize)]
pub(crate) struct Correction {
    pub(crate) revision: i32,
    pub(crate) previous_parent1_id: Uuid,
    pub(crate) previous_parent2_id: Uuid,
    pub(crate) parent1_id: Uuid,
    pub(crate) parent2_id: Uuid,
    pub(crate) reason: String,
    pub(crate) actor: Actor,
    pub(crate) changed_at_ms: i64,
}

#[derive(Default)]
pub(crate) struct PlanFilters {
    pub(crate) id: Option<Uuid>,
    pub(crate) project_id: Option<Uuid>,
    pub(crate) cross_id: Option<Uuid>,
    pub(crate) executed_only: bool,
}

pub(crate) fn routes() -> Router<AppState> {
    Router::new()
        .route("/germplasm/lineage/plans", get(list).post(plan))
        .route("/germplasm/lineage/plans/{id}", get(detail))
        .route("/germplasm/lineage/plans/{id}/execute", post(execute))
        .route(
            "/germplasm/lineage/plans/{id}/corrections",
            get(history).post(correct),
        )
}

pub(crate) fn access<'a>(
    state: &'a AppState,
    user: &AuthenticatedUser,
    permission: &str,
) -> Result<(Uuid, &'a PgGermplasmStore), HttpError> {
    let tenant = user
        .tenant_id
        .filter(|_| user.permissions.iter().any(|p| p == permission))
        .ok_or(StatusCode::FORBIDDEN)?;
    let store = state
        .lineage
        .as_deref()
        .ok_or(StatusCode::SERVICE_UNAVAILABLE)?;
    Ok((tenant, store))
}

fn error(problem: ContractError) -> HttpError {
    let (code, message) = match problem {
        ContractError::Invalid(message) => (StatusCode::BAD_REQUEST, message),
        ContractError::Conflict(message) => (StatusCode::CONFLICT, message),
        ContractError::NotFound => (StatusCode::NOT_FOUND, "Cross plan unavailable".into()),
        ContractError::Internal(_) => (
            StatusCode::INTERNAL_SERVER_ERROR,
            "Cross workflow failed".into(),
        ),
    };
    HttpError::new((code, Json(serde_json::json!({"error":{"message":message}}))))
}

fn actor(user: AuthenticatedUser) -> Actor {
    Actor {
        issuer: user.issuer,
        subject: user.subject,
        email: user.email,
    }
}

async fn list(
    State(s): State<AppState>,
    user: AuthenticatedUser,
) -> Result<Json<Vec<Plan>>, HttpError> {
    let (tenant, store) = access(&s, &user, "germplasm:accession:read")?;
    store
        .lineage_plans(tenant, None, 100, 0)
        .await
        .map(|(_, rows)| Json(rows))
        .map_err(error)
}

async fn detail(
    State(s): State<AppState>,
    user: AuthenticatedUser,
    Path(id): Path<Uuid>,
) -> Result<Json<Plan>, HttpError> {
    let (tenant, store) = access(&s, &user, "germplasm:accession:read")?;
    store
        .lineage_plans(tenant, Some(id), 1, 0)
        .await
        .map_err(error)?
        .1
        .pop()
        .map(Json)
        .ok_or_else(|| error(ContractError::NotFound))
}

async fn plan(
    State(s): State<AppState>,
    user: AuthenticatedUser,
    Json(input): Json<PlanInput>,
) -> Result<Json<Plan>, HttpError> {
    let (tenant, store) = access(&s, &user, "germplasm:accession:write")?;
    store
        .create_lineage_plan(tenant, input, actor(user))
        .await
        .map(Json)
        .map_err(error)
}

async fn execute(
    State(s): State<AppState>,
    user: AuthenticatedUser,
    Path(id): Path<Uuid>,
    Json(input): Json<ExecutionInput>,
) -> Result<Json<Execution>, HttpError> {
    let (tenant, store) = access(&s, &user, "germplasm:accession:write")?;
    store
        .execute_lineage_plan(tenant, id, input, actor(user))
        .await
        .map(Json)
        .map_err(error)
}

async fn history(
    State(s): State<AppState>,
    user: AuthenticatedUser,
    Path(id): Path<Uuid>,
) -> Result<Json<Vec<Correction>>, HttpError> {
    let (tenant, store) = access(&s, &user, "germplasm:accession:read")?;
    store
        .lineage_history(tenant, id)
        .await
        .map(Json)
        .map_err(error)
}

async fn correct(
    State(s): State<AppState>,
    user: AuthenticatedUser,
    Path(id): Path<Uuid>,
    Json(input): Json<CorrectionInput>,
) -> Result<Json<Correction>, HttpError> {
    let (tenant, store) = access(&s, &user, "germplasm:accession:write")?;
    store
        .correct_lineage(tenant, id, input, actor(user))
        .await
        .map(Json)
        .map_err(error)
}
