//! Shared contract crate: DTOs and store traits for all capabilities.
//!
//! Owner: BijMantra contributors.
//!
//! `#![warn(missing_docs)]` is enabled; all public items carry at least a
//! short documentation comment (BRE-001 §16).

#![warn(missing_docs)]
use serde::{Deserialize, Serialize};
use thiserror::Error;
use uuid::Uuid;

/// Accessions CSV import receipts and identity.
pub mod accession_import;
/// Shared BrAPI response conventions.
pub mod brapi;
/// Germplasm passport input and read contracts.
pub mod passport;

#[derive(Debug, Clone, Serialize, Deserialize, ts_rs::TS, utoipa::ToSchema)]
#[ts(export)]
/// Accession.
pub struct Accession {
    /// id.
    pub id: Uuid,
    /// tenant_id.
    pub tenant_id: Uuid,
    /// number.
    pub number: String,
    /// name.
    pub name: Option<String>,
    /// lifecycle_status: "active" or "retired".
    pub lifecycle_status: String,
    /// retired_at.
    pub retired_at: Option<String>,
    /// retired_by.
    pub retired_by: Option<Uuid>,
    /// retirement_reason.
    pub retirement_reason: Option<String>,
    /// retirement_note.
    pub retirement_note: Option<String>,
    /// superseded_by_accession_id.
    pub superseded_by_accession_id: Option<Uuid>,
}

#[derive(Debug, Clone, Serialize, Deserialize, ts_rs::TS, utoipa::ToSchema)]
#[ts(export)]
/// AccessionLifecycleEvent.
pub struct AccessionLifecycleEvent {
    /// id.
    pub id: Uuid,
    /// tenant_id.
    pub tenant_id: Uuid,
    /// accession_id.
    pub accession_id: Uuid,
    /// event_type: "retired" or "restored".
    pub event_type: String,
    /// reason.
    pub reason: Option<String>,
    /// note.
    pub note: Option<String>,
    /// actor_id.
    pub actor_id: Option<Uuid>,
    /// occurred_at.
    pub occurred_at: String,
}

#[derive(Debug, Deserialize, ts_rs::TS, utoipa::ToSchema)]
#[ts(export)]
/// RegisterAccession.
pub struct RegisterAccession {
    /// number.
    pub number: String,
    /// name.
    pub name: Option<String>,
}

#[derive(Debug, Error)]
/// ContractError.
pub enum ContractError {
    #[error("not found")]
    /// NotFound.
    NotFound,
    #[error("conflict: {0}")]
    /// item.
    Conflict(String),
    #[error("invalid input: {0}")]
    /// item.
    Invalid(String),
    #[error("internal: {0}")]
    /// item.
    Internal(String),
}

/// Result.
pub type Result<T> = std::result::Result<T, ContractError>;

// --- Shared response envelope (protocol discipline) ---
#[derive(Debug, Clone, Serialize, Deserialize, ts_rs::TS, utoipa::ToSchema)]
#[ts(export)]
/// Pagination.
pub struct Pagination {
    /// total.
    pub total: usize,
    /// limit.
    pub limit: usize,
    /// offset.
    pub offset: usize,
    /// next_cursor.
    pub next_cursor: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, ts_rs::TS, utoipa::ToSchema)]
#[ts(export)]
/// ApiResponse.
pub struct ApiResponse<T> {
    /// data.
    pub data: T,
    /// pagination.
    pub pagination: Option<Pagination>,
}

use async_trait::async_trait;

#[async_trait]
#[allow(missing_docs)]
/// GermplasmStore.
pub trait GermplasmStore: Send + Sync {
    /// register.
    async fn register(&self, tenant_id: Uuid, input: RegisterAccession) -> Result<Accession>;
    /// Create all accessions in one atomic operation, rejecting duplicate numbers within a tenant.
    async fn register_batch(
        &self,
        tenant_id: Uuid,
        inputs: Vec<RegisterAccession>,
    ) -> Result<Vec<Accession>>;
    /// Import an accession CSV batch and record its receipt in the same transaction.
    async fn import_accession_csv(
        &self,
        tenant_id: Uuid,
        actor: accession_import::AccessionImportActor,
        rows: Vec<RegisterAccession>,
        attempt: Option<accession_import::AccessionImportAttempt>,
    ) -> Result<accession_import::AccessionImportReceipt>;
    /// Atomically attach passport data to new or existing accession records.
    async fn import_passports(
        &self,
        tenant_id: Uuid,
        mode: passport::PassportImportMode,
        actor: passport::PassportActor,
        rows: Vec<passport::PassportInput>,
        attempt: Option<passport::PassportImportAttempt>,
    ) -> Result<passport::PassportReceipt>;
    /// Validate a proposed passport import and resolve enrichment targets without committing it.
    async fn preview_passport_import(
        &self,
        tenant_id: Uuid,
        mode: passport::PassportImportMode,
        actor: passport::PassportActor,
        rows: Vec<passport::PassportInput>,
    ) -> Result<passport::PassportPreview>;
    /// Read a tenant-scoped page of passport-complete records and its total.
    async fn passport_page(
        &self,
        tenant_id: Uuid,
        filter: passport::PassportFilter,
        limit: usize,
        offset: usize,
    ) -> Result<(usize, Vec<passport::PassportAccession>)> {
        let page = self
            .read_passport_page(tenant_id, filter, limit, offset, None)
            .await?;
        Ok((page.total, page.rows))
    }
    /// Read a page and, when requested, record what an authenticated reader was served.
    async fn read_passport_page(
        &self,
        tenant_id: Uuid,
        filter: passport::PassportFilter,
        limit: usize,
        offset: usize,
        audit: Option<passport::PassportReadAudit>,
    ) -> Result<passport::PassportReadPage>;
    /// Prepare a re-importable passport CSV. Attribute the export when an actor is supplied.
    async fn export_passports(
        &self,
        tenant_id: Uuid,
        filter: passport::PassportFilter,
        actor: Option<passport::PassportActor>,
    ) -> Result<passport::PassportExport>;
    /// Return a page and total for a literal search, optionally restricted to a passport import batch.
    async fn search_accessions(
        &self,
        tenant_id: Uuid,
        search: &str,
        import_batch_id: Option<Uuid>,
        limit: usize,
        offset: usize,
    ) -> Result<(Vec<Accession>, usize)>;
    /// get.
    async fn get(&self, tenant_id: Uuid, id: Uuid) -> Result<Accession>;
    /// list.
    async fn list(&self) -> Result<Vec<Accession>>;
    async fn list_by_tenant(&self, tenant_id: Uuid) -> Result<Vec<Accession>> {
        Ok(self
            .list()
            .await?
            .into_iter()
            .filter(|a| a.tenant_id == tenant_id)
            .collect())
    }
    /// list_paginated.
    async fn list_paginated(
        &self,
        tenant_id: Uuid,
        limit: usize,
        offset: usize,
    ) -> Result<Vec<Accession>>;
    /// count.
    async fn count(&self, tenant_id: Uuid) -> Result<usize>;
    /// retire an accession (lifecycle transition).
    async fn retire_accession(
        &self,
        tenant_id: Uuid,
        id: Uuid,
        reason: Option<String>,
        note: Option<String>,
        superseded_by: Option<Uuid>,
        actor_id: Option<Uuid>,
    ) -> Result<Accession>;
    /// restore a retired accession.
    async fn restore_accession(
        &self,
        tenant_id: Uuid,
        id: Uuid,
        reason: Option<String>,
        actor_id: Option<Uuid>,
    ) -> Result<Accession>;
    /// list lifecycle events for an accession.
    async fn list_lifecycle_events(
        &self,
        tenant_id: Uuid,
        accession_id: Uuid,
    ) -> Result<Vec<AccessionLifecycleEvent>>;
}

// --- Germplasm: Collection ---
#[derive(Debug, Clone, Serialize, Deserialize, ts_rs::TS, utoipa::ToSchema)]
#[ts(export)]
/// GermplasmCollection.
pub struct GermplasmCollection {
    /// id.
    pub id: Uuid,
    /// tenant_id.
    pub tenant_id: Uuid,
    /// collection_code.
    pub collection_code: String,
    /// name.
    pub name: String,
    /// description.
    pub description: Option<String>,
    /// status: active or archived.
    pub status: String,
}
#[derive(Debug, Deserialize, ts_rs::TS, utoipa::ToSchema)]
#[ts(export)]
/// RegisterGermplasmCollection.
pub struct RegisterGermplasmCollection {
    /// collection_code.
    pub collection_code: String,
    /// name.
    pub name: String,
    /// description.
    pub description: Option<String>,
}
#[async_trait]
/// GermplasmCollectionStore.
pub trait GermplasmCollectionStore: Send + Sync {
    /// register.
    async fn register(
        &self,
        tenant_id: Uuid,
        input: RegisterGermplasmCollection,
    ) -> Result<GermplasmCollection>;
    /// get.
    async fn get(&self, tenant_id: Uuid, id: Uuid) -> Result<GermplasmCollection>;
    /// list.
    async fn list(&self) -> Result<Vec<GermplasmCollection>>;
    /// list_by_tenant.
    async fn list_by_tenant(&self, tenant_id: Uuid) -> Result<Vec<GermplasmCollection>>;
    /// list_paginated.
    async fn list_paginated(
        &self,
        tenant_id: Uuid,
        limit: usize,
        offset: usize,
    ) -> Result<Vec<GermplasmCollection>>;
    /// count.
    async fn count(&self, tenant_id: Uuid) -> Result<usize>;
    /// archive.
    async fn archive(&self, tenant_id: Uuid, id: Uuid) -> Result<GermplasmCollection>;
    /// restore.
    async fn restore(&self, tenant_id: Uuid, id: Uuid) -> Result<GermplasmCollection>;
    /// add member.
    async fn add_member(
        &self,
        tenant_id: Uuid,
        collection_id: Uuid,
        accession_id: Uuid,
    ) -> Result<()>;
    /// remove member.
    async fn remove_member(
        &self,
        tenant_id: Uuid,
        collection_id: Uuid,
        accession_id: Uuid,
    ) -> Result<()>;
    /// list members.
    async fn list_members(&self, tenant_id: Uuid, collection_id: Uuid) -> Result<Vec<Uuid>>;
}

// --- Germplasm: SeedLot ---

#[derive(Debug, Clone, Serialize, Deserialize, ts_rs::TS, utoipa::ToSchema)]
#[ts(export)]
/// SeedLot.
pub struct SeedLot {
    /// id.
    pub id: Uuid,
    /// tenant_id.
    pub tenant_id: Uuid,
    /// lot_number.
    pub lot_number: String,
    /// accession_id.
    pub accession_id: Option<Uuid>,
    /// quantity.
    pub quantity: i64,
}
#[derive(Debug, Deserialize, ts_rs::TS, utoipa::ToSchema)]
#[ts(export)]
/// RegisterSeedLot.
pub struct RegisterSeedLot {
    /// lot_number.
    pub lot_number: String,
    /// accession_id.
    pub accession_id: Option<Uuid>,
    /// quantity.
    pub quantity: i64,
}
#[async_trait]
/// SeedLotStore.
pub trait SeedLotStore: Send + Sync {
    /// register.
    async fn register(&self, tenant_id: Uuid, input: RegisterSeedLot) -> Result<SeedLot>;
    /// get.
    async fn get(&self, tenant_id: Uuid, id: Uuid) -> Result<SeedLot>;
    /// list.
    async fn list(&self) -> Result<Vec<SeedLot>>;
    /// list_by_tenant.
    async fn list_by_tenant(&self, tenant_id: Uuid) -> Result<Vec<SeedLot>> {
        Ok(self
            .list()
            .await?
            .into_iter()
            .filter(|s| s.tenant_id == tenant_id)
            .collect())
    }
    /// list_paginated.
    async fn list_paginated(
        &self,
        tenant_id: Uuid,
        limit: usize,
        offset: usize,
    ) -> Result<Vec<SeedLot>>;
    /// count.
    async fn count(&self, tenant_id: Uuid) -> Result<usize>;
}

/// Authoritative stock for a lot with an opening stocktake.
pub struct VerifiedSeedLotBalance {
    /// Exact nonnegative quantity as decimal text.
    pub quantity: String,
    /// Canonical unit, either `seed` or `g`.
    pub unit: String,
}

/// Correlates a stock read with its Seed Bank audit receipt.
pub const SEED_LOT_READ_RECEIPT_HEADER: &str = "x-seed-lot-read-id";

/// Seed Bank and BrAPI surfaces that serve stock data from the ledger.
pub enum SeedLotReadSurface {
    /// Native balance and movement history.
    NativeHistory,
    /// BrAPI organization-wide transfer listing.
    BrApiTransactions,
    /// BrAPI transfers for a given lot.
    BrApiLotTransactions,
    /// Verified stock projection in a BrAPI lot listing.
    BrApiStockList,
    /// Verified stock projection in BrAPI lot detail.
    BrApiStockDetail,
}

/// Reader attribution from the request's authenticated identity.
pub struct SeedLotReadAudit<'a> {
    /// Identity issuer.
    pub issuer: &'a str,
    /// Identity subject.
    pub subject: &'a str,
    /// Surface serving the ledger data.
    pub surface: SeedLotReadSurface,
}

/// Verified stock and the receipt for the served lot data, when recorded.
#[derive(Default)]
pub struct VerifiedSeedLotBalances {
    /// Verified amounts by lot UUID.
    pub balances: std::collections::HashMap<Uuid, VerifiedSeedLotBalance>,
    /// Identifier of the optional read receipt.
    pub receipt_id: Option<Uuid>,
}

/// Read the Seed Bank ledger totals for a bounded page of lot identities.
#[async_trait]
pub trait SeedLotBalanceReader: Send + Sync {
    /// Return tenant-scoped totals for the supplied lots that have opened.
    async fn verified_balances(
        &self,
        tenant: Uuid,
        lots: &[Uuid],
        audit: Option<SeedLotReadAudit<'_>>,
    ) -> Result<VerifiedSeedLotBalances>;
}

#[derive(Debug, Clone, Serialize, Deserialize, ts_rs::TS, utoipa::ToSchema)]
#[ts(export)]
/// Program.
pub struct Program {
    /// id.
    pub id: Uuid,
    /// name.
    pub name: String,
    /// crop.
    pub crop: Option<String>,
    /// Short program code.
    pub abbreviation: Option<String>,
    /// Breeding objectives.
    pub objective: Option<String>,
}

#[derive(Debug, Default, Deserialize, ts_rs::TS, utoipa::ToSchema)]
#[ts(export)]
/// RegisterProgram.
pub struct RegisterProgram {
    /// name.
    pub name: String,
    /// crop.
    pub crop: Option<String>,
    /// Short program code.
    pub abbreviation: Option<String>,
    /// Breeding objectives.
    pub objective: Option<String>,
}

#[async_trait]
/// ProgramStore.
pub trait ProgramStore: Send + Sync {
    /// register.
    async fn register(&self, tenant_id: Uuid, input: RegisterProgram) -> Result<Program>;
    /// Update program form fields while preserving its crop.
    async fn update(&self, tenant_id: Uuid, id: Uuid, input: RegisterProgram) -> Result<Program>;
    /// get.
    async fn get(&self, tenant_id: Uuid, id: Uuid) -> Result<Program>;
    /// list.
    async fn list(&self, tenant_id: Uuid) -> Result<Vec<Program>>;
    /// list_paginated.
    async fn list_paginated(
        &self,
        tenant_id: Uuid,
        limit: usize,
        offset: usize,
    ) -> Result<Vec<Program>>;
    /// count.
    async fn count(&self, tenant_id: Uuid) -> Result<usize>;
}

// --- Phenotyping: Trait ---
#[derive(Debug, Clone, Serialize, Deserialize, ts_rs::TS, utoipa::ToSchema)]
#[ts(export)]
/// Trait.
pub struct Trait {
    /// id.
    pub id: Uuid,
    /// name.
    pub name: String,
    /// description.
    pub description: Option<String>,
}
#[derive(Debug, Deserialize, ts_rs::TS, utoipa::ToSchema)]
#[ts(export)]
/// RegisterTrait.
pub struct RegisterTrait {
    /// name.
    pub name: String,
    /// description.
    pub description: Option<String>,
}
#[async_trait]
/// TraitStore.
pub trait TraitStore: Send + Sync {
    /// register.
    async fn register(&self, input: RegisterTrait) -> Result<Trait>;
    /// get.
    async fn get(&self, id: Uuid) -> Result<Trait>;
    /// list.
    async fn list(&self) -> Result<Vec<Trait>>;
    /// list_paginated.
    async fn list_paginated(&self, limit: usize, offset: usize) -> Result<Vec<Trait>>;
    /// count.
    async fn count(&self) -> Result<usize>;
}

// --- Genotyping: Sample ---
#[derive(Debug, Clone, Serialize, Deserialize, ts_rs::TS, utoipa::ToSchema)]
#[ts(export)]
/// Sample.
pub struct Sample {
    /// id.
    pub id: Uuid,
    /// tenant_id.
    pub tenant_id: Uuid,
    /// name.
    pub name: String,
    /// germplasm_id.
    pub germplasm_id: Option<Uuid>,
}
#[derive(Debug, Deserialize, ts_rs::TS, utoipa::ToSchema)]
#[ts(export)]
/// RegisterSample.
pub struct RegisterSample {
    /// name.
    pub name: String,
    /// germplasm_id.
    pub germplasm_id: Option<Uuid>,
}
#[async_trait]
/// SampleStore.
pub trait SampleStore: Send + Sync {
    /// register.
    async fn register(&self, tenant_id: Uuid, input: RegisterSample) -> Result<Sample>;
    /// get.
    async fn get(&self, tenant_id: Uuid, id: Uuid) -> Result<Sample>;
    /// list.
    async fn list(&self) -> Result<Vec<Sample>>;
    /// list_by_tenant.
    async fn list_by_tenant(&self, tenant_id: Uuid) -> Result<Vec<Sample>>;
    /// list_paginated.
    async fn list_paginated(
        &self,
        tenant_id: Uuid,
        limit: usize,
        offset: usize,
    ) -> Result<Vec<Sample>>;
    /// count.
    async fn count(&self, tenant_id: Uuid) -> Result<usize>;
}

// --- GenX: Job ---
#[derive(Debug, Clone, Serialize, Deserialize, ts_rs::TS, utoipa::ToSchema)]
#[ts(export)]
/// Job.
pub struct Job {
    /// id.
    pub id: Uuid,
    /// name.
    pub name: String,
    /// status.
    pub status: String,
}
#[derive(Debug, Deserialize, ts_rs::TS, utoipa::ToSchema)]
#[ts(export)]
/// RegisterJob.
pub struct RegisterJob {
    /// name.
    pub name: String,
}
#[async_trait]
/// JobStore.
pub trait JobStore: Send + Sync {
    /// register.
    async fn register(&self, input: RegisterJob) -> Result<Job>;
    /// get.
    async fn get(&self, id: Uuid) -> Result<Job>;
    /// list.
    async fn list(&self) -> Result<Vec<Job>>;
    /// update_status.
    async fn update_status(&self, id: Uuid, status: String) -> Result<Job>;
}

// --- REEVU: Chat ---
#[derive(Debug, Clone, Serialize, Deserialize, ts_rs::TS, utoipa::ToSchema)]
#[ts(export)]
/// ChatRequest.
pub struct ChatRequest {
    /// message.
    pub message: String,
    #[serde(default)]
    /// detail_level.
    pub detail_level: Option<String>,
    #[serde(default)]
    /// conversation_id.
    pub conversation_id: Option<uuid::Uuid>,
}
#[derive(Debug, Clone, Serialize, Deserialize, ts_rs::TS, utoipa::ToSchema)]
#[ts(export)]
/// ChatResponse.
pub struct ChatResponse {
    /// answer.
    pub answer: String,
    /// provider.
    pub provider: String,
}

// --- Breeding: Cross ---
#[derive(Debug, Clone, Serialize, Deserialize, ts_rs::TS, utoipa::ToSchema)]
#[ts(export)]
/// Cross.
pub struct Cross {
    /// id.
    pub id: Uuid,
    /// female.
    pub female: String,
    /// male.
    pub male: String,
    #[serde(default)]
    /// cross_date.
    pub cross_date: Option<String>,
    #[serde(default)]
    /// notes.
    pub notes: Option<String>,
    #[serde(default = "default_cross_status")]
    /// status.
    pub status: String,
}

fn default_cross_status() -> String {
    "planned".to_string()
}
#[derive(Debug, Deserialize, ts_rs::TS, utoipa::ToSchema)]
#[ts(export)]
/// RegisterCross.
pub struct RegisterCross {
    /// female.
    pub female: String,
    /// male.
    pub male: String,
    #[serde(default)]
    /// cross_date.
    pub cross_date: Option<String>,
    #[serde(default)]
    /// notes.
    pub notes: Option<String>,
    #[serde(default = "default_cross_status")]
    /// status.
    pub status: String,
}
#[async_trait]
/// CrossStore.
pub trait CrossStore: Send + Sync {
    /// register.
    async fn register(&self, input: RegisterCross) -> Result<Cross>;
    /// get.
    async fn get(&self, id: Uuid) -> Result<Cross>;
    /// list.
    async fn list(&self) -> Result<Vec<Cross>>;
    /// list_paginated.
    async fn list_paginated(&self, limit: usize, offset: usize) -> Result<Vec<Cross>>;
    /// count.
    async fn count(&self) -> Result<usize>;
    /// update.
    async fn update(&self, id: Uuid, input: RegisterCross) -> Result<Cross>;
    /// delete.
    async fn delete(&self, id: Uuid) -> Result<()>;
}

// --- Genomics: Variant ---
#[derive(Debug, Clone, Serialize, Deserialize, ts_rs::TS, utoipa::ToSchema)]
#[ts(export)]
/// Variant.
pub struct Variant {
    /// id.
    pub id: Uuid,
    /// name.
    pub name: String,
    /// chromosome.
    pub chromosome: Option<String>,
}
#[derive(Debug, Deserialize, ts_rs::TS, utoipa::ToSchema)]
#[ts(export)]
/// RegisterVariant.
pub struct RegisterVariant {
    /// name.
    pub name: String,
    /// chromosome.
    pub chromosome: Option<String>,
}
#[async_trait]
/// VariantStore.
pub trait VariantStore: Send + Sync {
    /// register.
    async fn register(&self, input: RegisterVariant) -> Result<Variant>;
    /// get.
    async fn get(&self, id: Uuid) -> Result<Variant>;
    /// list.
    async fn list(&self) -> Result<Vec<Variant>>;
}

// --- Phenotyping: Method ---
#[derive(Debug, Clone, Serialize, Deserialize, ts_rs::TS, utoipa::ToSchema)]
#[ts(export)]
/// Method.
pub struct Method {
    /// id.
    pub id: Uuid,
    /// name.
    pub name: String,
    /// description.
    pub description: Option<String>,
}
#[derive(Debug, Deserialize, ts_rs::TS, utoipa::ToSchema)]
#[ts(export)]
/// RegisterMethod.
pub struct RegisterMethod {
    /// name.
    pub name: String,
    /// description.
    pub description: Option<String>,
}
#[async_trait]
/// MethodStore.
pub trait MethodStore: Send + Sync {
    /// register.
    async fn register(&self, input: RegisterMethod) -> Result<Method>;
    /// get.
    async fn get(&self, id: Uuid) -> Result<Method>;
    /// list.
    async fn list(&self) -> Result<Vec<Method>>;
    /// list_paginated.
    async fn list_paginated(&self, limit: usize, offset: usize) -> Result<Vec<Method>>;
    /// count.
    async fn count(&self) -> Result<usize>;
}

// --- Phenotyping: Variable (ObservationVariable) ---
#[derive(Debug, Clone, Serialize, Deserialize, ts_rs::TS, utoipa::ToSchema)]
#[ts(export)]
/// Variable.
pub struct Variable {
    /// id.
    pub id: Uuid,
    /// name.
    pub name: String,
    /// trait_id.
    pub trait_id: Option<Uuid>,
}
#[derive(Debug, Deserialize, ts_rs::TS, utoipa::ToSchema)]
#[ts(export)]
/// RegisterVariable.
pub struct RegisterVariable {
    /// name.
    pub name: String,
    /// trait_id.
    pub trait_id: Option<Uuid>,
}
#[async_trait]
/// VariableStore.
pub trait VariableStore: Send + Sync {
    /// register.
    async fn register(&self, input: RegisterVariable) -> Result<Variable>;
    /// get.
    async fn get(&self, id: Uuid) -> Result<Variable>;
    /// list.
    async fn list(&self) -> Result<Vec<Variable>>;
    /// list_paginated.
    async fn list_paginated(&self, limit: usize, offset: usize) -> Result<Vec<Variable>>;
    /// count.
    async fn count(&self) -> Result<usize>;
}

// --- Genotyping: VariantSet ---
#[derive(Debug, Clone, Serialize, Deserialize, ts_rs::TS, utoipa::ToSchema)]
#[ts(export)]
/// VariantSet.
pub struct VariantSet {
    /// id.
    pub id: Uuid,
    /// tenant_id.
    pub tenant_id: Uuid,
    /// name.
    pub name: String,
    /// reference_set_id.
    pub reference_set_id: Option<Uuid>,
}
#[derive(Debug, Deserialize, ts_rs::TS, utoipa::ToSchema)]
#[ts(export)]
/// RegisterVariantSet.
pub struct RegisterVariantSet {
    /// name.
    pub name: String,
    /// reference_set_id.
    pub reference_set_id: Option<Uuid>,
}
#[async_trait]
/// VariantSetStore.
pub trait VariantSetStore: Send + Sync {
    /// register.
    async fn register(&self, tenant_id: Uuid, input: RegisterVariantSet) -> Result<VariantSet>;
    /// get.
    async fn get(&self, tenant_id: Uuid, id: Uuid) -> Result<VariantSet>;
    /// list.
    async fn list(&self) -> Result<Vec<VariantSet>>;
    /// list_by_tenant.
    async fn list_by_tenant(&self, tenant_id: Uuid) -> Result<Vec<VariantSet>>;
    /// list_paginated.
    async fn list_paginated(
        &self,
        tenant_id: Uuid,
        limit: usize,
        offset: usize,
    ) -> Result<Vec<VariantSet>>;
    /// count.
    async fn count(&self, tenant_id: Uuid) -> Result<usize>;
}

// --- Genotyping: CallSet ---
#[derive(Debug, Clone, Serialize, Deserialize, ts_rs::TS, utoipa::ToSchema)]
#[ts(export)]
/// CallSet.
pub struct CallSet {
    /// id.
    pub id: Uuid,
    /// tenant_id.
    pub tenant_id: Uuid,
    /// name.
    pub name: String,
    /// variant_set_id.
    pub variant_set_id: Option<Uuid>,
}
#[derive(Debug, Deserialize, ts_rs::TS, utoipa::ToSchema)]
#[ts(export)]
/// RegisterCallSet.
pub struct RegisterCallSet {
    /// name.
    pub name: String,
    /// variant_set_id.
    pub variant_set_id: Option<Uuid>,
}
#[async_trait]
/// CallSetStore.
pub trait CallSetStore: Send + Sync {
    /// register.
    async fn register(&self, tenant_id: Uuid, input: RegisterCallSet) -> Result<CallSet>;
    /// get.
    async fn get(&self, tenant_id: Uuid, id: Uuid) -> Result<CallSet>;
    /// list.
    async fn list(&self) -> Result<Vec<CallSet>>;
    /// list_by_tenant.
    async fn list_by_tenant(&self, tenant_id: Uuid) -> Result<Vec<CallSet>>;
    /// list_paginated.
    async fn list_paginated(
        &self,
        tenant_id: Uuid,
        limit: usize,
        offset: usize,
    ) -> Result<Vec<CallSet>>;
    /// count.
    async fn count(&self, tenant_id: Uuid) -> Result<usize>;
}

// --- Core: Study ---
#[derive(Debug, Clone, Serialize, Deserialize, ts_rs::TS, utoipa::ToSchema)]
#[ts(export)]
/// Study.
pub struct Study {
    /// id.
    pub id: Uuid,
    /// name.
    pub name: String,
    /// program_id.
    pub program_id: Option<Uuid>,
    /// Trial this study belongs to.
    pub trial_id: Option<Uuid>,
    /// Study code.
    pub code: Option<String>,
    /// Study description.
    pub description: Option<String>,
    /// Study type.
    pub study_type: Option<String>,
    /// Optional field location.
    pub location_id: Option<Uuid>,
    /// Optional season.
    pub season_id: Option<Uuid>,
    /// Layout references.
    #[serde(default)]
    pub layout_refs: Vec<String>,
}
#[derive(Debug, Default, Deserialize, ts_rs::TS, utoipa::ToSchema)]
#[ts(export)]
/// RegisterStudy.
pub struct RegisterStudy {
    /// name.
    pub name: String,
    /// program_id.
    pub program_id: Option<Uuid>,
    /// Trial this study belongs to.
    pub trial_id: Option<Uuid>,
    /// Study code.
    pub code: Option<String>,
    /// Study description.
    pub description: Option<String>,
    /// Study type.
    pub study_type: Option<String>,
    /// Optional field location.
    pub location_id: Option<Uuid>,
    /// Optional season.
    pub season_id: Option<Uuid>,
    /// Layout references.
    #[serde(default)]
    pub layout_refs: Vec<String>,
}
#[async_trait]
/// StudyStore.
pub trait StudyStore: Send + Sync {
    /// register.
    async fn register(&self, tenant_id: Uuid, input: RegisterStudy) -> Result<Study>;
    /// get.
    async fn get(&self, tenant_id: Uuid, id: Uuid) -> Result<Study>;
    /// list.
    async fn list(&self, tenant_id: Uuid) -> Result<Vec<Study>>;
    /// list_paginated.
    async fn list_paginated(
        &self,
        tenant_id: Uuid,
        limit: usize,
        offset: usize,
    ) -> Result<Vec<Study>>;
    /// count.
    async fn count(&self, tenant_id: Uuid) -> Result<usize>;
}

// --- Core: Study tenant participation ---
#[derive(Debug, Clone, Serialize, Deserialize, ts_rs::TS, utoipa::ToSchema)]
#[ts(export)]
/// StudyTenantAccess.
pub struct StudyTenantAccess {
    /// id.
    pub id: Uuid,
    /// tenant_id.
    pub tenant_id: Uuid,
    /// study_id.
    pub study_id: Uuid,
    /// access_role.
    pub access_role: String,
    /// status.
    pub status: String,
    /// granted_by.
    pub granted_by: Option<Uuid>,
}
#[derive(Debug, Deserialize, ts_rs::TS, utoipa::ToSchema)]
#[ts(export)]
/// RegisterStudyTenantAccess.
pub struct RegisterStudyTenantAccess {
    /// target tenant receiving access.
    pub tenant_id: Uuid,
    /// study_id.
    pub study_id: Uuid,
    /// access_role.
    pub access_role: String,
}
#[async_trait]
/// StudyAccessStore.
pub trait StudyAccessStore: Send + Sync {
    /// grant.
    async fn grant(
        &self,
        tenant_id: Uuid,
        granted_by: Option<Uuid>,
        input: RegisterStudyTenantAccess,
    ) -> Result<StudyTenantAccess>;
    /// revoke.
    async fn revoke(&self, tenant_id: Uuid, study_id: Uuid) -> Result<()>;
    /// list by tenant.
    async fn list_by_tenant(&self, tenant_id: Uuid) -> Result<Vec<StudyTenantAccess>>;
    /// has access.
    async fn has_access(&self, tenant_id: Uuid, study_id: Uuid) -> Result<bool>;
}

// --- Core: Trial ---
#[derive(Debug, Clone, Serialize, Deserialize, ts_rs::TS, utoipa::ToSchema)]
#[ts(export)]
/// Trial.
pub struct Trial {
    /// id.
    pub id: Uuid,
    /// name.
    pub name: String,
    /// study_id.
    pub study_id: Option<Uuid>,
    /// Trial fields collected by the registration form.
    #[serde(flatten)]
    pub details: TrialDetails,
    /// Display name of the linked program.
    pub program_name: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, ts_rs::TS, utoipa::ToSchema)]
#[ts(export)]
/// Trial registration details.
pub struct TrialDetails {
    /// Optional program in the same organization.
    pub program_id: Option<Uuid>,
    /// Trial description.
    pub description: Option<String>,
    /// Trial classification.
    pub trial_type: Option<String>,
    /// Common name of the crop.
    pub common_crop_name: Option<String>,
    /// Start date in YYYY-MM-DD format.
    pub start_date: Option<String>,
    /// End date in YYYY-MM-DD format.
    pub end_date: Option<String>,
    /// Whether the trial is active, when recorded.
    pub active: Option<bool>,
}

#[derive(Debug, Default, Deserialize, ts_rs::TS, utoipa::ToSchema)]
#[ts(export)]
/// RegisterTrial.
pub struct RegisterTrial {
    /// name.
    pub name: String,
    #[serde(default)]
    /// study_id.
    pub study_id: Option<Uuid>,
    /// Trial fields collected by the registration form.
    #[serde(flatten)]
    pub details: TrialDetails,
}

#[derive(Debug, Deserialize, ts_rs::TS, utoipa::ToSchema)]
#[ts(export)]
/// Update the name and study association of an existing trial.
pub struct UpdateTrial {
    /// Trial name.
    pub name: String,
    /// Study in the same organization.
    pub study_id: Option<Uuid>,
}
#[async_trait]
/// TrialStore.
pub trait TrialStore: Send + Sync {
    /// register.
    async fn register(&self, tenant_id: Uuid, input: RegisterTrial) -> Result<Trial>;
    /// get.
    async fn get(&self, tenant_id: Uuid, id: Uuid) -> Result<Trial>;
    /// list.
    async fn list(&self, tenant_id: Uuid) -> Result<Vec<Trial>>;
    /// list_paginated.
    async fn list_paginated(
        &self,
        tenant_id: Uuid,
        limit: usize,
        offset: usize,
    ) -> Result<Vec<Trial>>;
    /// count.
    async fn count(&self, tenant_id: Uuid) -> Result<usize>;
    /// update.
    async fn update(&self, tenant_id: Uuid, id: Uuid, input: UpdateTrial) -> Result<Trial>;
    /// Replace the trial form fields while preserving its existing study reference.
    async fn edit_details(&self, tenant_id: Uuid, id: Uuid, input: RegisterTrial) -> Result<Trial>;
    /// delete.
    async fn delete(&self, tenant_id: Uuid, id: Uuid) -> Result<()>;
}

// --- Core: Location ---
#[derive(Debug, Clone, Serialize, Deserialize, ts_rs::TS, utoipa::ToSchema)]
#[ts(export)]
/// Location.
pub struct Location {
    /// id.
    pub id: Uuid,
    /// name.
    pub name: String,
    /// country.
    pub country: Option<String>,
}
#[derive(Debug, Deserialize, ts_rs::TS, utoipa::ToSchema)]
#[ts(export)]
/// RegisterLocation.
pub struct RegisterLocation {
    /// name.
    pub name: String,
    /// country.
    pub country: Option<String>,
}
#[async_trait]
/// LocationStore.
pub trait LocationStore: Send + Sync {
    /// register.
    async fn register(&self, input: RegisterLocation) -> Result<Location>;
    /// get.
    async fn get(&self, id: Uuid) -> Result<Location>;
    /// list.
    async fn list(&self) -> Result<Vec<Location>>;
    /// list_paginated.
    async fn list_paginated(&self, limit: usize, offset: usize) -> Result<Vec<Location>>;
    /// count.
    async fn count(&self) -> Result<usize>;
}

// --- Core: Person ---
#[derive(Debug, Clone, Serialize, Deserialize, ts_rs::TS, utoipa::ToSchema)]
#[ts(export)]
/// Person.
pub struct Person {
    /// id.
    pub id: Uuid,
    /// name.
    pub name: String,
    /// email.
    pub email: Option<String>,
}
#[derive(Debug, Deserialize, ts_rs::TS, utoipa::ToSchema)]
#[ts(export)]
/// RegisterPerson.
pub struct RegisterPerson {
    /// name.
    pub name: String,
    /// email.
    pub email: Option<String>,
}
#[async_trait]
/// PersonStore.
pub trait PersonStore: Send + Sync {
    /// register.
    async fn register(&self, input: RegisterPerson) -> Result<Person>;
    /// get.
    async fn get(&self, id: Uuid) -> Result<Person>;
    /// list.
    async fn list(&self) -> Result<Vec<Person>>;
    /// list_paginated.
    async fn list_paginated(&self, limit: usize, offset: usize) -> Result<Vec<Person>>;
    /// count.
    async fn count(&self) -> Result<usize>;
}

// --- Core: Season ---
#[derive(Debug, Clone, Serialize, Deserialize, ts_rs::TS, utoipa::ToSchema)]
#[ts(export)]
/// Season.
pub struct Season {
    /// id.
    pub id: Uuid,
    /// name.
    pub name: String,
    /// year.
    pub year: Option<i32>,
}
#[derive(Debug, Deserialize, ts_rs::TS, utoipa::ToSchema)]
#[ts(export)]
/// RegisterSeason.
pub struct RegisterSeason {
    /// name.
    pub name: String,
    /// year.
    pub year: Option<i32>,
}
#[async_trait]
/// SeasonStore.
pub trait SeasonStore: Send + Sync {
    /// register.
    async fn register(&self, input: RegisterSeason) -> Result<Season>;
    /// get.
    async fn get(&self, id: Uuid) -> Result<Season>;
    /// list.
    async fn list(&self) -> Result<Vec<Season>>;
    /// list_paginated.
    async fn list_paginated(&self, limit: usize, offset: usize) -> Result<Vec<Season>>;
    /// count.
    async fn count(&self) -> Result<usize>;
}

// --- Core: List ---
#[derive(Debug, Clone, Serialize, Deserialize, ts_rs::TS, utoipa::ToSchema)]
#[ts(export)]
/// BList.
pub struct BList {
    /// id.
    pub id: Uuid,
    /// name.
    pub name: String,
    /// list_type.
    pub list_type: Option<String>,
}
#[derive(Debug, Deserialize, ts_rs::TS, utoipa::ToSchema)]
#[ts(export)]
/// RegisterBList.
pub struct RegisterBList {
    /// name.
    pub name: String,
    /// list_type.
    pub list_type: Option<String>,
}
#[async_trait]
/// BListStore.
pub trait BListStore: Send + Sync {
    /// register.
    async fn register(&self, input: RegisterBList) -> Result<BList>;
    /// get.
    async fn get(&self, id: Uuid) -> Result<BList>;
    /// list.
    async fn list(&self) -> Result<Vec<BList>>;
    /// list_paginated.
    async fn list_paginated(&self, limit: usize, offset: usize) -> Result<Vec<BList>>;
    /// count.
    async fn count(&self) -> Result<usize>;
}

// --- GenX: Model ---
#[derive(Debug, Clone, Serialize, Deserialize, ts_rs::TS, utoipa::ToSchema)]
#[ts(export)]
/// Model.
pub struct Model {
    /// id.
    pub id: Uuid,
    /// name.
    pub name: String,
    /// model_type.
    pub model_type: Option<String>,
}
#[derive(Debug, Deserialize, ts_rs::TS, utoipa::ToSchema)]
#[ts(export)]
/// RegisterModel.
pub struct RegisterModel {
    /// name.
    pub name: String,
    /// model_type.
    pub model_type: Option<String>,
}
#[async_trait]
/// ModelStore.
pub trait ModelStore: Send + Sync {
    /// register.
    async fn register(&self, input: RegisterModel) -> Result<Model>;
    /// get.
    async fn get(&self, id: Uuid) -> Result<Model>;
    /// list.
    async fn list(&self) -> Result<Vec<Model>>;
}

// --- Genotyping: Variant ---
#[derive(Debug, Clone, Serialize, Deserialize, ts_rs::TS, utoipa::ToSchema)]
#[ts(export)]
/// GenVariant.
pub struct GenVariant {
    /// id.
    pub id: Uuid,
    /// tenant_id.
    pub tenant_id: Uuid,
    /// name.
    pub name: String,
    /// variant_set_id.
    pub variant_set_id: Option<Uuid>,
}
#[derive(Debug, Deserialize, ts_rs::TS, utoipa::ToSchema)]
#[ts(export)]
/// RegisterGenVariant.
pub struct RegisterGenVariant {
    /// name.
    pub name: String,
    /// variant_set_id.
    pub variant_set_id: Option<Uuid>,
}
#[async_trait]
/// GenVariantStore.
pub trait GenVariantStore: Send + Sync {
    /// register.
    async fn register(&self, tenant_id: Uuid, input: RegisterGenVariant) -> Result<GenVariant>;
    /// get.
    async fn get(&self, tenant_id: Uuid, id: Uuid) -> Result<GenVariant>;
    /// list.
    async fn list(&self) -> Result<Vec<GenVariant>>;
    /// list_by_tenant.
    async fn list_by_tenant(&self, tenant_id: Uuid) -> Result<Vec<GenVariant>>;
    /// list_paginated.
    async fn list_paginated(
        &self,
        tenant_id: Uuid,
        limit: usize,
        offset: usize,
    ) -> Result<Vec<GenVariant>>;
    /// count.
    async fn count(&self, tenant_id: Uuid) -> Result<usize>;
}

// --- Genotyping: Call ---
#[derive(Debug, Clone, Serialize, Deserialize, ts_rs::TS, utoipa::ToSchema)]
#[ts(export)]
/// Call.
pub struct Call {
    /// id.
    pub id: Uuid,
    /// tenant_id.
    pub tenant_id: Uuid,
    /// call_set_id.
    pub call_set_id: Option<Uuid>,
    /// variant_id.
    pub variant_id: Option<Uuid>,
    /// genotype.
    pub genotype: Option<String>,
}
#[derive(Debug, Deserialize, ts_rs::TS, utoipa::ToSchema)]
#[ts(export)]
/// RegisterCall.
pub struct RegisterCall {
    /// call_set_id.
    pub call_set_id: Option<Uuid>,
    /// variant_id.
    pub variant_id: Option<Uuid>,
    /// genotype.
    pub genotype: Option<String>,
}
#[async_trait]
/// CallStore.
pub trait CallStore: Send + Sync {
    /// register.
    async fn register(&self, tenant_id: Uuid, input: RegisterCall) -> Result<Call>;
    /// get.
    async fn get(&self, tenant_id: Uuid, id: Uuid) -> Result<Call>;
    /// list.
    async fn list(&self) -> Result<Vec<Call>>;
    /// list_by_tenant.
    async fn list_by_tenant(&self, tenant_id: Uuid) -> Result<Vec<Call>>;
    /// list_paginated.
    async fn list_paginated(
        &self,
        tenant_id: Uuid,
        limit: usize,
        offset: usize,
    ) -> Result<Vec<Call>>;
    /// count.
    async fn count(&self, tenant_id: Uuid) -> Result<usize>;
}

// --- REEVU: Conversation ---
#[derive(Debug, Clone, Serialize, Deserialize, ts_rs::TS, utoipa::ToSchema)]
#[ts(export)]
/// Conversation.
pub struct Conversation {
    /// id.
    pub id: Uuid,
    /// title.
    pub title: Option<String>,
}
#[derive(Debug, Deserialize, ts_rs::TS, utoipa::ToSchema)]
#[ts(export)]
/// RegisterConversation.
pub struct RegisterConversation {
    /// title.
    pub title: Option<String>,
}
#[async_trait]
/// ConversationStore.
pub trait ConversationStore: Send + Sync {
    /// create.
    async fn create(&self, input: RegisterConversation) -> Result<Conversation>;
    /// get.
    async fn get(&self, id: Uuid) -> Result<Conversation>;
    /// list.
    async fn list(&self) -> Result<Vec<Conversation>>;
    /// update.
    async fn update(&self, id: Uuid, input: RegisterConversation) -> Result<Conversation>;
}

// --- REEVU: Message ---
#[derive(Debug, Clone, Serialize, Deserialize, ts_rs::TS, utoipa::ToSchema)]
#[ts(export)]
/// Message.
pub struct Message {
    /// id.
    pub id: Uuid,
    /// conversation_id.
    pub conversation_id: Uuid,
    /// role.
    pub role: String,
    /// content.
    pub content: String,
}
#[derive(Debug, Deserialize, ts_rs::TS, utoipa::ToSchema)]
#[ts(export)]
/// RegisterMessage.
pub struct RegisterMessage {
    /// conversation_id.
    pub conversation_id: Uuid,
    /// role.
    pub role: String,
    /// content.
    pub content: String,
}
#[derive(Debug, Clone, Serialize, Deserialize, ts_rs::TS, utoipa::ToSchema)]
#[ts(export)]
/// MessageReadState.
pub struct MessageReadState {
    /// conversation_id.
    pub conversation_id: Uuid,
    /// last_read_message_id.
    pub last_read_message_id: Option<Uuid>,
    /// first_unread_message_id.
    pub first_unread_message_id: Option<Uuid>,
    /// unread_count.
    pub unread_count: usize,
}

#[async_trait]
/// MessageStore.
pub trait MessageStore: Send + Sync {
    /// append.
    async fn append(&self, input: RegisterMessage) -> Result<Message>;
    /// list.
    async fn list(&self, conversation_id: Uuid) -> Result<Vec<Message>>;

    /// Cursor-paginated read. `cursor` is the last message id from the previous
    /// page; `limit` of 0 means "use implementation default".
    async fn list_page(
        &self,
        conversation_id: Uuid,
        cursor: Option<Uuid>,
        limit: usize,
    ) -> Result<Vec<Message>> {
        let mut items = self.list(conversation_id).await?;
        items.sort_by_key(|m| m.id);
        if let Some(cursor) = cursor {
            items.retain(|m| m.id > cursor);
        }
        let limit = if limit == 0 { 100 } else { limit };
        items.truncate(limit);
        Ok(items)
    }

    /// read_state.
    async fn read_state(&self, conversation_id: Uuid) -> Result<MessageReadState>;
    /// mark_read.
    async fn mark_read(&self, conversation_id: Uuid) -> Result<MessageReadState>;
    /// mark_unread.
    async fn mark_unread(&self, conversation_id: Uuid) -> Result<MessageReadState>;
}

// --- REEVU: CaseFile ---
#[derive(Debug, Clone, Serialize, Deserialize, ts_rs::TS, utoipa::ToSchema)]
#[ts(export)]
/// CaseFile.
pub struct CaseFile {
    /// id.
    pub id: Uuid,
    /// title.
    pub title: String,
    /// conversation_id.
    pub conversation_id: Option<Uuid>,
}
#[derive(Debug, Deserialize, ts_rs::TS, utoipa::ToSchema)]
#[ts(export)]
/// RegisterCaseFile.
pub struct RegisterCaseFile {
    /// title.
    pub title: String,
    /// conversation_id.
    pub conversation_id: Option<Uuid>,
}
#[async_trait]
/// CaseFileStore.
pub trait CaseFileStore: Send + Sync {
    /// create.
    async fn create(&self, input: RegisterCaseFile) -> Result<CaseFile>;
    /// get.
    async fn get(&self, id: Uuid) -> Result<CaseFile>;
    /// list.
    async fn list(&self) -> Result<Vec<CaseFile>>;
}

// --- REEVU: RunEvent (run journal) ---
#[derive(Debug, Clone, Serialize, Deserialize, ts_rs::TS, utoipa::ToSchema)]
#[ts(export)]
/// RunEvent.
pub struct RunEvent {
    /// id.
    pub id: Uuid,
    /// case_id.
    pub case_id: Option<Uuid>,
    /// event_type.
    pub event_type: String,
    /// payload.
    pub payload: Option<String>,
}
#[derive(Debug, Deserialize, ts_rs::TS, utoipa::ToSchema)]
#[ts(export)]
/// RegisterRunEvent.
pub struct RegisterRunEvent {
    /// case_id.
    pub case_id: Option<Uuid>,
    /// event_type.
    pub event_type: String,
    /// payload.
    pub payload: Option<String>,
}
#[async_trait]
#[allow(missing_docs)]
/// RunEventStore.
pub trait RunEventStore: Send + Sync {
    /// append.
    async fn append(&self, input: RegisterRunEvent) -> Result<RunEvent>;
    /// list.
    async fn list(&self, case_id: Option<Uuid>) -> Result<Vec<RunEvent>>;

    async fn list_page(
        &self,
        case_id: Option<Uuid>,
        cursor: Option<Uuid>,
        limit: usize,
    ) -> Result<Vec<RunEvent>> {
        let mut items = self.list(case_id).await?;
        items.sort_by_key(|e| e.id);
        if let Some(cursor) = cursor {
            items.retain(|e| e.id > cursor);
        }
        let limit = if limit == 0 { 100 } else { limit };
        items.truncate(limit);
        Ok(items)
    }
}

// --- Genotyping: Reference ---
#[derive(Debug, Clone, Serialize, Deserialize, ts_rs::TS, utoipa::ToSchema)]
#[ts(export)]
/// Reference.
pub struct Reference {
    /// id.
    pub id: Uuid,
    /// ownership_scope: "platform" or "tenant".
    pub ownership_scope: String,
    /// owner_tenant_id (null for platform-owned).
    pub owner_tenant_id: Option<Uuid>,
    /// reference_set_id (parent).
    pub reference_set_id: Option<Uuid>,
    /// name.
    pub name: String,
    /// length.
    pub length: Option<i64>,
}
#[derive(Debug, Deserialize, ts_rs::TS, utoipa::ToSchema)]
#[ts(export)]
/// RegisterReference.
pub struct RegisterReference {
    /// name.
    pub name: String,
    /// length.
    pub length: Option<i64>,
    /// reference_set_id (parent).
    pub reference_set_id: Option<Uuid>,
}
#[async_trait]
/// ReferenceStore.
pub trait ReferenceStore: Send + Sync {
    /// register.
    async fn register(
        &self,
        tenant_id: Option<Uuid>,
        scope: String,
        input: RegisterReference,
    ) -> Result<Reference>;
    /// get.
    async fn get(&self, id: Uuid) -> Result<Reference>;
    /// get_visible.
    async fn get_visible(&self, tenant_id: Option<Uuid>, id: Uuid) -> Result<Reference> {
        let r = self.get(id).await?;
        if r.ownership_scope == "platform" || r.owner_tenant_id == tenant_id {
            Ok(r)
        } else {
            Err(ContractError::NotFound)
        }
    }
    /// list.
    async fn list(&self) -> Result<Vec<Reference>>;
    /// list_visible.
    async fn list_visible(&self, tenant_id: Option<Uuid>) -> Result<Vec<Reference>>;
}

// --- Genotyping: Plate ---
#[derive(Debug, Clone, Serialize, Deserialize, ts_rs::TS, utoipa::ToSchema)]
#[ts(export)]
/// Plate.
pub struct Plate {
    /// id.
    pub id: Uuid,
    /// tenant_id.
    pub tenant_id: Uuid,
    /// name.
    pub name: String,
    /// plate_format.
    pub plate_format: Option<String>,
    /// Barcode printed on the physical plate.
    pub plate_barcode: Option<String>,
    /// Declared material type.
    pub sample_type: Option<String>,
    /// Authenticated registrar, if captured when the plate was created.
    pub registered_by: Option<PlateRegistrar>,
    /// Registration time in Unix milliseconds, if captured at creation.
    #[ts(type = "number | null")]
    pub registered_at_ms: Option<i64>,
}
/// Authenticated identity at plate registration.
#[derive(Debug, Clone, Serialize, Deserialize, ts_rs::TS, utoipa::ToSchema)]
#[ts(export)]
pub struct PlateRegistrar {
    /// Stable identity-provider subject.
    pub subject: String,
    /// Identity provider.
    pub issuer: String,
    /// Registrar's email at the time of registration.
    pub email: String,
}
#[derive(Debug, Deserialize, ts_rs::TS, utoipa::ToSchema)]
#[ts(export)]
/// RegisterPlate.
pub struct RegisterPlate {
    /// name.
    pub name: String,
    /// plate_format.
    pub plate_format: Option<String>,
    /// Barcode printed on the physical plate.
    pub plate_barcode: Option<String>,
    /// Declared material type.
    pub sample_type: Option<String>,
    /// Stable ID for retrying this registration.
    pub request_id: Option<Uuid>,
}
/// Filters shared by the application and BrAPI plate registries.
#[derive(Debug, Default)]
pub struct PlateFilters {
    /// Exact plate ID.
    pub id: Option<Uuid>,
    /// Exact plate name.
    pub name: Option<String>,
    /// Exact barcode.
    pub barcode: Option<String>,
    /// Case-insensitive substring of the plate name or barcode.
    pub search: Option<String>,
}
/// The requested sample placement in a registered plate.
#[derive(Debug, Deserialize)]
pub struct AssignPlateWell {
    /// Stable request ID used when retrying the placement.
    pub request_id: Uuid,
    /// Canonical well label, such as B3.
    pub well: String,
    /// Existing sample being placed in the well.
    pub sample_id: Uuid,
}
/// An attributed placement and its accession lineage.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PlateWellAssignment {
    /// Well label on this plate.
    pub well: String,
    /// Original placement is revision zero.
    #[serde(default)]
    pub revision: i32,
    /// Sample placed in the well.
    pub sample_id: Uuid,
    /// Seed Bank accession linked to the sample.
    pub accession_id: Uuid,
    /// Authenticated member who assigned the sample.
    pub assigned_by: PlateRegistrar,
    /// Assignment time in Unix milliseconds.
    pub assigned_at_ms: i64,
}
/// Replace the sample recorded in an occupied well.
#[derive(Debug, Deserialize)]
pub struct CorrectPlateWell {
    /// Stable request ID used when retrying the correction.
    pub request_id: Uuid,
    /// Revision the caller reviewed before correcting the well.
    pub expected_revision: i32,
    /// Sample actually in the well.
    pub sample_id: Uuid,
    /// Why the assignment was corrected.
    pub reason: String,
}
/// One attributed change from the preceding assignment to the recorded replacement.
#[derive(Debug, Clone, Serialize)]
pub struct PlateWellCorrection {
    /// Previously recorded sample.
    pub previous_sample_id: Uuid,
    /// Accession of the previously recorded sample.
    pub previous_accession_id: Uuid,
    /// Corrected assignment, including actor and timestamp.
    pub assignment: PlateWellAssignment,
    /// Reason supplied by the editor.
    pub reason: String,
}
/// Original assignment and corrections in revision order.
#[derive(Debug, Serialize)]
pub struct PlateWellHistory {
    /// Initial assignment.
    pub original: PlateWellAssignment,
    /// Corrections, oldest first.
    pub corrections: Vec<PlateWellCorrection>,
}
#[async_trait]
/// PlateStore.
pub trait PlateStore: Send + Sync {
    /// register.
    async fn register(
        &self,
        tenant_id: Uuid,
        input: RegisterPlate,
        actor: PlateRegistrar,
    ) -> Result<Plate>;
    /// get.
    async fn get(&self, tenant_id: Uuid, id: Uuid) -> Result<Plate>;
    /// Assign an accession-linked sample to one well, or replay an identical assignment.
    async fn assign_well(
        &self,
        tenant_id: Uuid,
        plate_id: Uuid,
        input: AssignPlateWell,
        sample: Sample,
        actor: PlateRegistrar,
    ) -> Result<PlateWellAssignment>;
    /// List well assignments in an organization-owned plate.
    async fn wells(&self, tenant_id: Uuid, plate_id: Uuid) -> Result<Vec<PlateWellAssignment>>;
    /// Append a correction to the reviewed revision, or replay an identical correction.
    async fn correct_well(
        &self,
        tenant_id: Uuid,
        plate_id: Uuid,
        well: &str,
        input: CorrectPlateWell,
        sample: Sample,
        actor: PlateRegistrar,
    ) -> Result<PlateWellCorrection>;
    /// Read the original placement and corrections for an occupied well.
    async fn well_history(
        &self,
        tenant_id: Uuid,
        plate_id: Uuid,
        well: &str,
    ) -> Result<PlateWellHistory>;
    /// list_by_tenant.
    async fn list_by_tenant(&self, tenant_id: Uuid) -> Result<Vec<Plate>>;
    /// list_paginated.
    async fn list_paginated(
        &self,
        tenant_id: Uuid,
        limit: usize,
        offset: usize,
    ) -> Result<Vec<Plate>> {
        self.find_page(tenant_id, PlateFilters::default(), limit, offset)
            .await
            .map(|(_, rows)| rows)
    }
    /// Return a filtered page and its total count within one organization.
    async fn find_page(
        &self,
        tenant_id: Uuid,
        filters: PlateFilters,
        limit: usize,
        offset: usize,
    ) -> Result<(usize, Vec<Plate>)>;
    /// count.
    async fn count(&self, tenant_id: Uuid) -> Result<usize>;
}

// --- GenX: Provenance ---
#[derive(Debug, Clone, Serialize, Deserialize, ts_rs::TS, utoipa::ToSchema)]
#[ts(export)]
/// Provenance.
pub struct Provenance {
    /// id.
    pub id: Uuid,
    /// entity_type.
    pub entity_type: String,
    /// entity_id.
    pub entity_id: Uuid,
    /// source.
    pub source: Option<String>,
}
#[derive(Debug, Deserialize, ts_rs::TS, utoipa::ToSchema)]
#[ts(export)]
/// RegisterProvenance.
pub struct RegisterProvenance {
    /// entity_type.
    pub entity_type: String,
    /// entity_id.
    pub entity_id: Uuid,
    /// source.
    pub source: Option<String>,
}
#[async_trait]
/// ProvenanceStore.
pub trait ProvenanceStore: Send + Sync {
    /// register.
    async fn register(&self, input: RegisterProvenance) -> Result<Provenance>;
    /// get.
    async fn get(&self, id: Uuid) -> Result<Provenance>;
    /// list.
    async fn list(&self) -> Result<Vec<Provenance>>;
}

// --- Phenotyping: Scale ---
#[derive(Debug, Clone, Serialize, Deserialize, ts_rs::TS, utoipa::ToSchema)]
#[ts(export)]
/// Scale.
pub struct Scale {
    /// id.
    pub id: Uuid,
    /// name.
    pub name: String,
    /// data_type.
    pub data_type: Option<String>,
    /// Recorded unit for a numerical scale, when provided.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub unit: Option<String>,
}
#[derive(Debug, Deserialize, ts_rs::TS, utoipa::ToSchema)]
#[ts(export)]
/// RegisterScale.
pub struct RegisterScale {
    /// name.
    pub name: String,
    /// data_type.
    pub data_type: Option<String>,
    /// Unit for the scale.
    #[ts(optional)]
    pub unit: Option<String>,
}
#[async_trait]
/// ScaleStore.
pub trait ScaleStore: Send + Sync {
    /// register.
    async fn register(&self, input: RegisterScale) -> Result<Scale>;
    /// get.
    async fn get(&self, id: Uuid) -> Result<Scale>;
    /// list.
    async fn list(&self) -> Result<Vec<Scale>>;
    /// list_paginated.
    async fn list_paginated(&self, limit: usize, offset: usize) -> Result<Vec<Scale>>;
    /// count.
    async fn count(&self) -> Result<usize>;
}

// --- Phenotyping: ObservationUnit ---
#[derive(Debug, Clone, Serialize, Deserialize, ts_rs::TS, utoipa::ToSchema)]
#[ts(export)]
/// ObservationUnit.
pub struct ObservationUnit {
    /// id.
    pub id: Uuid,
    /// tenant_id.
    pub tenant_id: Uuid,
    /// name.
    pub name: String,
    /// study_id.
    pub study_id: Option<Uuid>,
    /// Accession planted in the plot, when assigned.
    pub accession_id: Option<Uuid>,
    /// Recorded position in an imported study grid.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub grid_position: Option<PlotGridPosition>,
}

/// One-based relative study grid coordinates and replicate number.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ts_rs::TS, utoipa::ToSchema)]
pub struct PlotGridPosition {
    /// Replicate within the study.
    pub replicate: i32,
    /// Row in the study grid.
    pub grid_row: i32,
    /// Column in the study grid.
    pub grid_column: i32,
}
#[derive(Debug, Deserialize, ts_rs::TS, utoipa::ToSchema)]
#[ts(export)]
/// RegisterObservationUnit.
pub struct RegisterObservationUnit {
    /// name.
    pub name: String,
    /// study_id.
    pub study_id: Option<Uuid>,
    /// Accession planted in the plot, when assigned.
    pub accession_id: Option<Uuid>,
}

/// Supported exact reference filters for the observation-unit read profile.
#[derive(Default)]
pub struct ObservationUnitFilter {
    /// Limit results to this observation unit.
    pub id: Option<Uuid>,
    /// Limit results to this study.
    pub study_id: Option<Uuid>,
    /// Limit results to plots linked to this accession.
    pub accession_id: Option<Uuid>,
}

impl ObservationUnitFilter {
    /// Whether a tenant-scoped unit matches every supplied filter.
    pub fn matches(&self, unit: &ObservationUnit) -> bool {
        self.id.is_none_or(|id| unit.id == id)
            && self.study_id.is_none_or(|id| unit.study_id == Some(id))
            && self
                .accession_id
                .is_none_or(|id| unit.accession_id == Some(id))
    }
}

#[async_trait]
/// ObservationUnitStore.
pub trait ObservationUnitStore: Send + Sync {
    /// register.
    async fn register(
        &self,
        tenant_id: Uuid,
        input: RegisterObservationUnit,
    ) -> Result<ObservationUnit>;
    /// get.
    async fn get(&self, tenant_id: Uuid, id: Uuid) -> Result<ObservationUnit>;
    /// list.
    async fn list(&self) -> Result<Vec<ObservationUnit>>;
    /// list_by_tenant.
    async fn list_by_tenant(&self, tenant_id: Uuid) -> Result<Vec<ObservationUnit>>;
    /// list_paginated.
    async fn list_paginated(
        &self,
        tenant_id: Uuid,
        limit: usize,
        offset: usize,
    ) -> Result<Vec<ObservationUnit>>;
    /// List records associated with the given reference within the tenant.
    async fn list_for_study(
        &self,
        tenant_id: Uuid,
        id: Uuid,
        limit: usize,
        offset: usize,
    ) -> Result<Vec<ObservationUnit>> {
        let mut rows: Vec<_> = self
            .list_by_tenant(tenant_id)
            .await?
            .into_iter()
            .filter(|record| record.study_id == Some(id))
            .collect();
        rows.sort_unstable_by_key(|record| record.id);
        Ok(rows.into_iter().skip(offset).take(limit).collect())
    }
    /// Read a filtered page and its total from the same tenant data snapshot.
    async fn read_page(
        &self,
        tenant_id: Uuid,
        filter: ObservationUnitFilter,
        limit: usize,
        offset: usize,
    ) -> Result<(usize, Vec<ObservationUnit>)> {
        let mut rows = self.list_by_tenant(tenant_id).await?;
        rows.retain(|unit| filter.matches(unit));
        rows.sort_unstable_by_key(|unit| unit.id);
        Ok((
            rows.len(),
            rows.into_iter().skip(offset).take(limit).collect(),
        ))
    }
    /// count.
    async fn count(&self, tenant_id: Uuid) -> Result<usize>;
}

// --- Phenotyping: ObservationLevel ---
#[derive(Debug, Clone, Serialize, Deserialize, ts_rs::TS, utoipa::ToSchema)]
#[ts(export)]
/// ObservationLevel.
pub struct ObservationLevel {
    /// id.
    pub id: Uuid,
    /// tenant_id.
    pub tenant_id: Uuid,
    /// level_name.
    pub level_name: String,
    /// level_code.
    pub level_code: Option<String>,
    /// level_order.
    pub level_order: i32,
}
#[derive(Debug, Deserialize, ts_rs::TS, utoipa::ToSchema)]
#[ts(export)]
/// RegisterObservationLevel.
pub struct RegisterObservationLevel {
    /// level_name.
    pub level_name: String,
    /// level_code.
    pub level_code: Option<String>,
    /// level_order.
    pub level_order: i32,
}
#[async_trait]
/// ObservationLevelStore.
pub trait ObservationLevelStore: Send + Sync {
    /// register.
    async fn register(
        &self,
        tenant_id: Uuid,
        input: RegisterObservationLevel,
    ) -> Result<ObservationLevel>;
    /// get.
    async fn get(&self, tenant_id: Uuid, id: Uuid) -> Result<ObservationLevel>;
    /// list.
    async fn list(&self) -> Result<Vec<ObservationLevel>>;
    /// list_by_tenant.
    async fn list_by_tenant(&self, tenant_id: Uuid) -> Result<Vec<ObservationLevel>>;
    /// list_paginated.
    async fn list_paginated(
        &self,
        tenant_id: Uuid,
        limit: usize,
        offset: usize,
    ) -> Result<Vec<ObservationLevel>>;
    /// count.
    async fn count(&self, tenant_id: Uuid) -> Result<usize>;
}

// --- Phenotyping: Observation ---
#[derive(Debug, Clone, Serialize, Deserialize, ts_rs::TS, utoipa::ToSchema)]
#[ts(export)]
/// Observation.
pub struct Observation {
    /// id.
    pub id: Uuid,
    /// tenant_id.
    pub tenant_id: Uuid,
    /// observation_unit_id.
    pub observation_unit_id: Option<Uuid>,
    /// accession_id.
    pub accession_id: Option<Uuid>,
    /// variable_id.
    pub variable_id: Option<Uuid>,
    /// value.
    pub value: Option<String>,
    /// unit.
    pub unit: Option<String>,
    /// Field measurement label supplied by the observer.
    pub trait_name: Option<String>,
    /// Reusable trait and unit definition, when selected.
    pub field_trait_id: Option<Uuid>,
    /// Revision zero is the original entry.
    #[serde(default)]
    pub revision: i32,
}
#[derive(Debug, Deserialize, ts_rs::TS, utoipa::ToSchema)]
#[ts(export)]
/// RegisterObservation.
pub struct RegisterObservation {
    /// Stable request ID for retrying a field measurement.
    pub request_id: Option<Uuid>,
    /// observation_unit_id.
    pub observation_unit_id: Option<Uuid>,
    /// accession_id.
    pub accession_id: Option<Uuid>,
    /// variable_id.
    pub variable_id: Option<Uuid>,
    /// value.
    pub value: Option<String>,
    /// unit.
    pub unit: Option<String>,
    /// Field measurement label supplied by the observer.
    pub trait_name: Option<String>,
    /// Reusable field trait and unit, when selected.
    pub field_trait_id: Option<Uuid>,
}
/// A reusable trait and unit within an organization.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FieldTrait {
    /// Definition ID.
    pub id: Uuid,
    /// Trait name.
    pub name: String,
    /// Standard unit.
    pub unit: String,
    /// Approved variable used by new measurements for this field trait.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub variable: Option<FieldVariable>,
}

/// Variable designation shown when using a mapped field trait.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FieldVariable {
    /// Canonical observation-variable ID.
    pub id: Uuid,
    /// Definition title.
    pub name: String,
    /// Measurement method title.
    pub method_name: String,
    /// Scale title.
    pub scale_name: String,
    /// Required recorded unit.
    pub unit: String,
}

/// Register an organization's field trait and standard unit.
#[derive(Debug, Deserialize)]
pub struct RegisterFieldTrait {
    /// Trait name.
    pub name: String,
    /// Standard unit.
    pub unit: String,
}

/// One reading in a study's field measurement batch.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct FieldMeasurementRow {
    /// Assigned plot.
    pub observation_unit_id: Uuid,
    /// Reusable trait that supplies the unit.
    pub field_trait_id: Uuid,
    /// Original numeric value.
    pub value: String,
}

/// One atomic submission of readings for an existing trial-backed study.
#[derive(Debug, Deserialize)]
pub struct RegisterFieldMeasurementBatch {
    /// Stable ID for retrying the complete submission.
    pub request_id: Uuid,
    /// Study receiving the readings.
    pub study_id: Uuid,
    /// Readings in preview order.
    pub rows: Vec<FieldMeasurementRow>,
}

/// Entry point that accepted an atomic field measurement batch.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FieldBatchSource {
    /// AuMaatiKaaya fieldbook.
    Native,
    /// BrAPI observations endpoint.
    Brapi,
}

impl FieldBatchSource {
    /// Stable value used in the receipt store.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Native => "native",
            Self::Brapi => "brapi",
        }
    }
}

/// Receipt metadata for a submission to an existing study.
#[derive(Debug, Clone, Serialize)]
pub struct FieldBatchSummary {
    /// Stable submission ID.
    pub id: Uuid,
    /// Authenticated submitter.
    pub actor: ObservationEditor,
    /// Entry point through which the batch was submitted.
    pub source: FieldBatchSource,
    /// Submission time in milliseconds since the Unix epoch.
    pub recorded_at_ms: i64,
    /// Number of readings originally submitted.
    pub reading_count: usize,
}

/// A submitted reading and its resolved observation history.
#[derive(Debug, Serialize)]
pub struct FieldBatchReading {
    /// Observation ID assigned to the original reading.
    pub observation_id: Uuid,
    /// Original values from the immutable receipt.
    pub submitted: FieldMeasurementRow,
    /// Original observation, including its unit, when available.
    pub original: Option<Observation>,
    /// Latest observation visible to the caller.
    pub current: Option<Observation>,
}

/// The intended new state of an existing field measurement.
#[derive(Debug, Deserialize)]
pub struct CorrectObservation {
    /// Stable ID for retrying the correction.
    pub request_id: Uuid,
    /// Revision last seen by the caller.
    pub expected_revision: i32,
    /// Destination plot in the same study.
    pub observation_unit_id: Uuid,
    /// Reusable trait and unit.
    pub field_trait_id: Uuid,
    /// Corrected numeric value.
    pub value: String,
    /// Reason for the correction.
    pub reason: String,
}

/// Authenticated identity recorded with a correction.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ObservationEditor {
    /// Stable subject.
    pub subject: String,
    /// Identity provider.
    pub issuer: String,
    /// Display identity at the time of the change.
    pub email: String,
}

/// The immutable history entry for a measurement correction.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ObservationCorrection {
    /// Original state before this correction.
    pub before: Observation,
    /// State saved by this correction.
    pub after: Observation,
    /// Authenticated editor.
    pub actor: ObservationEditor,
    /// Reason supplied for the correction.
    pub reason: String,
    /// Time in milliseconds since the Unix epoch.
    pub changed_at_ms: i64,
}

#[async_trait]
/// ObservationStore.
pub trait ObservationStore: Send + Sync {
    /// register.
    async fn register(&self, tenant_id: Uuid, input: RegisterObservation) -> Result<Observation>;
    /// Record the readings and the actor in one transaction, or acknowledge an exact replay.
    async fn register_field_batch(
        &self,
        tenant_id: Uuid,
        input: RegisterFieldMeasurementBatch,
        plots: Vec<ObservationUnit>,
        actor: ObservationEditor,
        source: FieldBatchSource,
    ) -> Result<usize>;
    /// List receipts for an organization-owned study in reverse submission order.
    async fn field_batches(
        &self,
        tenant_id: Uuid,
        study_id: Uuid,
        limit: usize,
        offset: usize,
    ) -> Result<Vec<FieldBatchSummary>>;
    /// Read the receipt's original readings and latest observations for that study.
    async fn field_batch_readings(
        &self,
        tenant_id: Uuid,
        study_id: Uuid,
        id: Uuid,
    ) -> Result<Vec<FieldBatchReading>>;
    /// List reusable field traits in the tenant.
    async fn field_traits(&self, tenant_id: Uuid) -> Result<Vec<FieldTrait>>;
    /// Register a reusable field trait, or return its identical definition.
    async fn register_field_trait(
        &self,
        tenant_id: Uuid,
        input: RegisterFieldTrait,
    ) -> Result<FieldTrait>;
    /// Correct the measurement atomically and preserve its history.
    async fn correct(
        &self,
        tenant_id: Uuid,
        id: Uuid,
        input: CorrectObservation,
        target: ObservationUnit,
        actor: ObservationEditor,
    ) -> Result<Observation>;
    /// List the measurement's corrections in revision order.
    async fn corrections(&self, tenant_id: Uuid, id: Uuid) -> Result<Vec<ObservationCorrection>>;
    /// get.
    async fn get(&self, tenant_id: Uuid, id: Uuid) -> Result<Observation>;
    /// list.
    async fn list(&self) -> Result<Vec<Observation>>;
    /// list_by_tenant.
    async fn list_by_tenant(&self, tenant_id: Uuid) -> Result<Vec<Observation>>;
    /// list_paginated.
    async fn list_paginated(
        &self,
        tenant_id: Uuid,
        limit: usize,
        offset: usize,
    ) -> Result<Vec<Observation>>;
    /// List records associated with the given reference within the tenant.
    async fn list_for_unit(
        &self,
        tenant_id: Uuid,
        id: Uuid,
        limit: usize,
        offset: usize,
    ) -> Result<Vec<Observation>> {
        let mut rows: Vec<_> = self
            .list_by_tenant(tenant_id)
            .await?
            .into_iter()
            .filter(|record| record.observation_unit_id == Some(id))
            .collect();
        rows.sort_unstable_by_key(|record| record.id);
        Ok(rows.into_iter().skip(offset).take(limit).collect())
    }
    /// count.
    async fn count(&self, tenant_id: Uuid) -> Result<usize>;
}

// --- Germplasm: Cross (BrAPI) ---
#[derive(Debug, Clone, Serialize, Deserialize, ts_rs::TS, utoipa::ToSchema)]
#[ts(export)]
/// GPCross.
pub struct GPCross {
    /// id.
    pub id: Uuid,
    /// tenant_id.
    pub tenant_id: Uuid,
    /// name.
    pub name: String,
    /// parent1_id.
    pub parent1_id: Option<Uuid>,
    /// parent2_id.
    pub parent2_id: Option<Uuid>,
}
#[derive(Debug, Deserialize, ts_rs::TS, utoipa::ToSchema)]
#[ts(export)]
/// RegisterGPCross.
pub struct RegisterGPCross {
    /// name.
    pub name: String,
    /// parent1_id.
    pub parent1_id: Option<Uuid>,
    /// parent2_id.
    pub parent2_id: Option<Uuid>,
}
#[async_trait]
/// GPCrossStore.
pub trait GPCrossStore: Send + Sync {
    /// register.
    async fn register(&self, tenant_id: Uuid, input: RegisterGPCross) -> Result<GPCross>;
    /// get.
    async fn get(&self, tenant_id: Uuid, id: Uuid) -> Result<GPCross>;
    /// list.
    async fn list(&self) -> Result<Vec<GPCross>>;
    /// list_by_tenant.
    async fn list_by_tenant(&self, tenant_id: Uuid) -> Result<Vec<GPCross>> {
        Ok(self
            .list()
            .await?
            .into_iter()
            .filter(|c| c.tenant_id == tenant_id)
            .collect())
    }
    /// list_paginated.
    async fn list_paginated(
        &self,
        tenant_id: Uuid,
        limit: usize,
        offset: usize,
    ) -> Result<Vec<GPCross>>;
    /// count.
    async fn count(&self, tenant_id: Uuid) -> Result<usize>;
}

// --- Germplasm: Pedigree ---
#[derive(Debug, Clone, Serialize, Deserialize, ts_rs::TS, utoipa::ToSchema)]
#[ts(export)]
/// Pedigree.
pub struct Pedigree {
    /// id.
    pub id: Uuid,
    /// tenant_id.
    pub tenant_id: Uuid,
    /// germplasm_id.
    pub germplasm_id: Uuid,
    /// parent1_id.
    pub parent1_id: Option<Uuid>,
    /// parent2_id.
    pub parent2_id: Option<Uuid>,
}
#[derive(Debug, Deserialize, ts_rs::TS, utoipa::ToSchema)]
#[ts(export)]
/// RegisterPedigree.
pub struct RegisterPedigree {
    /// germplasm_id.
    pub germplasm_id: Uuid,
    /// parent1_id.
    pub parent1_id: Option<Uuid>,
    /// parent2_id.
    pub parent2_id: Option<Uuid>,
}
#[async_trait]
/// PedigreeStore.
pub trait PedigreeStore: Send + Sync {
    /// register.
    async fn register(&self, tenant_id: Uuid, input: RegisterPedigree) -> Result<Pedigree>;
    /// get.
    async fn get(&self, tenant_id: Uuid, id: Uuid) -> Result<Pedigree>;
    /// list.
    async fn list(&self) -> Result<Vec<Pedigree>>;
    /// list_by_tenant.
    async fn list_by_tenant(&self, tenant_id: Uuid) -> Result<Vec<Pedigree>> {
        Ok(self
            .list()
            .await?
            .into_iter()
            .filter(|p| p.tenant_id == tenant_id)
            .collect())
    }
    /// list_paginated.
    async fn list_paginated(
        &self,
        tenant_id: Uuid,
        limit: usize,
        offset: usize,
    ) -> Result<Vec<Pedigree>>;
    /// count.
    async fn count(&self, tenant_id: Uuid) -> Result<usize>;
}

// --- Phenotyping: Image ---
#[derive(Debug, Clone, Serialize, Deserialize, ts_rs::TS, utoipa::ToSchema)]
#[ts(export)]
/// PImage.
pub struct PImage {
    /// id.
    pub id: Uuid,
    /// name.
    pub name: String,
    /// content_url.
    pub content_url: Option<String>,
}
#[derive(Debug, Deserialize, ts_rs::TS, utoipa::ToSchema)]
#[ts(export)]
/// RegisterPImage.
pub struct RegisterPImage {
    /// name.
    pub name: String,
    /// content_url.
    pub content_url: Option<String>,
}
#[async_trait]
/// PImageStore.
pub trait PImageStore: Send + Sync {
    /// register.
    async fn register(&self, input: RegisterPImage) -> Result<PImage>;
    /// get.
    async fn get(&self, id: Uuid) -> Result<PImage>;
    /// list.
    async fn list(&self) -> Result<Vec<PImage>>;
    /// list_paginated.
    async fn list_paginated(&self, limit: usize, offset: usize) -> Result<Vec<PImage>>;
    /// count.
    async fn count(&self) -> Result<usize>;
}

// --- Phenotyping: Ontology ---
#[derive(Debug, Clone, Serialize, Deserialize, ts_rs::TS, utoipa::ToSchema)]
#[ts(export)]
/// Ontology.
pub struct Ontology {
    /// id.
    pub id: Uuid,
    /// name.
    pub name: String,
    /// version.
    pub version: Option<String>,
}
#[derive(Debug, Deserialize, ts_rs::TS, utoipa::ToSchema)]
#[ts(export)]
/// RegisterOntology.
pub struct RegisterOntology {
    /// name.
    pub name: String,
    /// version.
    pub version: Option<String>,
}
#[async_trait]
/// OntologyStore.
pub trait OntologyStore: Send + Sync {
    /// register.
    async fn register(&self, input: RegisterOntology) -> Result<Ontology>;
    /// get.
    async fn get(&self, id: Uuid) -> Result<Ontology>;
    /// list.
    async fn list(&self) -> Result<Vec<Ontology>>;
    /// list_paginated.
    async fn list_paginated(&self, limit: usize, offset: usize) -> Result<Vec<Ontology>>;
    /// count.
    async fn count(&self) -> Result<usize>;
}

// --- Core: CommonCropName ---
#[derive(Debug, Clone, Serialize, Deserialize, ts_rs::TS, utoipa::ToSchema)]
#[ts(export)]
/// CommonCropName.
pub struct CommonCropName {
    /// id.
    pub id: Uuid,
    /// name.
    pub name: String,
}
#[derive(Debug, Deserialize, ts_rs::TS, utoipa::ToSchema)]
#[ts(export)]
/// RegisterCommonCropName.
pub struct RegisterCommonCropName {
    /// name.
    pub name: String,
}
#[async_trait]
/// CommonCropNameStore.
pub trait CommonCropNameStore: Send + Sync {
    /// register.
    async fn register(&self, input: RegisterCommonCropName) -> Result<CommonCropName>;
    /// get.
    async fn get(&self, id: Uuid) -> Result<CommonCropName>;
    /// list.
    async fn list(&self) -> Result<Vec<CommonCropName>>;
}

// --- Germplasm: GermplasmAttribute ---
#[derive(Debug, Clone, Serialize, Deserialize, ts_rs::TS, utoipa::ToSchema)]
#[ts(export)]
/// GermplasmAttribute.
pub struct GermplasmAttribute {
    /// id.
    pub id: Uuid,
    /// tenant_id.
    pub tenant_id: Uuid,
    /// name.
    pub name: String,
    /// data_type.
    pub data_type: Option<String>,
}
#[derive(Debug, Deserialize, ts_rs::TS, utoipa::ToSchema)]
#[ts(export)]
/// RegisterGermplasmAttribute.
pub struct RegisterGermplasmAttribute {
    /// name.
    pub name: String,
    /// data_type.
    pub data_type: Option<String>,
}
#[async_trait]
/// GermplasmAttributeStore.
pub trait GermplasmAttributeStore: Send + Sync {
    /// register.
    async fn register(
        &self,
        tenant_id: Uuid,
        input: RegisterGermplasmAttribute,
    ) -> Result<GermplasmAttribute>;
    /// get.
    async fn get(&self, tenant_id: Uuid, id: Uuid) -> Result<GermplasmAttribute>;
    /// list.
    async fn list(&self) -> Result<Vec<GermplasmAttribute>>;
    /// list_by_tenant.
    async fn list_by_tenant(&self, tenant_id: Uuid) -> Result<Vec<GermplasmAttribute>> {
        Ok(self
            .list()
            .await?
            .into_iter()
            .filter(|a| a.tenant_id == tenant_id)
            .collect())
    }
    /// list_paginated.
    async fn list_paginated(
        &self,
        tenant_id: Uuid,
        limit: usize,
        offset: usize,
    ) -> Result<Vec<GermplasmAttribute>>;
    /// count.
    async fn count(&self, tenant_id: Uuid) -> Result<usize>;
}

// --- Germplasm: GermplasmAttributeValue ---
#[derive(Debug, Clone, Serialize, Deserialize, ts_rs::TS, utoipa::ToSchema)]
#[ts(export)]
/// GermplasmAttributeValue.
pub struct GermplasmAttributeValue {
    /// id.
    pub id: Uuid,
    /// tenant_id.
    pub tenant_id: Uuid,
    /// germplasm_id.
    pub germplasm_id: Uuid,
    /// attribute_id.
    pub attribute_id: Uuid,
    /// value.
    pub value: Option<String>,
}
#[derive(Debug, Deserialize, ts_rs::TS, utoipa::ToSchema)]
#[ts(export)]
/// RegisterGermplasmAttributeValue.
pub struct RegisterGermplasmAttributeValue {
    /// germplasm_id.
    pub germplasm_id: Uuid,
    /// attribute_id.
    pub attribute_id: Uuid,
    /// value.
    pub value: Option<String>,
}
#[async_trait]
/// GermplasmAttributeValueStore.
pub trait GermplasmAttributeValueStore: Send + Sync {
    /// register.
    async fn register(
        &self,
        tenant_id: Uuid,
        input: RegisterGermplasmAttributeValue,
    ) -> Result<GermplasmAttributeValue>;
    /// get.
    async fn get(&self, tenant_id: Uuid, id: Uuid) -> Result<GermplasmAttributeValue>;
    /// list.
    async fn list(&self) -> Result<Vec<GermplasmAttributeValue>>;
    /// list_by_tenant.
    async fn list_by_tenant(&self, tenant_id: Uuid) -> Result<Vec<GermplasmAttributeValue>> {
        Ok(self
            .list()
            .await?
            .into_iter()
            .filter(|v| v.tenant_id == tenant_id)
            .collect())
    }
    /// list_paginated.
    async fn list_paginated(
        &self,
        tenant_id: Uuid,
        limit: usize,
        offset: usize,
    ) -> Result<Vec<GermplasmAttributeValue>>;
    /// count.
    async fn count(&self, tenant_id: Uuid) -> Result<usize>;
}

// --- Germplasm: CrossingProject ---
#[derive(Debug, Clone, Serialize, Deserialize, ts_rs::TS, utoipa::ToSchema)]
#[ts(export)]
/// CrossingProject.
pub struct CrossingProject {
    /// id.
    pub id: Uuid,
    /// tenant_id.
    pub tenant_id: Uuid,
    /// name.
    pub name: String,
    /// program_id.
    pub program_id: Option<Uuid>,
}
#[derive(Debug, Deserialize, ts_rs::TS, utoipa::ToSchema)]
#[ts(export)]
/// RegisterCrossingProject.
pub struct RegisterCrossingProject {
    /// name.
    pub name: String,
    /// program_id.
    pub program_id: Option<Uuid>,
}
#[async_trait]
/// CrossingProjectStore.
pub trait CrossingProjectStore: Send + Sync {
    /// register.
    async fn register(
        &self,
        tenant_id: Uuid,
        input: RegisterCrossingProject,
    ) -> Result<CrossingProject>;
    /// get.
    async fn get(&self, tenant_id: Uuid, id: Uuid) -> Result<CrossingProject>;
    /// list.
    async fn list(&self) -> Result<Vec<CrossingProject>>;
    /// list_by_tenant.
    async fn list_by_tenant(&self, tenant_id: Uuid) -> Result<Vec<CrossingProject>> {
        Ok(self
            .list()
            .await?
            .into_iter()
            .filter(|c| c.tenant_id == tenant_id)
            .collect())
    }
    /// list_paginated.
    async fn list_paginated(
        &self,
        tenant_id: Uuid,
        limit: usize,
        offset: usize,
    ) -> Result<Vec<CrossingProject>>;
    /// count.
    async fn count(&self, tenant_id: Uuid) -> Result<usize>;
}

// --- Germplasm: PlannedCross ---
#[derive(Debug, Clone, Serialize, Deserialize, ts_rs::TS, utoipa::ToSchema)]
#[ts(export)]
/// PlannedCross.
pub struct PlannedCross {
    /// id.
    pub id: Uuid,
    /// tenant_id.
    pub tenant_id: Uuid,
    /// crossing_project_id.
    pub crossing_project_id: Option<Uuid>,
    /// parent1_id.
    pub parent1_id: Option<Uuid>,
    /// parent2_id.
    pub parent2_id: Option<Uuid>,
}
#[derive(Debug, Deserialize, ts_rs::TS, utoipa::ToSchema)]
#[ts(export)]
/// RegisterPlannedCross.
pub struct RegisterPlannedCross {
    /// crossing_project_id.
    pub crossing_project_id: Option<Uuid>,
    /// parent1_id.
    pub parent1_id: Option<Uuid>,
    /// parent2_id.
    pub parent2_id: Option<Uuid>,
}
#[async_trait]
/// PlannedCrossStore.
pub trait PlannedCrossStore: Send + Sync {
    /// register.
    async fn register(&self, tenant_id: Uuid, input: RegisterPlannedCross) -> Result<PlannedCross>;
    /// get.
    async fn get(&self, tenant_id: Uuid, id: Uuid) -> Result<PlannedCross>;
    /// list.
    async fn list(&self) -> Result<Vec<PlannedCross>>;
    /// list_by_tenant.
    async fn list_by_tenant(&self, tenant_id: Uuid) -> Result<Vec<PlannedCross>> {
        Ok(self
            .list()
            .await?
            .into_iter()
            .filter(|p| p.tenant_id == tenant_id)
            .collect())
    }
    /// list_paginated.
    async fn list_paginated(
        &self,
        tenant_id: Uuid,
        limit: usize,
        offset: usize,
    ) -> Result<Vec<PlannedCross>>;
    /// count.
    async fn count(&self, tenant_id: Uuid) -> Result<usize>;
}

// --- Phenotyping: Event ---
#[derive(Debug, Clone, Serialize, Deserialize, ts_rs::TS, utoipa::ToSchema)]
#[ts(export)]
/// PEvent.
pub struct PEvent {
    /// id.
    pub id: Uuid,
    /// tenant_id.
    pub tenant_id: Uuid,
    /// name.
    pub name: String,
    /// event_type.
    pub event_type: Option<String>,
    /// observation_unit_id.
    pub observation_unit_id: Option<Uuid>,
}
#[derive(Debug, Deserialize, ts_rs::TS, utoipa::ToSchema)]
#[ts(export)]
/// RegisterPEvent.
pub struct RegisterPEvent {
    /// name.
    pub name: String,
    /// event_type.
    pub event_type: Option<String>,
    /// observation_unit_id.
    pub observation_unit_id: Option<Uuid>,
}
#[async_trait]
/// PEventStore.
pub trait PEventStore: Send + Sync {
    /// register.
    async fn register(&self, tenant_id: Uuid, input: RegisterPEvent) -> Result<PEvent>;
    /// get.
    async fn get(&self, tenant_id: Uuid, id: Uuid) -> Result<PEvent>;
    /// list.
    async fn list(&self) -> Result<Vec<PEvent>>;
    /// list_by_tenant.
    async fn list_by_tenant(&self, tenant_id: Uuid) -> Result<Vec<PEvent>>;
    /// list_paginated.
    async fn list_paginated(
        &self,
        tenant_id: Uuid,
        limit: usize,
        offset: usize,
    ) -> Result<Vec<PEvent>>;
    /// count.
    async fn count(&self, tenant_id: Uuid) -> Result<usize>;
}

// --- Genotyping: ReferenceSet ---
#[derive(Debug, Clone, Serialize, Deserialize, ts_rs::TS, utoipa::ToSchema)]
#[ts(export)]
/// ReferenceSet.
pub struct ReferenceSet {
    /// id.
    pub id: Uuid,
    /// ownership_scope: "platform" or "tenant".
    pub ownership_scope: String,
    /// owner_tenant_id (null for platform-owned).
    pub owner_tenant_id: Option<Uuid>,
    /// name.
    pub name: String,
    /// Permanent identifier supplied for this assembly version.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub assembly_pui: Option<String>,
    /// HTTPS location of the source assembly report.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub source_uri: Option<String>,
    /// SHA-256 of the exact source assembly report bytes.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub source_sha256: Option<String>,
}
#[derive(Debug, Deserialize, ts_rs::TS, utoipa::ToSchema)]
#[ts(export)]
/// RegisterReferenceSet.
pub struct RegisterReferenceSet {
    /// name.
    pub name: String,
    /// Optional permanent identifier of the exact assembly version.
    #[ts(optional)]
    pub assembly_pui: Option<String>,
    /// Optional HTTPS source report, supplied with its digest and assembly PUI.
    #[ts(optional)]
    pub source_uri: Option<String>,
    /// Optional lowercase SHA-256 of the source report bytes.
    #[ts(optional)]
    pub source_sha256: Option<String>,
}
#[derive(Debug, Clone, Serialize, Deserialize, ts_rs::TS, utoipa::ToSchema)]
#[ts(export)]
/// ReferenceSetShare.
pub struct ReferenceSetShare {
    /// id.
    pub id: Uuid,
    /// reference_set_id.
    pub reference_set_id: Uuid,
    /// owner_tenant_id.
    pub owner_tenant_id: Uuid,
    /// recipient_tenant_id.
    pub recipient_tenant_id: Uuid,
    /// granted_by.
    pub granted_by: Option<Uuid>,
    /// created_at (unix seconds).
    pub created_at: i64,
    /// status: "active" or "revoked".
    pub status: String,
}
#[derive(Debug, Deserialize, ts_rs::TS, utoipa::ToSchema)]
#[ts(export)]
/// RegisterReferenceSetShare.
pub struct RegisterReferenceSetShare {
    /// reference_set_id.
    pub reference_set_id: Uuid,
    /// recipient_tenant_id.
    pub recipient_tenant_id: Uuid,
}
#[async_trait]
/// ReferenceSetStore.
pub trait ReferenceSetStore: Send + Sync {
    /// register.
    async fn register(
        &self,
        tenant_id: Option<Uuid>,
        scope: String,
        input: RegisterReferenceSet,
    ) -> Result<ReferenceSet>;
    /// get.
    async fn get(&self, id: Uuid) -> Result<ReferenceSet>;
    /// get_visible.
    async fn get_visible(&self, tenant_id: Option<Uuid>, id: Uuid) -> Result<ReferenceSet> {
        let r = self.get(id).await?;
        if r.ownership_scope == "platform" || r.owner_tenant_id == tenant_id {
            Ok(r)
        } else {
            // sharing checked by impl override ideally; default denies
            Err(ContractError::NotFound)
        }
    }
    /// list.
    async fn list(&self) -> Result<Vec<ReferenceSet>>;
    /// list_visible.
    async fn list_visible(&self, tenant_id: Option<Uuid>) -> Result<Vec<ReferenceSet>>;
    /// grant share.
    async fn grant_share(
        &self,
        owner_tenant_id: Uuid,
        granted_by: Option<Uuid>,
        input: RegisterReferenceSetShare,
    ) -> Result<ReferenceSetShare>;
    /// revoke share.
    async fn revoke_share(
        &self,
        owner_tenant_id: Uuid,
        reference_set_id: Uuid,
        recipient_tenant_id: Uuid,
    ) -> Result<()>;
    /// list shares.
    async fn list_shares(
        &self,
        owner_tenant_id: Uuid,
        reference_set_id: Uuid,
    ) -> Result<Vec<ReferenceSetShare>>;
    /// has active share.
    async fn has_share(&self, _recipient_tenant_id: Uuid, _reference_set_id: Uuid) -> Result<bool> {
        Ok(false)
    }
}

// --- Genotyping: GenomeMap ---
#[derive(Debug, Clone, Serialize, Deserialize, ts_rs::TS, utoipa::ToSchema)]
#[ts(export)]
/// GenomeMap.
pub struct GenomeMap {
    /// id.
    pub id: Uuid,
    /// ownership_scope: "platform" or "tenant".
    pub ownership_scope: String,
    /// owner_tenant_id (null for platform-owned).
    pub owner_tenant_id: Option<Uuid>,
    /// reference_set_id (parent).
    pub reference_set_id: Option<Uuid>,
    /// name.
    pub name: String,
    /// species.
    pub species: Option<String>,
}
#[derive(Debug, Deserialize, ts_rs::TS, utoipa::ToSchema)]
#[ts(export)]
/// RegisterGenomeMap.
pub struct RegisterGenomeMap {
    /// name.
    pub name: String,
    /// species.
    pub species: Option<String>,
    /// reference_set_id (parent).
    pub reference_set_id: Option<Uuid>,
}
#[async_trait]
/// GenomeMapStore.
pub trait GenomeMapStore: Send + Sync {
    /// register.
    async fn register(
        &self,
        tenant_id: Option<Uuid>,
        scope: String,
        input: RegisterGenomeMap,
    ) -> Result<GenomeMap>;
    /// get.
    async fn get(&self, id: Uuid) -> Result<GenomeMap>;
    /// get_visible.
    async fn get_visible(&self, tenant_id: Option<Uuid>, id: Uuid) -> Result<GenomeMap> {
        let g = self.get(id).await?;
        if g.ownership_scope == "platform" || g.owner_tenant_id == tenant_id {
            Ok(g)
        } else {
            Err(ContractError::NotFound)
        }
    }
    /// list.
    async fn list(&self) -> Result<Vec<GenomeMap>>;
    /// list_visible.
    async fn list_visible(&self, tenant_id: Option<Uuid>) -> Result<Vec<GenomeMap>>;
}

// --- Genotyping: VendorSample ---
#[derive(Debug, Clone, Serialize, Deserialize, ts_rs::TS, utoipa::ToSchema)]
#[ts(export)]
/// VendorSample.
pub struct VendorSample {
    /// id.
    pub id: Uuid,
    /// tenant_id.
    pub tenant_id: Uuid,
    /// name.
    pub name: String,
    /// order_id.
    pub order_id: Option<String>,
    /// status.
    pub status: Option<String>,
}
#[derive(Debug, Deserialize, ts_rs::TS, utoipa::ToSchema)]
#[ts(export)]
/// RegisterVendorSample.
pub struct RegisterVendorSample {
    /// name.
    pub name: String,
    /// order_id.
    pub order_id: Option<String>,
    /// status.
    pub status: Option<String>,
}
#[async_trait]
/// VendorSampleStore.
pub trait VendorSampleStore: Send + Sync {
    /// register.
    async fn register(&self, tenant_id: Uuid, input: RegisterVendorSample) -> Result<VendorSample>;
    /// get.
    async fn get(&self, tenant_id: Uuid, id: Uuid) -> Result<VendorSample>;
    /// list.
    async fn list(&self) -> Result<Vec<VendorSample>>;
    /// list_by_tenant.
    async fn list_by_tenant(&self, tenant_id: Uuid) -> Result<Vec<VendorSample>>;
    /// list_paginated.
    async fn list_paginated(
        &self,
        tenant_id: Uuid,
        limit: usize,
        offset: usize,
    ) -> Result<Vec<VendorSample>>;
    /// count.
    async fn count(&self, tenant_id: Uuid) -> Result<usize>;
}

// --- Genotyping: AlleleMatrix ---
#[derive(Debug, Clone, Serialize, Deserialize, ts_rs::TS, utoipa::ToSchema)]
#[ts(export)]
/// AlleleMatrix.
pub struct AlleleMatrix {
    /// id.
    pub id: Uuid,
    /// tenant_id.
    pub tenant_id: Uuid,
    /// name.
    pub name: String,
    /// data.
    pub data: Option<String>,
}
#[derive(Debug, Deserialize, ts_rs::TS, utoipa::ToSchema)]
#[ts(export)]
/// RegisterAlleleMatrix.
pub struct RegisterAlleleMatrix {
    /// name.
    pub name: String,
    /// data.
    pub data: Option<String>,
}
#[async_trait]
/// AlleleMatrixStore.
pub trait AlleleMatrixStore: Send + Sync {
    /// register.
    async fn register(&self, tenant_id: Uuid, input: RegisterAlleleMatrix) -> Result<AlleleMatrix>;
    /// get.
    async fn get(&self, tenant_id: Uuid, id: Uuid) -> Result<AlleleMatrix>;
    /// list.
    async fn list(&self) -> Result<Vec<AlleleMatrix>>;
    /// list_by_tenant.
    async fn list_by_tenant(&self, tenant_id: Uuid) -> Result<Vec<AlleleMatrix>>;
    /// list_paginated.
    async fn list_paginated(
        &self,
        tenant_id: Uuid,
        limit: usize,
        offset: usize,
    ) -> Result<Vec<AlleleMatrix>>;
    /// count.
    async fn count(&self, tenant_id: Uuid) -> Result<usize>;
}

// --- Genotyping: MarkerPosition ---
#[derive(Debug, Clone, Serialize, Deserialize, ts_rs::TS, utoipa::ToSchema)]
#[ts(export)]
/// MarkerPosition.
pub struct MarkerPosition {
    /// id.
    pub id: Uuid,
    /// tenant_id.
    pub tenant_id: Uuid,
    /// variant_id.
    pub variant_id: Option<Uuid>,
    /// map_id.
    pub map_id: Option<Uuid>,
    /// linkage_group_name.
    pub linkage_group_name: Option<String>,
    /// position.
    pub position: Option<f64>,
}
#[derive(Debug, Deserialize, ts_rs::TS, utoipa::ToSchema)]
#[ts(export)]
/// RegisterMarkerPosition.
pub struct RegisterMarkerPosition {
    /// variant_id.
    pub variant_id: Option<Uuid>,
    /// map_id.
    pub map_id: Option<Uuid>,
    /// linkage_group_name.
    pub linkage_group_name: Option<String>,
    /// position.
    pub position: Option<f64>,
}
#[async_trait]
/// MarkerPositionStore.
pub trait MarkerPositionStore: Send + Sync {
    /// register.
    async fn register(
        &self,
        tenant_id: Uuid,
        input: RegisterMarkerPosition,
    ) -> Result<MarkerPosition>;
    /// get.
    async fn get(&self, tenant_id: Uuid, id: Uuid) -> Result<MarkerPosition>;
    /// list.
    async fn list(&self) -> Result<Vec<MarkerPosition>>;
    /// list_by_tenant.
    async fn list_by_tenant(&self, tenant_id: Uuid) -> Result<Vec<MarkerPosition>>;
    /// list_paginated.
    async fn list_paginated(
        &self,
        tenant_id: Uuid,
        limit: usize,
        offset: usize,
    ) -> Result<Vec<MarkerPosition>>;
    /// count.
    async fn count(&self, tenant_id: Uuid) -> Result<usize>;
}

// --- Graph: ancestry ---
#[derive(Debug, Clone, Serialize, Deserialize)]
/// GraphAncestor.
pub struct GraphAncestor {
    /// id.
    pub id: uuid::Uuid,
    /// depth.
    pub depth: u8,
}

#[async_trait]
/// GraphStore.
pub trait GraphStore: Send + Sync {
    /// project_pedigree.
    async fn project_pedigree(&self, tenant_id: uuid::Uuid) -> Result<()>;
    /// ancestry.
    async fn ancestry(
        &self,
        tenant_id: uuid::Uuid,
        germplasm_id: uuid::Uuid,
        max_depth: u8,
    ) -> Result<Vec<GraphAncestor>>;
    /// descendants.
    async fn descendants(
        &self,
        tenant_id: uuid::Uuid,
        germplasm_id: uuid::Uuid,
        max_depth: u8,
    ) -> Result<Vec<GraphAncestor>>;
}
