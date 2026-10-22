//! Germplasm passport cell — Phase 12a first admission.
//!
//! ## Purpose
//! Own accession identity, the MCPD-aligned passport core, and collection
//! membership refs for one tenant home-shard. Every accepted registration
//! writes one accession row and one local-first audit row, atomically.
//!
//! ## Mental model
//! ```text
//! HTTP / caller
//!    → kernel admit_write
//!    → atomic commit (idempotency + accession + audit)
//! ```
//!
//! ## Responsibilities
//! Accession command validation, idempotent register, tenant-scoped reads.
//! Pedigree links are stored as opaque refs and never resolved here.
//!
//! ## Non-responsibilities
//! Seed lots, inventory, legal title, observations, pedigree resolution,
//! GRIN/external registry sync, HTTP, broker transport, and event
//! publication. Those belong in other cells or later slices.
//!
//! ## Invariants
//! - The accession number is the curator-assigned identity; it is unique per
//!   tenant and enforced by the database, not by caller habit.
//! - Replay of an identical key returns the existing accession and adds no
//!   audit row.
//! - A reused key with a different payload is `IdempotencyConflict`.
//! - A reused accession number with a different payload is `InvalidInput`
//!   (identity collision, never a silent overwrite).
//! - The cell does not write unless the kernel gate admits the request.
//! - The store resolves idempotency and writes accession + audit in one
//!   transaction; `MemoryStore` mirrors that atomic shape only for isolated
//!   tests.

use std::fmt;
use std::str::FromStr;

use bij_kernel::{Denial, IdempotencyKey, TenantId};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

pub const GERMPLASM_CAPABILITY: &str = "germplasm.passport.accession";
pub const GERMPLASM_WRITE_PERMISSION: &str = "germplasm.accessions.write";
pub const GERMPLASM_READ_PERMISSION: &str = "germplasm.accessions.read";

/// Cell-owned write contract version. Bumped only by an accepted decision
/// with a migration; readers must not assume it.
pub const ACCESSION_SCHEMA: &str = "germplasm-accession-1";

/// Bound for opaque pedigree refs per accession. Refs are links, not data;
/// the cap keeps the payload bounded at the boundary.
pub const MAX_PEDIGREE_REFS: usize = 16;

/// Curator-assigned accession identity (MCPD ACCENUMB). Unique per tenant.
/// Bounded charset so the value is safe in URLs, logs, and BrAPI adapters.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct AccessionNumber(String);

impl AccessionNumber {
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

impl fmt::Display for AccessionNumber {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.0.fmt(f)
    }
}

/// Cell-issued public identity. UUIDv7 only, like the seedlot cell: same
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

fn parse_optional_name(
    value: Option<String>,
    field: &str,
    max_len: usize,
) -> Result<Option<String>, Denial> {
    match value {
        None => Ok(None),
        Some(raw) => {
            let trimmed = raw.trim();
            if trimmed.is_empty() || trimmed.len() > max_len {
                return Err(Denial::InvalidInput);
            }
            let _ = field;
            Ok(Some(trimmed.to_owned()))
        }
    }
}

fn parse_taxon(value: impl AsRef<str>) -> Result<String, Denial> {
    let trimmed = value.as_ref().trim();
    if trimmed.is_empty() || trimmed.len() > 128 {
        return Err(Denial::InvalidInput);
    }
    let has_letter = trimmed.bytes().any(|byte| byte.is_ascii_alphabetic());
    let valid_chars = trimmed
        .bytes()
        .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b' ' | b'-' | b'.' | b'\''));
    if has_letter && valid_chars {
        Ok(trimmed.to_owned())
    } else {
        Err(Denial::InvalidInput)
    }
}

/// MCPD ORIGCTY: ISO 3166-1 alpha-3 country code.
fn parse_origin_country(value: impl AsRef<str>) -> Result<String, Denial> {
    let trimmed = value.as_ref().trim();
    if trimmed.len() == 3 && trimmed.bytes().all(|byte| byte.is_ascii_uppercase()) {
        Ok(trimmed.to_owned())
    } else {
        Err(Denial::InvalidInput)
    }
}

/// MCPD ACQDATE: `YYYYMMDD` with month/day sanity bounds.
fn parse_acquisition_date(value: impl AsRef<str>) -> Result<String, Denial> {
    let trimmed = value.as_ref().trim();
    let digits: Vec<u8> = trimmed.bytes().collect();
    if digits.len() != 8 || !digits.iter().all(|byte| byte.is_ascii_digit()) {
        return Err(Denial::InvalidInput);
    }
    let month: u32 = trimmed[4..6].parse().map_err(|_| Denial::InvalidInput)?;
    let day: u32 = trimmed[6..8].parse().map_err(|_| Denial::InvalidInput)?;
    if (1..=12).contains(&month) && (1..=31).contains(&day) {
        Ok(trimmed.to_owned())
    } else {
        Err(Denial::InvalidInput)
    }
}

/// MCPD SAMPSTAT biological-status codes accepted in this slice.
pub const BIOLOGICAL_STATUSES: &[&str] = &[
    "100", "110", "200", "300", "400", "410", "411", "412", "413", "414", "415", "420", "421",
    "422", "423", "424", "500", "600", "999",
];

/// MCPD STORAGE germplasm-storage codes accepted in this slice.
pub const STORAGE_TYPES: &[&str] = &[
    "10", "11", "12", "13", "14", "15", "20", "30", "40", "50", "60", "80", "90", "99",
];

fn parse_code(value: impl AsRef<str>, allowed: &[&str]) -> Result<String, Denial> {
    let trimmed = value.as_ref().trim();
    if allowed.contains(&trimmed) {
        Ok(trimmed.to_owned())
    } else {
        Err(Denial::InvalidInput)
    }
}

/// Register-accession command. Optional fields arrive as raw strings and are
/// validated here, at the cell boundary of the domain — never in SQL.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GermplasmRegister {
    pub public_id: PublicId,
    pub accession_number: AccessionNumber,
    pub accession_name: Option<String>,
    pub genus: String,
    pub species: String,
    pub subtaxa: Option<String>,
    pub institute_code: Option<String>,
    pub origin_country: Option<String>,
    pub acquisition_date: Option<String>,
    pub biological_status: Option<String>,
    pub storage_type: Option<String>,
    pub pedigree_refs: Vec<String>,
    pub idempotency_key: IdempotencyKey,
}

impl GermplasmRegister {
    #[allow(clippy::too_many_arguments)]
    pub fn parse(
        public_id: PublicId,
        accession_number: impl AsRef<str>,
        accession_name: Option<String>,
        genus: impl AsRef<str>,
        species: impl AsRef<str>,
        subtaxa: Option<String>,
        institute_code: Option<String>,
        origin_country: Option<String>,
        acquisition_date: Option<String>,
        biological_status: Option<String>,
        storage_type: Option<String>,
        pedigree_refs: Vec<String>,
        idempotency_key: IdempotencyKey,
    ) -> Result<Self, Denial> {
        let refs: Vec<String> = pedigree_refs
            .into_iter()
            .map(|raw| {
                let trimmed = raw.trim();
                if trimmed.is_empty() || trimmed.len() > 128 {
                    return Err(Denial::InvalidInput);
                }
                Ok(trimmed.to_owned())
            })
            .collect::<Result<_, Denial>>()?;
        if refs.len() > MAX_PEDIGREE_REFS {
            return Err(Denial::InvalidInput);
        }
        Ok(Self {
            public_id,
            accession_number: AccessionNumber::parse(accession_number)?,
            accession_name: parse_optional_name(accession_name, "accession_name", 256)?,
            genus: parse_taxon(genus)?,
            species: parse_taxon(species)?,
            subtaxa: match subtaxa {
                None => None,
                Some(raw) => Some(parse_taxon(raw)?),
            },
            institute_code: parse_optional_name(institute_code, "institute_code", 32)?,
            origin_country: match origin_country {
                None => None,
                Some(raw) => Some(parse_origin_country(raw)?),
            },
            acquisition_date: match acquisition_date {
                None => None,
                Some(raw) => Some(parse_acquisition_date(raw)?),
            },
            biological_status: match biological_status {
                None => None,
                Some(raw) => Some(parse_code(raw, BIOLOGICAL_STATUSES)?),
            },
            storage_type: match storage_type {
                None => None,
                Some(raw) => Some(parse_code(raw, STORAGE_TYPES)?),
            },
            pedigree_refs: refs,
            idempotency_key,
        })
    }
}

/// One accession row owned by this cell.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AccessionEntry {
    pub public_id: PublicId,
    pub tenant_id: TenantId,
    pub accession_number: AccessionNumber,
    pub accession_name: Option<String>,
    pub genus: String,
    pub species: String,
    pub subtaxa: Option<String>,
    pub institute_code: Option<String>,
    pub origin_country: Option<String>,
    pub acquisition_date: Option<String>,
    pub biological_status: Option<String>,
    pub storage_type: Option<String>,
    pub pedigree_refs: Vec<String>,
    pub idempotency_key: IdempotencyKey,
    pub actor_id: String,
    pub schema_version: String,
}

/// Local-first audit row. Audit of other cells' data stays in those cells;
/// this table records only this cell's own registrations.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AuditRow {
    pub tenant_id: TenantId,
    pub actor_id: String,
    pub action: String,
    pub public_id: PublicId,
    pub local_append: bool,
}

/// Write contract owned by this cell.
pub const ACCESSION_REGISTERED_ACTION: &str = "germplasm.accession.registered";

/// Text search + taxonomy filter for paginated reads. `search` matches the
/// accession number or name as a case-insensitive literal substring (LIKE
/// metacharacters in input are escaped, so the match is always literal;
/// both sides are Unicode-lowercased before comparison); taxonomy and origin
/// filters are exact.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct AccessionFilter {
    pub search: Option<String>,
    pub genus: Option<String>,
    pub species: Option<String>,
    pub origin_country: Option<String>,
}

/// Tenant-scoped value lists backing discovery filter controls. Each list is
/// sorted in byte/codepoint order with no duplicates.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct FilterValues {
    pub genus: Vec<String>,
    pub species: Vec<String>,
    pub origins: Vec<String>,
    pub institutes: Vec<String>,
}

impl FromStr for AccessionNumber {
    type Err = Denial;

    fn from_str(value: &str) -> Result<Self, Self::Err> {
        Self::parse(value)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn accession_number_rejects_empty_and_unsafe_chars() {
        assert!(AccessionNumber::parse("ICRISAT-12345").is_ok());
        assert!(AccessionNumber::parse("IR64").is_ok());
        assert!(AccessionNumber::parse("").is_err());
        assert!(AccessionNumber::parse("  ").is_err());
        assert!(AccessionNumber::parse("a/b").is_err());
        assert!(AccessionNumber::parse("a;b").is_err());
    }

    #[test]
    fn taxon_requires_a_letter_and_bounded_charset() {
        assert_eq!(parse_taxon("Oryza").unwrap(), "Oryza");
        assert_eq!(
            parse_taxon("Triticum aestivum").unwrap(),
            "Triticum aestivum"
        );
        assert!(parse_taxon("").is_err());
        assert!(parse_taxon("123").is_err());
        assert!(parse_taxon("Oryza; drop").is_err());
    }

    #[test]
    fn origin_country_is_iso3_uppercase() {
        assert_eq!(parse_origin_country("IND").unwrap(), "IND");
        assert!(parse_origin_country("IN").is_err());
        assert!(parse_origin_country("ind").is_err());
        assert!(parse_origin_country("INDD").is_err());
    }

    #[test]
    fn acquisition_date_is_yyyymmdd_with_sane_month_day() {
        assert_eq!(parse_acquisition_date("20240115").unwrap(), "20240115");
        assert!(parse_acquisition_date("2024-01-15").is_err());
        assert!(parse_acquisition_date("20241301").is_err());
        assert!(parse_acquisition_date("20240000").is_err());
    }

    #[test]
    fn codes_restricted_to_mcpd_sets() {
        assert_eq!(parse_code("100", BIOLOGICAL_STATUSES).unwrap(), "100");
        assert!(parse_code("101", BIOLOGICAL_STATUSES).is_err());
        assert_eq!(parse_code("10", STORAGE_TYPES).unwrap(), "10");
        assert!(parse_code("16", STORAGE_TYPES).is_err());
    }

    #[test]
    fn pedigree_refs_capped_and_trimmed() {
        let refs: Vec<String> = (0..=MAX_PEDIGREE_REFS).map(|i| format!("P{i}")).collect();
        assert!(
            GermplasmRegister::parse(
                PublicId::new_uuid7(),
                "A-1",
                None,
                "Oryza",
                "sativa",
                None,
                None,
                None,
                None,
                None,
                None,
                refs,
                IdempotencyKey::parse("register-types-01").unwrap(),
            )
            .is_err()
        );
    }
}
