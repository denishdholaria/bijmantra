use aum_contracts::accession_import::{AccessionImportActor, AccessionImportAttempt};
use aum_contracts::passport::{
    PassportAccession, PassportActor, PassportCreation, PassportDetails, PassportFilter,
    PassportImportAttempt, PassportImportMode, PassportReadAudit, PassportReadSource,
    PassportReview,
};
use aum_contracts::{
    Accession, AccessionLifecycleEvent, ApiResponse, ContractError, CrossingProject, GPCross,
    GermplasmAttribute, GermplasmAttributeValue, GermplasmCollection, Pagination, Pedigree,
    PlannedCross, RegisterAccession, RegisterCrossingProject, RegisterGPCross,
    RegisterGermplasmAttribute, RegisterGermplasmAttributeValue, RegisterGermplasmCollection,
    RegisterPedigree, RegisterPlannedCross, RegisterSeedLot, SeedLot,
};
use axum::body::Bytes;
use axum::extract::{DefaultBodyLimit, Path, Query, State};
use axum::http::{HeaderMap, HeaderValue, Method, StatusCode, header};
use axum::response::{IntoResponse, Response};
use axum::routing::{delete, get, post};
use axum::{Extension, Json, Router};
use sha2::{Digest, Sha256};
use uuid::Uuid;

use crate::AppState;
use crate::UnscopedAccess;
use crate::brapi::AccessionReadProfile;

#[derive(serde::Deserialize)]
struct PaginationParams {
    limit: Option<usize>,
    offset: Option<usize>,
}

/// Returns REST routes for germplasm entities.
pub fn routes(state: AppState, unscoped: UnscopedAccess) -> Router {
    routes_with_profile(state, unscoped, AccessionReadProfile::Compatibility)
}

/// Compose the native Seed Bank preview with the configured BrAPI projection.
pub fn routes_with_profile(
    state: AppState,
    _unscoped: UnscopedAccess,
    profile: AccessionReadProfile,
) -> Router {
    Router::new()
        .merge(crate::lineage::routes())
        .route(
            "/seed-bank/field-collections",
            post(crate::pg::field_collection::save).layer(DefaultBodyLimit::max(64 * 1024)),
        )
        .route(
            "/seed-bank/accessions/{id}/field-collection",
            get(crate::pg::field_collection::get),
        )
        .route("/germplasm/accessions", post(create_acc).get(list_acc))
        .route("/germplasm/accessions/{id}", get(get_acc))
        .route("/germplasm/accessions/{id}/retire", post(retire_acc))
        .route("/germplasm/accessions/{id}/restore", post(restore_acc))
        .route(
            "/germplasm/accessions/{id}/lifecycle-events",
            get(list_lifecycle_events),
        )
        // Frontend-facing alias
        .route("/seed-bank/accessions", post(create_acc).get(list_acc))
        .route("/seed-bank/accessions/{id}", get(get_acc))
        .route("/seed-bank/accessions/catalog", get(search_acc))
        .route(
            "/seed-bank/accessions/import",
            post(import_acc).layer(DefaultBodyLimit::max(
                crate::accession_import::MAX_CSV_BYTES,
            )),
        )
        .route(
            "/seed-bank/accessions/passports/import",
            post(import_passports)
                .layer::<_, std::convert::Infallible>(Extension(PassportAction::Commit))
                .layer(DefaultBodyLimit::max(
                    crate::passport::MAX_EXCHANGE_CSV_BYTES,
                )),
        )
        .route(
            "/seed-bank/accessions/passports/import/reviewed",
            post(import_passports)
                .layer::<_, std::convert::Infallible>(Extension(PassportAction::Reviewed(profile)))
                .layer(DefaultBodyLimit::max(
                    crate::passport::MAX_EXCHANGE_CSV_BYTES,
                )),
        )
        .route(
            "/seed-bank/accessions/passports/preview",
            post(import_passports)
                .layer::<_, std::convert::Infallible>(Extension(PassportAction::Preview(profile)))
                .layer(DefaultBodyLimit::max(
                    crate::passport::MAX_EXCHANGE_CSV_BYTES,
                )),
        )
        .route(
            "/seed-bank/accessions/passports/export",
            get(export_passports),
        )
        .route(
            "/seed-bank/accessions/passports/imports/{id}/export",
            get(export_passport_batch),
        )
        .route("/seed-bank/accessions/{id}/passport", get(get_passport))
        .route(
            "/germplasm/seed-lots/registrations",
            post(crate::pg::lot_registration::save).layer(DefaultBodyLimit::max(4096)),
        )
        .route(
            "/germplasm/seed-lots/{id}/registration",
            get(crate::pg::lot_registration::get),
        )
        .route("/germplasm/seed-lots", post(create_sl).get(list_sl))
        .route("/germplasm/seed-lots/{id}", get(get_sl))
        .route("/germplasm/crosses", post(create_cross).get(list_cross))
        .route("/germplasm/crosses/{id}", get(get_cross))
        .route("/germplasm/crossing-projects", post(create_cp).get(list_cp))
        .route("/germplasm/crossing-projects/{id}", get(get_cp))
        .route("/germplasm/planned-crosses", post(create_pc).get(list_pc))
        .route("/germplasm/planned-crosses/{id}", get(get_pc))
        .route("/germplasm/collections", post(create_coll).get(list_coll))
        .route("/germplasm/collections/{id}", get(get_coll))
        .route("/germplasm/collections/{id}/archive", post(archive_coll))
        .route("/germplasm/collections/{id}/restore", post(restore_coll))
        .route(
            "/germplasm/collections/{id}/members",
            get(list_members).post(add_member),
        )
        .route(
            "/germplasm/collections/{id}/members/{accession_id}",
            delete(remove_member),
        )
        .route("/germplasm/pedigree", post(create_ped).get(list_ped))
        .route("/germplasm/pedigree/{id}", get(get_ped))
        .route("/germplasm/attributes", post(create_attr).get(list_attr))
        .route("/germplasm/attributes/{id}", get(get_attr))
        .route(
            "/germplasm/attribute-values",
            post(create_attrval).get(list_attrval),
        )
        .route("/germplasm/attribute-values/{id}", get(get_attrval))
        .with_state(state)
}

// accession handlers
#[utoipa::path(post, path = "/germplasm/accessions")]
async fn create_acc(
    State(s): State<AppState>,
    user: aum_gateway::AuthenticatedUser,
    Json(i): Json<RegisterAccession>,
) -> std::result::Result<Json<Accession>, axum::http::StatusCode> {
    let tenant_id = match user.tenant_id {
        Some(t) => t,
        None => return Err(axum::http::StatusCode::FORBIDDEN),
    };
    if !user
        .permissions
        .iter()
        .any(|p| p == "germplasm:accession:write")
    {
        return Err(axum::http::StatusCode::FORBIDDEN);
    }
    match s.germplasm.register(tenant_id, i).await {
        Ok(a) => Ok(Json(a)),
        Err(aum_contracts::ContractError::Invalid(_)) => Err(axum::http::StatusCode::BAD_REQUEST),
        Err(aum_contracts::ContractError::NotFound) => Err(axum::http::StatusCode::NOT_FOUND),
        Err(ContractError::Conflict(_)) => Err(StatusCode::CONFLICT),
        Err(_) => Err(axum::http::StatusCode::INTERNAL_SERVER_ERROR),
    }
}

#[derive(serde::Deserialize)]
struct CatalogParams {
    search: Option<String>,
    import_batch_id: Option<Uuid>,
    limit: Option<usize>,
    offset: Option<u32>,
}

#[utoipa::path(get, path = "/seed-bank/accessions/catalog")]
async fn search_acc(
    State(state): State<AppState>,
    user: aum_gateway::AuthenticatedUser,
    Query(params): Query<CatalogParams>,
) -> std::result::Result<Json<ApiResponse<Vec<Accession>>>, StatusCode> {
    let tenant_id = user.tenant_id.ok_or(StatusCode::FORBIDDEN)?;
    if !user
        .permissions
        .iter()
        .any(|permission| permission == "germplasm:accession:read")
    {
        return Err(StatusCode::FORBIDDEN);
    }
    let search = params.search.as_deref().unwrap_or_default().trim();
    if search.chars().count() > 256 || search.chars().any(char::is_control) {
        return Err(StatusCode::BAD_REQUEST);
    }
    let limit = params.limit.unwrap_or(20).clamp(1, 200);
    let offset = params.offset.unwrap_or(0) as usize;
    let (data, total) = state
        .germplasm
        .search_accessions(tenant_id, search, params.import_batch_id, limit, offset)
        .await
        .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;
    Ok(Json(ApiResponse {
        data,
        pagination: Some(Pagination {
            total,
            limit,
            offset,
            next_cursor: None,
        }),
    }))
}

#[utoipa::path(post, path = "/seed-bank/accessions/import", request_body(content = String, content_type = "text/csv"))]
async fn import_acc(
    State(state): State<AppState>,
    user: aum_gateway::AuthenticatedUser,
    headers: HeaderMap,
    body: Bytes,
) -> (StatusCode, Json<serde_json::Value>) {
    use serde_json::json;

    let tenant = user.tenant_id.filter(|_| {
        user.permissions
            .iter()
            .any(|permission| permission == "germplasm:accession:write")
    });
    let Some(tenant_id) = tenant else {
        return (
            StatusCode::FORBIDDEN,
            Json(json!({"message": "Accession write permission is required"})),
        );
    };
    let result = async {
        let csv = crate::accession_import::decode_csv(&body)?;
        let attempt = csv_import_attempt(&headers, csv)?;
        let keyed = attempt.is_some();
        let inputs = crate::accession_import::parse_accession_csv(csv)?;
        let actor = AccessionImportActor {
            issuer: user.issuer,
            subject: user.subject,
        };
        let receipt = state
            .germplasm
            .import_accession_csv(tenant_id, actor, inputs, attempt)
            .await?;
        Ok(if keyed {
            json!(receipt)
        } else {
            json!({"imported": receipt.imported})
        })
    }
    .await;
    match result {
        Ok(receipt) => (StatusCode::CREATED, Json(receipt)),
        Err(ContractError::Invalid(message)) => {
            (StatusCode::BAD_REQUEST, Json(json!({"message": message})))
        }
        Err(ContractError::Conflict(message)) => {
            (StatusCode::CONFLICT, Json(json!({"message": message})))
        }
        Err(_) => (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(json!({"message": "Unable to complete the import"})),
        ),
    }
}

fn csv_import_attempt(
    headers: &HeaderMap,
    csv: &str,
) -> Result<Option<AccessionImportAttempt>, ContractError> {
    let Some(key) = headers.get("idempotency-key") else {
        return Ok(None);
    };
    let request_id = key
        .to_str()
        .ok()
        .and_then(|key| Uuid::parse_str(key).ok())
        .filter(|id| !id.is_nil())
        .ok_or_else(|| ContractError::Invalid("Idempotency-Key must be a non-nil UUID".into()))?;
    Ok(Some(AccessionImportAttempt {
        request_id,
        source_sha256: Sha256::digest(csv.as_bytes()).into(),
    }))
}

#[derive(serde::Deserialize)]
struct PassportImportQuery {
    #[serde(default)]
    mode: PassportImportMode,
    #[serde(default)]
    include_records: bool,
    #[serde(default)]
    include_errors: bool,
    #[serde(default)]
    include_visibility: bool,
    #[serde(default)]
    include_targets: bool,
}

#[derive(serde::Serialize)]
struct PassportPreviewRecord<'a> {
    record: usize,
    number: &'a str,
    name: Option<&'a str>,
    common_crop_name: &'a str,
    germplasm_pui: &'a str,
    #[serde(flatten)]
    details: &'a PassportDetails,
}

#[derive(Clone, Copy)]
enum PassportAction {
    Commit,
    Reviewed(AccessionReadProfile),
    Preview(AccessionReadProfile),
}

// A comparison value, not authorization. The current write grant and the
// transactional conflict checks still apply to every reviewed submission.
fn review_fingerprint(
    tenant: Uuid,
    actor: &PassportActor,
    mode: PassportImportMode,
    profile: AccessionReadProfile,
    source_sha256: &str,
) -> Result<String, ContractError> {
    let context = serde_json::to_vec(&(
        "passport-review-v1",
        tenant,
        &actor.issuer,
        &actor.subject,
        mode,
        profile.selection(),
        source_sha256,
    ))
    .map_err(|e| ContractError::Internal(e.to_string()))?;
    Ok(crate::passport::csv_sha256(&context))
}

fn submitted_review(headers: &HeaderMap) -> Result<&str, ContractError> {
    let mut values = headers.get_all("x-passport-review").iter();
    values
        .next()
        .and_then(|v| v.to_str().ok())
        .filter(|s| {
            values.next().is_none()
                && s.len() == 64
                && s.bytes()
                    .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
        })
        .ok_or_else(|| {
            ContractError::Invalid("Supply one X-Passport-Review digest from Check CSV".into())
        })
}

async fn import_passports(
    State(state): State<AppState>,
    user: aum_gateway::AuthenticatedUser,
    Extension(action): Extension<PassportAction>,
    Query(query): Query<PassportImportQuery>,
    headers: HeaderMap,
    body: Bytes,
) -> Response {
    use serde_json::json;
    let Some(tenant_id) = user.tenant_id.filter(|_| {
        user.permissions
            .iter()
            .any(|permission| permission == "germplasm:accession:write")
    }) else {
        return (
            StatusCode::FORBIDDEN,
            Json(json!({"message": "Accession write permission is required"})),
        )
            .into_response();
    };
    let can_read_targets = query.mode == PassportImportMode::Enrich
        && user
            .permissions
            .iter()
            .any(|permission| permission == "germplasm:accession:read");
    let actor = PassportActor {
        issuer: user.issuer,
        subject: user.subject,
    };
    let source = crate::accession_import::decode_csv(&body);
    if body.len() > crate::accession_import::MAX_CSV_BYTES
        && !source
            .as_ref()
            .is_ok_and(|csv| crate::passport::has_exchange_header(csv))
    {
        return (
            StatusCode::PAYLOAD_TOO_LARGE,
            Json(json!({"message": "Passport template CSVs may be up to 256 KiB. Seed Bank exchange CSVs may be up to 2 MiB."})),
        )
            .into_response();
    }
    let mut row_errors = Vec::new();
    let result = async {
        let csv = source?;
        let rows = if query.include_errors && matches!(action, PassportAction::Preview(_)) {
            crate::passport::parse_csv_with_row_errors(csv, &mut row_errors)?
        } else {
            crate::passport::parse_csv(csv)?
        };
        match action {
            PassportAction::Commit | PassportAction::Reviewed(_) => {
                let submission = csv_import_attempt(&headers, csv)?;
                let review = if let PassportAction::Reviewed(profile) = action {
                    if submission.is_none() {
                        return Err(ContractError::Invalid(
                            "Reviewed imports require an Idempotency-Key".into(),
                        ));
                    }
                    let submitted = submitted_review(&headers)?;
                    let context = review_fingerprint(
                        tenant_id,
                        &actor,
                        query.mode,
                        profile,
                        &crate::passport::csv_sha256(&body),
                    )?;
                    if submitted == context {
                        // Existing file-only reviews retain their original contract.
                        PassportReview::Ready
                    } else if can_read_targets {
                        PassportReview::Enrichment {
                            context,
                            submitted: submitted.to_owned(),
                        }
                    } else {
                        PassportReview::ReplayOnly
                    }
                } else {
                    if headers.contains_key("x-passport-review") {
                        return Err(ContractError::Invalid(
                            "Use the reviewed passport import endpoint".into(),
                        ));
                    }
                    PassportReview::Ready
                };
                let attempt =
                    submission.map(|submission| PassportImportAttempt { submission, review });
                let receipt = state
                    .germplasm
                    .import_passports(tenant_id, query.mode, actor, rows, attempt)
                    .await?;
                Ok((StatusCode::CREATED, Json(json!(receipt))))
            }
            PassportAction::Preview(profile) => {
                let records = query.include_records.then(|| {
                    let records: Vec<_> = rows
                        .iter()
                        .map(|row| PassportPreviewRecord {
                            record: row.record,
                            number: &row.accession.number,
                            name: row.accession.name.as_deref(),
                            common_crop_name: &row.common_crop_name,
                            germplasm_pui: &row.germplasm_pui,
                            details: &row.details,
                        })
                        .collect();
                    json!(records)
                });
                let visibility = if query.include_visibility {
                    let source = crate::passport::csv_sha256(&body);
                    let review =
                        review_fingerprint(tenant_id, &actor, query.mode, profile, &source)?;
                    Some((source, review))
                } else {
                    None
                };
                let checked = state
                    .germplasm
                    .preview_passport_import(tenant_id, query.mode, actor, rows)
                    .await?;
                let mut payload = json!({"valid": checked.valid});
                if let Some((source, mut review)) = visibility {
                    if query.include_targets && query.mode == PassportImportMode::Enrich {
                        if can_read_targets {
                            review =
                                crate::passport::target_fingerprint(&review, &checked.targets)?;
                            payload["targets"] = json!(checked.targets);
                        } else {
                            // A write-only preview may show the submitted CSV but no stored identity.
                            payload["targets"] = serde_json::Value::Null;
                        }
                    }
                    payload["review_sha256"] = json!(review);
                    let (profile, optional_fields) = profile.selection();
                    payload["visibility"] = json!({
                        "profile": profile,
                        "optional_fields": optional_fields,
                        "source_sha256": source,
                    });
                }
                if let Some(records) = records {
                    payload["records"] = records;
                }
                Ok((StatusCode::OK, Json(payload)))
            }
        }
    }
    .await;
    let mut response = match result {
        Ok(response) => response,
        Err(ContractError::Invalid(message)) => {
            let mut payload = json!({"message": message});
            if !row_errors.is_empty() {
                payload["errors"] = json!(
                    row_errors
                        .iter()
                        .map(|message| json!({"message": message}))
                        .collect::<Vec<_>>()
                );
            }
            (StatusCode::BAD_REQUEST, Json(payload))
        }
        Err(ContractError::Conflict(message)) => {
            (StatusCode::CONFLICT, Json(json!({"message": message})))
        }
        Err(_) => (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(json!({"message": "Unable to complete the passport import"})),
        ),
    }
    .into_response();
    if matches!(action, PassportAction::Preview(_)) {
        response
            .headers_mut()
            .insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
    }
    response
}

#[derive(serde::Serialize)]
struct SeedBankPassport {
    #[serde(flatten)]
    passport: PassportAccession,
    #[serde(skip_serializing_if = "Option::is_none")]
    creation: Option<PassportCreation>,
}

async fn get_passport(
    State(state): State<AppState>,
    user: aum_gateway::AuthenticatedUser,
    method: Method,
    Path(id): Path<Uuid>,
) -> Result<Response, StatusCode> {
    let tenant_id = crate::brapi::accession_read_tenant(&user).ok_or(StatusCode::FORBIDDEN)?;
    let page = state
        .germplasm
        .read_passport_page(
            tenant_id,
            PassportFilter {
                accession_id: Some(id),
                ..Default::default()
            },
            1,
            0,
            passport_read_audit(method, user, PassportReadSource::SeedBankDetail),
        )
        .await
        .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;
    let passport = page
        .rows
        .into_iter()
        .next()
        .map(|passport| SeedBankPassport {
            passport,
            creation: page.creation,
        });
    if passport.is_none() {
        state
            .germplasm
            .get(tenant_id, id)
            .await
            .map_err(|error| match error {
                ContractError::NotFound => StatusCode::NOT_FOUND,
                _ => StatusCode::INTERNAL_SERVER_ERROR,
            })?;
    }
    Ok(passport_read_response(Json(passport), page.receipt_id))
}

pub(crate) fn passport_read_audit(
    method: Method,
    user: aum_gateway::AuthenticatedUser,
    source: PassportReadSource,
) -> Option<PassportReadAudit> {
    (method == Method::GET).then_some(PassportReadAudit {
        actor: PassportActor {
            issuer: user.issuer,
            subject: user.subject,
        },
        source,
    })
}

pub(crate) fn passport_read_response(
    body: impl IntoResponse,
    receipt_id: Option<Uuid>,
) -> Response {
    let mut response = ([(header::CACHE_CONTROL, "no-store")], body).into_response();
    if let Some(id) = receipt_id {
        response.headers_mut().insert(
            "x-passport-read-id",
            HeaderValue::from_str(&id.to_string()).expect("UUID is a valid response header"),
        );
    }
    response
}

#[derive(serde::Deserialize)]
struct PassportExportQuery {
    search: Option<String>,
}

async fn export_passports(
    State(state): State<AppState>,
    user: aum_gateway::AuthenticatedUser,
    method: Method,
    Query(query): Query<PassportExportQuery>,
) -> Response {
    use serde_json::json;
    let Some(tenant_id) = crate::brapi::accession_read_tenant(&user) else {
        return StatusCode::FORBIDDEN.into_response();
    };
    let search = query.search.as_deref().unwrap_or_default().trim();
    if search.chars().count() > 256 || search.chars().any(char::is_control) {
        return (
            StatusCode::BAD_REQUEST,
            Json(json!({"message": "Search must be at most 256 characters with no control characters"})),
        )
            .into_response();
    }
    let filter = PassportFilter {
        name: (!search.is_empty()).then(|| search.to_owned()),
        ..Default::default()
    };
    export_matching_passports(state, user, method, tenant_id, filter).await
}

async fn export_passport_batch(
    State(state): State<AppState>,
    user: aum_gateway::AuthenticatedUser,
    method: Method,
    Path(batch_id): Path<Uuid>,
) -> Response {
    let Some(tenant_id) = crate::brapi::accession_read_tenant(&user) else {
        return StatusCode::FORBIDDEN.into_response();
    };
    let filter = PassportFilter {
        import_batch_id: Some(batch_id),
        ..Default::default()
    };
    export_matching_passports(state, user, method, tenant_id, filter).await
}

async fn export_matching_passports(
    state: AppState,
    user: aum_gateway::AuthenticatedUser,
    method: Method,
    tenant_id: Uuid,
    filter: PassportFilter,
) -> Response {
    use serde_json::json;
    let actor = (method == Method::GET).then_some(PassportActor {
        issuer: user.issuer,
        subject: user.subject,
    });
    match state
        .germplasm
        .export_passports(tenant_id, filter, actor)
        .await
    {
        Ok(export) => {
            let mut response = (
                [
                    (header::CONTENT_TYPE.as_str(), "text/csv; charset=utf-8"),
                    (
                        header::CONTENT_DISPOSITION.as_str(),
                        "attachment; filename=accession-passports.csv",
                    ),
                    (header::CACHE_CONTROL.as_str(), "no-store"),
                    (
                        header::ACCESS_CONTROL_EXPOSE_HEADERS.as_str(),
                        "X-Passport-Export-Id, X-Passport-Export-SHA256",
                    ),
                    ("x-passport-export-sha256", export.sha256.as_str()),
                ],
                export.csv,
            )
                .into_response();
            if let Some(id) = export.receipt_id {
                response.headers_mut().insert(
                    "x-passport-export-id",
                    HeaderValue::from_str(&id.to_string())
                        .expect("UUID is a valid response header"),
                );
            }
            response
        }
        Err(ContractError::Invalid(message)) => (
            StatusCode::UNPROCESSABLE_ENTITY,
            Json(json!({"message": message})),
        )
            .into_response(),
        Err(ContractError::NotFound) => StatusCode::NOT_FOUND.into_response(),
        Err(_) => (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(json!({"message": "Unable to export passports"})),
        )
            .into_response(),
    }
}

#[utoipa::path(get, path = "/germplasm/accessions/{id}")]
async fn get_acc(
    State(s): State<AppState>,
    user: aum_gateway::AuthenticatedUser,
    Path(id): Path<Uuid>,
) -> std::result::Result<Json<Accession>, axum::http::StatusCode> {
    if !user
        .permissions
        .iter()
        .any(|p| p == "germplasm:accession:read")
    {
        return Err(axum::http::StatusCode::FORBIDDEN);
    }
    let tenant_id = match user.tenant_id {
        Some(t) => t,
        None => return Err(axum::http::StatusCode::FORBIDDEN),
    };
    match s.germplasm.get(tenant_id, id).await {
        Ok(a) => Ok(Json(a)),
        Err(aum_contracts::ContractError::NotFound) => Err(axum::http::StatusCode::NOT_FOUND),
        Err(aum_contracts::ContractError::Invalid(_)) => Err(axum::http::StatusCode::BAD_REQUEST),
        Err(_) => Err(axum::http::StatusCode::INTERNAL_SERVER_ERROR),
    }
}
#[derive(serde::Deserialize, utoipa::ToSchema)]
struct RetireRequest {
    reason: Option<String>,
    note: Option<String>,
    superseded_by: Option<Uuid>,
}

#[utoipa::path(post, path = "/germplasm/accessions/{id}/retire")]
async fn retire_acc(
    State(s): State<AppState>,
    user: aum_gateway::AuthenticatedUser,
    membership: Option<axum::Extension<aum_gateway::MembershipRecheck>>,
    Path(id): Path<Uuid>,
    Json(i): Json<RetireRequest>,
) -> std::result::Result<Json<Accession>, axum::http::StatusCode> {
    let tenant_id = match user.tenant_id {
        Some(t) => t,
        None => return Err(axum::http::StatusCode::FORBIDDEN),
    };
    if !user
        .permissions
        .iter()
        .any(|p| p == "germplasm:accession:write")
    {
        return Err(axum::http::StatusCode::FORBIDDEN);
    }
    let actor_id = membership
        .ok_or(axum::http::StatusCode::FORBIDDEN)?
        .account_id(&user)?;
    match s
        .germplasm
        .retire_accession(
            tenant_id,
            id,
            i.reason,
            i.note,
            i.superseded_by,
            Some(actor_id),
        )
        .await
    {
        Ok(a) => Ok(Json(a)),
        Err(aum_contracts::ContractError::NotFound) => Err(axum::http::StatusCode::NOT_FOUND),
        Err(aum_contracts::ContractError::Conflict(_)) => Err(axum::http::StatusCode::CONFLICT),
        Err(aum_contracts::ContractError::Invalid(_)) => Err(axum::http::StatusCode::BAD_REQUEST),
        Err(_) => Err(axum::http::StatusCode::INTERNAL_SERVER_ERROR),
    }
}
#[derive(serde::Deserialize, utoipa::ToSchema)]
struct RestoreRequest {
    reason: Option<String>,
}
#[utoipa::path(post, path = "/germplasm/accessions/{id}/restore")]
async fn restore_acc(
    State(s): State<AppState>,
    user: aum_gateway::AuthenticatedUser,
    membership: Option<axum::Extension<aum_gateway::MembershipRecheck>>,
    Path(id): Path<Uuid>,
    Json(i): Json<RestoreRequest>,
) -> std::result::Result<Json<Accession>, axum::http::StatusCode> {
    let tenant_id = match user.tenant_id {
        Some(t) => t,
        None => return Err(axum::http::StatusCode::FORBIDDEN),
    };
    if !user
        .permissions
        .iter()
        .any(|p| p == "germplasm:accession:write")
    {
        return Err(axum::http::StatusCode::FORBIDDEN);
    }
    let actor_id = membership
        .ok_or(axum::http::StatusCode::FORBIDDEN)?
        .account_id(&user)?;
    match s
        .germplasm
        .restore_accession(tenant_id, id, i.reason, Some(actor_id))
        .await
    {
        Ok(a) => Ok(Json(a)),
        Err(aum_contracts::ContractError::NotFound) => Err(axum::http::StatusCode::NOT_FOUND),
        Err(aum_contracts::ContractError::Conflict(_)) => Err(axum::http::StatusCode::CONFLICT),
        Err(aum_contracts::ContractError::Invalid(_)) => Err(axum::http::StatusCode::BAD_REQUEST),
        Err(_) => Err(axum::http::StatusCode::INTERNAL_SERVER_ERROR),
    }
}
#[utoipa::path(get, path = "/germplasm/accessions/{id}/lifecycle-events")]
async fn list_lifecycle_events(
    State(s): State<AppState>,
    user: aum_gateway::AuthenticatedUser,
    Path(id): Path<Uuid>,
) -> std::result::Result<Json<Vec<AccessionLifecycleEvent>>, axum::http::StatusCode> {
    let tenant_id = match user.tenant_id {
        Some(t) => t,
        None => return Err(axum::http::StatusCode::FORBIDDEN),
    };
    if !user
        .permissions
        .iter()
        .any(|p| p == "germplasm:accession:read")
    {
        return Err(axum::http::StatusCode::FORBIDDEN);
    }
    match s.germplasm.list_lifecycle_events(tenant_id, id).await {
        Ok(v) => Ok(Json(v)),
        Err(_) => Err(axum::http::StatusCode::INTERNAL_SERVER_ERROR),
    }
}

#[utoipa::path(get, path = "/germplasm/accessions")]
async fn list_acc(
    State(s): State<AppState>,
    user: aum_gateway::AuthenticatedUser,
    axum::extract::Query(p): axum::extract::Query<PaginationParams>,
) -> std::result::Result<Json<Vec<Accession>>, axum::http::StatusCode> {
    let tenant_id = match user.tenant_id {
        Some(t) => t,
        None => return Err(axum::http::StatusCode::FORBIDDEN),
    };
    if !user
        .permissions
        .iter()
        .any(|p| p == "germplasm:accession:read")
    {
        return Err(axum::http::StatusCode::FORBIDDEN);
    }
    let limit = p.limit.unwrap_or(50).min(200);
    let offset = p.offset.unwrap_or(0);
    match s.germplasm.list_paginated(tenant_id, limit, offset).await {
        Ok(v) => Ok(Json(v)),
        Err(aum_contracts::ContractError::Invalid(_)) => Err(axum::http::StatusCode::BAD_REQUEST),
        Err(_) => Err(axum::http::StatusCode::INTERNAL_SERVER_ERROR),
    }
}
// collection handlers
#[utoipa::path(post, path = "/germplasm/collections")]
async fn create_coll(
    State(s): State<AppState>,
    user: aum_gateway::AuthenticatedUser,
    Json(i): Json<RegisterGermplasmCollection>,
) -> std::result::Result<Json<GermplasmCollection>, axum::http::StatusCode> {
    let tenant_id = match user.tenant_id {
        Some(t) => t,
        None => return Err(axum::http::StatusCode::FORBIDDEN),
    };
    if !user
        .permissions
        .iter()
        .any(|p| p == "germplasm:accession:write")
    {
        return Err(axum::http::StatusCode::FORBIDDEN);
    }
    match s.collection.register(tenant_id, i).await {
        Ok(x) => Ok(Json(x)),
        Err(aum_contracts::ContractError::Invalid(_)) => Err(axum::http::StatusCode::BAD_REQUEST),
        Err(_) => Err(axum::http::StatusCode::INTERNAL_SERVER_ERROR),
    }
}
#[utoipa::path(get, path = "/germplasm/collections/{id}")]
async fn get_coll(
    State(s): State<AppState>,
    user: aum_gateway::AuthenticatedUser,
    Path(id): Path<Uuid>,
) -> std::result::Result<Json<GermplasmCollection>, axum::http::StatusCode> {
    let tenant_id = match user.tenant_id {
        Some(t) => t,
        None => return Err(axum::http::StatusCode::FORBIDDEN),
    };
    if !user
        .permissions
        .iter()
        .any(|p| p == "germplasm:accession:read")
    {
        return Err(axum::http::StatusCode::FORBIDDEN);
    }
    match s.collection.get(tenant_id, id).await {
        Ok(x) => Ok(Json(x)),
        Err(aum_contracts::ContractError::NotFound) => Err(axum::http::StatusCode::NOT_FOUND),
        Err(_) => Err(axum::http::StatusCode::INTERNAL_SERVER_ERROR),
    }
}
#[utoipa::path(get, path = "/germplasm/collections")]
async fn list_coll(
    State(s): State<AppState>,
    user: aum_gateway::AuthenticatedUser,
) -> std::result::Result<Json<Vec<GermplasmCollection>>, axum::http::StatusCode> {
    let tenant_id = match user.tenant_id {
        Some(t) => t,
        None => return Err(axum::http::StatusCode::FORBIDDEN),
    };
    if !user
        .permissions
        .iter()
        .any(|p| p == "germplasm:accession:read")
    {
        return Err(axum::http::StatusCode::FORBIDDEN);
    }
    let limit = 50usize;
    let offset = 0usize;
    match s.collection.list_paginated(tenant_id, limit, offset).await {
        Ok(v) => Ok(Json(v)),
        Err(_) => Err(axum::http::StatusCode::INTERNAL_SERVER_ERROR),
    }
}
#[utoipa::path(post, path = "/germplasm/collections/{id}/archive")]
async fn archive_coll(
    State(s): State<AppState>,
    user: aum_gateway::AuthenticatedUser,
    Path(id): Path<Uuid>,
) -> std::result::Result<Json<GermplasmCollection>, axum::http::StatusCode> {
    let tenant_id = match user.tenant_id {
        Some(t) => t,
        None => return Err(axum::http::StatusCode::FORBIDDEN),
    };
    if !user
        .permissions
        .iter()
        .any(|p| p == "germplasm:accession:write")
    {
        return Err(axum::http::StatusCode::FORBIDDEN);
    }
    match s.collection.archive(tenant_id, id).await {
        Ok(x) => Ok(Json(x)),
        Err(aum_contracts::ContractError::NotFound) => Err(axum::http::StatusCode::NOT_FOUND),
        Err(_) => Err(axum::http::StatusCode::INTERNAL_SERVER_ERROR),
    }
}
#[utoipa::path(post, path = "/germplasm/collections/{id}/restore")]
async fn restore_coll(
    State(s): State<AppState>,
    user: aum_gateway::AuthenticatedUser,
    Path(id): Path<Uuid>,
) -> std::result::Result<Json<GermplasmCollection>, axum::http::StatusCode> {
    let tenant_id = match user.tenant_id {
        Some(t) => t,
        None => return Err(axum::http::StatusCode::FORBIDDEN),
    };
    if !user
        .permissions
        .iter()
        .any(|p| p == "germplasm:accession:write")
    {
        return Err(axum::http::StatusCode::FORBIDDEN);
    }
    match s.collection.restore(tenant_id, id).await {
        Ok(x) => Ok(Json(x)),
        Err(aum_contracts::ContractError::NotFound) => Err(axum::http::StatusCode::NOT_FOUND),
        Err(_) => Err(axum::http::StatusCode::INTERNAL_SERVER_ERROR),
    }
}
#[utoipa::path(get, path = "/germplasm/collections/{id}/members")]
async fn list_members(
    State(s): State<AppState>,
    user: aum_gateway::AuthenticatedUser,
    Path(id): Path<Uuid>,
) -> std::result::Result<Json<Vec<Uuid>>, axum::http::StatusCode> {
    let tenant_id = match user.tenant_id {
        Some(t) => t,
        None => return Err(axum::http::StatusCode::FORBIDDEN),
    };
    if !user
        .permissions
        .iter()
        .any(|p| p == "germplasm:accession:read")
    {
        return Err(axum::http::StatusCode::FORBIDDEN);
    }
    match s.collection.list_members(tenant_id, id).await {
        Ok(v) => Ok(Json(v)),
        Err(aum_contracts::ContractError::NotFound) => Err(axum::http::StatusCode::NOT_FOUND),
        Err(_) => Err(axum::http::StatusCode::INTERNAL_SERVER_ERROR),
    }
}
#[utoipa::path(post, path = "/germplasm/collections/{id}/members")]
async fn add_member(
    State(s): State<AppState>,
    user: aum_gateway::AuthenticatedUser,
    Path(id): Path<Uuid>,
    Json(body): Json<serde_json::Value>,
) -> std::result::Result<Json<serde_json::Value>, axum::http::StatusCode> {
    let tenant_id = match user.tenant_id {
        Some(t) => t,
        None => return Err(axum::http::StatusCode::FORBIDDEN),
    };
    if !user
        .permissions
        .iter()
        .any(|p| p == "germplasm:accession:write")
    {
        return Err(axum::http::StatusCode::FORBIDDEN);
    }
    let accession_id = match body
        .get("accession_id")
        .and_then(|v| v.as_str())
        .and_then(|s| Uuid::parse_str(s).ok())
    {
        Some(a) => a,
        None => return Err(axum::http::StatusCode::BAD_REQUEST),
    };
    match s.collection.add_member(tenant_id, id, accession_id).await {
        Ok(()) => Ok(Json(serde_json::json!({"status":"ok"}))),
        Err(aum_contracts::ContractError::NotFound) => Err(axum::http::StatusCode::NOT_FOUND),
        Err(aum_contracts::ContractError::Invalid(_)) => Err(axum::http::StatusCode::BAD_REQUEST),
        Err(_) => Err(axum::http::StatusCode::INTERNAL_SERVER_ERROR),
    }
}
#[utoipa::path(delete, path = "/germplasm/collections/{id}/members/{accession_id}")]
async fn remove_member(
    State(s): State<AppState>,
    user: aum_gateway::AuthenticatedUser,
    Path((id, accession_id)): Path<(Uuid, Uuid)>,
) -> std::result::Result<Json<serde_json::Value>, axum::http::StatusCode> {
    let tenant_id = match user.tenant_id {
        Some(t) => t,
        None => return Err(axum::http::StatusCode::FORBIDDEN),
    };
    if !user
        .permissions
        .iter()
        .any(|p| p == "germplasm:accession:write")
    {
        return Err(axum::http::StatusCode::FORBIDDEN);
    }
    match s
        .collection
        .remove_member(tenant_id, id, accession_id)
        .await
    {
        Ok(()) => Ok(Json(serde_json::json!({"status":"ok"}))),
        Err(_) => Err(axum::http::StatusCode::INTERNAL_SERVER_ERROR),
    }
}

// seedlot handlers
#[utoipa::path(post, path = "/germplasm/seed-lots")]
async fn create_sl(
    State(s): State<AppState>,
    user: aum_gateway::AuthenticatedUser,
    Json(i): Json<RegisterSeedLot>,
) -> std::result::Result<Json<SeedLot>, axum::http::StatusCode> {
    let tenant_id = match user.tenant_id {
        Some(t) => t,
        None => return Err(axum::http::StatusCode::FORBIDDEN),
    };
    if !user
        .permissions
        .iter()
        .any(|p| p == "germplasm:accession:write")
    {
        return Err(axum::http::StatusCode::FORBIDDEN);
    }
    match s.seedlot.register(tenant_id, i).await {
        Ok(x) => Ok(Json(x)),
        Err(aum_contracts::ContractError::Invalid(_)) => Err(axum::http::StatusCode::BAD_REQUEST),
        Err(_) => Err(axum::http::StatusCode::BAD_REQUEST),
    }
}
#[utoipa::path(get, path = "/germplasm/seed-lots/{id}")]
async fn get_sl(
    State(s): State<AppState>,
    user: aum_gateway::AuthenticatedUser,
    Path(id): Path<Uuid>,
) -> std::result::Result<Json<SeedLot>, axum::http::StatusCode> {
    if !user
        .permissions
        .iter()
        .any(|p| p == "germplasm:accession:read")
    {
        return Err(axum::http::StatusCode::FORBIDDEN);
    }
    let tenant_id = match user.tenant_id {
        Some(t) => t,
        None => return Err(axum::http::StatusCode::FORBIDDEN),
    };
    match s.seedlot.get(tenant_id, id).await {
        Ok(x) => Ok(Json(x)),
        Err(aum_contracts::ContractError::NotFound) => Err(axum::http::StatusCode::NOT_FOUND),
        Err(_) => Err(axum::http::StatusCode::INTERNAL_SERVER_ERROR),
    }
}
#[utoipa::path(get, path = "/germplasm/seed-lots")]
async fn list_sl(
    State(s): State<AppState>,
    user: aum_gateway::AuthenticatedUser,
    axum::extract::Query(p): axum::extract::Query<PaginationParams>,
) -> std::result::Result<Json<Vec<SeedLot>>, axum::http::StatusCode> {
    let tenant_id = match user.tenant_id {
        Some(t) => t,
        None => return Err(axum::http::StatusCode::FORBIDDEN),
    };
    if !user
        .permissions
        .iter()
        .any(|p| p == "germplasm:accession:read")
    {
        return Err(axum::http::StatusCode::FORBIDDEN);
    }
    let limit = p.limit.unwrap_or(50).min(200);
    let offset = p.offset.unwrap_or(0);
    match s.seedlot.list_paginated(tenant_id, limit, offset).await {
        Ok(v) => Ok(Json(v)),
        Err(_) => Err(axum::http::StatusCode::INTERNAL_SERVER_ERROR),
    }
}
// cross handlers
#[utoipa::path(post, path = "/germplasm/crosses")]
async fn create_cross(
    State(s): State<AppState>,
    user: aum_gateway::AuthenticatedUser,
    Json(i): Json<RegisterGPCross>,
) -> std::result::Result<Json<GPCross>, axum::http::StatusCode> {
    let tenant_id = match user.tenant_id {
        Some(t) => t,
        None => return Err(axum::http::StatusCode::FORBIDDEN),
    };
    if !user
        .permissions
        .iter()
        .any(|p| p == "germplasm:accession:write")
    {
        return Err(axum::http::StatusCode::FORBIDDEN);
    }
    match s.cross.register(tenant_id, i).await {
        Ok(x) => Ok(Json(x)),
        Err(aum_contracts::ContractError::Invalid(_)) => Err(axum::http::StatusCode::BAD_REQUEST),
        Err(_) => Err(axum::http::StatusCode::BAD_REQUEST),
    }
}
#[utoipa::path(get, path = "/germplasm/crosses/{id}")]
async fn get_cross(
    State(s): State<AppState>,
    user: aum_gateway::AuthenticatedUser,
    Path(id): Path<Uuid>,
) -> std::result::Result<Json<GPCross>, axum::http::StatusCode> {
    if !user
        .permissions
        .iter()
        .any(|p| p == "germplasm:accession:read")
    {
        return Err(axum::http::StatusCode::FORBIDDEN);
    }
    let tenant_id = match user.tenant_id {
        Some(t) => t,
        None => return Err(axum::http::StatusCode::FORBIDDEN),
    };
    match s.cross.get(tenant_id, id).await {
        Ok(x) => Ok(Json(x)),
        Err(aum_contracts::ContractError::NotFound) => Err(axum::http::StatusCode::NOT_FOUND),
        Err(_) => Err(axum::http::StatusCode::INTERNAL_SERVER_ERROR),
    }
}
#[utoipa::path(get, path = "/germplasm/crosses")]
async fn list_cross(
    State(s): State<AppState>,
    user: aum_gateway::AuthenticatedUser,
    axum::extract::Query(p): axum::extract::Query<PaginationParams>,
) -> std::result::Result<Json<Vec<GPCross>>, axum::http::StatusCode> {
    let tenant_id = match user.tenant_id {
        Some(t) => t,
        None => return Err(axum::http::StatusCode::FORBIDDEN),
    };
    if !user
        .permissions
        .iter()
        .any(|p| p == "germplasm:accession:read")
    {
        return Err(axum::http::StatusCode::FORBIDDEN);
    }
    let limit = p.limit.unwrap_or(50).min(200);
    let offset = p.offset.unwrap_or(0);
    match s.cross.list_paginated(tenant_id, limit, offset).await {
        Ok(v) => Ok(Json(v)),
        Err(_) => Err(axum::http::StatusCode::INTERNAL_SERVER_ERROR),
    }
}
// pedigree handlers
#[utoipa::path(post, path = "/germplasm/pedigree")]
async fn create_ped(
    State(s): State<AppState>,
    user: aum_gateway::AuthenticatedUser,
    Json(i): Json<RegisterPedigree>,
) -> std::result::Result<Json<Pedigree>, axum::http::StatusCode> {
    let tenant_id = match user.tenant_id {
        Some(t) => t,
        None => return Err(axum::http::StatusCode::FORBIDDEN),
    };
    if !user
        .permissions
        .iter()
        .any(|p| p == "germplasm:accession:write")
    {
        return Err(axum::http::StatusCode::FORBIDDEN);
    }
    match s.pedigree.register(tenant_id, i).await {
        Ok(x) => Ok(Json(x)),
        Err(aum_contracts::ContractError::Invalid(_)) => Err(axum::http::StatusCode::BAD_REQUEST),
        Err(_) => Err(axum::http::StatusCode::BAD_REQUEST),
    }
}
#[utoipa::path(get, path = "/germplasm/pedigree/{id}")]
async fn get_ped(
    State(s): State<AppState>,
    user: aum_gateway::AuthenticatedUser,
    Path(id): Path<Uuid>,
) -> std::result::Result<Json<Pedigree>, axum::http::StatusCode> {
    if !user
        .permissions
        .iter()
        .any(|p| p == "germplasm:accession:read")
    {
        return Err(axum::http::StatusCode::FORBIDDEN);
    }
    let tenant_id = match user.tenant_id {
        Some(t) => t,
        None => return Err(axum::http::StatusCode::FORBIDDEN),
    };
    match s.pedigree.get(tenant_id, id).await {
        Ok(x) => Ok(Json(x)),
        Err(aum_contracts::ContractError::NotFound) => Err(axum::http::StatusCode::NOT_FOUND),
        Err(_) => Err(axum::http::StatusCode::INTERNAL_SERVER_ERROR),
    }
}
#[utoipa::path(get, path = "/germplasm/pedigree")]
async fn list_ped(
    State(s): State<AppState>,
    user: aum_gateway::AuthenticatedUser,
    axum::extract::Query(p): axum::extract::Query<PaginationParams>,
) -> std::result::Result<Json<Vec<Pedigree>>, axum::http::StatusCode> {
    let tenant_id = match user.tenant_id {
        Some(t) => t,
        None => return Err(axum::http::StatusCode::FORBIDDEN),
    };
    if !user
        .permissions
        .iter()
        .any(|p| p == "germplasm:accession:read")
    {
        return Err(axum::http::StatusCode::FORBIDDEN);
    }
    let limit = p.limit.unwrap_or(50).min(200);
    let offset = p.offset.unwrap_or(0);
    match s.pedigree.list_paginated(tenant_id, limit, offset).await {
        Ok(v) => Ok(Json(v)),
        Err(_) => Err(axum::http::StatusCode::INTERNAL_SERVER_ERROR),
    }
}

// attribute handlers
#[utoipa::path(post, path = "/germplasm/attributes")]
async fn create_attr(
    State(s): State<AppState>,
    user: aum_gateway::AuthenticatedUser,
    Json(i): Json<RegisterGermplasmAttribute>,
) -> std::result::Result<Json<GermplasmAttribute>, axum::http::StatusCode> {
    let tenant_id = match user.tenant_id {
        Some(t) => t,
        None => return Err(axum::http::StatusCode::FORBIDDEN),
    };
    if !user
        .permissions
        .iter()
        .any(|p| p == "germplasm:accession:write")
    {
        return Err(axum::http::StatusCode::FORBIDDEN);
    }
    match s.attribute.register(tenant_id, i).await {
        Ok(x) => Ok(Json(x)),
        Err(aum_contracts::ContractError::Invalid(_)) => Err(axum::http::StatusCode::BAD_REQUEST),
        Err(_) => Err(axum::http::StatusCode::BAD_REQUEST),
    }
}
#[utoipa::path(get, path = "/germplasm/attributes/{id}")]
async fn get_attr(
    State(s): State<AppState>,
    user: aum_gateway::AuthenticatedUser,
    Path(id): Path<Uuid>,
) -> std::result::Result<Json<GermplasmAttribute>, axum::http::StatusCode> {
    if !user
        .permissions
        .iter()
        .any(|p| p == "germplasm:accession:read")
    {
        return Err(axum::http::StatusCode::FORBIDDEN);
    }
    let tenant_id = match user.tenant_id {
        Some(t) => t,
        None => return Err(axum::http::StatusCode::FORBIDDEN),
    };
    match s.attribute.get(tenant_id, id).await {
        Ok(x) => Ok(Json(x)),
        Err(aum_contracts::ContractError::NotFound) => Err(axum::http::StatusCode::NOT_FOUND),
        Err(_) => Err(axum::http::StatusCode::INTERNAL_SERVER_ERROR),
    }
}
#[utoipa::path(get, path = "/germplasm/attributes")]
async fn list_attr(
    State(s): State<AppState>,
    user: aum_gateway::AuthenticatedUser,
    axum::extract::Query(p): axum::extract::Query<PaginationParams>,
) -> std::result::Result<Json<Vec<GermplasmAttribute>>, axum::http::StatusCode> {
    let tenant_id = match user.tenant_id {
        Some(t) => t,
        None => return Err(axum::http::StatusCode::FORBIDDEN),
    };
    if !user
        .permissions
        .iter()
        .any(|p| p == "germplasm:accession:read")
    {
        return Err(axum::http::StatusCode::FORBIDDEN);
    }
    let limit = p.limit.unwrap_or(50).min(200);
    let offset = p.offset.unwrap_or(0);
    match s.attribute.list_paginated(tenant_id, limit, offset).await {
        Ok(v) => Ok(Json(v)),
        Err(_) => Err(axum::http::StatusCode::INTERNAL_SERVER_ERROR),
    }
}
// attribute value handlers
#[utoipa::path(post, path = "/germplasm/attribute-values")]
async fn create_attrval(
    State(s): State<AppState>,
    user: aum_gateway::AuthenticatedUser,
    Json(i): Json<RegisterGermplasmAttributeValue>,
) -> std::result::Result<Json<GermplasmAttributeValue>, axum::http::StatusCode> {
    let tenant_id = match user.tenant_id {
        Some(t) => t,
        None => return Err(axum::http::StatusCode::FORBIDDEN),
    };
    if !user
        .permissions
        .iter()
        .any(|p| p == "germplasm:accession:write")
    {
        return Err(axum::http::StatusCode::FORBIDDEN);
    }
    match s.attribute_value.register(tenant_id, i).await {
        Ok(x) => Ok(Json(x)),
        Err(aum_contracts::ContractError::Invalid(_)) => Err(axum::http::StatusCode::BAD_REQUEST),
        Err(_) => Err(axum::http::StatusCode::BAD_REQUEST),
    }
}
#[utoipa::path(get, path = "/germplasm/attribute-values/{id}")]
async fn get_attrval(
    State(s): State<AppState>,
    user: aum_gateway::AuthenticatedUser,
    Path(id): Path<Uuid>,
) -> std::result::Result<Json<GermplasmAttributeValue>, axum::http::StatusCode> {
    if !user
        .permissions
        .iter()
        .any(|p| p == "germplasm:accession:read")
    {
        return Err(axum::http::StatusCode::FORBIDDEN);
    }
    let tenant_id = match user.tenant_id {
        Some(t) => t,
        None => return Err(axum::http::StatusCode::FORBIDDEN),
    };
    match s.attribute_value.get(tenant_id, id).await {
        Ok(x) => Ok(Json(x)),
        Err(aum_contracts::ContractError::NotFound) => Err(axum::http::StatusCode::NOT_FOUND),
        Err(_) => Err(axum::http::StatusCode::INTERNAL_SERVER_ERROR),
    }
}
#[utoipa::path(get, path = "/germplasm/attribute-values")]
async fn list_attrval(
    State(s): State<AppState>,
    user: aum_gateway::AuthenticatedUser,
    axum::extract::Query(p): axum::extract::Query<PaginationParams>,
) -> std::result::Result<Json<Vec<GermplasmAttributeValue>>, axum::http::StatusCode> {
    let tenant_id = match user.tenant_id {
        Some(t) => t,
        None => return Err(axum::http::StatusCode::FORBIDDEN),
    };
    if !user
        .permissions
        .iter()
        .any(|p| p == "germplasm:accession:read")
    {
        return Err(axum::http::StatusCode::FORBIDDEN);
    }
    let limit = p.limit.unwrap_or(50).min(200);
    let offset = p.offset.unwrap_or(0);
    match s
        .attribute_value
        .list_paginated(tenant_id, limit, offset)
        .await
    {
        Ok(v) => Ok(Json(v)),
        Err(_) => Err(axum::http::StatusCode::INTERNAL_SERVER_ERROR),
    }
}
// crossing project handlers
#[utoipa::path(post, path = "/germplasm/crossing-projects")]
async fn create_cp(
    State(s): State<AppState>,
    user: aum_gateway::AuthenticatedUser,
    Json(i): Json<RegisterCrossingProject>,
) -> std::result::Result<Json<CrossingProject>, axum::http::StatusCode> {
    let tenant_id = match user.tenant_id {
        Some(t) => t,
        None => return Err(axum::http::StatusCode::FORBIDDEN),
    };
    if !user
        .permissions
        .iter()
        .any(|p| p == "germplasm:accession:write")
    {
        return Err(axum::http::StatusCode::FORBIDDEN);
    }
    match s.crossing_project.register(tenant_id, i).await {
        Ok(x) => Ok(Json(x)),
        Err(aum_contracts::ContractError::Invalid(_)) => Err(axum::http::StatusCode::BAD_REQUEST),
        Err(_) => Err(axum::http::StatusCode::BAD_REQUEST),
    }
}
#[utoipa::path(get, path = "/germplasm/crossing-projects/{id}")]
async fn get_cp(
    State(s): State<AppState>,
    user: aum_gateway::AuthenticatedUser,
    Path(id): Path<Uuid>,
) -> std::result::Result<Json<CrossingProject>, axum::http::StatusCode> {
    if !user
        .permissions
        .iter()
        .any(|p| p == "germplasm:accession:read")
    {
        return Err(axum::http::StatusCode::FORBIDDEN);
    }
    let tenant_id = match user.tenant_id {
        Some(t) => t,
        None => return Err(axum::http::StatusCode::FORBIDDEN),
    };
    match s.crossing_project.get(tenant_id, id).await {
        Ok(x) => Ok(Json(x)),
        Err(aum_contracts::ContractError::NotFound) => Err(axum::http::StatusCode::NOT_FOUND),
        Err(_) => Err(axum::http::StatusCode::INTERNAL_SERVER_ERROR),
    }
}
#[utoipa::path(get, path = "/germplasm/crossing-projects")]
async fn list_cp(
    State(s): State<AppState>,
    user: aum_gateway::AuthenticatedUser,
    axum::extract::Query(p): axum::extract::Query<PaginationParams>,
) -> std::result::Result<Json<Vec<CrossingProject>>, axum::http::StatusCode> {
    let tenant_id = match user.tenant_id {
        Some(t) => t,
        None => return Err(axum::http::StatusCode::FORBIDDEN),
    };
    if !user
        .permissions
        .iter()
        .any(|p| p == "germplasm:accession:read")
    {
        return Err(axum::http::StatusCode::FORBIDDEN);
    }
    let limit = p.limit.unwrap_or(50).min(200);
    let offset = p.offset.unwrap_or(0);
    match s
        .crossing_project
        .list_paginated(tenant_id, limit, offset)
        .await
    {
        Ok(v) => Ok(Json(v)),
        Err(_) => Err(axum::http::StatusCode::INTERNAL_SERVER_ERROR),
    }
}
// planned cross handlers
#[utoipa::path(post, path = "/germplasm/planned-crosses")]
async fn create_pc(
    State(s): State<AppState>,
    user: aum_gateway::AuthenticatedUser,
    Json(i): Json<RegisterPlannedCross>,
) -> std::result::Result<Json<PlannedCross>, axum::http::StatusCode> {
    let tenant_id = match user.tenant_id {
        Some(t) => t,
        None => return Err(axum::http::StatusCode::FORBIDDEN),
    };
    if !user
        .permissions
        .iter()
        .any(|p| p == "germplasm:accession:write")
    {
        return Err(axum::http::StatusCode::FORBIDDEN);
    }
    match s.planned_cross.register(tenant_id, i).await {
        Ok(x) => Ok(Json(x)),
        Err(aum_contracts::ContractError::Invalid(_)) => Err(axum::http::StatusCode::BAD_REQUEST),
        Err(_) => Err(axum::http::StatusCode::BAD_REQUEST),
    }
}
#[utoipa::path(get, path = "/germplasm/planned-crosses/{id}")]
async fn get_pc(
    State(s): State<AppState>,
    user: aum_gateway::AuthenticatedUser,
    Path(id): Path<Uuid>,
) -> std::result::Result<Json<PlannedCross>, axum::http::StatusCode> {
    if !user
        .permissions
        .iter()
        .any(|p| p == "germplasm:accession:read")
    {
        return Err(axum::http::StatusCode::FORBIDDEN);
    }
    let tenant_id = match user.tenant_id {
        Some(t) => t,
        None => return Err(axum::http::StatusCode::FORBIDDEN),
    };
    match s.planned_cross.get(tenant_id, id).await {
        Ok(x) => Ok(Json(x)),
        Err(aum_contracts::ContractError::NotFound) => Err(axum::http::StatusCode::NOT_FOUND),
        Err(_) => Err(axum::http::StatusCode::INTERNAL_SERVER_ERROR),
    }
}
#[utoipa::path(get, path = "/germplasm/planned-crosses")]
async fn list_pc(
    State(s): State<AppState>,
    user: aum_gateway::AuthenticatedUser,
    axum::extract::Query(p): axum::extract::Query<PaginationParams>,
) -> std::result::Result<Json<Vec<PlannedCross>>, axum::http::StatusCode> {
    let tenant_id = match user.tenant_id {
        Some(t) => t,
        None => return Err(axum::http::StatusCode::FORBIDDEN),
    };
    if !user
        .permissions
        .iter()
        .any(|p| p == "germplasm:accession:read")
    {
        return Err(axum::http::StatusCode::FORBIDDEN);
    }
    let limit = p.limit.unwrap_or(50).min(200);
    let offset = p.offset.unwrap_or(0);
    match s
        .planned_cross
        .list_paginated(tenant_id, limit, offset)
        .await
    {
        Ok(v) => Ok(Json(v)),
        Err(_) => Err(axum::http::StatusCode::INTERNAL_SERVER_ERROR),
    }
}

#[derive(utoipa::OpenApi)]
#[openapi(
    paths(
        create_acc,
        list_acc,
        get_acc,
        search_acc,
        import_acc,
        retire_acc,
        restore_acc,
        list_lifecycle_events,
        create_sl,
        list_sl,
        get_sl,
        create_cross,
        list_cross,
        get_cross,
        create_ped,
        list_ped,
        get_ped,
        create_attr,
        list_attr,
        get_attr,
        create_attrval,
        list_attrval,
        get_attrval,
        create_cp,
        list_cp,
        get_cp,
        create_pc,
        list_pc,
        get_pc
    ),
    components(schemas())
)]
/// OpenAPI documentation for germplasm routes.
pub struct ApiDoc;
