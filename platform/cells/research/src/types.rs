//! Research asset cell — Phase 12f sixth admission.
//!
//! ## Purpose
//! Own FAIR metadata envelopes and explicit promotion decisions for one
//! tenant home-shard. Every accepted registration writes one record row and
//! one local-first audit row, atomically.
//!
//! ## Mental model
//! ```text
//! HTTP / caller
//!    → kernel admit_write
//!    → atomic commit (idempotency + record + audit)
//! ```
//!
//! ## Responsibilities
//! Record command validation, idempotent register, tenant-scoped reads.
//! Source refs are stored opaque and never resolved here; the promotion's
//! asset ref is existence-gated in-tenant (same cell) — cross-cell reads
//! are forbidden in the critical write path.
//!
//! ## Non-responsibilities
//! Source scientific facts, resolved source records, contributor/person
//! identity, persistent identifiers, connectors, knowledge graph, vector
//! search, BrAPI-shaped bundle tables, HTTP, broker transport, and event
//! publication. Those belong in other cells or later slices.
//!
//! ## Invariants
//! - Each kind carries a curator-assigned code, unique per tenant per kind,
//!   enforced by the database, not by caller habit.
//! - Replay of an identical key returns the existing record and adds no
//!   audit row.
//! - A reused key with a different payload is `IdempotencyConflict`.
//! - A reused code with a different payload is `InvalidInput` (identity
//!   collision, never a silent overwrite).
//! - A promotion's asset ref must exist in-tenant at registration; the
//!   registry is append-only, so the check cannot go stale by deletion.
//! - Asset kinds are the prototype's federated vocabulary verbatim, exact
//!   match, no aliases.
//! - The cell does not write unless the kernel gate admits the request.
//! - The store resolves idempotency and writes record + audit in one
//!   transaction; `MemoryStore` mirrors that atomic shape only for isolated
//!   tests.

use std::fmt;

use bij_kernel::{Denial, IdempotencyKey, TenantId};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

pub const RESEARCH_CAPABILITY: &str = "research.asset.registry";
pub const RESEARCH_WRITE_PERMISSION: &str = "research.assets.write";
pub const RESEARCH_READ_PERMISSION: &str = "research.assets.read";

/// Cell-owned write contract version. Bumped only by an accepted decision
/// with a migration; readers must not assume it.
pub const RESEARCH_SCHEMA: &str = "research-asset-1";

/// Bound for opaque source-fact refs per asset. Refs are links, not data;
/// the cap keeps the payload bounded at the boundary.
pub const MAX_SOURCE_REFS: usize = 16;

/// Bound for opaque creator names per asset. Person identity belongs to the
/// future identity cell; names here are strings, not identities.
pub const MAX_CREATORS: usize = 16;

/// Bound for keywords per asset.
pub const MAX_KEYWORDS: usize = 32;

/// Curator-assigned record identity (per kind). Unique per tenant per kind.
/// Bounded charset so the value is safe in URLs, logs, and adapters.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct RecordCode(String);

impl RecordCode {
    pub fn parse(value: impl AsRef<str>) -> Result<Self, Denial> {
        let trimmed = value.as_ref().trim();
        let valid_len = (1..=128).contains(&trimmed.len());
        let valid_chars = trimmed
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_' | b'.' | b':'));
        if valid_len && valid_chars {
            Ok(Self(trimmed.to_owned()))
        } else {
            Err(Denial::InvalidInput)
        }
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl fmt::Display for RecordCode {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.0.fmt(f)
    }
}

/// Cell-issued public identity. UUIDv7 only, like the other cells: same
/// rule, independent type, no cross-cell import.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(try_from = "Uuid", into = "Uuid")]
pub struct PublicId(Uuid);

impl PublicId {
    pub fn new_uuid7() -> Self {
        Self(Uuid::now_v7())
    }

    pub fn parse(value: &str) -> Result<Self, Denial> {
        let uuid = Uuid::parse_str(value).map_err(|_| Denial::InvalidInput)?;
        Self(uuid).require_uuid7()
    }

    pub fn require_uuid7(self) -> Result<Self, Denial> {
        if self.0.as_bytes()[6] >> 4 == 0x7 {
            Ok(self)
        } else {
            Err(Denial::InvalidInput)
        }
    }

    pub fn as_uuid(self) -> Uuid {
        self.0
    }
}

impl TryFrom<Uuid> for PublicId {
    type Error = Denial;

    fn try_from(value: Uuid) -> Result<Self, Self::Error> {
        Self(value).require_uuid7()
    }
}

impl From<PublicId> for Uuid {
    fn from(value: PublicId) -> Self {
        value.0
    }
}

impl fmt::Display for PublicId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.0.fmt(f)
    }
}

fn parse_name(value: impl AsRef<str>, max_len: usize) -> Result<String, Denial> {
    let trimmed = value.as_ref().trim();
    if trimmed.is_empty() || trimmed.len() > max_len {
        Err(Denial::InvalidInput)
    } else {
        Ok(trimmed.to_owned())
    }
}

fn parse_optional_text(value: Option<String>, max_len: usize) -> Result<Option<String>, Denial> {
    match value {
        None => Ok(None),
        Some(raw) => {
            let trimmed = raw.trim();
            if trimmed.is_empty() || trimmed.len() > max_len {
                return Err(Denial::InvalidInput);
            }
            Ok(Some(trimmed.to_owned()))
        }
    }
}

/// Asset-kind vocabulary, adopted verbatim from the prototype's federated
/// registry (exact match, no aliases — alias machinery is a later slice).
pub const ASSET_KINDS: &[&str] = &[
    "dataset",
    "api",
    "ai_model",
    "pipeline",
    "visualization",
    "notebook",
    "object_storage_artifact",
    "ontology",
];

fn parse_asset_kind(value: impl AsRef<str>) -> Result<String, Denial> {
    let trimmed = value.as_ref().trim();
    if ASSET_KINDS.contains(&trimmed) {
        Ok(trimmed.to_owned())
    } else {
        Err(Denial::InvalidInput)
    }
}

/// Slice-1 subset of access rights.
pub const ACCESS_LEVELS: &[&str] = &["public", "restricted"];

fn parse_access(value: Option<String>) -> Result<String, Denial> {
    match value {
        None => Ok("public".to_owned()),
        Some(raw) => {
            let trimmed = raw.trim();
            if ACCESS_LEVELS.contains(&trimmed) {
                Ok(trimmed.to_owned())
            } else {
                Err(Denial::InvalidInput)
            }
        }
    }
}

fn parse_bounded_list(
    value: Vec<String>,
    max_items: usize,
    max_len: usize,
) -> Result<Vec<String>, Denial> {
    let items: Vec<String> = value
        .into_iter()
        .map(|raw| {
            let trimmed = raw.trim();
            if trimmed.is_empty() || trimmed.len() > max_len {
                return Err(Denial::InvalidInput);
            }
            Ok(trimmed.to_owned())
        })
        .collect::<Result<_, Denial>>()?;
    if items.len() > max_items {
        return Err(Denial::InvalidInput);
    }
    Ok(items)
}

fn parse_opaque_refs(value: Vec<String>) -> Result<Vec<String>, Denial> {
    let refs: Vec<String> = value
        .into_iter()
        .map(|raw| {
            let trimmed = raw.trim();
            if trimmed.is_empty() || trimmed.len() > 128 {
                return Err(Denial::InvalidInput);
            }
            PublicId::parse(trimmed)?;
            Ok(trimmed.to_owned())
        })
        .collect::<Result<_, Denial>>()?;
    if refs.len() > MAX_SOURCE_REFS {
        return Err(Denial::InvalidInput);
    }
    Ok(refs)
}

/// Promotion decision vocabulary: the atomic publishing decision this cell
/// owns. The prototype's full FAIR-payload promotion (contributors, funding,
/// external refs, persistent identifiers) is a later slice.
pub const PROMOTION_DECISIONS: &[&str] = &["approve", "reject"];

fn parse_decision(value: impl AsRef<str>) -> Result<String, Denial> {
    let trimmed = value.as_ref().trim();
    if PROMOTION_DECISIONS.contains(&trimmed) {
        Ok(trimmed.to_owned())
    } else {
        Err(Denial::InvalidInput)
    }
}

/// Register-asset command. All strings arrive raw and are validated here, at
/// the cell boundary of the domain — never in SQL.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AssetRegister {
    pub public_id: PublicId,
    pub code: RecordCode,
    pub title: String,
    pub description: Option<String>,
    pub asset_kind: String,
    pub license: Option<String>,
    pub access: String,
    pub creators: Vec<String>,
    pub keywords: Vec<String>,
    pub version: Option<String>,
    pub data_standard: Option<String>,
    pub source_refs: Vec<String>,
    pub idempotency_key: IdempotencyKey,
}

impl AssetRegister {
    #[allow(clippy::too_many_arguments)]
    pub fn parse(
        public_id: PublicId,
        code: impl AsRef<str>,
        title: impl AsRef<str>,
        description: Option<String>,
        asset_kind: impl AsRef<str>,
        license: Option<String>,
        access: Option<String>,
        creators: Vec<String>,
        keywords: Vec<String>,
        version: Option<String>,
        data_standard: Option<String>,
        source_refs: Vec<String>,
        idempotency_key: IdempotencyKey,
    ) -> Result<Self, Denial> {
        Ok(Self {
            public_id,
            code: RecordCode::parse(code)?,
            title: parse_name(title, 256)?,
            description: parse_optional_text(description, 1000)?,
            asset_kind: parse_asset_kind(asset_kind)?,
            license: parse_optional_text(license, 64)?,
            access: parse_access(access)?,
            creators: parse_bounded_list(creators, MAX_CREATORS, 128)?,
            keywords: parse_bounded_list(keywords, MAX_KEYWORDS, 64)?,
            version: parse_optional_text(version, 32)?,
            data_standard: parse_optional_text(data_standard, 64)?,
            source_refs: parse_opaque_refs(source_refs)?,
            idempotency_key,
        })
    }
}

/// Register-promotion command: an explicit publishing decision over one
/// in-tenant asset.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PromotionRegister {
    pub public_id: PublicId,
    pub code: RecordCode,
    pub name: String,
    pub asset_ref: PublicId,
    pub decision: String,
    pub notes: Option<String>,
    pub idempotency_key: IdempotencyKey,
}

impl PromotionRegister {
    #[allow(clippy::too_many_arguments)]
    pub fn parse(
        public_id: PublicId,
        code: impl AsRef<str>,
        name: impl AsRef<str>,
        asset_ref: PublicId,
        decision: impl AsRef<str>,
        notes: Option<String>,
        idempotency_key: IdempotencyKey,
    ) -> Result<Self, Denial> {
        Ok(Self {
            public_id,
            code: RecordCode::parse(code)?,
            name: parse_name(name, 256)?,
            asset_ref,
            decision: parse_decision(decision)?,
            notes: parse_optional_text(notes, 1000)?,
            idempotency_key,
        })
    }
}

/// One asset row owned by this cell.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AssetEntry {
    pub public_id: PublicId,
    pub tenant_id: TenantId,
    pub code: RecordCode,
    pub title: String,
    pub description: Option<String>,
    pub asset_kind: String,
    pub license: Option<String>,
    pub access: String,
    pub creators: Vec<String>,
    pub keywords: Vec<String>,
    pub version: Option<String>,
    pub data_standard: Option<String>,
    pub source_refs: Vec<String>,
    pub idempotency_key: IdempotencyKey,
    pub actor_id: String,
    pub schema_version: String,
}

/// One promotion row owned by this cell.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PromotionEntry {
    pub public_id: PublicId,
    pub tenant_id: TenantId,
    pub code: RecordCode,
    pub name: String,
    pub asset_ref: PublicId,
    pub decision: String,
    pub notes: Option<String>,
    pub idempotency_key: IdempotencyKey,
    pub actor_id: String,
    pub schema_version: String,
}

/// Local-first audit row. Audit of other cells' data stays in those cells;
/// this table records only this cell's own registrations, with the entity
/// kind carried in the action string (`research.<kind>.registered`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AuditRow {
    pub tenant_id: TenantId,
    pub actor_id: String,
    pub action: String,
    pub public_id: PublicId,
    pub local_append: bool,
}

/// Write-contract actions owned by this cell, one per entity kind.
pub const ASSET_REGISTERED_ACTION: &str = "research.asset.registered";
pub const PROMOTION_RECORDED_ACTION: &str = "research.promotion.recorded";

/// Text search over code or title prefixes, shared by both list queries.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct RecordFilter {
    pub search: Option<String>,
}

/// Promotion list filter: prefix search plus an exact asset-code filter.
/// The asset filter resolves the asset in-tenant (same cell); promotion
/// records never expand the asset.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct PromotionFilter {
    pub search: Option<String>,
    pub asset_code: Option<String>,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn record_code_rejects_empty_and_unsafe_chars() {
        assert!(RecordCode::parse("FAIR-2024-001").is_ok());
        assert!(RecordCode::parse("A1").is_ok());
        assert!(RecordCode::parse("").is_err());
        assert!(RecordCode::parse("  ").is_err());
        assert!(RecordCode::parse("a/b").is_err());
        assert!(RecordCode::parse("a;b").is_err());
    }

    #[test]
    fn asset_kind_restricted_to_adopted_vocabulary() {
        assert_eq!(parse_asset_kind("dataset").unwrap(), "dataset");
        assert_eq!(parse_asset_kind("ontology").unwrap(), "ontology");
        assert!(parse_asset_kind("Dataset").is_err());
        assert!(parse_asset_kind("spreadsheet").is_err());
        assert!(parse_asset_kind("").is_err());
    }

    #[test]
    fn access_defaults_to_public_and_restricts_values() {
        assert_eq!(parse_access(None).unwrap(), "public");
        assert_eq!(
            parse_access(Some("restricted".into())).unwrap(),
            "restricted"
        );
        assert!(parse_access(Some("embargoed".into())).is_err());
    }

    #[test]
    fn decision_restricted_to_vocabulary() {
        assert_eq!(parse_decision("approve").unwrap(), "approve");
        assert_eq!(parse_decision("reject").unwrap(), "reject");
        assert!(parse_decision("promote").is_err());
        assert!(parse_decision("").is_err());
    }

    #[test]
    fn source_refs_must_be_uuids_and_capped() {
        let good = "01999999-0000-7000-8000-000000000001".to_owned();
        assert_eq!(parse_opaque_refs(vec![good.clone()]).unwrap(), vec![good]);
        assert!(parse_opaque_refs(vec!["not-a-uuid".into()]).is_err());
        let many: Vec<String> = (0..=MAX_SOURCE_REFS)
            .map(|_| "01999999-0000-7000-8000-000000000001".to_owned())
            .collect();
        assert!(parse_opaque_refs(many).is_err());
    }

    #[test]
    fn lists_capped_by_count_and_length() {
        let too_many: Vec<String> = (0..=MAX_KEYWORDS).map(|i| format!("k{i}")).collect();
        assert!(parse_bounded_list(too_many, MAX_KEYWORDS, 64).is_err());
        assert!(parse_bounded_list(vec!["  ".into()], MAX_KEYWORDS, 64).is_err());
    }
}
