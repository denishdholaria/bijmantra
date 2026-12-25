use aum_contracts::{ContractError, PlateRegistrar, Result};
use aum_gateway::{AuthenticatedUser, HttpError};
use axum::{
    Json, Router,
    extract::{DefaultBodyLimit, Path, State},
    http::{StatusCode, header},
    response::IntoResponse,
    routing::get,
};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::{
    AppState,
    plate_map::{access, actor},
    routes::well_error,
};

const RECORD_PERMISSION: &str = "genotyping.lab_handoff.record";
const PATH: &str = "/genotyping/plates/{plate}/submission-manifests/{manifest}/lab-handoff";

pub(crate) fn routes() -> Router<AppState> {
    Router::new()
        .route(PATH, get(get_handoff).post(record))
        .layer(DefaultBodyLimit::max(4 * 1024))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct HandoffInput {
    pub(crate) expected_sha256: String,
    pub(crate) export_receipt_id: Uuid,
    pub(crate) lab_namespace: String,
    pub(crate) order_reference: String,
    pub(crate) assay: String,
}

impl HandoffInput {
    fn normalize(mut self) -> Result<Self> {
        self.lab_namespace = self.lab_namespace.trim().to_ascii_lowercase();
        if !(1..=63).contains(&self.lab_namespace.len())
            || !self.lab_namespace.as_bytes()[0].is_ascii_alphanumeric()
            || !self
                .lab_namespace
                .bytes()
                .all(|byte| byte.is_ascii_digit() || byte.is_ascii_lowercase() || byte == b'-')
        {
            return Err(ContractError::Invalid(
                "Use a lab namespace with letters, digits and hyphens".into(),
            ));
        }
        if self.export_receipt_id.is_nil()
            || self.expected_sha256.len() != 64
            || !self
                .expected_sha256
                .bytes()
                .all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte))
        {
            return Err(ContractError::Invalid(
                "Supply the manifest SHA-256 and its export receipt ID".into(),
            ));
        }
        self.order_reference = checked_text(&self.order_reference, 128)
            .ok_or_else(|| ContractError::Invalid("Supply a lab order reference".into()))?;
        self.assay = checked_text(&self.assay, 120)
            .ok_or_else(|| ContractError::Invalid("Supply an assay name".into()))?;
        Ok(self)
    }
}

fn checked_text(value: &str, max: usize) -> Option<String> {
    let value = value.trim();
    ((1..=max).contains(&value.chars().count()) && !value.chars().any(char::is_control))
        .then(|| value.to_owned())
}

#[derive(Serialize, sqlx::FromRow)]
pub(crate) struct LabHandoff {
    pub(crate) id: Uuid,
    pub(crate) manifest_id: Uuid,
    pub(crate) manifest_version: i32,
    pub(crate) manifest_sha256: String,
    pub(crate) export_receipt_id: Uuid,
    pub(crate) lab_namespace: String,
    pub(crate) order_reference: String,
    pub(crate) assay: String,
    #[sqlx(json)]
    pub(crate) actor: PlateRegistrar,
    pub(crate) recorded_at_ms: i64,
}

impl LabHandoff {
    pub(crate) fn replay(self, input: &HandoffInput, actor: &PlateRegistrar) -> Result<Self> {
        if self.export_receipt_id != input.export_receipt_id
            || self.manifest_sha256 != input.expected_sha256
            || self.lab_namespace != input.lab_namespace
            || self.order_reference != input.order_reference
            || self.assay != input.assay
            || self.actor.issuer != actor.issuer
            || self.actor.subject != actor.subject
        {
            return Err(ContractError::Conflict(
                "This manifest already has a recorded lab handoff".into(),
            ));
        }
        Ok(self)
    }
}

async fn get_handoff(
    State(state): State<AppState>,
    user: AuthenticatedUser,
    Path((plate, manifest)): Path<(Uuid, Uuid)>,
) -> std::result::Result<impl IntoResponse, HttpError> {
    let (tenant, store) = access(&state, &user, "genotyping.read")?;
    let handoff = store
        .lab_handoff(tenant, plate, manifest)
        .await
        .map_err(well_error)?;
    Ok(([(header::CACHE_CONTROL, "no-store")], Json(handoff)))
}

async fn record(
    State(state): State<AppState>,
    user: AuthenticatedUser,
    Path((plate, manifest)): Path<(Uuid, Uuid)>,
    Json(input): Json<HandoffInput>,
) -> std::result::Result<impl IntoResponse, HttpError> {
    let (tenant, store) = access(&state, &user, "genotyping.read")?;
    if !user
        .permissions
        .iter()
        .any(|grant| grant == RECORD_PERMISSION)
    {
        return Err(StatusCode::FORBIDDEN.into());
    }
    let input = input.normalize().map_err(well_error)?;
    let handoff = store
        .record_lab_handoff(tenant, plate, manifest, input, actor(user))
        .await
        .map_err(well_error)?;
    Ok(([(header::CACHE_CONTROL, "no-store")], Json(handoff)))
}
