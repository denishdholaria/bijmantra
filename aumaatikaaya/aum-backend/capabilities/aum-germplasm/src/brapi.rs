use aum_contracts::brapi::metadata;
use aum_contracts::passport::{PassportAccession, PassportFilter, PassportReadSource};
use axum::extract::{Path, Query, State};
use axum::http::{Method, StatusCode};
use axum::response::{IntoResponse, Response};

use crate::UnscopedAccess;
use axum::routing::{get, post};
use axum::{Extension, Json, Router};
use serde::Deserialize;
use serde_json::json;
use std::str::FromStr;
use uuid::Uuid;

use crate::AppState;
use crate::routes::{passport_read_audit, passport_read_response};

mod lineage;
pub use lineage::LINEAGE_READS;
mod seed_lot_catalog;
pub use seed_lot_catalog::SEED_LOT_READS;

pub(crate) fn accession_read_tenant(user: &aum_gateway::AuthenticatedUser) -> Option<Uuid> {
    user.tenant_id.filter(|_| {
        user.permissions
            .iter()
            .any(|permission| permission == "germplasm:accession:read")
    })
}

const GERMPLASM_LIST: &str = "/brapi/v2/germplasm";
const GERMPLASM_DETAIL: &str = "/brapi/v2/germplasm/{germplasmDbId}";

/// Selects the legacy read view or the official passport-backed read profile.
#[derive(Clone, Copy)]
pub enum AccessionReadProfile {
    /// Retain the pre-passport response for existing local and API clients.
    Compatibility,
    /// Publish only passport-complete accessions under the standard contract.
    Passport(PassportOptionalFields),
}

impl AccessionReadProfile {
    /// The native import preview describes the same profile as both Germplasm reads.
    pub(crate) fn selection(self) -> (&'static str, Vec<&'static str>) {
        match self {
            Self::Compatibility => ("compatibility", Vec::new()),
            Self::Passport(fields) => (
                "passport",
                [
                    ("genus", fields.genus),
                    ("species", fields.species),
                    ("countryOfOriginCode", fields.country_of_origin),
                    ("externalReferences", fields.external_references),
                ]
                .into_iter()
                .filter_map(|(name, allowed)| allowed.then_some(name))
                .collect(),
            ),
        }
    }

    /// Routes suitable for advertising in BrAPI ServerInfo.
    pub const fn calls(self) -> &'static [&'static str] {
        match self {
            Self::Compatibility => &[],
            Self::Passport(_) => &[GERMPLASM_LIST, GERMPLASM_DETAIL],
        }
    }
}

/// Optional fields included in BrAPI passport responses for this deployment.
#[derive(Clone, Copy, Default)]
pub struct PassportOptionalFields {
    genus: bool,
    species: bool,
    country_of_origin: bool,
    external_references: bool,
}

impl PassportOptionalFields {
    /// Preserve the original passport profile when no field list is configured.
    pub const ALL: Self = Self {
        genus: true,
        species: true,
        country_of_origin: true,
        external_references: true,
    };
}

impl FromStr for PassportOptionalFields {
    type Err = &'static str;

    fn from_str(value: &str) -> Result<Self, Self::Err> {
        let mut fields = Self::default();
        if !value.trim().is_empty() {
            for name in value.split(',').map(str::trim) {
                match name {
                    "genus" => fields.genus = true,
                    "species" => fields.species = true,
                    "countryOfOriginCode" => fields.country_of_origin = true,
                    "externalReferences" => fields.external_references = true,
                    _ => {
                        return Err(
                            "use a comma-separated list of genus, species, countryOfOriginCode, or externalReferences",
                        );
                    }
                }
            }
        }
        Ok(fields)
    }
}

/// Returns BrAPI v2 compatible routes for germplasm entities.
pub fn routes(
    state: AppState,
    unscoped: UnscopedAccess,
    profile: AccessionReadProfile,
    seed_lot_balances: Option<std::sync::Arc<dyn aum_contracts::SeedLotBalanceReader>>,
) -> Router {
    let mut router = Router::new()
        .route(
            GERMPLASM_LIST,
            get(list_germplasm).layer(Extension(profile)),
        )
        .route(
            GERMPLASM_DETAIL,
            get(get_germplasm).layer(Extension(profile)),
        )
        .route("/brapi/v2/search/germplasm", post(search_germplasm))
        .route(
            "/brapi/v2/search/germplasm/{searchResultsDbId}",
            get(get_search_germplasm),
        );
    if state.lineage.is_some() {
        router = router.merge(lineage::routes());
    } else if unscoped == UnscopedAccess::Allowed {
        router = router
            .route("/brapi/v2/crosses", get(list_crosses))
            .route("/brapi/v2/crosses/{id}", get(get_cross))
            .route("/brapi/v2/pedigree", get(list_pedigree))
            .route("/brapi/v2/crossingprojects", get(list_crossingprojects))
            .route("/brapi/v2/plannedcrosses", get(list_plannedcrosses));
    }
    if state.seedlot_catalog.is_some() {
        router = router.merge(seed_lot_catalog::routes(seed_lot_balances));
    } else if unscoped == UnscopedAccess::Allowed {
        router = router
            .route("/brapi/v2/seedlots", get(list_seedlots))
            .route("/brapi/v2/seedlots/{id}", get(get_seedlot));
    }
    if unscoped == UnscopedAccess::Allowed {
        router = router
            .route("/brapi/v2/attributes", get(list_attributes))
            .route("/brapi/v2/attributevalues", get(list_attributevalues));
        if state.lineage.is_some() {
            router = router.route("/brapi/v2/crosses/{id}", get(get_cross));
        }
    }
    router.with_state(state)
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct GermplasmQuery {
    germplasm_db_id: Option<Uuid>,
    germplasm_name: Option<String>,
    accession_number: Option<String>,
    common_crop_name: Option<String>,
    #[serde(rename = "germplasmPUI")]
    germplasm_pui: Option<String>,
    page: Option<usize>,
    page_size: Option<usize>,
}

fn passport_json(
    passport: &PassportAccession,
    fields: PassportOptionalFields,
) -> serde_json::Value {
    let mut result = json!({
        "germplasmDbId": passport.accession_id,
        "germplasmName": passport.name.as_deref().unwrap_or(&passport.number),
        "accessionNumber": passport.number,
        "defaultDisplayName": passport.name.as_deref().unwrap_or(&passport.number),
        "commonCropName": passport.common_crop_name,
        "germplasmPUI": passport.germplasm_pui,
    });
    for (key, value, allowed) in [
        ("genus", &passport.details.genus, fields.genus),
        ("species", &passport.details.species, fields.species),
        (
            "countryOfOriginCode",
            &passport.details.country_of_origin_code,
            fields.country_of_origin,
        ),
    ] {
        if allowed && let Some(value) = value {
            result[key] = json!(value);
        }
    }
    if fields.external_references
        && let Some((source, id)) = passport.details.reference_key()
    {
        result["externalReferences"] = json!([{ "referenceSource": source, "referenceId": id }]);
    }
    result
}

fn germplasm_json(accession: &crate::Accession) -> serde_json::Value {
    json!({
        "germplasmDbId": accession.id,
        "germplasmName": accession.number,
        "accessionNumber": accession.number,
        "defaultDisplayName": accession.name.as_deref().unwrap_or(&accession.number),
    })
}

fn germplasm_read_error(error: aum_contracts::ContractError) -> StatusCode {
    match error {
        aum_contracts::ContractError::NotFound => StatusCode::NOT_FOUND,
        _ => StatusCode::INTERNAL_SERVER_ERROR,
    }
}

async fn list_germplasm(
    State(s): State<AppState>,
    user: aum_gateway::AuthenticatedUser,
    method: Method,
    Extension(profile): Extension<AccessionReadProfile>,
    Query(query): Query<GermplasmQuery>,
) -> Result<Response, StatusCode> {
    let tenant_id = accession_read_tenant(&user).ok_or(StatusCode::FORBIDDEN)?;
    let page = query.page.unwrap_or(0);
    let page_size = query.page_size.unwrap_or(100).clamp(1, 1000);
    let offset = page
        .checked_mul(page_size)
        .filter(|offset| i64::try_from(*offset).is_ok())
        .ok_or(StatusCode::BAD_REQUEST)?;
    if let AccessionReadProfile::Passport(fields) = profile {
        let filter = PassportFilter {
            accession_id: query.germplasm_db_id,
            accession_number: query.accession_number,
            name: query.germplasm_name,
            crop: query.common_crop_name,
            pui: query.germplasm_pui,
            ..Default::default()
        };
        let result = s
            .germplasm
            .read_passport_page(
                tenant_id,
                filter,
                page_size,
                offset,
                passport_read_audit(method, user, PassportReadSource::BrApiList),
            )
            .await
            .map_err(germplasm_read_error)?;
        return Ok(passport_read_response(
            Json(json!({
                "metadata": metadata(result.total, page, page_size),
                "result": {"data": result.rows.iter().map(|row| passport_json(row, fields)).collect::<Vec<_>>()}
            })),
            result.receipt_id,
        ));
    }
    let search = query.germplasm_name.as_deref().unwrap_or_default().trim();
    let (rows, total) = if let Some(id) = query.germplasm_db_id {
        match s.germplasm.get(tenant_id, id).await {
            Ok(accession) => {
                let search = search.to_lowercase();
                if accession.number.to_lowercase().contains(&search)
                    || accession
                        .name
                        .as_deref()
                        .unwrap_or_default()
                        .to_lowercase()
                        .contains(&search)
                {
                    ([accession].into_iter().skip(offset).collect(), 1)
                } else {
                    (Vec::new(), 0)
                }
            }
            Err(aum_contracts::ContractError::NotFound) => (Vec::new(), 0),
            Err(error) => return Err(germplasm_read_error(error)),
        }
    } else {
        s.germplasm
            .search_accessions(tenant_id, search, None, page_size, offset)
            .await
            .map_err(germplasm_read_error)?
    };
    let data: Vec<_> = rows.iter().map(germplasm_json).collect();
    Ok(
        Json(json!({"metadata": metadata(total, page, page_size), "result": { "data": data }}))
            .into_response(),
    )
}
async fn get_germplasm(
    State(s): State<AppState>,
    user: aum_gateway::AuthenticatedUser,
    method: Method,
    Extension(profile): Extension<AccessionReadProfile>,
    Path(id): Path<String>,
) -> Result<Response, StatusCode> {
    let tenant_id = accession_read_tenant(&user).ok_or(StatusCode::FORBIDDEN)?;
    let id = Uuid::parse_str(&id).map_err(|_| StatusCode::NOT_FOUND)?;
    if let AccessionReadProfile::Passport(fields) = profile {
        let result = s
            .germplasm
            .read_passport_page(
                tenant_id,
                PassportFilter {
                    accession_id: Some(id),
                    ..Default::default()
                },
                1,
                0,
                passport_read_audit(method, user, PassportReadSource::BrApiDetail),
            )
            .await
            .map_err(germplasm_read_error)?;
        let passport = result.rows.first().ok_or(StatusCode::NOT_FOUND)?;
        return Ok(passport_read_response(
            Json(json!({"metadata": metadata(1, 0, 1), "result": passport_json(passport, fields)})),
            result.receipt_id,
        ));
    }
    let accession = s
        .germplasm
        .get(tenant_id, id)
        .await
        .map_err(germplasm_read_error)?;
    Ok(
        Json(json!({"metadata": metadata(1, 0, 1), "result": germplasm_json(&accession)}))
            .into_response(),
    )
}
async fn list_seedlots(
    State(s): State<AppState>,
    user: aum_gateway::AuthenticatedUser,
) -> Json<serde_json::Value> {
    let tenant_id = match user.tenant_id {
        Some(t) => t,
        None => return Json(json!({"metadata":{}, "result":{"data":[]}})),
    };
    let list = s
        .seedlot
        .list_by_tenant(tenant_id)
        .await
        .unwrap_or_default();
    let data: Vec<serde_json::Value> = list.iter().map(|x: &crate::SeedLot| json!({"seedLotDbId": x.id, "seedLotNumber": x.lot_number, "quantity": x.quantity})).collect();
    let total = data.len();
    Json(
        json!({"metadata": { "pagination": { "totalCount": total, "pageSize": total, "currentPage": 0, "totalPages": 1 } }, "result": { "data": data }}),
    )
}
async fn get_seedlot(
    State(s): State<AppState>,
    user: aum_gateway::AuthenticatedUser,
    Path(id): Path<String>,
) -> Json<serde_json::Value> {
    let tenant_id = match user.tenant_id {
        Some(t) => t,
        None => return Json(json!({"metadata":{}, "result": null})),
    };
    let uuid = Uuid::parse_str(&id).ok();
    let item = match uuid {
        Some(u) => s.seedlot.get(tenant_id, u).await.ok(),
        None => None,
    };
    match item {
        Some(x) => Json(
            json!({"metadata":{}, "result": {"seedLotDbId": x.id, "seedLotNumber": x.lot_number}}),
        ),
        None => Json(json!({"metadata":{}, "result": null})),
    }
}
async fn list_crosses(
    State(s): State<AppState>,
    user: aum_gateway::AuthenticatedUser,
) -> Json<serde_json::Value> {
    let tenant_id = match user.tenant_id {
        Some(t) => t,
        None => return Json(json!({"metadata":{}, "result":{"data":[]}})),
    };
    let list = s.cross.list_by_tenant(tenant_id).await.unwrap_or_default();
    let data: Vec<serde_json::Value> = list
        .iter()
        .map(|x: &crate::GPCross| json!({"crossDbId": x.id, "crossName": x.name}))
        .collect();
    let total = data.len();
    Json(
        json!({"metadata": { "pagination": { "totalCount": total, "pageSize": total, "currentPage": 0, "totalPages": 1 } }, "result": { "data": data }}),
    )
}
async fn get_cross(
    State(s): State<AppState>,
    user: aum_gateway::AuthenticatedUser,
    Path(id): Path<String>,
) -> Json<serde_json::Value> {
    let tenant_id = match user.tenant_id {
        Some(t) => t,
        None => return Json(json!({"metadata":{}, "result": null})),
    };
    let uuid = Uuid::parse_str(&id).ok();
    let item = match uuid {
        Some(u) => s.cross.get(tenant_id, u).await.ok(),
        None => None,
    };
    match item {
        Some(x) => Json(json!({"metadata":{}, "result": {"crossDbId": x.id, "crossName": x.name}})),
        None => Json(json!({"metadata":{}, "result": null})),
    }
}
async fn list_pedigree(
    State(s): State<AppState>,
    user: aum_gateway::AuthenticatedUser,
) -> Json<serde_json::Value> {
    let tenant_id = match user.tenant_id {
        Some(t) => t,
        None => return Json(json!({"metadata":{}, "result":{"data":[]}})),
    };
    let list = s
        .pedigree
        .list_by_tenant(tenant_id)
        .await
        .unwrap_or_default();
    let data: Vec<serde_json::Value> = list
        .iter()
        .map(|x: &crate::Pedigree| json!({"pedigreeDbId": x.id, "germplasmDbId": x.germplasm_id}))
        .collect();
    let total = data.len();
    Json(
        json!({"metadata": { "pagination": { "totalCount": total, "pageSize": total, "currentPage": 0, "totalPages": 1 } }, "result": { "data": data }}),
    )
}
async fn list_attributes(
    State(s): State<AppState>,
    user: aum_gateway::AuthenticatedUser,
) -> Json<serde_json::Value> {
    let tenant_id = match user.tenant_id {
        Some(t) => t,
        None => return Json(json!({"metadata":{}, "result":{"data":[]}})),
    };
    let list = s
        .attribute
        .list_by_tenant(tenant_id)
        .await
        .unwrap_or_default();
    let data: Vec<serde_json::Value> = list
        .iter()
        .map(
            |x: &crate::GermplasmAttribute| json!({"attributeDbId": x.id, "attributeName": x.name}),
        )
        .collect();
    let total = data.len();
    Json(
        json!({"metadata": { "pagination": { "totalCount": total, "pageSize": total, "currentPage": 0, "totalPages": 1 } }, "result": { "data": data }}),
    )
}
async fn list_attributevalues(
    State(s): State<AppState>,
    user: aum_gateway::AuthenticatedUser,
) -> Json<serde_json::Value> {
    let tenant_id = match user.tenant_id {
        Some(t) => t,
        None => return Json(json!({"metadata":{}, "result":{"data":[]}})),
    };
    let list = s
        .attribute_value
        .list_by_tenant(tenant_id)
        .await
        .unwrap_or_default();
    let data: Vec<serde_json::Value> = list.iter().map(|x: &crate::GermplasmAttributeValue| json!({"attributeValueDbId": x.id, "value": x.value})).collect();
    let total = data.len();
    Json(
        json!({"metadata": { "pagination": { "totalCount": total, "pageSize": total, "currentPage": 0, "totalPages": 1 } }, "result": { "data": data }}),
    )
}
async fn list_crossingprojects(
    State(s): State<AppState>,
    user: aum_gateway::AuthenticatedUser,
) -> Json<serde_json::Value> {
    let tenant_id = match user.tenant_id {
        Some(t) => t,
        None => return Json(json!({"metadata":{}, "result":{"data":[]}})),
    };
    let list = s
        .crossing_project
        .list_by_tenant(tenant_id)
        .await
        .unwrap_or_default();
    let data: Vec<serde_json::Value> = list.iter().map(|x: &crate::CrossingProject| json!({"crossingProjectDbId": x.id, "crossingProjectName": x.name})).collect();
    let total = data.len();
    Json(
        json!({"metadata": { "pagination": { "totalCount": total, "pageSize": total, "currentPage": 0, "totalPages": 1 } }, "result": { "data": data }}),
    )
}
async fn list_plannedcrosses(
    State(s): State<AppState>,
    user: aum_gateway::AuthenticatedUser,
) -> Json<serde_json::Value> {
    let tenant_id = match user.tenant_id {
        Some(t) => t,
        None => return Json(json!({"metadata":{}, "result":{"data":[]}})),
    };
    let list = s
        .planned_cross
        .list_by_tenant(tenant_id)
        .await
        .unwrap_or_default();
    let data: Vec<serde_json::Value> = list
        .iter()
        .map(|x: &crate::PlannedCross| json!({"plannedCrossDbId": x.id}))
        .collect();
    let total = data.len();
    Json(
        json!({"metadata": { "pagination": { "totalCount": total, "pageSize": total, "currentPage": 0, "totalPages": 1 } }, "result": { "data": data }}),
    )
}

/// Filters for BrAPI Germplasm Search.
#[derive(serde::Deserialize, serde::Serialize, Default)]
pub struct GermplasmSearchRequest {
    /// Accession display names to match when supplied.
    #[serde(rename = "germplasmNames")]
    pub germplasm_names: Option<Vec<String>>,
    /// Accession numbers to match when supplied.
    #[serde(rename = "accessionNumbers")]
    pub accession_numbers: Option<Vec<String>>,
}

async fn search_germplasm(
    State(s): State<AppState>,
    user: aum_gateway::AuthenticatedUser,
    Json(req): Json<GermplasmSearchRequest>,
) -> (axum::http::StatusCode, axum::Json<serde_json::Value>) {
    use axum::http::StatusCode;
    let tenant_id = match accession_read_tenant(&user) {
        Some(t) => t,
        None => {
            return (
                StatusCode::FORBIDDEN,
                axum::Json(json!({"metadata":{}, "result":null})),
            );
        }
    };
    // validate filter value counts
    let cfg = &s.search_config;
    let mut count_vals = 0usize;
    if let Some(v) = &req.germplasm_names {
        count_vals += v.len();
    }
    if let Some(v) = &req.accession_numbers {
        count_vals += v.len();
    }
    if count_vals > cfg.max_filter_values {
        return (
            StatusCode::BAD_REQUEST,
            axum::Json(json!({"metadata":{}, "result":null, "error":"too many filter values"})),
        );
    }
    let all = match s.germplasm.list_by_tenant(tenant_id).await {
        Ok(accessions) => accessions,
        Err(_) => {
            return (
                StatusCode::INTERNAL_SERVER_ERROR,
                Json(json!({"metadata":{}, "result":null})),
            );
        }
    };
    let data: Vec<serde_json::Value> = all
        .iter()
        .filter(|a| {
            let name_ok = req
                .germplasm_names
                .as_ref()
                .map(|names| names.iter().any(|n| a.number.contains(n) || a.name.as_ref().map(|nm| nm.contains(n)).unwrap_or(false)))
                .unwrap_or(true);
            let acc_ok = req
                .accession_numbers
                .as_ref()
                .map(|nums| nums.contains(&a.number))
                .unwrap_or(true);
            name_ok && acc_ok
        })
        .map(|a| {
            json!({"germplasmDbId": a.id, "germplasmName": a.number, "accessionNumber": a.number, "defaultDisplayName": a.name.clone().unwrap_or_else(|| a.number.clone())})
        })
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
    // async path
    let filter = serde_json::to_value(&req).unwrap_or(serde_json::Value::Null);
    match s
        .search_store
        .create_job(
            tenant_id,
            user.subject.clone(),
            user.issuer.clone(),
            "germplasm".into(),
            filter,
            cfg.result_ttl_seconds,
            cfg.max_attempts,
        )
        .await
    {
        Ok(job) => {
            // store precomputed? We'll let worker recompute; but to avoid recompute mismatch, store results count? Worker recomputes.
            (
                StatusCode::ACCEPTED,
                axum::Json(json!({"metadata":{}, "result":{"searchResultsDbId": job.id}})),
            )
        }
        Err(e) => (
            StatusCode::INTERNAL_SERVER_ERROR,
            axum::Json(json!({"metadata":{}, "result":null, "error": e})),
        ),
    }
}

#[derive(serde::Deserialize, Default)]
struct GermplasmSearchParams {
    page: Option<usize>,
    #[serde(rename = "pageSize")]
    page_size: Option<usize>,
}

async fn get_search_germplasm(
    State(s): State<AppState>,
    user: aum_gateway::AuthenticatedUser,
    Path(search_results_db_id): Path<String>,
    Query(p): Query<GermplasmSearchParams>,
) -> (axum::http::StatusCode, axum::Json<serde_json::Value>) {
    use axum::http::StatusCode;
    let tenant_id = match accession_read_tenant(&user) {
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
    // auth: requester must match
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
    if job.subject != user.subject || job.issuer != user.issuer {
        return (
            StatusCode::FORBIDDEN,
            axum::Json(json!({"metadata":{}, "result":null})),
        );
    }
    if job.entity != "germplasm" {
        return (
            StatusCode::NOT_FOUND,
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
    // pagination from query params? BrAPI search retrieval usually supports page/pageSize via query. Extract from request? We don't have Query here. Add Query param.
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
