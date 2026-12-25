use crate::{GwasResult, Qtl, RegisterGwasResult, RegisterQtl};
use aum_contracts::{RegisterVariant, Variant};
use axum::extract::{Path, State};
use axum::routing::{get, post};
use axum::{Json, Router};
use uuid::Uuid;

use crate::AppState;

/// Pagination query parameters for list endpoints.
#[derive(serde::Deserialize)]
#[allow(unused, dead_code)]
pub struct PaginationParams {
    limit: Option<usize>,
    offset: Option<usize>,
}

/// Returns REST routes for genomics entities.
pub fn routes(state: AppState) -> Router {
    Router::new()
        .route(
            "/genomics/variants",
            post(create_variant).get(list_variants),
        )
        .route(
            "/genomics/variants/{id}",
            get(get_variant).delete(delete_variant),
        )
        .route("/genomics/gwas", post(create_gwas).get(list_gwas))
        .route("/genomics/qtls", post(create_qtl).get(list_qtls))
        // adapter endpoints for frontend
        .route("/gwas", get(list_gwas_adapter))
        .route("/qtl-mapping/qtls", get(list_qtls_adapter))
        .route("/qtl-mapping/gwas", get(list_gwas_adapter))
        .route("/qtl-mapping/summary", get(qtl_summary_adapter))
        .with_state(state)
}

#[utoipa::path(post, path = "/genomics/variants", request_body = RegisterVariant, responses((status = 200, body = Variant), (status = 404)))]
async fn create_variant(
    State(s): State<AppState>,
    Json(i): Json<RegisterVariant>,
) -> std::result::Result<Json<Variant>, axum::http::StatusCode> {
    match s.store.register_variant(i).await {
        Ok(x) => Ok(Json(x)),
        Err(_) => Err(axum::http::StatusCode::BAD_REQUEST),
    }
}
#[utoipa::path(get, path = "/genomics/variants/{id}", params(("id" = Uuid, Path)), responses((status = 200, body = Variant), (status = 404)))]
async fn get_variant(
    State(s): State<AppState>,
    Path(id): Path<Uuid>,
) -> std::result::Result<Json<Variant>, axum::http::StatusCode> {
    match s.store.get_variant(id).await {
        Ok(x) => Ok(Json(x)),
        Err(aum_contracts::ContractError::NotFound) => Err(axum::http::StatusCode::NOT_FOUND),
        Err(_) => Err(axum::http::StatusCode::INTERNAL_SERVER_ERROR),
    }
}
async fn delete_variant(
    State(s): State<AppState>,
    Path(id): Path<Uuid>,
) -> std::result::Result<axum::http::StatusCode, axum::http::StatusCode> {
    match s.store.delete_variant(id).await {
        Ok(()) => Ok(axum::http::StatusCode::NO_CONTENT),
        Err(aum_contracts::ContractError::NotFound) => Err(axum::http::StatusCode::NOT_FOUND),
        Err(_) => Err(axum::http::StatusCode::INTERNAL_SERVER_ERROR),
    }
}
#[utoipa::path(get, path = "/genomics/variants", responses((status = 200, body = GwasResult), (status = 404)))]
async fn list_variants(
    State(s): State<AppState>,
    axum::extract::Query(p): axum::extract::Query<PaginationParams>,
) -> std::result::Result<Json<Vec<Variant>>, axum::http::StatusCode> {
    let limit = p.limit.unwrap_or(50).min(200);
    let offset = p.offset.unwrap_or(0);
    match s.store.list_variants_paginated(limit, offset).await {
        Ok(v) => Ok(Json(v)),
        Err(_) => Err(axum::http::StatusCode::INTERNAL_SERVER_ERROR),
    }
}
#[utoipa::path(post, path = "/genomics/gwas", request_body = RegisterGwasResult, responses((status = 200, body = GwasResult), (status = 404)))]
async fn create_gwas(
    State(s): State<AppState>,
    Json(i): Json<RegisterGwasResult>,
) -> std::result::Result<Json<GwasResult>, axum::http::StatusCode> {
    match s.store.register_gwas(i).await {
        Ok(x) => Ok(Json(x)),
        Err(_) => Err(axum::http::StatusCode::BAD_REQUEST),
    }
}
#[utoipa::path(get, path = "/genomics/gwas", responses((status = 200, body = Qtl), (status = 404)))]
async fn list_gwas(
    State(s): State<AppState>,
    axum::extract::Query(p): axum::extract::Query<PaginationParams>,
) -> std::result::Result<Json<Vec<GwasResult>>, axum::http::StatusCode> {
    let limit = p.limit.unwrap_or(50).min(200);
    let offset = p.offset.unwrap_or(0);
    match s.store.list_gwas_paginated(limit, offset).await {
        Ok(v) => Ok(Json(v)),
        Err(_) => Err(axum::http::StatusCode::INTERNAL_SERVER_ERROR),
    }
}
#[utoipa::path(post, path = "/genomics/qtls", request_body = RegisterQtl, responses((status = 200, body = Qtl), (status = 404)))]
async fn create_qtl(
    State(s): State<AppState>,
    Json(i): Json<RegisterQtl>,
) -> std::result::Result<Json<Qtl>, axum::http::StatusCode> {
    match s.store.register_qtl(i).await {
        Ok(x) => Ok(Json(x)),
        Err(_) => Err(axum::http::StatusCode::BAD_REQUEST),
    }
}
#[utoipa::path(get, path = "/genomics/qtls")]
async fn list_qtls(
    State(s): State<AppState>,
    axum::extract::Query(p): axum::extract::Query<PaginationParams>,
) -> std::result::Result<Json<Vec<Qtl>>, axum::http::StatusCode> {
    let limit = p.limit.unwrap_or(50).min(200);
    let offset = p.offset.unwrap_or(0);
    match s.store.list_qtls_paginated(limit, offset).await {
        Ok(v) => Ok(Json(v)),
        Err(_) => Err(axum::http::StatusCode::INTERNAL_SERVER_ERROR),
    }
}
// adapter handlers
async fn list_gwas_adapter(State(s): State<AppState>) -> Json<serde_json::Value> {
    let items = s.store.list_gwas().await.unwrap_or_default();
    Json(serde_json::json!({ "associations": items, "total": items.len() }))
}
async fn list_qtls_adapter(State(s): State<AppState>) -> Json<serde_json::Value> {
    let items = s.store.list_qtls().await.unwrap_or_default();
    Json(serde_json::json!({ "qtls": items, "traits": [], "total": items.len() }))
}
async fn qtl_summary_adapter(State(s): State<AppState>) -> Json<serde_json::Value> {
    let qtls = s.store.list_qtls().await.unwrap_or_default();
    Json(serde_json::json!({ "total_qtls": qtls.len() }))
}
#[derive(utoipa::OpenApi)]
#[openapi(paths(
    create_variant,
    list_variants,
    get_variant,
    create_gwas,
    list_gwas,
    create_qtl,
    list_qtls
))]
/// OpenAPI documentation for genomics routes.
pub struct ApiDoc;
