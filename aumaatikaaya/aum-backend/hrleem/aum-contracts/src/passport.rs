use super::RegisterAccession;
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

pub use crate::accession_import::{
    AccessionImportActor as PassportActor, AccessionImportReceipt as PassportReceipt,
};

/// A stale preview may recover an existing committed receipt, never create new rows.
#[derive(Debug)]
pub struct PassportImportAttempt {
    /// Tenant-scoped retry key and digest of the submitted bytes.
    pub submission: crate::accession_import::AccessionImportAttempt,
    /// Review requirements for a new write, after checking for a committed retry.
    pub review: PassportReview,
}

/// A reviewed enrichment must still refer to the accessions shown to the reader.
#[derive(Debug)]
pub enum PassportReview {
    /// Direct import or an already verified file and projection review.
    Ready,
    /// Only a previously committed receipt can be returned.
    ReplayOnly,
    /// Compare the reviewed targets under the same lock as the write.
    Enrichment {
        /// Digest of the current file, actor, mode, organization and projection.
        context: String,
        /// Opaque fingerprint submitted by the caller.
        submitted: String,
    },
}

/// A resolved accession at the time of the passport check, in CSV order.
#[derive(Debug, Serialize)]
pub struct EnrichmentTarget {
    /// CSV record number, including the header.
    pub record: usize,
    /// Accession number from the exact match.
    pub number: String,
    /// Stable identifier of the existing accession.
    pub accession_id: Uuid,
    /// Stored name retained by enrichment even when absent from the CSV.
    pub name: Option<String>,
    /// Current accession lifecycle state.
    pub lifecycle_status: String,
}

/// Validated records and their existing identities, without staged registration IDs.
pub struct PassportPreview {
    /// Number of successfully checked rows.
    pub valid: usize,
    /// One target per enrichment row, empty for new registrations.
    pub targets: Vec<EnrichmentTarget>,
}

/// Required, source-supplied fields for sharing an accession through BrAPI.
#[derive(Debug)]
pub struct PassportInput {
    /// CSV record number used in import diagnostics.
    pub record: usize,
    /// Original accession number and optional display name.
    pub accession: RegisterAccession,
    /// Common name of the crop from an authoritative source.
    pub common_crop_name: String,
    /// Permanent identifier assigned to the material.
    pub germplasm_pui: String,
    /// Additional source-supplied descriptors and one external reference.
    pub details: PassportDetails,
}

/// Optional descriptors held by the accession passport profile.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct PassportDetails {
    /// Scientific genus with its supplied capitalization.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub genus: Option<String>,
    /// Specific epithet or `sp.` as supplied by the source.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub species: Option<String>,
    /// ISO 3166-1 alpha-3 code assigned to the recorded origin.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub country_of_origin_code: Option<String>,
    /// Stable namespace of the source dataset or system.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub external_reference_source: Option<String>,
    /// Literal identity within the source namespace.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub external_reference_id: Option<String>,
}

impl PassportDetails {
    /// The reference identity is meaningful only with both source and ID.
    pub fn reference_key(&self) -> Option<(&str, &str)> {
        self.external_reference_source
            .as_deref()
            .zip(self.external_reference_id.as_deref())
    }
}

/// Determines whether a passport import creates or enriches accessions.
#[derive(Debug, Clone, Copy, Default, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum PassportImportMode {
    /// Create an accession and its passport in one transaction.
    #[default]
    Register,
    /// Add a passport to an existing accession selected by its exact number.
    Enrich,
}

/// A bounded exchange file and its optional export receipt.
pub struct PassportExport {
    /// Export receipt identifier, present for an attributed download.
    pub receipt_id: Option<Uuid>,
    /// UTF-8 data in the native passport exchange format.
    pub csv: String,
    /// Lowercase SHA-256 digest of the exact UTF-8 bytes.
    pub sha256: String,
}

/// Surface that disclosed a passport to an authorized reader.
#[derive(Clone, Copy)]
pub enum PassportReadSource {
    /// Native Seed Bank passport detail.
    SeedBankDetail,
    /// Published BrAPI passport list.
    BrApiList,
    /// Published BrAPI passport detail.
    BrApiDetail,
}

/// Authenticated identity and surface for a passport read receipt.
pub struct PassportReadAudit {
    /// Identity resolved by the gateway.
    pub actor: PassportActor,
    /// Surface serving the data.
    pub source: PassportReadSource,
}

/// One page of passport-complete accessions and its optional read receipt.
pub struct PassportReadPage {
    /// Total matches before pagination.
    pub total: usize,
    /// Accessions in their response order.
    pub rows: Vec<PassportAccession>,
    /// Committed receipt identifier for a nonempty, attributed PostgreSQL read.
    pub receipt_id: Option<Uuid>,
    /// Original creation receipt included for an authorized Seed Bank detail read.
    pub creation: Option<PassportCreation>,
}

/// Attribution for the batch that first attached a passport to its accession.
#[derive(Deserialize, Serialize)]
pub struct PassportCreation {
    /// Identifier of the committed import batch.
    pub batch_id: Uuid,
    /// Whether the batch registered or enriched the accession.
    pub mode: PassportImportMode,
    /// Issuer of the original writer's authenticated identity.
    pub actor_issuer: String,
    /// Subject of the original writer's authenticated identity.
    pub actor_subject: String,
    /// Server time recorded with the original import.
    pub recorded_at: DateTime<Utc>,
    /// Hexadecimal SHA-256 of the uploaded bytes, when retained by the import.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub source_sha256: Option<String>,
}

/// An accession with both mandatory passport fields.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PassportAccession {
    /// Existing accession UUID.
    pub accession_id: Uuid,
    /// Accession number, including any leading zeros.
    pub number: String,
    /// Current accession name.
    pub name: Option<String>,
    /// Common name of the crop.
    pub common_crop_name: String,
    /// Assigned permanent identifier.
    pub germplasm_pui: String,
    /// Optional passport details, serialized alongside the required fields.
    #[serde(flatten)]
    pub details: PassportDetails,
}

/// Filters over passport-complete accessions.
#[derive(Default)]
pub struct PassportFilter {
    /// Exact accession UUID.
    pub accession_id: Option<Uuid>,
    /// Exact accession number.
    pub accession_number: Option<String>,
    /// Case-insensitive search on display name or number.
    pub name: Option<String>,
    /// Case-insensitive exact crop name.
    pub crop: Option<String>,
    /// Exact permanent identifier.
    pub pui: Option<String>,
    /// Exact committed import batch for native Seed Bank reads.
    pub import_batch_id: Option<Uuid>,
}
