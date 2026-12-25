use aum_contracts::{ContractError, ObservationEditor, Result};
use aum_gateway::{AuthenticatedUser, HttpError};
use axum::extract::{Path, State};
use axum::http::StatusCode;
use axum::{
    Json, Router,
    routing::{get, post},
};
use serde::Deserialize;
use serde_json::{Value, json};
use std::collections::HashSet;
use uuid::Uuid;

use crate::{AppState, PgReferenceCatalog};

#[derive(Clone, Copy, Deserialize)]
pub(crate) enum MapKind {
    Genetic,
    Physical,
}

impl MapKind {
    pub(crate) fn names(self) -> (&'static str, &'static str) {
        match self {
            Self::Genetic => ("Genetic", "cM"),
            Self::Physical => ("Physical", "bp"),
        }
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct MapRegistration {
    pub(crate) name: String,
    pub(crate) map_pui: String,
    pub(crate) common_crop_name: String,
    pub(crate) species: Option<String>,
    pub(crate) map_type: MapKind,
    pub(crate) unit: String,
    pub(crate) reference_set_id: Option<Uuid>,
    pub(crate) groups: Vec<LinkageGroup>,
    pub(crate) source_uri: Option<String>,
    pub(crate) source_sha256: Option<String>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct LinkageGroup {
    pub(crate) name: String,
    pub(crate) reference_id: Option<Uuid>,
    pub(crate) max_position: Option<f64>,
}

impl MapRegistration {
    fn validate(&self) -> Result<()> {
        if !label(&self.name)
            || !label(&self.common_crop_name)
            || self.species.as_deref().is_some_and(|value| !label(value))
            || !(1..=100).contains(&self.groups.len())
        {
            return Err(ContractError::Invalid(
                "Enter a map name, crop and 1 to 100 linkage groups".into(),
            ));
        }
        crate::validate_assembly_pui(Some(&self.map_pui))?;
        crate::validate_source_report(self.source_uri.as_deref(), self.source_sha256.as_deref())?;
        if self.unit != self.map_type.names().1 {
            return Err(ContractError::Invalid(
                "Physical maps use bp and genetic maps use cM".into(),
            ));
        }
        let mut names = HashSet::new();
        for group in &self.groups {
            if !label(&group.name) || !names.insert(&group.name) {
                return Err(ContractError::Invalid(
                    "Use distinct linkage-group names".into(),
                ));
            }
            match self.map_type {
                MapKind::Physical
                    if self.reference_set_id.is_none()
                        || group.reference_id.is_none()
                        || group.max_position.is_some() =>
                {
                    return Err(ContractError::Invalid("Physical groups require a sequence in the selected assembly and use its length".into()));
                }
                MapKind::Genetic
                    if !group
                        .max_position
                        .is_some_and(|max| (0.0..=9_007_199_254_740_991.0).contains(&max)) =>
                {
                    return Err(ContractError::Invalid(
                        "Provide a finite nonnegative genetic map limit for each group".into(),
                    ));
                }
                _ => {}
            }
        }
        Ok(())
    }
}

fn label(value: &str) -> bool {
    (1..=120).contains(&value.chars().count())
        && value.trim() == value
        && !value.chars().any(char::is_control)
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct MarkerRegistration {
    pub(crate) variant_id: Uuid,
    pub(crate) linkage_group: String,
    pub(crate) position: f64,
    pub(crate) unit: String,
}

#[derive(Default)]
pub(crate) struct MapFilter {
    pub(crate) id: Option<Uuid>,
    pub(crate) pui: Option<String>,
    pub(crate) kind: Option<MapKind>,
    pub(crate) crop: Option<String>,
    pub(crate) species: Option<String>,
}

#[derive(Default)]
pub(crate) struct MarkerFilter {
    pub(crate) map: Option<Uuid>,
    pub(crate) variant: Option<Uuid>,
    pub(crate) group: Option<String>,
    pub(crate) min: Option<i32>,
    pub(crate) max: Option<i32>,
}

pub(crate) fn routes() -> Router<AppState> {
    Router::new()
        .route("/genotyping/genome-maps/managed", post(register_map))
        .route("/genotyping/genome-maps/legacy", get(legacy_maps))
        .route(
            "/genotyping/genome-maps/{id}/marker-positions",
            post(register_marker),
        )
}

async fn legacy_maps(
    State(state): State<AppState>,
    user: AuthenticatedUser,
) -> std::result::Result<Json<Value>, HttpError> {
    let tenant = user
        .tenant_id
        .filter(|_| user.permissions.iter().any(|p| p == "genotyping.read"))
        .ok_or(StatusCode::FORBIDDEN)?;
    let store = state
        .reference_catalog
        .as_deref()
        .ok_or(StatusCode::SERVICE_UNAVAILABLE)?;
    let rows = store.legacy_maps(tenant).await.map_err(problem)?;
    Ok(Json(json!(
        rows.into_iter()
            .map(|(id, name)| json!({"id":id,"name":name}))
            .collect::<Vec<_>>()
    )))
}

fn permitted_writer<'a>(
    state: &'a AppState,
    user: &AuthenticatedUser,
) -> std::result::Result<(Uuid, &'a PgReferenceCatalog), HttpError> {
    let tenant = user
        .tenant_id
        .filter(|_| user.permissions.iter().any(|p| p == "genotyping.write"))
        .ok_or(StatusCode::FORBIDDEN)?;
    let store = state
        .reference_catalog
        .as_deref()
        .ok_or(StatusCode::SERVICE_UNAVAILABLE)?;
    Ok((tenant, store))
}

fn problem(error: ContractError) -> HttpError {
    let (status, message) = match error {
        ContractError::Invalid(message) => (StatusCode::BAD_REQUEST, message),
        ContractError::Conflict(message) => (StatusCode::CONFLICT, message),
        ContractError::NotFound => (StatusCode::NOT_FOUND, "Map unavailable".into()),
        ContractError::Internal(_) => (
            StatusCode::INTERNAL_SERVER_ERROR,
            "Map operation failed".into(),
        ),
    };
    HttpError::new((status, Json(json!({"error":{"message":message}}))))
}

fn editor(user: AuthenticatedUser) -> ObservationEditor {
    ObservationEditor {
        subject: user.subject,
        issuer: user.issuer,
        email: user.email,
    }
}

async fn register_map(
    State(state): State<AppState>,
    user: AuthenticatedUser,
    Json(input): Json<MapRegistration>,
) -> std::result::Result<Json<Value>, HttpError> {
    let (tenant, store) = permitted_writer(&state, &user)?;
    input.validate().map_err(problem)?;
    store
        .register_mapped_catalog(tenant, input, editor(user))
        .await
        .map(Json)
        .map_err(problem)
}

async fn register_marker(
    State(state): State<AppState>,
    user: AuthenticatedUser,
    Path(map): Path<Uuid>,
    Json(input): Json<MarkerRegistration>,
) -> std::result::Result<Json<Value>, HttpError> {
    let (tenant, store) = permitted_writer(&state, &user)?;
    if !label(&input.linkage_group) || !input.position.is_finite() {
        return Err(problem(ContractError::Invalid(
            "Enter a linkage group and finite coordinate".into(),
        )));
    }
    store
        .register_mapped_marker(tenant, map, input, editor(user))
        .await
        .map(Json)
        .map_err(problem)
}
