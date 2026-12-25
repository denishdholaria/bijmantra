use axum::extract::{Path, State};
use axum::routing::{get, post};
use axum::{Json, Router};
use uuid::Uuid;

use crate::AppState;
use crate::Knowledge;
use crate::RegisterKnowledge;
use crate::RegisterReport;
use crate::Report;

#[derive(serde::Deserialize)]
struct PaginationParams {
    limit: Option<usize>,
    offset: Option<usize>,
}

/// Returns REST API routes for research entities.
pub fn routes(state: AppState) -> Router {
    Router::new()
        .route("/reports", post(create).get(list))
        .route("/reports/{id}", get(get_one).put(update).delete(delete_one))
        .route("/knowledge", post(create_knowledge).get(list_knowledge))
        .route(
            "/knowledge/{id}",
            get(get_knowledge)
                .put(update_knowledge)
                .delete(delete_knowledge),
        )
        .route("/knowledge-graph", get(kg_list))
        .route("/knowledge-graph/", get(kg_list))
        .route("/knowledge-graph/edges", get(kg_edges))
        .route("/knowledge-graph/facets", get(kg_facets))
        .route("/knowledge-graph/retrieval-diagnostics", get(kg_retrieval))
        .with_state(state)
}
#[utoipa::path(post, path = "/reports", request_body = RegisterReport, responses((status = 200, body = Report)))]
async fn create(
    State(s): State<AppState>,
    Json(i): Json<RegisterReport>,
) -> std::result::Result<Json<Report>, axum::http::StatusCode> {
    match s.store.register(i).await {
        Ok(x) => Ok(Json(x)),
        Err(_) => Err(axum::http::StatusCode::BAD_REQUEST),
    }
}
#[utoipa::path(get, path = "/reports/{id}", params(("id" = Uuid, Path)), responses((status = 200, body = Report), (status = 404)))]
async fn get_one(
    State(s): State<AppState>,
    Path(id): Path<Uuid>,
) -> std::result::Result<Json<Report>, axum::http::StatusCode> {
    match s.store.get(id).await {
        Ok(x) => Ok(Json(x)),
        Err(aum_contracts::ContractError::NotFound) => Err(axum::http::StatusCode::NOT_FOUND),
        Err(_) => Err(axum::http::StatusCode::INTERNAL_SERVER_ERROR),
    }
}
#[utoipa::path(get, path = "/reports", responses((status = 200, body = Vec<Report>)))]
async fn list(
    State(s): State<AppState>,
    axum::extract::Query(p): axum::extract::Query<PaginationParams>,
) -> std::result::Result<Json<Vec<Report>>, axum::http::StatusCode> {
    let limit = p.limit.unwrap_or(50).min(200);
    let offset = p.offset.unwrap_or(0);
    match s.store.list_paginated(limit, offset).await {
        Ok(v) => Ok(Json(v)),
        Err(_) => Err(axum::http::StatusCode::INTERNAL_SERVER_ERROR),
    }
}
#[utoipa::path(put, path = "/reports/{id}", params(("id" = Uuid, Path)), request_body = RegisterReport, responses((status = 200, body = Report), (status = 404)))]
async fn update(
    State(s): State<AppState>,
    Path(id): Path<Uuid>,
    Json(i): Json<RegisterReport>,
) -> std::result::Result<Json<Report>, axum::http::StatusCode> {
    match s.store.update(id, i).await {
        Ok(x) => Ok(Json(x)),
        Err(aum_contracts::ContractError::NotFound) => Err(axum::http::StatusCode::NOT_FOUND),
        Err(_) => Err(axum::http::StatusCode::BAD_REQUEST),
    }
}
#[utoipa::path(delete, path = "/reports/{id}", params(("id" = Uuid, Path)), responses((status = 204), (status = 404)))]
async fn delete_one(
    State(s): State<AppState>,
    Path(id): Path<Uuid>,
) -> std::result::Result<axum::http::StatusCode, axum::http::StatusCode> {
    match s.store.delete(id).await {
        Ok(()) => Ok(axum::http::StatusCode::NO_CONTENT),
        Err(aum_contracts::ContractError::NotFound) => Err(axum::http::StatusCode::NOT_FOUND),
        Err(_) => Err(axum::http::StatusCode::INTERNAL_SERVER_ERROR),
    }
}

async fn create_knowledge(
    State(s): State<AppState>,
    Json(i): Json<RegisterKnowledge>,
) -> std::result::Result<Json<Knowledge>, axum::http::StatusCode> {
    match s.knowledge_store.register(i).await {
        Ok(x) => Ok(Json(x)),
        Err(_) => Err(axum::http::StatusCode::BAD_REQUEST),
    }
}
async fn get_knowledge(
    State(s): State<AppState>,
    Path(id): Path<Uuid>,
) -> std::result::Result<Json<Knowledge>, axum::http::StatusCode> {
    match s.knowledge_store.get(id).await {
        Ok(x) => Ok(Json(x)),
        Err(aum_contracts::ContractError::NotFound) => Err(axum::http::StatusCode::NOT_FOUND),
        Err(_) => Err(axum::http::StatusCode::INTERNAL_SERVER_ERROR),
    }
}
async fn list_knowledge(
    State(s): State<AppState>,
    axum::extract::Query(p): axum::extract::Query<PaginationParams>,
) -> std::result::Result<Json<Vec<Knowledge>>, axum::http::StatusCode> {
    let limit = p.limit.unwrap_or(50).min(200);
    let offset = p.offset.unwrap_or(0);
    match s.knowledge_store.list_paginated(limit, offset).await {
        Ok(v) => Ok(Json(v)),
        Err(_) => Err(axum::http::StatusCode::INTERNAL_SERVER_ERROR),
    }
}
async fn update_knowledge(
    State(s): State<AppState>,
    Path(id): Path<Uuid>,
    Json(i): Json<RegisterKnowledge>,
) -> std::result::Result<Json<Knowledge>, axum::http::StatusCode> {
    match s.knowledge_store.update(id, i).await {
        Ok(x) => Ok(Json(x)),
        Err(aum_contracts::ContractError::NotFound) => Err(axum::http::StatusCode::NOT_FOUND),
        Err(_) => Err(axum::http::StatusCode::BAD_REQUEST),
    }
}
async fn delete_knowledge(
    State(s): State<AppState>,
    Path(id): Path<Uuid>,
) -> std::result::Result<axum::http::StatusCode, axum::http::StatusCode> {
    match s.knowledge_store.delete(id).await {
        Ok(()) => Ok(axum::http::StatusCode::NO_CONTENT),
        Err(aum_contracts::ContractError::NotFound) => Err(axum::http::StatusCode::NOT_FOUND),
        Err(_) => Err(axum::http::StatusCode::INTERNAL_SERVER_ERROR),
    }
}

#[allow(dead_code)]
async fn knowledge_list(State(s): State<AppState>) -> Json<serde_json::Value> {
    let items = s.knowledge_store.list().await.unwrap_or_default();
    Json(serde_json::json!({ "items": items }))
}

async fn kg_list(State(s): State<AppState>) -> Json<serde_json::Value> {
    let items = s.knowledge_store.list().await.unwrap_or_default();
    let nodes: Vec<serde_json::Value> = items
        .into_iter()
        .map(|k| serde_json::json!({"id": k.id, "label": k.name, "type": "knowledge"}))
        .collect();
    Json(serde_json::json!({ "nodes": nodes, "edges": [] }))
}

async fn kg_edges(State(_s): State<AppState>) -> Json<serde_json::Value> {
    Json(serde_json::json!([]))
}

async fn kg_facets(State(s): State<AppState>) -> Json<serde_json::Value> {
    let items = s.knowledge_store.list().await.unwrap_or_default();
    let mut categories: std::collections::HashMap<String, usize> = std::collections::HashMap::new();
    for k in items {
        *categories.entry(k.category).or_insert(0) += 1;
    }
    Json(serde_json::json!({
        "source_asset_types": categories,
        "target_asset_types": {},
        "relationship_types": {}
    }))
}

async fn kg_retrieval(
    State(s): State<AppState>,
    axum::extract::Query(p): axum::extract::Query<PaginationParams>,
) -> Json<serde_json::Value> {
    let limit = p.limit.unwrap_or(50).min(200);
    let offset = p.offset.unwrap_or(0);
    let all = s.knowledge_store.list().await.unwrap_or_default();
    let total = all.len();
    let page: Vec<_> = all.into_iter().skip(offset).take(limit).collect();
    Json(serde_json::json!({
        "items": page,
        "total": total,
        "limit": limit,
        "offset": offset,
        "diagnostics": { "count": total }
    }))
}

#[derive(utoipa::OpenApi)]
#[openapi(
    paths(create, get_one, list, update, delete_one),
    components(schemas(Report, RegisterReport))
)]
/// API documentation for research endpoints.
pub struct ApiDoc;
