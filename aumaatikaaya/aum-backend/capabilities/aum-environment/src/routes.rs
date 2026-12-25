use axum::extract::{Path, State};
use axum::routing::{get, post};
use axum::{Json, Router};
use serde::Deserialize;
use uuid::Uuid;

use crate::AppState;
use crate::RegisterSoilProfile;
use crate::RegisterStation;
use crate::RegisterWeatherObservation;
use crate::SoilProfile;
use crate::Station;
use crate::WeatherObservation;

#[derive(serde::Deserialize)]
#[allow(unused, dead_code, missing_docs)]
pub struct PaginationParams {
    limit: Option<usize>,
    offset: Option<usize>,
}

/// Returns REST API routes for environment entities.
pub fn routes(state: AppState) -> Router {
    Router::new()
        .route("/stations", post(create_station).get(list_stations))
        .route("/stations/{id}", get(get_station))
        .route(
            "/stations/{id}/weather",
            post(add_weather).get(list_weather),
        )
        .route("/soil-profiles", post(create_soil).get(list_soil))
        .route(
            "/field-environment/soil-profiles",
            get(fe_soil_list).post(fe_soil_create),
        )
        .route("/field-environment/soil-profiles/{id}", get(fe_soil_get))
        .route(
            "/sensors/devices",
            get(sensor_devices_list).post(sensor_device_create),
        )
        .route("/sensors/devices/{id}", get(sensor_device_get))
        .route("/sensors/devices/{id}/status", get(sensor_device_status))
        // Frontend-facing aliases
        .route("/field-environment/soil-textures", get(fe_soil_textures))
        .route(
            "/field-environment/input-logs",
            get(fe_input_logs_list).post(fe_input_logs_create),
        )
        .route(
            "/field-environment/irrigation",
            get(fe_irrigation_list).post(fe_irrigation_create),
        )
        .route(
            "/field-environment/irrigation/summary/{id}",
            get(fe_irrigation_summary),
        )
        .route(
            "/field-environment/field-history/{id}",
            get(fe_field_history),
        )
        .route(
            "/field-environment/irrigation-types",
            get(fe_irrigation_types),
        )
        .route("/weather/stations", get(list_stations).post(create_station))
        .route("/weather/stations/{id}", get(get_station))
        .route(
            "/weather/stations/{id}/weather",
            get(list_weather).post(add_weather),
        )
        .with_state(state)
}
#[utoipa::path(post, path = "/stations", request_body = RegisterStation, responses((status = 200, body = Station), (status = 404)))]
async fn create_station(
    State(s): State<AppState>,
    Json(i): Json<RegisterStation>,
) -> std::result::Result<Json<Station>, axum::http::StatusCode> {
    match s.store.register(i).await {
        Ok(x) => Ok(Json(x)),
        Err(_) => Err(axum::http::StatusCode::BAD_REQUEST),
    }
}
#[utoipa::path(get, path = "/stations/{id}", params(("id" = Uuid, Path)), responses((status = 200, body = Station), (status = 404)))]
async fn get_station(
    State(s): State<AppState>,
    Path(id): Path<Uuid>,
) -> std::result::Result<Json<Station>, axum::http::StatusCode> {
    match s.store.get(id).await {
        Ok(x) => Ok(Json(x)),
        Err(aum_contracts::ContractError::NotFound) => Err(axum::http::StatusCode::NOT_FOUND),
        Err(_) => Err(axum::http::StatusCode::INTERNAL_SERVER_ERROR),
    }
}
#[utoipa::path(get, path = "/stations", responses((status = 200, body = WeatherObservation), (status = 404)))]
async fn list_stations(
    State(s): State<AppState>,
    axum::extract::Query(p): axum::extract::Query<PaginationParams>,
) -> std::result::Result<Json<Vec<Station>>, axum::http::StatusCode> {
    let limit = p.limit.unwrap_or(50).min(200);
    let offset = p.offset.unwrap_or(0);
    match s.store.list_paginated(limit, offset).await {
        Ok(v) => Ok(Json(v)),
        Err(_) => Err(axum::http::StatusCode::INTERNAL_SERVER_ERROR),
    }
}
#[utoipa::path(post, path = "/stations/{id}/weather", params(("id" = Uuid, Path)), request_body = RegisterWeatherObservation, responses((status = 200, body = WeatherObservation), (status = 404)))]
async fn add_weather(
    State(s): State<AppState>,
    Path(id): Path<Uuid>,
    Json(mut i): Json<RegisterWeatherObservation>,
) -> std::result::Result<Json<WeatherObservation>, axum::http::StatusCode> {
    i.station_id = id;
    match s.store.add_weather(i).await {
        Ok(x) => Ok(Json(x)),
        Err(_) => Err(axum::http::StatusCode::BAD_REQUEST),
    }
}
#[utoipa::path(get, path = "/stations/{id}/weather", params(("id" = Uuid, Path)), responses((status = 200, body = SoilProfile), (status = 404)))]
async fn list_weather(
    State(s): State<AppState>,
    Path(id): Path<Uuid>,
) -> std::result::Result<Json<Vec<WeatherObservation>>, axum::http::StatusCode> {
    match s.store.list_weather(id).await {
        Ok(v) => Ok(Json(v)),
        Err(_) => Err(axum::http::StatusCode::NOT_FOUND),
    }
}
#[utoipa::path(post, path = "/soil-profiles", request_body = RegisterSoilProfile, responses((status = 200, body = SoilProfile), (status = 404)))]
async fn create_soil(
    State(s): State<AppState>,
    Json(i): Json<RegisterSoilProfile>,
) -> std::result::Result<Json<SoilProfile>, axum::http::StatusCode> {
    match s.store.register_soil(i).await {
        Ok(x) => Ok(Json(x)),
        Err(_) => Err(axum::http::StatusCode::BAD_REQUEST),
    }
}
#[utoipa::path(get, path = "/soil-profiles", responses((status = 200, body = serde_json::Value), (status = 404)))]
async fn list_soil(
    State(s): State<AppState>,
) -> std::result::Result<Json<Vec<SoilProfile>>, axum::http::StatusCode> {
    match s.store.list_soil().await {
        Ok(v) => Ok(Json(v)),
        Err(_) => Err(axum::http::StatusCode::INTERNAL_SERVER_ERROR),
    }
}

#[derive(Deserialize, utoipa::ToSchema)]
struct FeSoilCreateReq {
    #[serde(default)]
    field_id: String,
    #[serde(default)]
    sample_date: Option<String>,
    #[serde(default)]
    depth_cm: Option<i32>,
    #[serde(default)]
    texture: Option<String>,
    ph: Option<f64>,
    #[serde(default)]
    organic_matter: Option<f64>,
    #[serde(default)]
    nitrogen_ppm: Option<f64>,
    #[serde(default)]
    phosphorus_ppm: Option<f64>,
    #[serde(default)]
    potassium_ppm: Option<f64>,
    #[serde(default)]
    cec: Option<f64>,
    #[serde(default)]
    notes: Option<String>,
}

async fn fe_soil_create(
    State(s): State<AppState>,
    Json(req): Json<FeSoilCreateReq>,
) -> std::result::Result<Json<serde_json::Value>, axum::http::StatusCode> {
    let input = RegisterSoilProfile {
        location: if req.field_id.is_empty() {
            "unknown".into()
        } else {
            req.field_id
        },
        ph: req.ph,
        organic_matter_pct: req.organic_matter,
        nitrogen_ppm: req.nitrogen_ppm,
        phosphorus_ppm: req.phosphorus_ppm,
        potassium_ppm: req.potassium_ppm,
        sampled_at: req.sample_date.clone().unwrap_or_default(),
    };
    let p = s
        .store
        .register_soil(input)
        .await
        .map_err(|_| axum::http::StatusCode::BAD_REQUEST)?;
    Ok(Json(serde_json::json!({
        "id": p.id,
        "field_id": p.location,
        "sample_date": p.sampled_at,
        "depth_cm": req.depth_cm.unwrap_or(0),
        "texture": req.texture,
        "ph": p.ph,
        "organic_matter": p.organic_matter_pct,
        "nitrogen_ppm": p.nitrogen_ppm,
        "phosphorus_ppm": p.phosphorus_ppm,
        "potassium_ppm": p.potassium_ppm,
        "cec": req.cec,
        "notes": req.notes
    })))
}

#[utoipa::path(get, path = "/field-environment/soil-profiles", responses((status = 200, body = serde_json::Value), (status = 404)))]
async fn fe_soil_list(State(s): State<AppState>) -> Json<serde_json::Value> {
    let profiles = s.store.list_soil().await.unwrap_or_default();
    let mapped: Vec<serde_json::Value> = profiles
        .into_iter()
        .map(|p| {
            serde_json::json!({
                "id": p.id,
                "field_id": p.location,
                "sample_date": p.sampled_at,
                "depth_cm": 0,
                "texture": null,
                "ph": p.ph,
                "organic_matter": p.organic_matter_pct,
                "nitrogen_ppm": p.nitrogen_ppm,
                "phosphorus_ppm": p.phosphorus_ppm,
                "potassium_ppm": p.potassium_ppm,
                "cec": null,
                "notes": null
            })
        })
        .collect();
    Json(serde_json::json!(mapped))
}

#[utoipa::path(get, path = "/field-environment/soil-profiles/{id}", params(("id" = Uuid, Path)), responses((status = 200, body = serde_json::Value), (status = 404)))]
async fn fe_soil_get(
    State(s): State<AppState>,
    Path(id): Path<Uuid>,
) -> std::result::Result<Json<serde_json::Value>, axum::http::StatusCode> {
    // find by id in list (no direct get for soil)
    let profiles = s
        .store
        .list_soil()
        .await
        .map_err(|_| axum::http::StatusCode::INTERNAL_SERVER_ERROR)?;
    let p = profiles
        .into_iter()
        .find(|p| p.id == id)
        .ok_or(axum::http::StatusCode::NOT_FOUND)?;
    Ok(Json(serde_json::json!({
        "id": p.id,
        "field_id": p.location,
        "sample_date": p.sampled_at,
        "depth_cm": 0,
        "texture": null,
        "ph": p.ph,
        "organic_matter": p.organic_matter_pct,
        "nitrogen_ppm": p.nitrogen_ppm,
        "phosphorus_ppm": p.phosphorus_ppm,
        "potassium_ppm": p.potassium_ppm,
        "cec": null,
        "notes": null
    })))
}

async fn sensor_devices_list() -> Json<serde_json::Value> {
    Json(serde_json::json!({ "devices": [], "total": 0 }))
}

async fn sensor_device_create(Json(_payload): Json<serde_json::Value>) -> Json<serde_json::Value> {
    Json(serde_json::json!({ "status": "created" }))
}

async fn sensor_device_get(Path(id): Path<String>) -> Json<serde_json::Value> {
    Json(
        serde_json::json!({ "device_id": id, "name": "unknown", "device_type": "sensor", "location": "", "sensors": [], "status": "offline", "battery": 0, "signal": 0, "last_seen": "" }),
    )
}

async fn fe_soil_textures() -> Json<serde_json::Value> {
    Json(serde_json::json!([]))
}
async fn fe_input_logs_list() -> Json<serde_json::Value> {
    Json(serde_json::json!([]))
}
async fn fe_input_logs_create(Json(_p): Json<serde_json::Value>) -> Json<serde_json::Value> {
    Json(serde_json::json!({ "status": "created" }))
}
async fn fe_irrigation_list() -> Json<serde_json::Value> {
    Json(serde_json::json!([]))
}
async fn fe_irrigation_create(Json(_p): Json<serde_json::Value>) -> Json<serde_json::Value> {
    Json(serde_json::json!({ "status": "created" }))
}
async fn fe_irrigation_summary(Path(_id): Path<Uuid>) -> Json<serde_json::Value> {
    Json(serde_json::json!({}))
}
async fn fe_field_history(Path(_id): Path<Uuid>) -> Json<serde_json::Value> {
    Json(serde_json::json!([]))
}
async fn fe_irrigation_types() -> Json<serde_json::Value> {
    Json(serde_json::json!([]))
}
async fn sensor_device_status(Path(id): Path<String>) -> Json<serde_json::Value> {
    Json(
        serde_json::json!({ "device_id": id, "status": "offline", "battery": 0, "signal": 0, "last_seen": "" }),
    )
}

#[derive(utoipa::OpenApi)]
#[openapi(paths(
    create_station,
    list_stations,
    get_station,
    add_weather,
    list_weather,
    create_soil,
    list_soil,
    fe_soil_list,
    fe_soil_get
))]
/// API documentation for environment endpoints.
pub struct ApiDoc;
