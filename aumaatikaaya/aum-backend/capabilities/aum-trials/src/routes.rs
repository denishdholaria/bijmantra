use aum_contracts::{RegisterTrial, Trial, UpdateTrial};
use aum_gateway::AuthenticatedUser;
use axum::extract::{Path, State};
use axum::http::StatusCode;
use axum::routing::{get, post};
use axum::{Json, Router};
use uuid::Uuid;

use crate::AppState;

#[derive(serde::Deserialize)]
struct PaginationParams {
    limit: Option<usize>,
    offset: Option<usize>,
}

/// Returns REST API routes for trial entities.
pub fn routes(state: AppState) -> Router {
    Router::new()
        .route("/trials", post(create).get(list))
        .route("/trials/{id}", get(get_one).put(update).delete(delete_one))
        .with_state(state)
}
async fn create(
    State(s): State<AppState>,
    user: AuthenticatedUser,
    Json(i): Json<RegisterTrial>,
) -> std::result::Result<Json<Trial>, axum::http::StatusCode> {
    let tenant_id = user
        .tenant_id
        .filter(|tenant| !tenant.is_nil())
        .ok_or(StatusCode::FORBIDDEN)?;
    match s.store.register(tenant_id, i).await {
        Ok(x) => Ok(Json(x)),
        Err(_) => Err(axum::http::StatusCode::BAD_REQUEST),
    }
}
async fn get_one(
    State(s): State<AppState>,
    user: AuthenticatedUser,
    Path(id): Path<Uuid>,
) -> std::result::Result<Json<Trial>, axum::http::StatusCode> {
    let tenant_id = user
        .tenant_id
        .filter(|tenant| !tenant.is_nil())
        .ok_or(StatusCode::FORBIDDEN)?;
    match s.store.get(tenant_id, id).await {
        Ok(x) => Ok(Json(x)),
        Err(aum_contracts::ContractError::NotFound) => Err(axum::http::StatusCode::NOT_FOUND),
        Err(_) => Err(axum::http::StatusCode::INTERNAL_SERVER_ERROR),
    }
}
async fn list(
    State(s): State<AppState>,
    user: AuthenticatedUser,
    axum::extract::Query(p): axum::extract::Query<PaginationParams>,
) -> std::result::Result<Json<Vec<Trial>>, axum::http::StatusCode> {
    let limit = p.limit.unwrap_or(50).min(200);
    let offset = p.offset.unwrap_or(0);
    let tenant_id = user
        .tenant_id
        .filter(|tenant| !tenant.is_nil())
        .ok_or(StatusCode::FORBIDDEN)?;
    match s.store.list_paginated(tenant_id, limit, offset).await {
        Ok(v) => Ok(Json(v)),
        Err(_) => Err(axum::http::StatusCode::INTERNAL_SERVER_ERROR),
    }
}
async fn update(
    State(s): State<AppState>,
    user: AuthenticatedUser,
    Path(id): Path<Uuid>,
    Json(i): Json<UpdateTrial>,
) -> std::result::Result<Json<Trial>, axum::http::StatusCode> {
    let tenant_id = user
        .tenant_id
        .filter(|tenant| !tenant.is_nil())
        .ok_or(StatusCode::FORBIDDEN)?;
    match s.store.update(tenant_id, id, i).await {
        Ok(x) => Ok(Json(x)),
        Err(aum_contracts::ContractError::NotFound) => Err(axum::http::StatusCode::NOT_FOUND),
        Err(_) => Err(axum::http::StatusCode::BAD_REQUEST),
    }
}
async fn delete_one(
    State(s): State<AppState>,
    user: AuthenticatedUser,
    Path(id): Path<Uuid>,
) -> std::result::Result<axum::http::StatusCode, axum::http::StatusCode> {
    let tenant_id = user
        .tenant_id
        .filter(|tenant| !tenant.is_nil())
        .ok_or(StatusCode::FORBIDDEN)?;
    match s.store.delete(tenant_id, id).await {
        Ok(()) => Ok(axum::http::StatusCode::NO_CONTENT),
        Err(aum_contracts::ContractError::NotFound) => Err(axum::http::StatusCode::NOT_FOUND),
        Err(_) => Err(axum::http::StatusCode::INTERNAL_SERVER_ERROR),
    }
}
