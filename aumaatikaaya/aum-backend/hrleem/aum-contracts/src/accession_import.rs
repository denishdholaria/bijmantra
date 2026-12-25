use serde::Serialize;
use uuid::Uuid;

/// Immutable receipt for a committed accession import.
#[derive(Clone, Debug, Serialize)]
pub struct AccessionImportReceipt {
    /// Identifier for the import batch.
    pub batch_id: Uuid,
    /// Number of records committed.
    pub imported: usize,
}

/// Identity of a retryable accession submission and its literal CSV.
#[derive(Debug, PartialEq, Eq)]
pub struct AccessionImportAttempt {
    /// Client-supplied idempotency UUID, scoped to an organization and import route.
    pub request_id: Uuid,
    /// SHA-256 of the exact submitted CSV bytes.
    pub source_sha256: [u8; 32],
}

/// Identity resolved from the authorized request.
#[derive(PartialEq, Eq)]
pub struct AccessionImportActor {
    /// Identity provider.
    pub issuer: String,
    /// Stable user identifier within the issuer.
    pub subject: String,
}
