use std::collections::HashSet;

use aum_contracts::{ContractError, ObservationEditor, Result};
use aum_gateway::{AuthenticatedUser, HttpError};
use axum::extract::{Path, State};
use axum::http::StatusCode;
use axum::{
    Json, Router,
    routing::{get, post},
};
use serde::{Deserialize, Serialize};
use serde_json::json;
use sha2::{Digest, Sha256};
use uuid::Uuid;

use crate::{AppState, PgGenotypeExchange};

mod vcf;

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct DatasetInput {
    #[serde(skip_serializing)]
    pub(crate) request_id: Uuid,
    pub(crate) manifest_version: i16,
    pub(crate) name: String,
    pub(crate) reference_set_id: Uuid,
    pub(crate) samples: Vec<DatasetSample>,
    pub(crate) variants: Vec<DatasetVariant>,
    pub(crate) genotypes: Vec<Vec<Option<Genotype>>>,
    #[serde(skip_deserializing, skip_serializing_if = "Option::is_none")]
    pub(crate) source: Option<DatasetSource>,
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct DatasetSample {
    pub(crate) sample_id: Uuid,
    pub(crate) label: String,
}

#[derive(Serialize, sqlx::FromRow)]
pub(crate) struct ResolvedSample {
    label: String,
    sample_id: Uuid,
    sample_name: String,
    accession_id: Option<Uuid>,
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct DatasetVariant {
    pub(crate) label: String,
    pub(crate) reference_id: Uuid,
    pub(crate) start: i64,
    pub(crate) reference_bases: String,
    pub(crate) alternate_bases: Vec<String>,
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Genotype {
    alleles: Vec<Option<u16>>,
    phased: bool,
}

impl Genotype {
    pub(crate) fn text(&self) -> String {
        let separator = if self.phased { "|" } else { "/" };
        self.alleles
            .iter()
            .map(|value| value.map_or_else(|| ".".into(), |index| index.to_string()))
            .collect::<Vec<_>>()
            .join(separator)
    }
}

#[derive(Deserialize, Serialize)]
pub(crate) struct DatasetReceipt {
    pub(crate) variant_set_id: Uuid,
    pub(crate) manifest_version: i16,
    pub(crate) manifest_sha256: String,
    pub(crate) assembly_pui: String,
    pub(crate) sample_count: i32,
    pub(crate) variant_count: i32,
    pub(crate) call_count: i32,
    pub(crate) actor: ObservationEditor,
    pub(crate) recorded_at_ms: i64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) source: Option<DatasetSource>,
}

#[derive(Clone, Deserialize, Serialize)]
pub(crate) struct DatasetSource {
    format: String,
    sha256: String,
}

impl DatasetInput {
    fn validate(&self) -> Result<()> {
        if self.request_id.is_nil()
            || self.manifest_version != 1
            || !label(&self.name)
            || !(1..=128).contains(&self.samples.len())
            || !(1..=1000).contains(&self.variants.len())
            || self.genotypes.len() != self.variants.len()
        {
            return Err(ContractError::Invalid("Use manifest version 1, a dataset name, 1 to 128 samples and 1 to 1000 variant rows".into()));
        }
        let mut sample_labels = HashSet::new();
        let mut sample_ids = HashSet::new();
        for sample in &self.samples {
            if !label(&sample.label)
                || !sample_labels.insert(&sample.label)
                || !sample_ids.insert(sample.sample_id)
            {
                return Err(ContractError::Invalid(
                    "Resolve each distinct sample label to one distinct sample ID".into(),
                ));
            }
        }
        let mut variant_labels = HashSet::new();
        for (index, (variant, cells)) in self.variants.iter().zip(&self.genotypes).enumerate() {
            if !label(&variant.label)
                || !variant_labels.insert(&variant.label)
                || variant.start < 0
                || !bases(&variant.reference_bases)
                || !(1..=64).contains(&variant.alternate_bases.len())
                || variant
                    .alternate_bases
                    .iter()
                    .any(|base| !bases(base) || base == &variant.reference_bases)
                || variant.alternate_bases.iter().collect::<HashSet<_>>().len()
                    != variant.alternate_bases.len()
                || cells.len() != self.samples.len()
            {
                return Err(ContractError::Invalid(format!(
                    "Variant row {} has invalid fields or a mismatched sample count",
                    index + 1
                )));
            }
            for (column, cell) in cells.iter().enumerate() {
                if let Some(cell) = cell
                    && (!(1..=16).contains(&cell.alleles.len())
                        || (cell.phased && cell.alleles.len() == 1)
                        || cell
                            .alleles
                            .iter()
                            .flatten()
                            .any(|index| usize::from(*index) > variant.alternate_bases.len()))
                {
                    return Err(ContractError::Invalid(format!(
                        "Variant row {}, sample column {} has an invalid genotype",
                        index + 1,
                        column + 1
                    )));
                }
            }
        }
        Ok(())
    }

    fn digest(&self) -> Result<String> {
        let data =
            serde_json::to_vec(self).map_err(|error| ContractError::Internal(error.to_string()))?;
        Ok(sha256(&data))
    }
}

fn sha256(data: &[u8]) -> String {
    Sha256::digest(data)
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

fn label(value: &str) -> bool {
    (1..=160).contains(&value.chars().count())
        && value.trim() == value
        && !value.chars().any(char::is_control)
}

fn bases(value: &str) -> bool {
    (1..=512).contains(&value.len())
        && value
            .bytes()
            .all(|byte| matches!(byte, b'A' | b'C' | b'G' | b'T' | b'N'))
}

pub(crate) fn routes() -> Router<AppState> {
    Router::new()
        .route("/genotyping/genotype-datasets", post(register))
        .route("/genotyping/genotype-datasets/{id}", get(receipt))
        .merge(vcf::routes())
}

pub(crate) fn access<'a>(
    state: &'a AppState,
    user: &AuthenticatedUser,
    permission: &str,
) -> std::result::Result<(Uuid, &'a PgGenotypeExchange), StatusCode> {
    let tenant = user
        .tenant_id
        .filter(|_| user.permissions.iter().any(|p| p == permission))
        .ok_or(StatusCode::FORBIDDEN)?;
    let store = state
        .genotype_exchange
        .as_deref()
        .ok_or(StatusCode::SERVICE_UNAVAILABLE)?;
    Ok((tenant, store))
}

fn problem(error: ContractError) -> HttpError {
    let (status, message) = match error {
        ContractError::Invalid(message) => (StatusCode::BAD_REQUEST, message),
        ContractError::Conflict(message) => (StatusCode::CONFLICT, message),
        ContractError::NotFound => (StatusCode::NOT_FOUND, "Genotype dataset unavailable".into()),
        ContractError::Internal(_) => (
            StatusCode::INTERNAL_SERVER_ERROR,
            "Genotype dataset operation failed".into(),
        ),
    };
    HttpError::new((status, Json(json!({"error":{"message":message}}))))
}

async fn register(
    State(state): State<AppState>,
    user: AuthenticatedUser,
    Json(input): Json<DatasetInput>,
) -> std::result::Result<Json<DatasetReceipt>, HttpError> {
    let (tenant, store) = access(&state, &user, "genotyping.write")?;
    input.validate().map_err(problem)?;
    let digest = input.digest().map_err(problem)?;
    let actor = ObservationEditor {
        subject: user.subject,
        issuer: user.issuer,
        email: user.email,
    };
    store
        .register(tenant, input, digest, actor)
        .await
        .map(Json)
        .map_err(problem)
}

async fn receipt(
    State(state): State<AppState>,
    user: AuthenticatedUser,
    Path(id): Path<Uuid>,
) -> std::result::Result<Json<DatasetReceipt>, HttpError> {
    let (tenant, store) = access(&state, &user, "genotyping.read")?;
    store.receipt(tenant, id).await.map(Json).map_err(problem)
}
