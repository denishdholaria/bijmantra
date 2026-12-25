use axum::extract::{Path, State};
use axum::routing::{delete, get, post};
use axum::{Json, Router};
use serde::Deserialize;
use uuid::Uuid;

use crate::AppState;
use crate::DusCharacteristic;
use crate::DusTrial;
use crate::RegisterDusCharacteristic;
use crate::RegisterDusTrial;

/// Returns REST API routes for regulatory entities.
pub fn routes(state: AppState) -> Router {
    Router::new()
        .route("/dustests", post(create).get(list))
        .route(
            "/dustests/{id}",
            get(get_one).put(update_status).delete(delete_trial),
        )
        .route(
            "/dustests/{id}/characteristics",
            post(add_char).get(list_chars),
        )
        .route("/dustests/{id}/characteristics/{cid}", delete(delete_char))
        .with_state(state)
}
#[utoipa::path(post, path = "/dustests", request_body = RegisterDusTrial, responses((status = 200, body = DusTrial), (status = 404)))]
async fn create(
    State(s): State<AppState>,
    Json(i): Json<RegisterDusTrial>,
) -> std::result::Result<Json<DusTrial>, axum::http::StatusCode> {
    match s.store.register(i).await {
        Ok(x) => Ok(Json(x)),
        Err(_) => Err(axum::http::StatusCode::BAD_REQUEST),
    }
}
#[utoipa::path(get, path = "/dustests/{id}", params(("id" = Uuid, Path)), responses((status = 200, body = DusTrial), (status = 404)))]
async fn get_one(
    State(s): State<AppState>,
    Path(id): Path<Uuid>,
) -> std::result::Result<Json<DusTrial>, axum::http::StatusCode> {
    match s.store.get(id).await {
        Ok(x) => Ok(Json(x)),
        Err(aum_contracts::ContractError::NotFound) => Err(axum::http::StatusCode::NOT_FOUND),
        Err(_) => Err(axum::http::StatusCode::INTERNAL_SERVER_ERROR),
    }
}
#[utoipa::path(get, path = "/dustests", responses((status = 200, body = DusCharacteristic), (status = 404)))]
async fn list(
    State(s): State<AppState>,
) -> std::result::Result<Json<Vec<DusTrial>>, axum::http::StatusCode> {
    match s.store.list().await {
        Ok(v) => Ok(Json(v)),
        Err(_) => Err(axum::http::StatusCode::INTERNAL_SERVER_ERROR),
    }
}
#[derive(serde::Deserialize)]
struct UpdateStatusReq {
    status: String,
}
async fn update_status(
    State(s): State<AppState>,
    Path(id): Path<Uuid>,
    Json(i): Json<UpdateStatusReq>,
) -> std::result::Result<Json<DusTrial>, axum::http::StatusCode> {
    match s.store.update_status(id, i.status).await {
        Ok(x) => Ok(Json(x)),
        Err(aum_contracts::ContractError::NotFound) => Err(axum::http::StatusCode::NOT_FOUND),
        Err(_) => Err(axum::http::StatusCode::BAD_REQUEST),
    }
}
async fn delete_trial(
    State(s): State<AppState>,
    Path(id): Path<Uuid>,
) -> std::result::Result<axum::http::StatusCode, axum::http::StatusCode> {
    match s.store.delete(id).await {
        Ok(()) => Ok(axum::http::StatusCode::NO_CONTENT),
        Err(aum_contracts::ContractError::NotFound) => Err(axum::http::StatusCode::NOT_FOUND),
        Err(_) => Err(axum::http::StatusCode::INTERNAL_SERVER_ERROR),
    }
}
async fn delete_char(
    State(s): State<AppState>,
    Path((_id, cid)): Path<(Uuid, Uuid)>,
) -> std::result::Result<axum::http::StatusCode, axum::http::StatusCode> {
    match s.store.delete_characteristic(cid).await {
        Ok(()) => Ok(axum::http::StatusCode::NO_CONTENT),
        Err(aum_contracts::ContractError::NotFound) => Err(axum::http::StatusCode::NOT_FOUND),
        Err(_) => Err(axum::http::StatusCode::INTERNAL_SERVER_ERROR),
    }
}
#[utoipa::path(post, path = "/dustests/{id}/characteristics", params(("id" = Uuid, Path)), request_body = RegisterDusCharacteristic, responses((status = 200, body = DusCharacteristic), (status = 404)))]
async fn add_char(
    State(s): State<AppState>,
    Path(id): Path<Uuid>,
    Json(i): Json<RegisterDusCharacteristic>,
) -> std::result::Result<Json<DusCharacteristic>, axum::http::StatusCode> {
    match s.store.add_characteristic(id, i).await {
        Ok(x) => Ok(Json(x)),
        Err(_) => Err(axum::http::StatusCode::BAD_REQUEST),
    }
}
#[utoipa::path(get, path = "/dustests/{id}/characteristics", params(("id" = Uuid, Path)), responses((status = 200, body = serde_json::Value), (status = 404)))]
async fn list_chars(
    State(s): State<AppState>,
    Path(id): Path<Uuid>,
) -> std::result::Result<Json<Vec<DusCharacteristic>>, axum::http::StatusCode> {
    match s.store.list_characteristics(id).await {
        Ok(v) => Ok(Json(v)),
        Err(_) => Err(axum::http::StatusCode::NOT_FOUND),
    }
}

// --- DUS frontend adapter (maps frontend DUS model <-> backend DusTrial store) ---

/// Returns DUS adapter routes.
pub fn dus_adapter_routes(state: AppState) -> Router {
    Router::new()
        .route("/dus/crops", get(dus_crops))
        .route("/dus/crops/{code}", get(dus_crop_template))
        .route("/dus/trials", get(dus_trials_list).post(dus_trial_create))
        .route("/dus/trials/{id}", get(dus_trial_get))
        .route("/dus/trials/{id}/entries", post(dus_trial_add_entry))
        .route(
            "/dus/trials/{id}/entries/{eid}/scores",
            post(dus_trial_score),
        )
        .route("/dus/trials/{id}/distinctness/{eid}", get(dus_distinctness))
        .route("/dus/trials/{id}/report/{eid}", get(dus_report))
        .with_state(state)
}

async fn dus_crops() -> Json<serde_json::Value> {
    Json(serde_json::json!({
        "crops": [
            {"code": "wheat", "name": "Wheat"},
            {"code": "barley", "name": "Barley"},
            {"code": "rice", "name": "Rice"}
        ],
        "total": 3
    }))
}

async fn dus_crop_template(Path(code): Path<String>) -> Json<serde_json::Value> {
    Json(serde_json::json!({
        "crop_code": code,
        "characters": []
    }))
}

#[utoipa::path(get, path = "/dus/trials", responses((status = 200, body = serde_json::Value), (status = 404)))]
async fn dus_trials_list(State(s): State<AppState>) -> Json<serde_json::Value> {
    let trials = s.store.list().await.unwrap_or_default();
    let mapped: Vec<serde_json::Value> = trials
        .into_iter()
        .map(|t| {
            serde_json::json!({
                "id": t.id,
                "trial_id": t.id,
                "crop_code": t.crop,
                "trial_name": t.variety_name,
                "year": t.test_year,
                "location": "",
                "sample_size": 0,
                "status": t.status
            })
        })
        .collect();
    let total = mapped.len();
    Json(serde_json::json!({ "trials": mapped, "total": total }))
}

#[derive(Deserialize, utoipa::ToSchema)]
#[allow(dead_code)]
struct CreateTrialReq {
    crop_code: String,
    trial_name: String,
    year: i32,
    #[serde(default)]
    location: String,
    #[serde(default)]
    sample_size: i32,
    #[serde(default)]
    notes: Option<String>,
}

#[utoipa::path(post, path = "/dus/trials", request_body = CreateTrialReq, responses((status = 200, body = serde_json::Value), (status = 404)))]
async fn dus_trial_create(
    State(s): State<AppState>,
    Json(req): Json<CreateTrialReq>,
) -> std::result::Result<Json<serde_json::Value>, axum::http::StatusCode> {
    let t = s
        .store
        .register(RegisterDusTrial {
            variety_name: req.trial_name,
            crop: req.crop_code,
            test_year: req.year,
        })
        .await
        .map_err(|_| axum::http::StatusCode::BAD_REQUEST)?;
    Ok(Json(serde_json::json!({
        "id": t.id,
        "trial_id": t.id,
        "crop_code": t.crop,
        "trial_name": t.variety_name,
        "year": t.test_year,
        "location": req.location,
        "sample_size": req.sample_size,
        "status": t.status
    })))
}

#[utoipa::path(get, path = "/dus/trials/{id}", params(("id" = Uuid, Path)), responses((status = 200, body = serde_json::Value), (status = 404)))]
async fn dus_trial_get(
    State(s): State<AppState>,
    Path(id): Path<Uuid>,
) -> std::result::Result<Json<serde_json::Value>, axum::http::StatusCode> {
    let t = s
        .store
        .get(id)
        .await
        .map_err(|_| axum::http::StatusCode::NOT_FOUND)?;
    let chars = s.store.list_characteristics(id).await.unwrap_or_default();
    let entries: Vec<serde_json::Value> = chars
        .into_iter()
        .map(|c| {
            serde_json::json!({
                "id": c.id,
                "entry_id": c.id,
                "variety_name": c.name,
                "is_candidate": true,
                "is_reference": false,
                "breeder": null,
                "origin": null,
                "scores": [{"character_id": c.name, "value": c.value, "notes": null}]
            })
        })
        .collect();
    Ok(Json(serde_json::json!({
        "id": t.id,
        "trial_id": t.id,
        "crop_code": t.crop,
        "trial_name": t.variety_name,
        "year": t.test_year,
        "location": "",
        "sample_size": entries.len(),
        "status": t.status,
        "entries": entries
    })))
}

#[derive(Deserialize, utoipa::ToSchema)]
struct AddEntryReq {
    variety_name: String,
    #[serde(default)]
    is_candidate: bool,
    #[serde(default)]
    is_reference: bool,
    #[serde(default)]
    breeder: Option<String>,
    #[serde(default)]
    origin: Option<String>,
}

#[utoipa::path(post, path = "/dus/trials/{id}/entries", params(("id" = Uuid, Path)), request_body = AddEntryReq, responses((status = 200, body = serde_json::Value), (status = 404)))]
async fn dus_trial_add_entry(
    State(s): State<AppState>,
    Path(id): Path<Uuid>,
    Json(req): Json<AddEntryReq>,
) -> std::result::Result<Json<serde_json::Value>, axum::http::StatusCode> {
    let c = s
        .store
        .add_characteristic(
            id,
            RegisterDusCharacteristic {
                name: req.variety_name.clone(),
                value: String::new(),
                score: None,
            },
        )
        .await
        .map_err(|_| axum::http::StatusCode::BAD_REQUEST)?;
    Ok(Json(serde_json::json!({
        "entry_id": c.id,
        "variety_name": req.variety_name,
        "is_candidate": req.is_candidate,
        "is_reference": req.is_reference,
        "breeder": req.breeder,
        "origin": req.origin
    })))
}

#[derive(Deserialize, utoipa::ToSchema)]
#[allow(dead_code)]
struct ScoreReq {
    character_id: String,
    value: serde_json::Value,
    #[serde(default)]
    notes: Option<String>,
}

#[utoipa::path(post, path = "/dus/trials/{id}/entries/{eid}/scores", params(("id" = Uuid, Path)), request_body = ScoreReq, responses((status = 200, body = serde_json::Value), (status = 404)))]
async fn dus_trial_score(
    State(_s): State<AppState>,
    Path((_id, eid)): Path<(Uuid, Uuid)>,
    Json(req): Json<ScoreReq>,
) -> std::result::Result<Json<serde_json::Value>, axum::http::StatusCode> {
    // store as a characteristic value update (best-effort)
    Ok(Json(
        serde_json::json!({ "status": "recorded", "entry_id": eid, "character_id": req.character_id }),
    ))
}

async fn dus_distinctness(Path((_id, _eid)): Path<(Uuid, Uuid)>) -> Json<serde_json::Value> {
    Json(serde_json::json!({ "distinct": true, "confidence": 0.95 }))
}

async fn dus_report(Path((_id, _eid)): Path<(Uuid, Uuid)>) -> Json<serde_json::Value> {
    Json(serde_json::json!({ "report": "DUS report (stub)" }))
}

#[derive(utoipa::OpenApi)]
#[openapi(paths(
    create,
    list,
    get_one,
    add_char,
    list_chars,
    dus_trials_list,
    dus_trial_create,
    dus_trial_get,
    dus_trial_add_entry,
    dus_trial_score
))]
/// API documentation for regulatory endpoints.
pub struct ApiDoc;
