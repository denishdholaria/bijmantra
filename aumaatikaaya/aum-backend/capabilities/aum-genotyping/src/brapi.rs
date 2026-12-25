use aum_contracts::brapi::metadata;
use axum::extract::{Path, Query, State};
use axum::routing::{get, post};
use axum::{Json, Router};
use serde::{Deserialize, Serialize};
use serde_json::json;
use uuid::Uuid;

use crate::AppState;

mod genotype_exchange;
mod mapped_coordinates;
mod reference_catalog;
pub(crate) mod samples;

const PLATES: &str = "/brapi/v2/plates";
const PLATE: &str = "/brapi/v2/plates/{plateDbId}";
/// Genotyping read operations admitted to the BrAPI discovery profile.
pub const READ_PROFILE: &[&str] = &[PLATES, PLATE];
const SAMPLES: &str = "/brapi/v2/samples";
const SAMPLE: &str = "/brapi/v2/samples/{sampleDbId}";
/// PostgreSQL sample reads admitted to the BrAPI discovery profile.
pub const SAMPLE_READS: &[&str] = &[SAMPLES, SAMPLE];
/// PostgreSQL sample submission admitted to the BrAPI discovery profile.
pub const SAMPLE_POSTS: &[&str] = &[SAMPLES];
const REFERENCES: &str = "/brapi/v2/references";
const REFERENCE: &str = "/brapi/v2/references/{referenceDbId}";
const REFERENCE_SETS: &str = "/brapi/v2/referencesets";
const REFERENCE_SET: &str = "/brapi/v2/referencesets/{referenceSetDbId}";
/// PostgreSQL reference catalog reads admitted to discovery.
pub const REFERENCE_READS: &[&str] = &[REFERENCES, REFERENCE, REFERENCE_SETS, REFERENCE_SET];
const MAPS: &str = "/brapi/v2/maps";
const MAP: &str = "/brapi/v2/maps/{mapDbId}";
const LINKAGE_GROUPS: &str = "/brapi/v2/maps/{mapDbId}/linkagegroups";
const MARKER_POSITIONS: &str = "/brapi/v2/markerpositions";
/// PostgreSQL map, linkage-group and checked marker reads admitted to discovery.
pub const MAPPED_COORDINATE_READS: &[&str] = &[MAPS, MAP, LINKAGE_GROUPS, MARKER_POSITIONS];
const VARIANT_SETS: &str = "/brapi/v2/variantsets";
const VARIANT_SET: &str = "/brapi/v2/variantsets/{variantSetDbId}";
const ALLELE_MATRIX: &str = "/brapi/v2/allelematrix";
const VARIANTS: &str = "/brapi/v2/variants";
const VARIANT: &str = "/brapi/v2/variants/{variantDbId}";
const CALL_SETS: &str = "/brapi/v2/callsets";
const CALL_SET: &str = "/brapi/v2/callsets/{callSetDbId}";
const CALLS: &str = "/brapi/v2/calls";
/// PostgreSQL normalized genotype exchange reads admitted to discovery.
pub const GENOTYPE_EXCHANGE_READS: &[&str] = &[
    VARIANT_SETS,
    VARIANT_SET,
    VARIANTS,
    VARIANT,
    CALL_SETS,
    CALL_SET,
    CALLS,
    ALLELE_MATRIX,
];

/// Returns BrAPI v2 compatible routes for genotyping entities.
pub fn routes(state: AppState) -> Router {
    let router = if state.brapi_sample_store.is_some() {
        Router::new()
            .route(SAMPLES, get(samples::list).post(samples::submit))
            .route(SAMPLE, get(samples::detail))
    } else {
        Router::new()
            .route(
                SAMPLES,
                get(list_samples).post(crate::routes::create_sample),
            )
            .route(SAMPLE, get(get_sample))
    };
    let router = if state.reference_catalog.is_some() {
        router
            .route(REFERENCES, get(reference_catalog::list_references))
            .route(REFERENCE, get(reference_catalog::reference))
            .route(REFERENCE_SETS, get(reference_catalog::list_sets))
            .route(REFERENCE_SET, get(reference_catalog::reference_set))
            .route(MAPS, get(mapped_coordinates::list_maps))
            .route(MAP, get(mapped_coordinates::map))
            .route(LINKAGE_GROUPS, get(mapped_coordinates::linkage_groups))
            .route(MARKER_POSITIONS, get(mapped_coordinates::markers))
    } else {
        router
            .route(REFERENCES, get(list_references))
            .route(REFERENCE, get(get_reference))
            .route(REFERENCE_SETS, get(list_referencesets))
            .route(REFERENCE_SET, get(get_referenceset))
            .route(MARKER_POSITIONS, get(list_markerpositions))
    };
    let router = if state.genotype_exchange.is_some() {
        router
            .route(VARIANT_SETS, get(genotype_exchange::list_sets))
            .route(VARIANT_SET, get(genotype_exchange::get_set))
            .route(VARIANTS, get(genotype_exchange::list_variants))
            .route(VARIANT, get(genotype_exchange::variant))
            .route(CALL_SETS, get(genotype_exchange::list_call_sets))
            .route(CALL_SET, get(genotype_exchange::call_set))
            .route(CALLS, get(genotype_exchange::list_calls))
            .route(ALLELE_MATRIX, get(genotype_exchange::matrix))
    } else {
        router
            .route(VARIANT_SETS, get(list_variantsets))
            .route(VARIANT_SET, get(get_variantset))
            .route(VARIANTS, get(list_variants))
            .route(VARIANT, get(get_variant))
            .route(CALL_SETS, get(list_callsets))
            .route(CALL_SET, get(get_callset))
            .route(CALLS, get(list_calls))
            .route(ALLELE_MATRIX, get(list_allelematrix))
    };
    router
        .route("/brapi/v2/search/samples", post(search_samples))
        .route(
            "/brapi/v2/search/samples/{searchResultsDbId}",
            get(get_search_samples),
        )
        .route("/brapi/v2/search/variants", post(search_variants))
        .route(
            "/brapi/v2/search/variants/{searchResultsDbId}",
            get(get_search_variants),
        )
        .route("/brapi/v2/markerpositions/{id}", get(get_markerposition))
        .route("/brapi/v2/calls/{id}", get(get_call))
        .route(PLATES, get(list_plates))
        .route(PLATE, get(get_plate))
        .route("/brapi/v2/genomemaps", get(list_genomemaps))
        .route("/brapi/v2/genomemaps/{id}", get(get_genomemap))
        .route("/brapi/v2/allelematrix/{id}", get(get_allelematrix))
        .route("/brapi/v2/vendor", get(list_vendor))
        .route("/brapi/v2/vendor/{id}", get(get_vendor))
        .with_state(state)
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

async fn list_samples(
    State(s): State<AppState>,
    user: aum_gateway::AuthenticatedUser,
) -> Json<serde_json::Value> {
    let tenant_id = match user.tenant_id {
        Some(t) => t,
        None => return Json(json!({"metadata":{}, "result":{"data":[]}})),
    };
    let list = s
        .sample_store
        .list_by_tenant(tenant_id)
        .await
        .unwrap_or_default();
    let data: Vec<serde_json::Value> = list
        .iter()
        .map(|x: &crate::Sample| json!({"sampleDbId": x.id, "sampleName": x.name}))
        .collect();
    let total = data.len();
    Json(
        json!({"metadata": { "pagination": { "totalCount": total, "pageSize": total, "currentPage": 0, "totalPages": 1 } }, "result": { "data": data }}),
    )
}
async fn get_sample(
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
        Some(u) => s.sample_store.get(tenant_id, u).await.ok(),
        None => None,
    };
    match item {
        Some(x) => {
            Json(json!({"metadata":{}, "result": {"sampleDbId": x.id, "sampleName": x.name}}))
        }
        None => Json(json!({"metadata":{}, "result": null})),
    }
}
fn legacy_genotyping_tenant(
    user: &aum_gateway::AuthenticatedUser,
) -> Result<Uuid, axum::http::StatusCode> {
    user.tenant_id
        .filter(|_| {
            user.permissions
                .iter()
                .any(|permission| permission == "genotyping.read")
        })
        .ok_or(axum::http::StatusCode::FORBIDDEN)
}

fn legacy_genotyping_error(problem: aum_contracts::ContractError) -> axum::http::StatusCode {
    use axum::http::StatusCode;
    match problem {
        aum_contracts::ContractError::NotFound => StatusCode::NOT_FOUND,
        _ => StatusCode::INTERNAL_SERVER_ERROR,
    }
}

async fn list_variantsets(
    State(s): State<AppState>,
    user: aum_gateway::AuthenticatedUser,
) -> Result<Json<serde_json::Value>, axum::http::StatusCode> {
    let tenant = legacy_genotyping_tenant(&user)?;
    let rows = s
        .variant_set_store
        .list_paginated(tenant, 100, 0)
        .await
        .map_err(legacy_genotyping_error)?;
    let total = s
        .variant_set_store
        .count(tenant)
        .await
        .map_err(legacy_genotyping_error)?;
    let data: Vec<_> = rows
        .into_iter()
        .map(|x| json!({"variantSetDbId": x.id, "variantSetName":x.name}))
        .collect();
    Ok(Json(
        json!({"metadata":metadata(total,0,100),"result":{"data":data}}),
    ))
}

async fn get_variantset(
    State(s): State<AppState>,
    user: aum_gateway::AuthenticatedUser,
    Path(id): Path<String>,
) -> Result<Json<serde_json::Value>, axum::http::StatusCode> {
    let tenant = legacy_genotyping_tenant(&user)?;
    let id = Uuid::parse_str(&id).map_err(|_| axum::http::StatusCode::NOT_FOUND)?;
    let x = s
        .variant_set_store
        .get(tenant, id)
        .await
        .map_err(legacy_genotyping_error)?;
    Ok(Json(
        json!({"metadata":metadata(1,0,1),"result":{"variantSetDbId": x.id, "variantSetName":x.name}}),
    ))
}

async fn list_variants(
    State(s): State<AppState>,
    user: aum_gateway::AuthenticatedUser,
) -> Result<Json<serde_json::Value>, axum::http::StatusCode> {
    let tenant = legacy_genotyping_tenant(&user)?;
    let rows = s
        .variant_store
        .list_paginated(tenant, 100, 0)
        .await
        .map_err(legacy_genotyping_error)?;
    let total = s
        .variant_store
        .count(tenant)
        .await
        .map_err(legacy_genotyping_error)?;
    let data: Vec<_> = rows
        .into_iter()
        .map(|x| json!({"variantDbId":x.id,"variantName":x.name}))
        .collect();
    Ok(Json(
        json!({"metadata":metadata(total,0,100),"result":{"data":data}}),
    ))
}

async fn get_variant(
    State(s): State<AppState>,
    user: aum_gateway::AuthenticatedUser,
    Path(id): Path<String>,
) -> Result<Json<serde_json::Value>, axum::http::StatusCode> {
    let tenant = legacy_genotyping_tenant(&user)?;
    let id = Uuid::parse_str(&id).map_err(|_| axum::http::StatusCode::NOT_FOUND)?;
    let x = s
        .variant_store
        .get(tenant, id)
        .await
        .map_err(legacy_genotyping_error)?;
    Ok(Json(
        json!({"metadata":metadata(1,0,1),"result":{"variantDbId":x.id,"variantName":x.name}}),
    ))
}

async fn list_markerpositions(
    State(s): State<AppState>,
    user: aum_gateway::AuthenticatedUser,
) -> Json<serde_json::Value> {
    let tenant_id = match user.tenant_id {
        Some(t) => t,
        None => return Json(json!({"metadata":{}, "result":{"data":[]}})),
    };
    let list = s
        .marker_position_store
        .list_by_tenant(tenant_id)
        .await
        .unwrap_or_default();
    let data: Vec<serde_json::Value> = list.iter().map(|x: &crate::MarkerPosition| json!({"markerPositionDbId": x.id, "variantDbId": x.variant_id, "mapDbId": x.map_id, "linkageGroupName": x.linkage_group_name, "position": x.position})).collect();
    let total = data.len();
    Json(
        json!({"metadata": { "pagination": { "totalCount": total, "pageSize": total, "currentPage": 0, "totalPages": 1 } }, "result": { "data": data }}),
    )
}
async fn get_markerposition(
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
        Some(u) => s.marker_position_store.get(tenant_id, u).await.ok(),
        None => None,
    };
    match item {
        Some(x) => Json(
            json!({"metadata":{}, "result": {"markerPositionDbId": x.id, "variantDbId": x.variant_id, "mapDbId": x.map_id, "linkageGroupName": x.linkage_group_name, "position": x.position}}),
        ),
        None => Json(json!({"metadata":{}, "result": null})),
    }
}

async fn list_callsets(
    State(s): State<AppState>,
    user: aum_gateway::AuthenticatedUser,
) -> Result<Json<serde_json::Value>, axum::http::StatusCode> {
    let tenant = legacy_genotyping_tenant(&user)?;
    let rows = s
        .call_set_store
        .list_paginated(tenant, 100, 0)
        .await
        .map_err(legacy_genotyping_error)?;
    let total = s
        .call_set_store
        .count(tenant)
        .await
        .map_err(legacy_genotyping_error)?;
    let data: Vec<_> = rows
        .into_iter()
        .map(|x| json!({"callSetDbId":x.id,"callSetName":x.name}))
        .collect();
    Ok(Json(
        json!({"metadata":metadata(total,0,100),"result":{"data":data}}),
    ))
}

async fn get_callset(
    State(s): State<AppState>,
    user: aum_gateway::AuthenticatedUser,
    Path(id): Path<String>,
) -> Result<Json<serde_json::Value>, axum::http::StatusCode> {
    let tenant = legacy_genotyping_tenant(&user)?;
    let id = Uuid::parse_str(&id).map_err(|_| axum::http::StatusCode::NOT_FOUND)?;
    let x = s
        .call_set_store
        .get(tenant, id)
        .await
        .map_err(legacy_genotyping_error)?;
    Ok(Json(
        json!({"metadata":metadata(1,0,1),"result":{"callSetDbId":x.id,"callSetName":x.name}}),
    ))
}

async fn list_calls(
    State(s): State<AppState>,
    user: aum_gateway::AuthenticatedUser,
) -> Result<Json<serde_json::Value>, axum::http::StatusCode> {
    let tenant = legacy_genotyping_tenant(&user)?;
    let rows = s
        .call_store
        .list_paginated(tenant, 100, 0)
        .await
        .map_err(legacy_genotyping_error)?;
    let total = s
        .call_store
        .count(tenant)
        .await
        .map_err(legacy_genotyping_error)?;
    let data: Vec<_> = rows.into_iter().map(|x| json!({"callDbId":x.id})).collect();
    Ok(Json(
        json!({"metadata":metadata(total,0,100),"result":{"data":data}}),
    ))
}

async fn get_call(
    State(s): State<AppState>,
    user: aum_gateway::AuthenticatedUser,
    Path(id): Path<String>,
) -> Result<Json<serde_json::Value>, axum::http::StatusCode> {
    let tenant = legacy_genotyping_tenant(&user)?;
    let id = Uuid::parse_str(&id).map_err(|_| axum::http::StatusCode::NOT_FOUND)?;
    let x = s
        .call_store
        .get(tenant, id)
        .await
        .map_err(legacy_genotyping_error)?;
    Ok(Json(
        json!({"metadata":metadata(1,0,1),"result":{"callDbId":x.id}}),
    ))
}

async fn list_references(
    State(s): State<AppState>,
    user: aum_gateway::AuthenticatedUser,
) -> Json<serde_json::Value> {
    let tenant_id = user.tenant_id;
    let list = s
        .reference_store
        .list_visible(tenant_id)
        .await
        .unwrap_or_default();
    let data: Vec<serde_json::Value> = list
        .iter()
        .map(|x: &crate::Reference| json!({"referenceDbId": x.id, "referenceName": x.name}))
        .collect();
    let total = data.len();
    Json(
        json!({"metadata": { "pagination": { "totalCount": total, "pageSize": total, "currentPage": 0, "totalPages": 1 } }, "result": { "data": data }}),
    )
}
async fn get_reference(
    State(s): State<AppState>,
    user: aum_gateway::AuthenticatedUser,
    Path(id): Path<String>,
) -> Json<serde_json::Value> {
    let tenant_id = user.tenant_id;
    let uuid = Uuid::parse_str(&id).ok();
    let item = match uuid {
        Some(u) => s.reference_store.get_visible(tenant_id, u).await.ok(),
        None => None,
    };
    match item {
        Some(x) => {
            Json(json!({"metadata":{}, "result": {"referenceDbId": x.id, "referenceName": x.name}}))
        }
        None => Json(json!({"metadata":{}, "result": null})),
    }
}
async fn list_referencesets(
    State(s): State<AppState>,
    user: aum_gateway::AuthenticatedUser,
) -> Json<serde_json::Value> {
    let tenant_id = user.tenant_id;
    let list = s
        .reference_set_store
        .list_visible(tenant_id)
        .await
        .unwrap_or_default();
    let data: Vec<serde_json::Value> = list
        .iter()
        .map(
            |x: &crate::ReferenceSet| json!({"referenceSetDbId": x.id, "referenceSetName": x.name}),
        )
        .collect();
    let total = data.len();
    Json(
        json!({"metadata": { "pagination": { "totalCount": total, "pageSize": total, "currentPage": 0, "totalPages": 1 } }, "result": { "data": data }}),
    )
}
async fn get_referenceset(
    State(s): State<AppState>,
    user: aum_gateway::AuthenticatedUser,
    Path(id): Path<String>,
) -> Json<serde_json::Value> {
    let tenant_id = user.tenant_id;
    let uuid = Uuid::parse_str(&id).ok();
    let item = match uuid {
        Some(u) => s.reference_set_store.get_visible(tenant_id, u).await.ok(),
        None => None,
    };
    match item {
        Some(x) => Json(
            json!({"metadata":{}, "result": {"referenceSetDbId": x.id, "referenceSetName": x.name}}),
        ),
        None => Json(json!({"metadata":{}, "result": null})),
    }
}
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct BrApiPlateQuery {
    plate_db_id: Option<Uuid>,
    plate_name: Option<String>,
    plate_barcode: Option<String>,
    page: Option<usize>,
    page_size: Option<usize>,
}

fn brapi_plate(plate: crate::Plate) -> serde_json::Value {
    let mut record = json!({
        "plateDbId": plate.id,
        "plateName": plate.name,
        "plateBarcode": plate.plate_barcode,
    });
    match plate.plate_format.as_deref() {
        Some(format @ ("PLATE_96" | "TUBES")) => record["plateFormat"] = json!(format),
        Some(format) => record["additionalInfo"] = json!({"aumPlateFormat": format}),
        None => (),
    }
    if let Some(sample_type @ ("DNA" | "RNA" | "TISSUE" | "MIXED")) = plate.sample_type.as_deref() {
        record["sampleType"] = json!(sample_type);
    }
    record
}

async fn list_plates(
    State(s): State<AppState>,
    user: aum_gateway::AuthenticatedUser,
    Query(query): Query<BrApiPlateQuery>,
) -> Result<Json<serde_json::Value>, axum::http::StatusCode> {
    use axum::http::StatusCode;
    let tenant = user.tenant_id.ok_or(StatusCode::FORBIDDEN)?;
    let page = query.page.unwrap_or(0);
    let page_size = query.page_size.unwrap_or(50).clamp(1, 100);
    let offset = page.checked_mul(page_size).ok_or(StatusCode::BAD_REQUEST)?;
    let filters = aum_contracts::PlateFilters {
        id: query.plate_db_id,
        name: query.plate_name,
        barcode: query.plate_barcode,
        ..Default::default()
    };
    let (total, plates) = s
        .plate_store
        .find_page(tenant, filters, page_size, offset)
        .await
        .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;
    let data: Vec<_> = plates.into_iter().map(brapi_plate).collect();
    Ok(Json(json!({
        "metadata": metadata(total, page, page_size),
        "result": {"data": data}
    })))
}

async fn get_plate(
    State(s): State<AppState>,
    user: aum_gateway::AuthenticatedUser,
    Path(id): Path<Uuid>,
) -> Result<Json<serde_json::Value>, axum::http::StatusCode> {
    use axum::http::StatusCode;
    let tenant = user.tenant_id.ok_or(StatusCode::FORBIDDEN)?;
    let plate = s
        .plate_store
        .get(tenant, id)
        .await
        .map_err(|error| match error {
            aum_contracts::ContractError::NotFound => StatusCode::NOT_FOUND,
            _ => StatusCode::INTERNAL_SERVER_ERROR,
        })?;
    Ok(Json(
        json!({"metadata": metadata(1, 0, 1), "result": brapi_plate(plate)}),
    ))
}
async fn list_genomemaps(
    State(s): State<AppState>,
    user: aum_gateway::AuthenticatedUser,
) -> Json<serde_json::Value> {
    let tenant_id = user.tenant_id;
    let list = s
        .genome_map_store
        .list_visible(tenant_id)
        .await
        .unwrap_or_default();
    let data: Vec<serde_json::Value> = list
        .iter()
        .map(|x: &crate::GenomeMap| json!({"mapDbId": x.id, "mapName": x.name}))
        .collect();
    let total = data.len();
    Json(
        json!({"metadata": { "pagination": { "totalCount": total, "pageSize": total, "currentPage": 0, "totalPages": 1 } }, "result": { "data": data }}),
    )
}
async fn get_genomemap(
    State(s): State<AppState>,
    user: aum_gateway::AuthenticatedUser,
    Path(id): Path<String>,
) -> Json<serde_json::Value> {
    let tenant_id = user.tenant_id;
    let uuid = Uuid::parse_str(&id).ok();
    let item = match uuid {
        Some(u) => s.genome_map_store.get_visible(tenant_id, u).await.ok(),
        None => None,
    };
    match item {
        Some(x) => Json(json!({"metadata":{}, "result": {"mapDbId": x.id, "mapName": x.name}})),
        None => Json(json!({"metadata":{}, "result": null})),
    }
}
async fn list_allelematrix(
    State(s): State<AppState>,
    user: aum_gateway::AuthenticatedUser,
) -> Result<Json<serde_json::Value>, axum::http::StatusCode> {
    let tenant = legacy_genotyping_tenant(&user)?;
    let rows = s
        .allele_matrix_store
        .list_paginated(tenant, 100, 0)
        .await
        .map_err(legacy_genotyping_error)?;
    let total = s
        .allele_matrix_store
        .count(tenant)
        .await
        .map_err(legacy_genotyping_error)?;
    let data: Vec<_> = rows
        .into_iter()
        .map(|x| json!({"matrixDbId":x.id,"matrixName":x.name}))
        .collect();
    Ok(Json(
        json!({"metadata":metadata(total,0,100),"result":{"data":data}}),
    ))
}

async fn get_allelematrix(
    State(s): State<AppState>,
    user: aum_gateway::AuthenticatedUser,
    Path(id): Path<String>,
) -> Result<Json<serde_json::Value>, axum::http::StatusCode> {
    let tenant = legacy_genotyping_tenant(&user)?;
    let id = Uuid::parse_str(&id).map_err(|_| axum::http::StatusCode::NOT_FOUND)?;
    let x = s
        .allele_matrix_store
        .get(tenant, id)
        .await
        .map_err(legacy_genotyping_error)?;
    Ok(Json(
        json!({"metadata":metadata(1,0,1),"result":{"matrixDbId":x.id,"matrixName":x.name}}),
    ))
}

async fn list_vendor(State(s): State<AppState>) -> Json<serde_json::Value> {
    brapi_list!(
        s.vendor_sample_store,
        |x: &crate::VendorSample| json!({"vendorSampleDbId": x.id, "vendorSampleName": x.name, "orderId": x.order_id, "status": x.status})
    )
}
async fn get_vendor(State(s): State<AppState>, Path(id): Path<String>) -> Json<serde_json::Value> {
    let uuid = Uuid::parse_str(&id).ok();
    let item = match uuid {
        Some(u) => s
            .vendor_sample_store
            .list()
            .await
            .ok()
            .and_then(|v| v.into_iter().find(|x| x.id == u)),
        None => None,
    };
    match item {
        Some(x) => Json(
            json!({"metadata":{}, "result": {"vendorSampleDbId": x.id, "vendorSampleName": x.name}}),
        ),
        None => Json(json!({"metadata":{}, "result": null})),
    }
}

/// BrAPI filters for a sample name search.
#[derive(Deserialize, Serialize, Default)]
pub struct SampleSearchRequest {
    /// Sample names to match.
    #[serde(rename = "sampleNames")]
    pub sample_names: Option<Vec<String>>,
}

/// BrAPI filters for a variant name search.
#[derive(Deserialize, Serialize, Default)]
pub struct VariantSearchRequest {
    /// Variant names to match.
    #[serde(rename = "variantNames")]
    pub variant_names: Option<Vec<String>>,
}

async fn search_samples(
    State(s): State<AppState>,
    user: aum_gateway::AuthenticatedUser,
    Json(req): Json<SampleSearchRequest>,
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
    if let Some(v) = &req.sample_names {
        vals += v.len();
    }
    if vals > cfg.max_filter_values {
        return (
            StatusCode::BAD_REQUEST,
            axum::Json(json!({"metadata":{}, "result":null})),
        );
    }
    let all = s
        .sample_store
        .list_by_tenant(tenant_id)
        .await
        .unwrap_or_default();
    let data: Vec<serde_json::Value> = all
        .iter()
        .filter(|x| {
            req.sample_names
                .as_ref()
                .map(|ns| ns.iter().any(|n| x.name.contains(n)))
                .unwrap_or(true)
        })
        .map(|x| json!({"sampleDbId": x.id, "sampleName": x.name}))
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
            "samples".into(),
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

async fn search_variants(
    State(s): State<AppState>,
    user: aum_gateway::AuthenticatedUser,
    Json(req): Json<VariantSearchRequest>,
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
    if let Some(v) = &req.variant_names {
        vals += v.len();
    }
    if vals > cfg.max_filter_values {
        return (
            StatusCode::BAD_REQUEST,
            axum::Json(json!({"metadata":{}, "result":null})),
        );
    }
    let all = s
        .variant_store
        .list_by_tenant(tenant_id)
        .await
        .unwrap_or_default();
    let data: Vec<serde_json::Value> = all
        .iter()
        .filter(|x| {
            req.variant_names
                .as_ref()
                .map(|ns| ns.iter().any(|n| x.name.contains(n)))
                .unwrap_or(true)
        })
        .map(|x| json!({"variantDbId": x.id, "variantName": x.name}))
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
            "variants".into(),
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
struct GenoSearchParams {
    page: Option<usize>,
    #[serde(rename = "pageSize")]
    page_size: Option<usize>,
}

async fn get_search_samples(
    State(s): State<AppState>,
    user: aum_gateway::AuthenticatedUser,
    Path(search_results_db_id): Path<String>,
    Query(p): Query<GenoSearchParams>,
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
    if job.subject != user.subject || job.issuer != user.issuer || job.entity != "samples" {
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

async fn get_search_variants(
    State(s): State<AppState>,
    user: aum_gateway::AuthenticatedUser,
    Path(search_results_db_id): Path<String>,
    Query(p): Query<GenoSearchParams>,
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
    if job.subject != user.subject || job.issuer != user.issuer || job.entity != "variants" {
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
