use aum_contracts::brapi::metadata;
use aum_contracts::{ContractError, ObservationUnitFilter};
use aum_gateway::HttpError;
use axum::extract::{Path, Query, State, rejection::QueryRejection};
use axum::http::{Method, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use axum::{Json, Router};
use serde::{Deserialize, Serialize};
use serde_json::json;
use uuid::Uuid;

use crate::AppState;
use crate::routes::fieldbook_read_response;
use crate::standard_variables::{StandardVariable, StandardVariableFilter};

pub(crate) mod fieldbook;

const OBSERVATION_UNITS: &str = "/brapi/v2/observationunits";
const OBSERVATION_UNIT: &str = "/brapi/v2/observationunits/{observationUnitDbId}";
const TRAITS: &str = "/brapi/v2/traits";
const TRAIT: &str = "/brapi/v2/traits/{traitDbId}";
const METHODS: &str = "/brapi/v2/methods";
const METHOD: &str = "/brapi/v2/methods/{methodDbId}";
const SCALES: &str = "/brapi/v2/scales";
const SCALE: &str = "/brapi/v2/scales/{scaleDbId}";
const VARIABLES: &str = "/brapi/v2/variables";
const VARIABLE: &str = "/brapi/v2/variables/{observationVariableDbId}";
const IMAGES: &str = "/brapi/v2/images";
const IMAGE: &str = "/brapi/v2/images/{imageDbId}";

/// Supported observation-unit reads contributed to ServerInfo.
pub const READ_PROFILE: &[&str] = &[OBSERVATION_UNITS, OBSERVATION_UNIT];
/// PostgreSQL read profile for complete variables and the shared vocabulary.
pub const STANDARD_VARIABLE_READS: &[&str] = &[
    TRAITS, TRAIT, METHODS, METHOD, SCALES, SCALE, VARIABLES, VARIABLE,
];
/// PostgreSQL read profile for fieldbook exchange.
pub const FIELDBOOK_READS: &[&str] = &[
    "/brapi/v2/observations",
    "/brapi/v2/observations/{observationDbId}",
];
/// PostgreSQL batch submission profile for fieldbook exchange.
pub const FIELDBOOK_POSTS: &[&str] = &["/brapi/v2/observations"];
/// Scoped scientific event reads available in PostgreSQL mode.
pub const PLOT_EVENT_READS: &[&str] = &["/brapi/v2/events"];

/// Advertise metadata-only image reads when both the opt-in and storage are configured.
pub fn plot_image_read_profile(state: &AppState) -> &'static [&'static str] {
    if state.brapi_plot_image_reads && state.plot_image_store.is_some() {
        &[IMAGES, IMAGE]
    } else {
        &[]
    }
}

/// Returns BrAPI v2 compatible routes for phenotyping entities.
pub fn routes(state: AppState) -> Router {
    let events = if state.plot_event_store.is_some() {
        get(crate::plot_events::brapi_events)
    } else {
        get(list_events)
    };
    let observations = get(list_observations);
    let observations = if state.fieldbook_read_store.is_some() {
        observations.post(fieldbook::submit)
    } else {
        observations
    };
    let image_reads = !plot_image_read_profile(&state).is_empty();
    let images = if image_reads {
        get(crate::plot_images::brapi::list)
    } else {
        get(images_unavailable)
    };
    let router = Router::new()
        .route(TRAITS, get(list_traits))
        .route(TRAIT, get(get_trait))
        .route(METHODS, get(list_methods))
        .route(METHOD, get(get_method))
        .route(SCALES, get(list_scales))
        .route(SCALE, get(get_scale))
        .route(VARIABLES, get(list_variables))
        .route(VARIABLE, get(get_variable))
        .route("/brapi/v2/observations", observations)
        .route("/brapi/v2/observations/{id}", get(get_observation))
        .route("/brapi/v2/search/observations", post(search_observations))
        .route(
            "/brapi/v2/search/observations/{searchResultsDbId}",
            get(get_search_observations),
        )
        .route(OBSERVATION_UNITS, get(list_ous))
        .route(OBSERVATION_UNIT, get(get_ou))
        .route("/brapi/v2/observationlevels", get(list_observationlevels))
        .route("/brapi/v2/ontologies", get(list_ontologies))
        .route(IMAGES, images.post(images_unavailable))
        .route("/brapi/v2/images/upload", post(images_unavailable))
        .route("/brapi/v2/events", events);
    let router = if image_reads {
        router.route(IMAGE, get(crate::plot_images::brapi::detail))
    } else {
        router
    };
    router.with_state(state)
}

macro_rules! brapi_list {
    ($store:expr, $map:expr) => {{
        let list = $store.list().await.unwrap_or_default();
        let data: Vec<serde_json::Value> = list.iter().map($map).collect();
        let total = data.len();
        Json(json!({
            "metadata": { "pagination": { "totalCount": total, "pageSize": total, "currentPage": 0, "totalPages": 1 } },
            "result": { "data": data }
        }))
    }};
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct VocabularyQuery {
    trait_db_id: Option<Uuid>,
    method_db_id: Option<Uuid>,
    scale_db_id: Option<Uuid>,
    observation_variable_db_id: Option<Uuid>,
    page: Option<usize>,
    page_size: Option<usize>,
}

impl VocabularyQuery {
    fn paging(&self) -> Result<(usize, usize, usize), StatusCode> {
        let page = self.page.unwrap_or(0);
        let size = self.page_size.unwrap_or(100).clamp(1, 1000);
        let offset = page.checked_mul(size).ok_or(StatusCode::BAD_REQUEST)?;
        Ok((page, size, offset))
    }
}

fn read_error(error: ContractError) -> StatusCode {
    match error {
        ContractError::NotFound => StatusCode::NOT_FOUND,
        ContractError::Invalid(_) => StatusCode::BAD_REQUEST,
        _ => StatusCode::INTERNAL_SERVER_ERROR,
    }
}

macro_rules! vocabulary_list {
    ($store:expr, $query:expr, $id:expr, $json:ident) => {{
        let (page, size, offset) = $query.paging()?;
        let (total, items) = if let Some(id) = $id {
            match $store.get(id).await {
                Ok(item) => (1, [item].into_iter().skip(offset).collect::<Vec<_>>()),
                Err(ContractError::NotFound) => (0, Vec::new()),
                Err(error) => return Err(read_error(error)),
            }
        } else {
            let total = $store.count().await.map_err(read_error)?;
            let items = $store.list_paginated(size, offset).await.map_err(read_error)?;
            (total, items)
        };
        let data: Vec<_> = items.iter().map($json).collect();
        Ok(Json(json!({"metadata":metadata(total,page,size),"result":{"data":data}})))
    }};
}

fn trait_json(item: &crate::Trait) -> serde_json::Value {
    json!({"traitDbId": item.id, "traitName": item.name, "traitDescription": item.description})
}

async fn list_traits(
    State(s): State<AppState>,
    _user: aum_gateway::AuthenticatedUser,
    Query(query): Query<VocabularyQuery>,
) -> Result<Json<serde_json::Value>, StatusCode> {
    vocabulary_list!(s.trait_store, query, query.trait_db_id, trait_json)
}

async fn get_trait(
    State(s): State<AppState>,
    _user: aum_gateway::AuthenticatedUser,
    Path(id): Path<Uuid>,
) -> Result<Json<serde_json::Value>, StatusCode> {
    let item = s.trait_store.get(id).await.map_err(read_error)?;
    Ok(Json(
        json!({"metadata":metadata(1,0,1),"result":trait_json(&item)}),
    ))
}

fn method_json(item: &crate::Method) -> serde_json::Value {
    json!({"methodDbId": item.id, "methodName": item.name, "methodDescription": item.description})
}

async fn list_methods(
    State(s): State<AppState>,
    _user: aum_gateway::AuthenticatedUser,
    Query(query): Query<VocabularyQuery>,
) -> Result<Json<serde_json::Value>, StatusCode> {
    vocabulary_list!(s.method_store, query, query.method_db_id, method_json)
}

async fn get_method(
    State(s): State<AppState>,
    _user: aum_gateway::AuthenticatedUser,
    Path(id): Path<Uuid>,
) -> Result<Json<serde_json::Value>, StatusCode> {
    let item = s.method_store.get(id).await.map_err(read_error)?;
    Ok(Json(
        json!({"metadata":metadata(1,0,1),"result":method_json(&item)}),
    ))
}

fn scale_json(item: &crate::Scale) -> serde_json::Value {
    let mut payload = json!({"scaleDbId": item.id, "scaleName": item.name, "units": item.unit});
    if let Some(kind) = item.data_type.as_deref().filter(|kind| {
        matches!(
            *kind,
            "Code" | "Date" | "Duration" | "Nominal" | "Numerical" | "Ordinal" | "Text"
        )
    }) {
        payload["dataType"] = json!(kind);
    }
    payload
}

async fn list_scales(
    State(s): State<AppState>,
    _user: aum_gateway::AuthenticatedUser,
    Query(query): Query<VocabularyQuery>,
) -> Result<Json<serde_json::Value>, StatusCode> {
    vocabulary_list!(s.scale_store, query, query.scale_db_id, scale_json)
}

async fn get_scale(
    State(s): State<AppState>,
    _user: aum_gateway::AuthenticatedUser,
    Path(id): Path<Uuid>,
) -> Result<Json<serde_json::Value>, StatusCode> {
    let item = s.scale_store.get(id).await.map_err(read_error)?;
    Ok(Json(
        json!({"metadata":metadata(1,0,1),"result":scale_json(&item)}),
    ))
}

fn variable_json(item: &StandardVariable) -> serde_json::Value {
    let mut payload = json!({
        "observationVariableDbId": item.id, "observationVariableName": item.name,
        "trait": trait_json(&item.r#trait), "method": method_json(&item.method), "scale": scale_json(&item.scale),
    });
    if let Some(reference) = &item.external_reference {
        payload["externalReferences"] =
            json!([{"referenceId": reference.id, "referenceSource": reference.source}]);
    }
    payload
}

fn legacy_variable_json(item: &crate::Variable) -> serde_json::Value {
    json!({"observationVariableDbId":item.id,"name":item.name})
}

async fn list_variables(
    State(s): State<AppState>,
    user: aum_gateway::AuthenticatedUser,
    Query(query): Query<VocabularyQuery>,
) -> Result<Json<serde_json::Value>, StatusCode> {
    let (page, size, offset) = query.paging()?;
    if let Some(store) = &s.standard_variable_store {
        let tenant = user.tenant_id.ok_or(StatusCode::FORBIDDEN)?;
        let filter = StandardVariableFilter {
            id: query.observation_variable_db_id,
            trait_id: query.trait_db_id,
            method_id: query.method_db_id,
            scale_id: query.scale_db_id,
        };
        let (total, rows) = store
            .definitions(tenant, filter, size, offset)
            .await
            .map_err(read_error)?;
        let data: Vec<_> = rows.iter().map(variable_json).collect();
        return Ok(Json(
            json!({"metadata":metadata(total,page,size),"result":{"data":data}}),
        ));
    }
    vocabulary_list!(
        s.variable_store,
        query,
        query.observation_variable_db_id,
        legacy_variable_json
    )
}

async fn get_variable(
    State(s): State<AppState>,
    user: aum_gateway::AuthenticatedUser,
    Path(id): Path<Uuid>,
) -> Result<Json<serde_json::Value>, StatusCode> {
    if let Some(store) = &s.standard_variable_store {
        let tenant = user.tenant_id.ok_or(StatusCode::FORBIDDEN)?;
        let (_, rows) = store
            .definitions(
                tenant,
                StandardVariableFilter {
                    id: Some(id),
                    ..Default::default()
                },
                1,
                0,
            )
            .await
            .map_err(read_error)?;
        let item = rows.first().ok_or(StatusCode::NOT_FOUND)?;
        return Ok(Json(
            json!({"metadata":metadata(1,0,1),"result":variable_json(item)}),
        ));
    }
    let item = s.variable_store.get(id).await.map_err(read_error)?;
    Ok(Json(
        json!({"metadata":metadata(1,0,1),"result":legacy_variable_json(&item)}),
    ))
}
pub(crate) fn observation_json(record: &crate::Observation) -> serde_json::Value {
    let mut payload = json!({
        "observationDbId": record.id, "value": record.value, "unit": record.unit,
        "observationUnitDbId": record.observation_unit_id, "germplasmDbId": record.accession_id,
        "observationVariableDbId": record.variable_id,
    });
    if record.field_trait_id.is_none() || record.variable_id.is_none() {
        payload["observationVariableName"] = json!(record.trait_name);
    }
    payload
}

fn unit_json(record: &crate::ObservationUnit) -> serde_json::Value {
    let mut unit = json!({
        "observationUnitDbId": record.id, "observationUnitName": record.name,
        "studyDbId": record.study_id, "germplasmDbId": record.accession_id,
    });
    if let Some(grid) = &record.grid_position {
        unit["observationUnitPosition"] = json!({
            "observationLevel": {"levelName": "plot", "levelCode": record.name, "levelOrder": 4},
            "observationLevelRelationships": [{"levelName": "rep", "levelCode": grid.replicate.to_string(), "levelOrder": 3}],
            "positionCoordinateX": grid.grid_column.to_string(), "positionCoordinateXType": "GRID_COL",
            "positionCoordinateY": grid.grid_row.to_string(), "positionCoordinateYType": "GRID_ROW",
        });
    }
    unit
}

async fn list_observations(
    State(s): State<AppState>,
    user: aum_gateway::AuthenticatedUser,
    method: Method,
    query: Result<Query<fieldbook::ReadQuery>, QueryRejection>,
) -> Result<Response, HttpError> {
    let tenant_id = user.tenant_id.ok_or_else(|| {
        fieldbook::error(StatusCode::FORBIDDEN, "An active organization is required")
    })?;
    if let Some(store) = &s.fieldbook_read_store {
        let Query(query) = query.map_err(|_| {
            fieldbook::error(
                StatusCode::BAD_REQUEST,
                "Invalid observation filter or page",
            )
        })?;
        let (page, size, offset) = query.paging()?;
        let audit = (method == Method::GET).then_some((&user, fieldbook::ReadSource::List));
        let (total, rows, receipt) = store
            .brapi_observations(tenant_id, query, size, offset, audit)
            .await
            .map_err(fieldbook::store_error)?;
        let data: Vec<_> = rows
            .iter()
            .map(|row| fieldbook::with_study(&row.observation, row.study_id))
            .collect();
        return Ok(fieldbook_read_response(
            Json(json!({"metadata":metadata(total,page,size), "result":{"data":data}})),
            receipt,
        ));
    }
    let list = s
        .observation_store
        .list_by_tenant(tenant_id)
        .await
        .unwrap_or_default();
    let data: Vec<serde_json::Value> = list.iter().map(observation_json).collect();
    let total = data.len();
    Ok(Json(
        json!({"metadata": { "pagination": { "totalCount": total, "pageSize": total, "currentPage": 0, "totalPages": 1 } }, "result": { "data": data }}),
    ).into_response())
}
async fn get_observation(
    State(s): State<AppState>,
    user: aum_gateway::AuthenticatedUser,
    method: Method,
    Path(id): Path<String>,
) -> Result<Response, HttpError> {
    let tenant = user.tenant_id.ok_or_else(|| {
        fieldbook::error(StatusCode::FORBIDDEN, "An active organization is required")
    })?;
    let id = Uuid::parse_str(&id).map_err(|_| fieldbook::store_error(ContractError::NotFound))?;
    if let Some(store) = &s.fieldbook_read_store {
        let query = fieldbook::ReadQuery::for_observation(id);
        let audit = (method == Method::GET).then_some((&user, fieldbook::ReadSource::Detail));
        let (_, rows, receipt) = store
            .brapi_observations(tenant, query, 1, 0, audit)
            .await
            .map_err(fieldbook::store_error)?;
        let row = rows
            .first()
            .ok_or_else(|| fieldbook::store_error(ContractError::NotFound))?;
        return Ok(fieldbook_read_response(
            Json(
                json!({"metadata":metadata(1,0,1), "result":fieldbook::with_study(&row.observation, row.study_id)}),
            ),
            receipt,
        ));
    }
    let record = s
        .observation_store
        .get(tenant, id)
        .await
        .map_err(read_error)?;
    Ok(Json(json!({"metadata":{}, "result":observation_json(&record)})).into_response())
}
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct ObservationUnitQuery {
    study_db_id: Option<Uuid>,
    germplasm_db_id: Option<Uuid>,
    observation_unit_db_id: Option<Uuid>,
    page: Option<usize>,
    page_size: Option<usize>,
}

async fn list_ous(
    State(s): State<AppState>,
    user: aum_gateway::AuthenticatedUser,
    Query(query): Query<ObservationUnitQuery>,
) -> Result<Json<serde_json::Value>, StatusCode> {
    let tenant_id = user.tenant_id.ok_or(StatusCode::FORBIDDEN)?;
    let page = query.page.unwrap_or(0);
    let page_size = query.page_size.unwrap_or(100).clamp(1, 1000);
    let offset = page.checked_mul(page_size).ok_or(StatusCode::BAD_REQUEST)?;
    let filter = ObservationUnitFilter {
        study_id: query.study_db_id,
        accession_id: query.germplasm_db_id,
        id: query.observation_unit_db_id,
    };
    let (total, list) = s
        .observation_unit_store
        .read_page(tenant_id, filter, page_size, offset)
        .await
        .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;
    let data: Vec<serde_json::Value> = list.iter().map(unit_json).collect();
    Ok(Json(
        json!({"metadata": metadata(total, page, page_size), "result": { "data": data }}),
    ))
}
async fn get_ou(
    State(s): State<AppState>,
    user: aum_gateway::AuthenticatedUser,
    Path(id): Path<String>,
) -> Result<Json<serde_json::Value>, StatusCode> {
    let tenant = user.tenant_id.ok_or(StatusCode::FORBIDDEN)?;
    let id = Uuid::parse_str(&id).map_err(|_| StatusCode::NOT_FOUND)?;
    let record = s
        .observation_unit_store
        .get(tenant, id)
        .await
        .map_err(|error| match error {
            ContractError::NotFound => StatusCode::NOT_FOUND,
            _ => StatusCode::INTERNAL_SERVER_ERROR,
        })?;
    Ok(Json(
        json!({"metadata": metadata(1, 0, 1), "result": unit_json(&record)}),
    ))
}
const OBSERVATION_LEVELS: &[(&str, &str, i32)] = &[
    ("study", "STUDY", 0),
    ("field", "FIELD", 1),
    ("block", "BLOCK", 2),
    ("rep", "REP", 3),
    ("plot", "PLOT", 4),
    ("sub-plot", "SUBPLOT", 5),
    ("plant", "PLANT", 6),
];

async fn list_observationlevels() -> Json<serde_json::Value> {
    // BrapiParams not defined in pheno; use simple pagination
    let page = 0usize;
    let page_size = 1000usize;
    let total = OBSERVATION_LEVELS.len();
    let data: Vec<serde_json::Value> = OBSERVATION_LEVELS
        .iter()
        .map(|(name, code, order)| json!({"levelName": name, "levelCode": code, "levelOrder": order}))
        .collect();
    Json(
        json!({"metadata": {"pagination": {"currentPage": page, "pageSize": page_size, "totalCount": total, "totalPages": 1}, "status": [{"message":"Success","messageType":"INFO"}], "datafiles": []}, "result": {"data": data}}),
    )
}

async fn list_ontologies(State(s): State<AppState>) -> Json<serde_json::Value> {
    brapi_list!(
        s.ontology_store,
        |x: &crate::Ontology| json!({"ontologyDbId": x.id, "ontologyName": x.name})
    )
}
async fn images_unavailable() -> impl IntoResponse {
    (
        StatusCode::NOT_IMPLEMENTED,
        Json(json!({
            "metadata": {
                "status": [{"message": crate::IMAGES_UNAVAILABLE, "messageType": "ERROR"}]
            }
        })),
    )
}
async fn list_events(State(s): State<AppState>) -> Json<serde_json::Value> {
    brapi_list!(
        s.event_store,
        |x: &crate::PEvent| json!({"eventDbId": x.id, "eventName": x.name})
    )
}

/// Filters for BrAPI Observation Search.
#[derive(Deserialize, Serialize, Default)]
pub struct ObservationSearchRequest {
    /// Observation database IDs to match when supplied.
    #[serde(rename = "observationDbIds")]
    pub observation_db_ids: Option<Vec<String>>,
}

async fn search_observations(
    State(s): State<AppState>,
    user: aum_gateway::AuthenticatedUser,
    Json(req): Json<ObservationSearchRequest>,
) -> (axum::http::StatusCode, axum::Json<serde_json::Value>) {
    use axum::http::StatusCode;
    let tenant_id = match user.tenant_id {
        Some(t) => t,
        None => {
            return (
                StatusCode::OK,
                axum::Json(json!({"metadata":{}, "result":{"data":[]}})),
            );
        }
    };
    let cfg = &s.search_config;
    let mut vals = 0usize;
    if let Some(v) = &req.observation_db_ids {
        vals += v.len();
    }
    if vals > cfg.max_filter_values {
        return (
            StatusCode::BAD_REQUEST,
            axum::Json(json!({"metadata":{}, "result":null})),
        );
    }
    let all = s
        .observation_store
        .list_by_tenant(tenant_id)
        .await
        .unwrap_or_default();
    let data: Vec<serde_json::Value> = all
        .iter()
        .filter(|x| {
            req.observation_db_ids
                .as_ref()
                .map(|ids| ids.iter().any(|id| x.id.to_string() == *id))
                .unwrap_or(true)
        })
        .map(observation_json)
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
            "observations".into(),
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

#[derive(serde::Deserialize, Default)]
struct PhenoSearchParams {
    page: Option<usize>,
    #[serde(rename = "pageSize")]
    page_size: Option<usize>,
}

async fn get_search_observations(
    State(s): State<AppState>,
    user: aum_gateway::AuthenticatedUser,
    Path(search_results_db_id): Path<String>,
    Query(p): Query<PhenoSearchParams>,
) -> (axum::http::StatusCode, axum::Json<serde_json::Value>) {
    use axum::http::StatusCode;
    let tenant_id = match user.tenant_id {
        Some(t) => t,
        None => {
            return (
                StatusCode::FORBIDDEN,
                axum::Json(json!({"metadata":{}, "result":null})),
            );
        }
    };
    let id = match uuid::Uuid::parse_str(&search_results_db_id) {
        Ok(u) => u,
        Err(_) => {
            return (
                StatusCode::NOT_FOUND,
                axum::Json(json!({"metadata":{}, "result":null})),
            );
        }
    };
    let job = match s.search_store.get_job(tenant_id, id).await {
        Ok(Some(j)) => j,
        Ok(None) => {
            return (
                StatusCode::NOT_FOUND,
                axum::Json(json!({"metadata":{}, "result":null})),
            );
        }
        Err(_) => {
            return (
                StatusCode::INTERNAL_SERVER_ERROR,
                axum::Json(json!({"metadata":{}, "result":null})),
            );
        }
    };
    if job.subject != user.subject || job.issuer != user.issuer || job.entity != "observations" {
        return (
            StatusCode::FORBIDDEN,
            axum::Json(json!({"metadata":{}, "result":null})),
        );
    }
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs() as i64;
    if job.expires_at <= now || job.status == "expired" {
        return (
            StatusCode::GONE,
            axum::Json(json!({"metadata":{}, "result":null})),
        );
    }
    match job.status.as_str() {
        "queued" | "running" => {
            return (
                StatusCode::ACCEPTED,
                axum::Json(
                    json!({"metadata":{}, "result":{"searchResultsDbId": job.id, "status": job.status}}),
                ),
            );
        }
        "failed" => {
            return (
                StatusCode::INTERNAL_SERVER_ERROR,
                axum::Json(json!({"metadata":{}, "result":null, "error": job.error})),
            );
        }
        "completed" => {}
        _ => {
            return (
                StatusCode::NOT_FOUND,
                axum::Json(json!({"metadata":{}, "result":null})),
            );
        }
    }
    let page = p.page.unwrap_or(0);
    let page_size = p
        .page_size
        .unwrap_or(100)
        .clamp(1, s.search_config.max_page_size);
    let offset = page * page_size;
    match s
        .search_store
        .list_results(tenant_id, id, offset, page_size)
        .await
    {
        Ok((rows, total)) => {
            let total_pages = if total == 0 {
                0
            } else {
                (total as usize).div_ceil(page_size)
            };
            (
                StatusCode::OK,
                axum::Json(
                    json!({"metadata": { "pagination": { "totalCount": total, "pageSize": page_size, "currentPage": page, "totalPages": total_pages } }, "result": { "data": rows }}),
                ),
            )
        }
        Err(e) if e == "expired" => (
            StatusCode::GONE,
            axum::Json(json!({"metadata":{}, "result":null})),
        ),
        Err(_) => (
            StatusCode::INTERNAL_SERVER_ERROR,
            axum::Json(json!({"metadata":{}, "result":null})),
        ),
    }
}
