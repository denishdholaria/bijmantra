use std::collections::{HashMap, HashSet};

use aum_contracts::{ContractError, PlateRegistrar, Result};
use aum_gateway::{AuthenticatedUser, HttpError};
use axum::{
    Json, Router,
    extract::{Path, Query, State},
    http::{HeaderValue, Method, header},
    response::{IntoResponse, Response},
    routing::{get, post},
};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use uuid::Uuid;

use crate::{
    AppState,
    plate_handoff::LabHandoff,
    plate_map::{PreviewRow, SnapshotRow, access, actor, parse, parse_identity_csv},
    routes::well_error,
};

pub(crate) const PAGE_SIZE: i64 = 25;
const DUPLICATE_WELL: &str = "This well already appears in the file";

#[derive(Deserialize, Serialize)]
pub(crate) struct Snapshot {
    pub(crate) version: u16,
    pub(crate) plate_id: Uuid,
    pub(crate) rows: Vec<SnapshotRow>,
}

impl Snapshot {
    pub(crate) fn canonical_bytes(&self) -> Result<Vec<u8>> {
        serde_json::to_vec(self).map_err(|error| ContractError::Internal(error.to_string()))
    }
}

#[derive(Serialize)]
pub(crate) struct ManifestPreview {
    pub(crate) snapshot: Snapshot,
    pub(crate) sha256: String,
}

impl ManifestPreview {
    pub(crate) fn new(plate_id: Uuid, rows: Vec<SnapshotRow>) -> Result<Self> {
        let snapshot = Snapshot {
            version: 1,
            plate_id,
            rows,
        };
        let sha256 = sha256_hex(&snapshot.canonical_bytes()?);
        Ok(Self { snapshot, sha256 })
    }
}

#[derive(Serialize)]
pub(crate) struct FrozenManifest {
    pub(crate) id: Uuid,
    pub(crate) sha256: String,
    pub(crate) snapshot: Snapshot,
    pub(crate) actor: PlateRegistrar,
    pub(crate) recorded_at_ms: i64,
}

pub(crate) struct ManifestFile {
    pub(crate) bytes: Vec<u8>,
    pub(crate) sha256: String,
    pub(crate) receipt_id: Option<Uuid>,
}

#[derive(Serialize, sqlx::FromRow)]
pub(crate) struct ManifestSummary {
    id: Uuid,
    recorded_at_ms: i64,
    well_count: i32,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct FreezeInput {
    request_id: Uuid,
    expected_sha256: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct ReturnInput {
    pub(crate) expected_sha256: String,
    pub(crate) csv: String,
    pub(crate) lab_handoff_id: Option<Uuid>,
}

#[derive(Default, Deserialize)]
#[serde(deny_unknown_fields)]
struct HistoryPage {
    page: Option<u32>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ReturnPage {
    page: Option<u32>,
    lab_handoff_id: Option<Uuid>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ReturnFilter {
    lab_handoff_id: Option<Uuid>,
}

#[derive(Deserialize, Serialize)]
pub(crate) struct Reconciliation {
    plate_changed: bool,
    matched: usize,
    unresolved_wells: Vec<String>,
    pub(crate) rows: Vec<PreviewRow>,
}

impl Reconciliation {
    pub(crate) fn validate_saved(&self, snapshot: &Snapshot) -> Result<()> {
        let mut matched = HashSet::new();
        let rows_match = self.rows.iter().all(|row| {
            row.errors.is_empty()
                && matched.insert(row.well.as_str())
                && snapshot.rows.iter().any(|expected| {
                    expected.well == row.well
                        && Some(expected.sample_id) == row.sample_id
                        && Some(expected.accession_id) == row.accession_id
                })
        });
        let unresolved = snapshot
            .rows
            .iter()
            .map(|row| row.well.as_str())
            .filter(|well| !matched.contains(well));
        if self.rows.is_empty()
            || !rows_match
            || self.matched != matched.len()
            || !unresolved.eq(self.unresolved_wells.iter().map(String::as_str))
        {
            return Err(ContractError::Internal(
                "Saved return does not match the frozen manifest".into(),
            ));
        }
        Ok(())
    }
}

#[derive(Serialize)]
pub(crate) struct ReturnReceipt {
    pub(crate) source_sha256: String,
    pub(crate) manifest_sha256: String,
    pub(crate) report: Reconciliation,
    pub(crate) actor: PlateRegistrar,
    pub(crate) recorded_at_ms: i64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) lab_handoff_id: Option<Uuid>,
}

#[derive(Serialize, sqlx::FromRow)]
pub(crate) struct ReturnSummary {
    source_sha256: String,
    matched: i32,
    recorded_at_ms: i64,
    #[serde(skip_serializing_if = "Option::is_none")]
    lab_handoff_id: Option<Uuid>,
}

#[derive(Serialize)]
pub(crate) struct ReturnCoverage {
    pub(crate) manifest_sha256: String,
    pub(crate) saved_files: i64,
    pub(crate) matched_wells: Vec<String>,
    pub(crate) outstanding_wells: Vec<String>,
}

pub(crate) fn routes() -> Router<AppState> {
    Router::new()
        .route(
            "/genotyping/plates/{plate}/submission-manifests/preview",
            get(preview),
        )
        .route(
            "/genotyping/plates/{plate}/submission-manifests",
            get(history).post(freeze),
        )
        .route(
            "/genotyping/plates/{plate}/submission-manifests/{manifest}",
            get(detail),
        )
        .route(
            "/genotyping/plates/{plate}/submission-manifests/{manifest}/snapshot.json",
            get(download),
        )
        .route(
            "/genotyping/plates/{plate}/submission-manifests/{manifest}/reconciliation-preview",
            post(reconcile),
        )
        .route(
            "/genotyping/plates/{plate}/submission-manifests/{manifest}/reconciliation-coverage",
            get(return_coverage),
        )
        .route(
            "/genotyping/plates/{plate}/submission-manifests/{manifest}/reconciliations",
            get(return_history).post(save_return),
        )
        .route(
            "/genotyping/plates/{plate}/submission-manifests/{manifest}/reconciliations/{source}",
            get(return_detail),
        )
}

async fn preview(
    State(state): State<AppState>,
    user: AuthenticatedUser,
    Path(plate): Path<Uuid>,
) -> std::result::Result<Json<ManifestPreview>, HttpError> {
    let (tenant, store) = access(&state, &user, "genotyping.read")?;
    store
        .preview_manifest(tenant, plate)
        .await
        .map(Json)
        .map_err(well_error)
}

async fn history(
    State(state): State<AppState>,
    user: AuthenticatedUser,
    Path(plate): Path<Uuid>,
    Query(query): Query<HistoryPage>,
) -> std::result::Result<Json<Vec<ManifestSummary>>, HttpError> {
    let (tenant, store) = access(&state, &user, "genotyping.read")?;
    let offset = i64::from(query.page.unwrap_or_default()) * PAGE_SIZE;
    store
        .manifest_history(tenant, plate, offset)
        .await
        .map(Json)
        .map_err(well_error)
}

async fn freeze(
    State(state): State<AppState>,
    user: AuthenticatedUser,
    Path(plate): Path<Uuid>,
    Json(input): Json<FreezeInput>,
) -> std::result::Result<Json<FrozenManifest>, HttpError> {
    let (tenant, store) = access(&state, &user, "genotyping.write")?;
    if input.request_id.is_nil()
        || input.expected_sha256.len() != 64
        || !input
            .expected_sha256
            .bytes()
            .all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte))
    {
        return Err(well_error(ContractError::Invalid(
            "Supply a request UUID and the preview SHA-256".into(),
        )));
    }
    store
        .freeze_manifest(
            tenant,
            plate,
            input.request_id,
            &input.expected_sha256,
            actor(user),
        )
        .await
        .map(Json)
        .map_err(well_error)
}

async fn detail(
    State(state): State<AppState>,
    user: AuthenticatedUser,
    Path((plate, manifest)): Path<(Uuid, Uuid)>,
) -> std::result::Result<Json<FrozenManifest>, HttpError> {
    let (tenant, store) = access(&state, &user, "genotyping.read")?;
    store
        .frozen_manifest(tenant, plate, manifest)
        .await
        .map(Json)
        .map_err(well_error)
}

async fn download(
    State(state): State<AppState>,
    user: AuthenticatedUser,
    method: Method,
    Path((plate, manifest)): Path<(Uuid, Uuid)>,
) -> std::result::Result<Response, HttpError> {
    let (tenant, store) = access(&state, &user, "genotyping.read")?;
    let reader = (method == Method::GET).then_some((user.issuer.as_str(), user.subject.as_str()));
    let file = store
        .download_manifest(tenant, plate, manifest, reader)
        .await
        .map_err(well_error)?;
    let attachment = format!("attachment; filename=\"plate-manifest-{manifest}.json\"");
    let mut response = (
        [
            ("content-type", "application/json"),
            ("content-disposition", attachment.as_str()),
            ("cache-control", "no-store"),
            ("x-plate-manifest-sha256", file.sha256.as_str()),
        ],
        file.bytes,
    )
        .into_response();
    if let Some(id) = file.receipt_id {
        response.headers_mut().insert(
            "x-plate-manifest-export-id",
            HeaderValue::from_str(&id.to_string()).expect("UUID is a valid header value"),
        );
    }
    Ok(response)
}

async fn reconcile(
    State(state): State<AppState>,
    user: AuthenticatedUser,
    Path((plate, manifest)): Path<(Uuid, Uuid)>,
    Json(input): Json<ReturnInput>,
) -> std::result::Result<Json<Reconciliation>, HttpError> {
    let (tenant, store) = access(&state, &user, "genotyping.read")?;
    store
        .preview_return(tenant, plate, manifest, input)
        .await
        .map(Json)
        .map_err(well_error)
}

async fn save_return(
    State(state): State<AppState>,
    user: AuthenticatedUser,
    Path((plate, manifest)): Path<(Uuid, Uuid)>,
    Json(input): Json<ReturnInput>,
) -> std::result::Result<Json<ReturnReceipt>, HttpError> {
    let (tenant, store) = access(&state, &user, "genotyping.write")?;
    store
        .save_return(tenant, plate, manifest, input, actor(user))
        .await
        .map(Json)
        .map_err(well_error)
}

async fn return_history(
    State(state): State<AppState>,
    user: AuthenticatedUser,
    Path((plate, manifest)): Path<(Uuid, Uuid)>,
    Query(query): Query<ReturnPage>,
) -> std::result::Result<Json<Vec<ReturnSummary>>, HttpError> {
    let (tenant, store) = access(&state, &user, "genotyping.read")?;
    let offset = i64::from(query.page.unwrap_or_default()) * PAGE_SIZE;
    store
        .return_history(tenant, plate, manifest, offset, query.lab_handoff_id)
        .await
        .map(Json)
        .map_err(well_error)
}

async fn return_coverage(
    State(state): State<AppState>,
    user: AuthenticatedUser,
    Path((plate, manifest)): Path<(Uuid, Uuid)>,
    Query(query): Query<ReturnFilter>,
) -> std::result::Result<Response, HttpError> {
    let (tenant, store) = access(&state, &user, "genotyping.read")?;
    let coverage = store
        .return_coverage(tenant, plate, manifest, query.lab_handoff_id)
        .await
        .map_err(well_error)?;
    Ok(([(header::CACHE_CONTROL, "no-store")], Json(coverage)).into_response())
}

async fn return_detail(
    State(state): State<AppState>,
    user: AuthenticatedUser,
    Path((plate, manifest, source)): Path<(Uuid, Uuid, String)>,
) -> std::result::Result<Json<ReturnReceipt>, HttpError> {
    let (tenant, store) = access(&state, &user, "genotyping.read")?;
    store
        .saved_return(tenant, plate, manifest, &source)
        .await
        .map(Json)
        .map_err(well_error)
}

pub(crate) fn check_return_manifest(frozen: &FrozenManifest, expected: &str) -> Result<()> {
    if frozen.sha256 != expected {
        return Err(ContractError::Conflict(
            "The returned samples reference a different manifest checksum".into(),
        ));
    }
    Ok(())
}

pub(crate) fn parse_return_rows(
    csv: &str,
    handoff: Option<&LabHandoff>,
) -> Result<Vec<PreviewRow>> {
    let Some(handoff) = handoff else {
        return parse(csv);
    };
    parse_identity_csv(
        csv,
        &[
            "well",
            "sample_id",
            "lab_namespace",
            "order_reference",
            "manifest_sha256",
        ],
        |record, line| {
            for (index, expected, label) in [
                (2, handoff.lab_namespace.as_str(), "Lab namespace"),
                (3, handoff.order_reference.as_str(), "Lab order reference"),
                (4, handoff.manifest_sha256.as_str(), "Manifest checksum"),
            ] {
                if record.get(index) != Some(expected) {
                    return Err(ContractError::Conflict(format!(
                        "Row {line}. {label} does not match the recorded handoff.",
                    )));
                }
            }
            Ok(())
        },
    )
}

pub(crate) fn sha256_hex(bytes: &[u8]) -> String {
    Sha256::digest(bytes)
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

pub(crate) fn reconcile_rows(
    snapshot: &Snapshot,
    mut rows: Vec<PreviewRow>,
    plate_changed: bool,
) -> Reconciliation {
    let frozen_wells: HashMap<_, _> = snapshot
        .rows
        .iter()
        .map(|row| (row.well.as_str(), row))
        .collect();
    let duplicates: HashSet<_> = rows
        .iter()
        .filter(|row| row.errors.iter().any(|error| error == DUPLICATE_WELL))
        .map(|row| row.well.clone())
        .collect();
    for row in &mut rows {
        if row.errors.is_empty() && duplicates.contains(&row.well) {
            row.errors.push(DUPLICATE_WELL.into());
        }
        if !row.errors.is_empty() {
            continue;
        }
        match frozen_wells.get(row.well.as_str()) {
            Some(frozen) if row.sample_id == Some(frozen.sample_id) => {
                row.accession_id = Some(frozen.accession_id)
            }
            Some(_) => row
                .errors
                .push("Returned sample does not match the frozen well".into()),
            None => row
                .errors
                .push("Well is absent from the frozen manifest".into()),
        }
    }
    let matched_wells: HashSet<_> = rows
        .iter()
        .filter(|row| row.errors.is_empty())
        .map(|row| row.well.as_str())
        .collect();
    let matched = matched_wells.len();
    let unresolved_wells = snapshot
        .rows
        .iter()
        .filter(|row| !matched_wells.contains(row.well.as_str()))
        .map(|row| row.well.clone())
        .collect();
    Reconciliation {
        plate_changed,
        matched,
        unresolved_wells,
        rows,
    }
}
