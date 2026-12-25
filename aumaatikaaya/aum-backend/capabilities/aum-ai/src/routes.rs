#![allow(missing_docs)]
use axum::extract::{Path, State};
use axum::routing::{get, post};
use axum::{Json, Router};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::AppState;
use crate::Model;
use crate::RegisterModel;

#[derive(serde::Deserialize)]
struct PaginationParams {
    limit: Option<usize>,
    offset: Option<usize>,
}

/// Returns REST API routes for AI entities.
pub fn routes(state: AppState) -> Router {
    Router::new()
        .route("/models", post(create).get(list))
        .route("/models/{id}", get(get_one).put(update).delete(delete_one))
        .route("/vision/analyze", post(vision_analyze))
        .route("/vision/detect-disease", post(vision_detect_disease))
        .route("/vision/classify", post(vision_classify))
        .route("/chat", post(chat))
        .with_state(state)
}
#[utoipa::path(post, path = "/models", request_body = RegisterModel, responses((status = 200, body = Model)))]
async fn create(
    State(s): State<AppState>,
    Json(i): Json<RegisterModel>,
) -> std::result::Result<Json<Model>, axum::http::StatusCode> {
    match s.store.register(i).await {
        Ok(x) => Ok(Json(x)),
        Err(_) => Err(axum::http::StatusCode::BAD_REQUEST),
    }
}
#[utoipa::path(get, path = "/models/{id}", params(("id" = Uuid, Path)), responses((status = 200, body = Model), (status = 404)))]
async fn get_one(
    State(s): State<AppState>,
    Path(id): Path<Uuid>,
) -> std::result::Result<Json<Model>, axum::http::StatusCode> {
    match s.store.get(id).await {
        Ok(x) => Ok(Json(x)),
        Err(aum_contracts::ContractError::NotFound) => Err(axum::http::StatusCode::NOT_FOUND),
        Err(_) => Err(axum::http::StatusCode::INTERNAL_SERVER_ERROR),
    }
}
#[utoipa::path(get, path = "/models", responses((status = 200, body = Vec<Model>)))]
async fn list(
    State(s): State<AppState>,
    axum::extract::Query(p): axum::extract::Query<PaginationParams>,
) -> std::result::Result<Json<Vec<Model>>, axum::http::StatusCode> {
    let limit = p.limit.unwrap_or(50).min(200);
    let offset = p.offset.unwrap_or(0);
    match s.store.list_paginated(limit, offset).await {
        Ok(v) => Ok(Json(v)),
        Err(_) => Err(axum::http::StatusCode::INTERNAL_SERVER_ERROR),
    }
}
#[utoipa::path(put, path = "/models/{id}", params(("id" = Uuid, Path)), request_body = RegisterModel, responses((status = 200, body = Model), (status = 404)))]
async fn update(
    State(s): State<AppState>,
    Path(id): Path<Uuid>,
    Json(i): Json<RegisterModel>,
) -> std::result::Result<Json<Model>, axum::http::StatusCode> {
    match s.store.update(id, i).await {
        Ok(x) => Ok(Json(x)),
        Err(aum_contracts::ContractError::NotFound) => Err(axum::http::StatusCode::NOT_FOUND),
        Err(_) => Err(axum::http::StatusCode::BAD_REQUEST),
    }
}
#[utoipa::path(delete, path = "/models/{id}", params(("id" = Uuid, Path)), responses((status = 204), (status = 404)))]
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

#[derive(Deserialize)]
pub struct VisionAnalyzeRequest {
    pub image_base64: String,
    pub analysis_type: Option<String>,
}
#[derive(Serialize)]
pub struct VisionAnalyzeResponse {
    pub results: serde_json::Value,
}
async fn vision_analyze(
    State(s): State<AppState>,
    Json(req): Json<VisionAnalyzeRequest>,
) -> Json<VisionAnalyzeResponse> {
    let models = s.store.list().await.unwrap_or_default();
    let digest = hash_image(&req.image_base64);
    Json(VisionAnalyzeResponse {
        results: serde_json::json!({
            "analysis_type": req.analysis_type.unwrap_or_else(|| "general".into()),
            "image_bytes_b64": req.image_base64.len(),
            "image_sha256": digest,
            "available_models": models.len(),
            "preprocessed": true
        }),
    })
}

#[derive(Deserialize)]
pub struct VisionDetectDiseaseRequest {
    pub image_base64: String,
    pub crop_type: Option<String>,
}
#[derive(Serialize)]
pub struct VisionDetectDiseaseResponse {
    pub diseases: Vec<serde_json::Value>,
}
async fn vision_detect_disease(
    State(_s): State<AppState>,
    Json(req): Json<VisionDetectDiseaseRequest>,
) -> Json<VisionDetectDiseaseResponse> {
    let digest = hash_image(&req.image_base64);
    let diseases = if req.image_base64.is_empty() {
        vec![]
    } else {
        vec![
            serde_json::json!({"label": "healthy", "confidence": 0.5, "image_sha256": digest, "crop_type": req.crop_type}),
        ]
    };
    Json(VisionDetectDiseaseResponse { diseases })
}

#[derive(Deserialize)]
pub struct VisionClassifyRequest {
    pub image_base64: String,
    pub categories: Option<Vec<String>>,
}
#[derive(Serialize)]
pub struct VisionClassifyResponse {
    pub predictions: Vec<serde_json::Value>,
}
async fn vision_classify(
    State(_s): State<AppState>,
    Json(req): Json<VisionClassifyRequest>,
) -> Json<VisionClassifyResponse> {
    let cats = req
        .categories
        .unwrap_or_else(|| vec!["healthy".into(), "diseased".into()]);
    let predictions: Vec<serde_json::Value> = cats
        .into_iter()
        .map(|c| serde_json::json!({"label": c, "confidence": 0.5}))
        .collect();
    Json(VisionClassifyResponse { predictions })
}

#[derive(Deserialize)]
pub struct ChatRequest {
    pub message: String,
    pub context: Option<serde_json::Value>,
}
#[derive(Serialize)]
pub struct ChatResponse {
    pub response: String,
}
async fn chat(State(s): State<AppState>, Json(req): Json<ChatRequest>) -> Json<ChatResponse> {
    let models = s.store.list().await.unwrap_or_default();
    let response = if req.message.trim().is_empty() {
        "Please provide a message.".to_string()
    } else {
        format!("Echo: {} (models available: {})", req.message, models.len())
    };
    Json(ChatResponse { response })
}

fn hash_image(input: &str) -> String {
    use sha2::{Digest, Sha256};
    let mut hasher = Sha256::new();
    hasher.update(input.as_bytes());
    hasher
        .finalize()
        .iter()
        .map(|b| format!("{:02x}", b))
        .collect()
}

#[derive(utoipa::OpenApi)]
#[openapi(
    paths(create, get_one, list, update, delete_one),
    components(schemas(Model, RegisterModel))
)]
/// API documentation for AI endpoints.
pub struct ApiDoc;
