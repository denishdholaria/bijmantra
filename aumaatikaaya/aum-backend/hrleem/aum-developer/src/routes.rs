use axum::extract::{Path, State};
use axum::routing::{get, post};
use axum::{Json, Router};
use uuid::Uuid;

use crate::AppState;
use crate::RegisterTool;
use crate::Tool;

/// Returns REST API routes for developer entities.
pub fn routes(state: AppState) -> Router {
    Router::new()
        .route("/tools", post(create).get(list))
        .route("/tools/{id}", get(get_one))
        .with_state(state)
}
#[utoipa::path(post, path = "/tools", request_body = RegisterTool, responses((status = 200, body = Tool), (status = 404)))]
async fn create(
    State(s): State<AppState>,
    Json(i): Json<RegisterTool>,
) -> std::result::Result<Json<Tool>, axum::http::StatusCode> {
    match s.store.register(i).await {
        Ok(x) => Ok(Json(x)),
        Err(_) => Err(axum::http::StatusCode::BAD_REQUEST),
    }
}
#[utoipa::path(get, path = "/tools/{id}", params(("id" = Uuid, Path)), responses((status = 200, body = Tool), (status = 404)))]
async fn get_one(
    State(s): State<AppState>,
    Path(id): Path<Uuid>,
) -> std::result::Result<Json<Tool>, axum::http::StatusCode> {
    match s.store.get(id).await {
        Ok(x) => Ok(Json(x)),
        Err(aum_contracts::ContractError::NotFound) => Err(axum::http::StatusCode::NOT_FOUND),
        Err(_) => Err(axum::http::StatusCode::INTERNAL_SERVER_ERROR),
    }
}
#[utoipa::path(get, path = "/tools", responses((status = 200, body = Vec<Tool>)))]
async fn list(
    State(s): State<AppState>,
) -> std::result::Result<Json<Vec<Tool>>, axum::http::StatusCode> {
    match s.store.list().await {
        Ok(v) => Ok(Json(v)),
        Err(_) => Err(axum::http::StatusCode::INTERNAL_SERVER_ERROR),
    }
}

#[derive(utoipa::OpenApi)]
#[openapi(paths(create, list, get_one))]
/// API documentation for developer endpoints.
pub struct ApiDoc;
