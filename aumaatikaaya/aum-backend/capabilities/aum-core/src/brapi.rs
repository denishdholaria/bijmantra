use aum_contracts::brapi::metadata;
use aum_contracts::{ContractError, Location, Program, Season, Study, Trial};
use aum_gateway::AuthenticatedUser;
use axum::extract::{Path, Query, State};
use axum::http::StatusCode;
use axum::routing::{get, post};
use axum::{Extension, Json, Router};
use serde::{Deserialize, Serialize};
use serde_json::json;
use std::sync::Arc;
use uuid::Uuid;

use crate::AppState;
use crate::routes::{breeding_status, breeding_tenant};

// Fresh job keys prevent delivery of results cached before organization scoping.
pub(crate) const PROGRAM_SEARCH: &str = "tenant-programs-v1";
pub(crate) const STUDY_SEARCH: &str = "tenant-studies-v1";
pub(crate) const TRIAL_SEARCH: &str = "tenant-trials-v1";

const PROGRAMS: &str = "/brapi/v2/programs";
const PROGRAM: &str = "/brapi/v2/programs/{programDbId}";
const STUDIES: &str = "/brapi/v2/studies";
const STUDY: &str = "/brapi/v2/studies/{studyDbId}";
const TRIALS: &str = "/brapi/v2/trials";
const TRIAL: &str = "/brapi/v2/trials/{trialDbId}";
const LOCATIONS: &str = "/brapi/v2/locations";
const LOCATION: &str = "/brapi/v2/locations/{locationDbId}";
const SEASONS: &str = "/brapi/v2/seasons";
const SEASON: &str = "/brapi/v2/seasons/{seasonDbId}";
const SERVER_INFO: &str = "/brapi/v2/serverinfo";
const CORE_READ_PROFILE: &[&str] = &[
    PROGRAMS,
    PROGRAM,
    STUDIES,
    STUDY,
    TRIALS,
    TRIAL,
    LOCATIONS,
    LOCATION,
    SEASONS,
    SEASON,
    SERVER_INFO,
];

#[derive(Deserialize, Default)]
struct BrapiParams {
    page: Option<usize>,
    #[serde(rename = "pageSize")]
    page_size: Option<usize>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct ProgramQuery {
    program_db_id: Option<Uuid>,
    page: Option<usize>,
    page_size: Option<usize>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct StudyQuery {
    study_db_id: Option<Uuid>,
    page: Option<usize>,
    page_size: Option<usize>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct TrialQuery {
    trial_db_id: Option<Uuid>,
    page: Option<usize>,
    page_size: Option<usize>,
}

fn page_params(p: BrapiParams) -> (usize, usize) {
    let page = p.page.unwrap_or(0);
    let page_size = p.page_size.unwrap_or(100).clamp(1, 1000);
    (page, page_size)
}

#[derive(Clone)]
struct ServerProfile {
    reads: Arc<[&'static str]>,
    posts: Arc<[&'static str]>,
}

/// Mount Core BrAPI routes and advertise the selected application profile.
pub fn routes(
    state: AppState,
    capability_reads: &[&[&'static str]],
    capability_posts: &[&[&'static str]],
) -> Router {
    let profile = ServerProfile {
        reads: CORE_READ_PROFILE
            .iter()
            .copied()
            .chain(
                capability_reads
                    .iter()
                    .flat_map(|paths| paths.iter().copied()),
            )
            .collect::<Vec<_>>()
            .into(),
        posts: capability_posts
            .iter()
            .flat_map(|paths| paths.iter().copied())
            .collect::<Vec<_>>()
            .into(),
    };
    Router::new()
        .route(PROGRAMS, get(list_programs))
        .route(PROGRAM, get(get_program))
        .route(STUDIES, get(list_studies))
        .route(STUDY, get(get_study))
        .route(TRIALS, get(list_trials))
        .route(TRIAL, get(get_trial))
        .route(LOCATIONS, get(list_locations))
        .route(LOCATION, get(get_location))
        .route("/brapi/v2/people", get(list_people))
        .route("/brapi/v2/people/{id}", get(get_person))
        .route(SEASONS, get(list_seasons))
        .route(SEASON, get(get_season))
        .route("/brapi/v2/lists", get(list_lists))
        .route("/brapi/v2/lists/{id}", get(get_list))
        .route("/brapi/v2/commoncropnames", get(list_cropnames))
        .route("/brapi/v2/studytypes", get(list_studytypes))
        .route("/brapi/v2/search/studies", post(search_studies))
        .route(
            "/brapi/v2/search/studies/{searchResultsDbId}",
            get(get_search_studies),
        )
        .route("/brapi/v2/search/programs", post(search_programs))
        .route(
            "/brapi/v2/search/programs/{searchResultsDbId}",
            get(get_search_programs),
        )
        .route("/brapi/v2/search/trials", post(search_trials))
        .route(
            "/brapi/v2/search/trials/{searchResultsDbId}",
            get(get_search_trials),
        )
        .route("/brapi/v2/search/locations", post(search_locations))
        .route(
            "/brapi/v2/search/locations/{searchResultsDbId}",
            get(get_search_locations),
        )
        .route(SERVER_INFO, get(server_info).layer(Extension(profile)))
        .with_state(state)
}

pub(crate) fn program_json(program: &Program) -> serde_json::Value {
    json!({
        "programDbId": program.id, "programName": program.name, "crop": program.crop,
        "commonCropName": program.crop,
        "abbreviation": program.abbreviation, "objective": program.objective,
    })
}

pub(crate) fn trial_json(trial: &Trial) -> serde_json::Value {
    json!({
        "trialDbId": trial.id, "trialName": trial.name, "studyDbId": trial.study_id,
        "programDbId": trial.details.program_id, "programName": trial.program_name,
        "trialDescription": trial.details.description, "trialType": trial.details.trial_type,
        "commonCropName": trial.details.common_crop_name, "startDate": trial.details.start_date,
        "endDate": trial.details.end_date, "active": trial.details.active,
    })
}

pub(crate) fn study_json(study: &Study) -> serde_json::Value {
    let mut record = json!({
        "studyDbId": study.id, "studyName": study.name, "programDbId": study.program_id,
        "code": study.code, "studyCode": study.code,
        "studyType": study.study_type, "locationDbId": study.location_id,
        "seasonDbId": study.season_id, "layoutRefs": study.layout_refs,
    });
    if let Some(trial_id) = study.trial_id {
        record["trialDbId"] = json!(trial_id);
    }
    if let Some(description) = &study.description {
        record["studyDescription"] = json!(description);
    }
    if let Some(season_id) = study.season_id {
        record["seasons"] = json!([season_id]);
    }
    record
}

fn page_for_id<T>(
    result: Result<T, ContractError>,
    offset: usize,
) -> Result<(usize, Vec<T>), StatusCode> {
    match result {
        Ok(record) => Ok((1, [record].into_iter().skip(offset).collect())),
        Err(ContractError::NotFound) => Ok((0, Vec::new())),
        Err(error) => Err(breeding_status(error)),
    }
}

async fn list_programs(
    State(s): State<AppState>,
    user: AuthenticatedUser,
    Query(query): Query<ProgramQuery>,
) -> Result<Json<serde_json::Value>, StatusCode> {
    let tenant_id = breeding_tenant(&user)?;
    let (page, page_size) = page_params(BrapiParams {
        page: query.page,
        page_size: query.page_size,
    });
    let offset = page.checked_mul(page_size).ok_or(StatusCode::BAD_REQUEST)?;
    let (total, rows) = if let Some(id) = query.program_db_id {
        page_for_id(s.program_store.get(tenant_id, id).await, offset)?
    } else {
        let total = s
            .program_store
            .count(tenant_id)
            .await
            .map_err(breeding_status)?;
        let rows = s
            .program_store
            .list_paginated(tenant_id, page_size, offset)
            .await
            .map_err(breeding_status)?;
        (total, rows)
    };
    let data: Vec<_> = rows.iter().map(program_json).collect();
    Ok(Json(
        json!({ "metadata": metadata(total, page, page_size), "result": { "data": data } }),
    ))
}

async fn get_program(
    State(s): State<AppState>,
    user: AuthenticatedUser,
    Path(id): Path<String>,
) -> Result<Json<serde_json::Value>, StatusCode> {
    let tenant_id = breeding_tenant(&user)?;
    let id = Uuid::parse_str(&id).map_err(|_| StatusCode::NOT_FOUND)?;
    let x = s
        .program_store
        .get(tenant_id, id)
        .await
        .map_err(breeding_status)?;
    Ok(Json(
        json!({"metadata": metadata(1,0,1), "result": program_json(&x)}),
    ))
}
async fn list_studies(
    State(s): State<AppState>,
    user: AuthenticatedUser,
    Query(query): Query<StudyQuery>,
) -> Result<Json<serde_json::Value>, StatusCode> {
    let tenant_id = breeding_tenant(&user)?;
    let (page, page_size) = page_params(BrapiParams {
        page: query.page,
        page_size: query.page_size,
    });
    let offset = page.checked_mul(page_size).ok_or(StatusCode::BAD_REQUEST)?;
    let (total, rows) = if let Some(id) = query.study_db_id {
        page_for_id(s.study_store.get(tenant_id, id).await, offset)?
    } else {
        let total = s
            .study_store
            .count(tenant_id)
            .await
            .map_err(breeding_status)?;
        let rows = s
            .study_store
            .list_paginated(tenant_id, page_size, offset)
            .await
            .map_err(breeding_status)?;
        (total, rows)
    };
    let data: Vec<_> = rows.iter().map(study_json).collect();
    Ok(Json(
        json!({ "metadata": metadata(total, page, page_size), "result": { "data": data } }),
    ))
}

async fn get_study(
    State(s): State<AppState>,
    user: AuthenticatedUser,
    Path(id): Path<String>,
) -> Result<Json<serde_json::Value>, StatusCode> {
    let tenant_id = breeding_tenant(&user)?;
    let id = Uuid::parse_str(&id).map_err(|_| StatusCode::NOT_FOUND)?;
    let x = s
        .study_store
        .get(tenant_id, id)
        .await
        .map_err(breeding_status)?;
    Ok(Json(
        json!({"metadata": metadata(1,0,1), "result": study_json(&x)}),
    ))
}
async fn list_trials(
    State(s): State<AppState>,
    user: AuthenticatedUser,
    Query(query): Query<TrialQuery>,
) -> Result<Json<serde_json::Value>, StatusCode> {
    let tenant_id = breeding_tenant(&user)?;
    let (page, page_size) = page_params(BrapiParams {
        page: query.page,
        page_size: query.page_size,
    });
    let offset = page.checked_mul(page_size).ok_or(StatusCode::BAD_REQUEST)?;
    let (total, rows) = if let Some(id) = query.trial_db_id {
        page_for_id(s.trial_store.get(tenant_id, id).await, offset)?
    } else {
        let total = s
            .trial_store
            .count(tenant_id)
            .await
            .map_err(breeding_status)?;
        let rows = s
            .trial_store
            .list_paginated(tenant_id, page_size, offset)
            .await
            .map_err(breeding_status)?;
        (total, rows)
    };
    let data: Vec<_> = rows.iter().map(trial_json).collect();
    Ok(Json(
        json!({ "metadata": metadata(total, page, page_size), "result": { "data": data } }),
    ))
}

async fn get_trial(
    State(s): State<AppState>,
    user: AuthenticatedUser,
    Path(id): Path<String>,
) -> Result<Json<serde_json::Value>, StatusCode> {
    let tenant_id = breeding_tenant(&user)?;
    let id = Uuid::parse_str(&id).map_err(|_| StatusCode::NOT_FOUND)?;
    let x = s
        .trial_store
        .get(tenant_id, id)
        .await
        .map_err(breeding_status)?;
    Ok(Json(
        json!({"metadata": metadata(1,0,1), "result": trial_json(&x)}),
    ))
}
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct LocationQuery {
    location_db_id: Option<Uuid>,
    location_name: Option<String>,
    page: Option<usize>,
    page_size: Option<usize>,
}

fn location_json(location: &Location) -> serde_json::Value {
    json!({
        "locationDbId": location.id, "locationName": location.name,
        "countryName": location.country, "country": location.country,
    })
}

async fn list_locations(
    State(s): State<AppState>,
    _user: AuthenticatedUser,
    Query(query): Query<LocationQuery>,
) -> Result<Json<serde_json::Value>, StatusCode> {
    let (page, page_size) = page_params(BrapiParams {
        page: query.page,
        page_size: query.page_size,
    });
    let offset = page.checked_mul(page_size).ok_or(StatusCode::BAD_REQUEST)?;
    let name = query.location_name.map(|name| name.trim().to_lowercase());
    let mut matches = s.location_store.list().await.map_err(breeding_status)?;
    matches.retain(|location| {
        query.location_db_id.is_none_or(|id| location.id == id)
            && name
                .as_ref()
                .is_none_or(|name| location.name.to_lowercase().contains(name))
    });
    matches.sort_unstable_by_key(|location| location.id);
    let total = matches.len();
    let data: Vec<_> = matches
        .iter()
        .skip(offset)
        .take(page_size)
        .map(location_json)
        .collect();
    Ok(Json(
        json!({ "metadata": metadata(total, page, page_size), "result": { "data": data } }),
    ))
}

async fn get_location(
    State(s): State<AppState>,
    _user: AuthenticatedUser,
    Path(id): Path<String>,
) -> Result<Json<serde_json::Value>, StatusCode> {
    let id = Uuid::parse_str(&id).map_err(|_| StatusCode::NOT_FOUND)?;
    let location = s.location_store.get(id).await.map_err(breeding_status)?;
    Ok(Json(
        json!({"metadata": metadata(1,0,1), "result": location_json(&location)}),
    ))
}
async fn list_people(
    State(s): State<AppState>,
    Query(p): Query<BrapiParams>,
) -> Json<serde_json::Value> {
    let (page, page_size) = page_params(p);
    let all = s.person_store.list().await.unwrap_or_default();
    let total = all.len();
    let data: Vec<serde_json::Value> = all
        .iter()
        .skip(page * page_size)
        .take(page_size)
        .map(|x| json!({"personDbId": x.id, "personName": x.name, "email": x.email}))
        .collect();
    Json(json!({ "metadata": metadata(total, page, page_size), "result": { "data": data } }))
}
async fn get_person(State(s): State<AppState>, Path(id): Path<String>) -> Json<serde_json::Value> {
    let uuid = Uuid::parse_str(&id).ok();
    let item = match uuid {
        Some(u) => s.person_store.get(u).await.ok(),
        None => None,
    };
    match item {
        Some(x) => Json(
            json!({"metadata": metadata(1,0,1), "result": {"personDbId": x.id, "personName": x.name, "email": x.email}}),
        ),
        None => Json(json!({"metadata": metadata(0,0,1), "result": null})),
    }
}
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct SeasonQuery {
    season_db_id: Option<Uuid>,
    season_name: Option<String>,
    year: Option<i32>,
    page: Option<usize>,
    page_size: Option<usize>,
}

fn season_json(season: &Season) -> serde_json::Value {
    json!({
        "seasonDbId": season.id, "seasonName": season.name,
        "year": season.year,
    })
}

async fn list_seasons(
    State(s): State<AppState>,
    _user: AuthenticatedUser,
    Query(query): Query<SeasonQuery>,
) -> Result<Json<serde_json::Value>, StatusCode> {
    let (page, page_size) = page_params(BrapiParams {
        page: query.page,
        page_size: query.page_size,
    });
    let offset = page.checked_mul(page_size).ok_or(StatusCode::BAD_REQUEST)?;
    let name = query.season_name.map(|name| name.trim().to_lowercase());
    let mut matches = s.season_store.list().await.map_err(breeding_status)?;
    matches.retain(|season| {
        query.season_db_id.is_none_or(|id| season.id == id)
            && query.year.is_none_or(|year| season.year == Some(year))
            && name
                .as_ref()
                .is_none_or(|name| season.name.to_lowercase().contains(name))
    });
    matches.sort_unstable_by_key(|season| season.id);
    let total = matches.len();
    let data: Vec<_> = matches
        .iter()
        .skip(offset)
        .take(page_size)
        .map(season_json)
        .collect();
    Ok(Json(
        json!({ "metadata": metadata(total, page, page_size), "result": { "data": data } }),
    ))
}

async fn get_season(
    State(s): State<AppState>,
    _user: AuthenticatedUser,
    Path(id): Path<String>,
) -> Result<Json<serde_json::Value>, StatusCode> {
    let id = Uuid::parse_str(&id).map_err(|_| StatusCode::NOT_FOUND)?;
    let season = s.season_store.get(id).await.map_err(breeding_status)?;
    Ok(Json(
        json!({"metadata": metadata(1,0,1), "result": season_json(&season)}),
    ))
}
async fn list_lists(
    State(s): State<AppState>,
    Query(p): Query<BrapiParams>,
) -> Json<serde_json::Value> {
    let (page, page_size) = page_params(p);
    let all = s.list_store.list().await.unwrap_or_default();
    let total = all.len();
    let data: Vec<serde_json::Value> = all
        .iter()
        .skip(page * page_size)
        .take(page_size)
        .map(|x| json!({"listDbId": x.id, "listName": x.name, "listType": x.list_type}))
        .collect();
    Json(json!({ "metadata": metadata(total, page, page_size), "result": { "data": data } }))
}
async fn get_list(State(s): State<AppState>, Path(id): Path<String>) -> Json<serde_json::Value> {
    let uuid = Uuid::parse_str(&id).ok();
    let item = match uuid {
        Some(u) => s.list_store.get(u).await.ok(),
        None => None,
    };
    match item {
        Some(x) => Json(
            json!({"metadata": metadata(1,0,1), "result": {"listDbId": x.id, "listName": x.name, "listType": x.list_type}}),
        ),
        None => Json(json!({"metadata": metadata(0,0,1), "result": null})),
    }
}
async fn list_cropnames(
    State(s): State<AppState>,
    Query(p): Query<BrapiParams>,
) -> Json<serde_json::Value> {
    let (page, page_size) = page_params(p);
    let all = s.crop_name_store.list().await.unwrap_or_default();
    let total = all.len();
    let data: Vec<serde_json::Value> = all
        .iter()
        .skip(page * page_size)
        .take(page_size)
        .map(|x| json!({"commonCropName": x.name}))
        .collect();
    Json(json!({ "metadata": metadata(total, page, page_size), "result": { "data": data } }))
}
const STUDY_TYPES: &[&str] = &[
    "Phenotyping Study",
    "Genotyping Study",
    "Yield Trial",
    "Multi-Environment Trial",
    "Preliminary Yield Trial",
    "Advanced Yield Trial",
    "Regional Trial",
    "National Trial",
    "Observation Nursery",
    "Crossing Block",
    "Seed Multiplication",
    "DUS Trial",
    "VCU Trial",
    "Agronomic Trial",
    "Disease Screening",
    "Pest Screening",
    "Drought Screening",
    "Heat Screening",
    "Salinity Screening",
    "Quality Evaluation",
    "Molecular Breeding",
    "Genomic Selection",
    "Speed Breeding",
    "Doubled Haploid Production",
    "Tissue Culture",
    "Field Evaluation",
    "Greenhouse Study",
    "Growth Chamber Study",
    "Laboratory Study",
    "On-Farm Trial",
];

async fn list_studytypes(Query(p): Query<BrapiParams>) -> Json<serde_json::Value> {
    let (page, page_size) = page_params(p);
    let total = STUDY_TYPES.len();
    let data: Vec<serde_json::Value> = STUDY_TYPES
        .iter()
        .skip(page * page_size)
        .take(page_size)
        .map(|x| json!({"studyType": x}))
        .collect();
    Json(json!({ "metadata": metadata(total, page, page_size), "result": { "data": data } }))
}

/// Filters for BrAPI Study Search.
#[derive(Deserialize, Serialize, Default)]
pub struct StudySearchRequest {
    /// Study names to match when supplied.
    #[serde(rename = "studyNames")]
    pub study_names: Option<Vec<String>>,
    /// Program database IDs to match when supplied.
    #[serde(rename = "programDbIds")]
    pub program_db_ids: Option<Vec<String>>,
}

/// Filters for BrAPI Program Search.
#[derive(Deserialize, Serialize, Default)]
pub struct ProgramSearchRequest {
    /// Program names to match when supplied.
    #[serde(rename = "programNames")]
    pub program_names: Option<Vec<String>>,
}

/// Filters for BrAPI Trial Search.
#[derive(Deserialize, Serialize, Default)]
pub struct TrialSearchRequest {
    /// Trial names to match when supplied.
    #[serde(rename = "trialNames")]
    pub trial_names: Option<Vec<String>>,
}

/// Filters for BrAPI Location Search.
#[derive(Deserialize, Serialize, Default)]
pub struct LocationSearchRequest {
    /// Location names to match when supplied.
    #[serde(rename = "locationNames")]
    pub location_names: Option<Vec<String>>,
}

async fn search_studies(
    State(s): State<AppState>,
    user: aum_gateway::AuthenticatedUser,
    Json(req): Json<StudySearchRequest>,
) -> (axum::http::StatusCode, axum::Json<serde_json::Value>) {
    let Ok(tenant_id) = breeding_tenant(&user) else {
        return (
            StatusCode::FORBIDDEN,
            Json(json!({"metadata":{}, "result":null})),
        );
    };
    let cfg = &s.search_config;
    let mut vals = 0usize;
    if let Some(v) = &req.study_names {
        vals += v.len();
    }
    if let Some(v) = &req.program_db_ids {
        vals += v.len();
    }
    if vals > cfg.max_filter_values {
        return (
            StatusCode::BAD_REQUEST,
            axum::Json(json!({"metadata":{}, "result":null})),
        );
    }
    let all = match s.study_store.list(tenant_id).await {
        Ok(rows) => rows,
        Err(error) => {
            return (
                breeding_status(error),
                Json(json!({"metadata":{}, "result":null})),
            );
        }
    };
    let data: Vec<serde_json::Value> = all
        .iter()
        .filter(|x| {
            let name_ok = req
                .study_names
                .as_ref()
                .map(|ns| ns.iter().any(|n| x.name.contains(n)))
                .unwrap_or(true);
            let prog_ok = req
                .program_db_ids
                .as_ref()
                .map(|ids| {
                    ids.iter()
                        .any(|pid| x.program_id.map(|p| p.to_string() == *pid).unwrap_or(false))
                })
                .unwrap_or(true);
            name_ok && prog_ok
        })
        .map(study_json)
        .collect();
    let total = data.len();
    if total <= cfg.sync_max_results {
        return (
            StatusCode::OK,
            axum::Json(
                json!({"metadata": { "pagination": { "totalCount": total, "pageSize": total, "currentPage": 0, "totalPages": 1 } }, "result": { "data": data }}),
            ),
        );
    }
    let filter = serde_json::to_value(&req).unwrap_or(serde_json::Value::Null);
    match s
        .search_store
        .create_job(
            tenant_id,
            user.subject.clone(),
            user.issuer.clone(),
            STUDY_SEARCH.into(),
            filter,
            cfg.result_ttl_seconds,
            cfg.max_attempts,
        )
        .await
    {
        Ok(job) => (
            StatusCode::ACCEPTED,
            axum::Json(json!({"metadata":{}, "result":{"searchResultsDbId": job.id}})),
        ),
        Err(e) => (
            StatusCode::INTERNAL_SERVER_ERROR,
            axum::Json(json!({"metadata":{}, "result":null, "error": e})),
        ),
    }
}

async fn search_programs(
    State(s): State<AppState>,
    user: aum_gateway::AuthenticatedUser,
    Json(req): Json<ProgramSearchRequest>,
) -> (axum::http::StatusCode, axum::Json<serde_json::Value>) {
    let Ok(tenant_id) = breeding_tenant(&user) else {
        return (
            StatusCode::FORBIDDEN,
            Json(json!({"metadata":{}, "result":null})),
        );
    };
    let cfg = &s.search_config;
    let mut vals = 0usize;
    if let Some(v) = &req.program_names {
        vals += v.len();
    }
    if vals > cfg.max_filter_values {
        return (
            StatusCode::BAD_REQUEST,
            axum::Json(json!({"metadata":{}, "result":null})),
        );
    }
    let all = match s.program_store.list(tenant_id).await {
        Ok(rows) => rows,
        Err(error) => {
            return (
                breeding_status(error),
                Json(json!({"metadata":{}, "result":null})),
            );
        }
    };
    let data: Vec<serde_json::Value> = all
        .iter()
        .filter(|x| {
            req.program_names
                .as_ref()
                .map(|ns| ns.iter().any(|n| x.name.contains(n)))
                .unwrap_or(true)
        })
        .map(program_json)
        .collect();
    let total = data.len();
    if total <= cfg.sync_max_results {
        return (
            StatusCode::OK,
            axum::Json(
                json!({"metadata": { "pagination": { "totalCount": total, "pageSize": total, "currentPage": 0, "totalPages": 1 } }, "result": { "data": data }}),
            ),
        );
    }
    let filter = serde_json::to_value(&req).unwrap_or(serde_json::Value::Null);
    match s
        .search_store
        .create_job(
            tenant_id,
            user.subject.clone(),
            user.issuer.clone(),
            PROGRAM_SEARCH.into(),
            filter,
            cfg.result_ttl_seconds,
            cfg.max_attempts,
        )
        .await
    {
        Ok(job) => (
            StatusCode::ACCEPTED,
            axum::Json(json!({"metadata":{}, "result":{"searchResultsDbId": job.id}})),
        ),
        Err(e) => (
            StatusCode::INTERNAL_SERVER_ERROR,
            axum::Json(json!({"metadata":{}, "result":null, "error": e})),
        ),
    }
}

async fn search_trials(
    State(s): State<AppState>,
    user: aum_gateway::AuthenticatedUser,
    Json(req): Json<TrialSearchRequest>,
) -> (axum::http::StatusCode, axum::Json<serde_json::Value>) {
    let Ok(tenant_id) = breeding_tenant(&user) else {
        return (
            StatusCode::FORBIDDEN,
            Json(json!({"metadata":{}, "result":null})),
        );
    };
    let cfg = &s.search_config;
    let mut vals = 0usize;
    if let Some(v) = &req.trial_names {
        vals += v.len();
    }
    if vals > cfg.max_filter_values {
        return (
            StatusCode::BAD_REQUEST,
            axum::Json(json!({"metadata":{}, "result":null})),
        );
    }
    let all = match s.trial_store.list(tenant_id).await {
        Ok(rows) => rows,
        Err(error) => {
            return (
                breeding_status(error),
                Json(json!({"metadata":{}, "result":null})),
            );
        }
    };
    let data: Vec<serde_json::Value> = all
        .iter()
        .filter(|x| {
            req.trial_names
                .as_ref()
                .map(|ns| ns.iter().any(|n| x.name.contains(n)))
                .unwrap_or(true)
        })
        .map(trial_json)
        .collect();
    let total = data.len();
    if total <= cfg.sync_max_results {
        return (
            StatusCode::OK,
            axum::Json(
                json!({"metadata": { "pagination": { "totalCount": total, "pageSize": total, "currentPage": 0, "totalPages": 1 } }, "result": { "data": data }}),
            ),
        );
    }
    let filter = serde_json::to_value(&req).unwrap_or(serde_json::Value::Null);
    match s
        .search_store
        .create_job(
            tenant_id,
            user.subject.clone(),
            user.issuer.clone(),
            TRIAL_SEARCH.into(),
            filter,
            cfg.result_ttl_seconds,
            cfg.max_attempts,
        )
        .await
    {
        Ok(job) => (
            StatusCode::ACCEPTED,
            axum::Json(json!({"metadata":{}, "result":{"searchResultsDbId": job.id}})),
        ),
        Err(e) => (
            StatusCode::INTERNAL_SERVER_ERROR,
            axum::Json(json!({"metadata":{}, "result":null, "error": e})),
        ),
    }
}

async fn search_locations(
    State(s): State<AppState>,
    user: aum_gateway::AuthenticatedUser,
    Json(req): Json<LocationSearchRequest>,
) -> (axum::http::StatusCode, axum::Json<serde_json::Value>) {
    use axum::http::StatusCode;
    let tenant_id = user.tenant_id.unwrap_or(uuid::Uuid::nil());
    let cfg = &s.search_config;
    let mut vals = 0usize;
    if let Some(v) = &req.location_names {
        vals += v.len();
    }
    if vals > cfg.max_filter_values {
        return (
            StatusCode::BAD_REQUEST,
            axum::Json(json!({"metadata":{}, "result":null})),
        );
    }
    let all = s.location_store.list().await.unwrap_or_default();
    let data: Vec<serde_json::Value> = all
        .iter()
        .filter(|x| {
            req.location_names
                .as_ref()
                .map(|ns| ns.iter().any(|n| x.name.contains(n)))
                .unwrap_or(true)
        })
        .map(|x| json!({"locationDbId": x.id, "locationName": x.name, "country": x.country}))
        .collect();
    let total = data.len();
    if total <= cfg.sync_max_results {
        return (
            StatusCode::OK,
            axum::Json(
                json!({"metadata": { "pagination": { "totalCount": total, "pageSize": total, "currentPage": 0, "totalPages": 1 } }, "result": { "data": data }}),
            ),
        );
    }
    let filter = serde_json::to_value(&req).unwrap_or(serde_json::Value::Null);
    match s
        .search_store
        .create_job(
            tenant_id,
            user.subject.clone(),
            user.issuer.clone(),
            "locations".into(),
            filter,
            cfg.result_ttl_seconds,
            cfg.max_attempts,
        )
        .await
    {
        Ok(job) => (
            StatusCode::ACCEPTED,
            axum::Json(json!({"metadata":{}, "result":{"searchResultsDbId": job.id}})),
        ),
        Err(e) => (
            StatusCode::INTERNAL_SERVER_ERROR,
            axum::Json(json!({"metadata":{}, "result":null, "error": e})),
        ),
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct ServerInfoQuery {
    content_type: Option<String>,
    data_type: Option<String>,
}

async fn server_info(
    Extension(profile): Extension<ServerProfile>,
    Query(query): Query<ServerInfoQuery>,
) -> Json<serde_json::Value> {
    const JSON: &str = "application/json";
    let include_json = [query.content_type.as_deref(), query.data_type.as_deref()]
        .into_iter()
        .flatten()
        .all(|value| value.eq_ignore_ascii_case(JSON));
    let calls: Vec<_> = profile
        .reads
        .iter()
        .filter(|_| include_json)
        .map(|path| {
            let mut methods = vec!["GET"];
            if profile.posts.contains(path) {
                methods.push("POST");
            }
            json!({
                "service": path.trim_start_matches("/brapi/v2/"),
                "methods": methods,
                "versions": ["2.1"],
                "contentTypes": [JSON],
            })
        })
        .collect();
    Json(json!({
        "metadata": metadata(calls.len(), 0, profile.reads.len()),
        "result": {
            "serverName": "aum-backend",
            "serverVersion": "0.1.0",
            "available": true,
            "calls": calls
        }
    }))
}

#[derive(serde::Deserialize, Default)]
struct CoreSearchParams {
    page: Option<usize>,
    #[serde(rename = "pageSize")]
    page_size: Option<usize>,
}

macro_rules! core_search_get {
    ($fnname:ident, $entity:expr, $requires_tenant:literal) => {
        async fn $fnname(
            State(s): State<AppState>,
            user: aum_gateway::AuthenticatedUser,
            Path(search_results_db_id): Path<String>,
            Query(p): Query<CoreSearchParams>,
        ) -> (axum::http::StatusCode, axum::Json<serde_json::Value>) {
            use axum::http::StatusCode;
            let tenant_id = match breeding_tenant(&user) {
                Ok(tenant_id) => tenant_id,
                Err(_) if !$requires_tenant => Uuid::nil(),
                Err(status) => return (status, Json(json!({"metadata":{}, "result":null}))),
            };
            let id = match uuid::Uuid::parse_str(&search_results_db_id) { Ok(u)=>u, Err(_)=> return (StatusCode::NOT_FOUND, axum::Json(json!({"metadata":{}, "result":null}))) };
            let job = match s.search_store.get_job(tenant_id, id).await { Ok(Some(j))=>j, Ok(None)=> return (StatusCode::NOT_FOUND, axum::Json(json!({"metadata":{}, "result":null}))), Err(_)=> return (StatusCode::INTERNAL_SERVER_ERROR, axum::Json(json!({"metadata":{}, "result":null}))) };
            if job.subject != user.subject || job.issuer != user.issuer || job.entity != $entity {
                return (StatusCode::FORBIDDEN, axum::Json(json!({"metadata":{}, "result":null})));
            }
            let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap_or_default().as_secs() as i64;
            if job.expires_at <= now || job.status == "expired" {
                return (StatusCode::GONE, axum::Json(json!({"metadata":{}, "result":null})));
            }
            match job.status.as_str() {
                "queued" | "running" => return (StatusCode::ACCEPTED, axum::Json(json!({"metadata":{}, "result":{"searchResultsDbId": job.id, "status": job.status}}))),
                "failed" => return (StatusCode::INTERNAL_SERVER_ERROR, axum::Json(json!({"metadata":{}, "result":null, "error": job.error}))),
                "completed" => {},
                _ => return (StatusCode::NOT_FOUND, axum::Json(json!({"metadata":{}, "result":null}))),
            }
            let page = p.page.unwrap_or(0);
            let page_size = p.page_size.unwrap_or(100).clamp(1, s.search_config.max_page_size);
            let offset = page.saturating_mul(page_size).min(i64::MAX as usize);
            match s.search_store.list_results(tenant_id, id, offset, page_size).await {
                Ok((rows, total)) => {
                    let total_pages = if total == 0 { 0 } else { (total as usize).div_ceil(page_size) };
                    (StatusCode::OK, axum::Json(json!({"metadata": { "pagination": { "totalCount": total, "pageSize": page_size, "currentPage": page, "totalPages": total_pages } }, "result": { "data": rows }})))
                }
                Err(e) if e == "expired" => (StatusCode::GONE, axum::Json(json!({"metadata":{}, "result":null}))),
                Err(_) => (StatusCode::INTERNAL_SERVER_ERROR, axum::Json(json!({"metadata":{}, "result":null}))),
            }
        }
    };
}

core_search_get!(get_search_studies, STUDY_SEARCH, true);
core_search_get!(get_search_programs, PROGRAM_SEARCH, true);
core_search_get!(get_search_trials, TRIAL_SEARCH, true);
core_search_get!(get_search_locations, "locations", false);
