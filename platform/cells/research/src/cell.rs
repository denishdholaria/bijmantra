use bij_kernel::{Activation, Denial, RequestContext, admit_read, admit_write};

use crate::store::{CommitOutcome, ResearchStore};
use crate::types::{
    ASSET_REGISTERED_ACTION, AssetEntry, AssetRegister, PROMOTION_RECORDED_ACTION, PromotionEntry,
    PromotionFilter, PromotionRegister, PublicId, RESEARCH_CAPABILITY, RESEARCH_SCHEMA, RecordCode,
    RecordFilter,
};

const MAX_PAGE_SIZE: u64 = 200;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RegisterOutcome<T> {
    Applied(T),
    Replayed(T),
}

pub struct ResearchCell<S> {
    activation: Activation,
    store: S,
}

impl<S: ResearchStore> ResearchCell<S> {
    pub fn new(activation: Activation, store: S) -> Self {
        Self { activation, store }
    }

    pub fn activation(&self) -> &Activation {
        &self.activation
    }

    /// Refresh the authority snapshot from the control plane. Identity never
    /// changes at runtime; epoch, lease, and autonomy state do.
    pub fn activate(&mut self, activation: Activation) {
        self.activation = activation;
    }

    pub fn store(&self) -> &S {
        &self.store
    }

    fn audit(
        request: &RequestContext,
        action: &str,
        public_id: crate::types::PublicId,
    ) -> AuditRow {
        AuditRow {
            tenant_id: request.tenant_id.clone(),
            actor_id: request.actor_id.to_string(),
            action: action.into(),
            public_id,
            local_append: true,
        }
    }

    pub async fn register_asset(
        &mut self,
        request: &RequestContext,
        command: AssetRegister,
    ) -> Result<RegisterOutcome<AssetEntry>, Denial> {
        admit_write(&self.activation, request)?;
        let audit = Self::audit(request, ASSET_REGISTERED_ACTION, command.public_id);
        let entry = AssetEntry {
            public_id: command.public_id,
            tenant_id: request.tenant_id.clone(),
            code: command.code.clone(),
            title: command.title.clone(),
            description: command.description.clone(),
            asset_kind: command.asset_kind.clone(),
            license: command.license.clone(),
            access: command.access.clone(),
            creators: command.creators.clone(),
            keywords: command.keywords.clone(),
            version: command.version.clone(),
            data_standard: command.data_standard.clone(),
            source_refs: command.source_refs.clone(),
            idempotency_key: command.idempotency_key.clone(),
            actor_id: request.actor_id.to_string(),
            schema_version: RESEARCH_SCHEMA.into(),
        };
        match self.store.register_asset_once(entry, audit).await? {
            CommitOutcome::Applied(committed) => Ok(RegisterOutcome::Applied(committed)),
            CommitOutcome::Replayed(existing) => Ok(RegisterOutcome::Replayed(existing)),
        }
    }

    pub async fn register_promotion(
        &mut self,
        request: &RequestContext,
        command: PromotionRegister,
    ) -> Result<RegisterOutcome<PromotionEntry>, Denial> {
        admit_write(&self.activation, request)?;
        // The asset ref must exist in-tenant. Stored opaque; this is an
        // existence gate, not a join and not a resolution.
        if !self
            .store
            .asset_exists(&request.tenant_id, command.asset_ref)
            .await?
        {
            return Err(Denial::InvalidInput);
        }
        let audit = Self::audit(request, PROMOTION_RECORDED_ACTION, command.public_id);
        let entry = PromotionEntry {
            public_id: command.public_id,
            tenant_id: request.tenant_id.clone(),
            code: command.code.clone(),
            name: command.name.clone(),
            asset_ref: command.asset_ref,
            decision: command.decision.clone(),
            notes: command.notes.clone(),
            idempotency_key: command.idempotency_key.clone(),
            actor_id: request.actor_id.to_string(),
            schema_version: RESEARCH_SCHEMA.into(),
        };
        match self.store.register_promotion_once(entry, audit).await? {
            CommitOutcome::Applied(committed) => Ok(RegisterOutcome::Applied(committed)),
            CommitOutcome::Replayed(existing) => Ok(RegisterOutcome::Replayed(existing)),
        }
    }

    pub async fn read_asset_page(
        &self,
        request: &RequestContext,
        filter: &RecordFilter,
        page: u64,
        page_size: u64,
    ) -> Result<RecordPage<AssetEntry>, Denial> {
        admit_read(&self.activation, request)?;
        let page_size = page_size.clamp(1, MAX_PAGE_SIZE);
        let page = page.max(1);
        let offset = (page - 1).saturating_mul(page_size);
        let entries = self
            .store
            .list_assets(&request.tenant_id, filter, page_size, offset)
            .await?;
        let total = self.store.count_assets(&request.tenant_id, filter).await?;
        Ok(RecordPage { entries, total })
    }

    pub async fn read_asset(
        &self,
        request: &RequestContext,
        public_id: PublicId,
    ) -> Result<Option<AssetEntry>, Denial> {
        admit_read(&self.activation, request)?;
        self.store
            .get_asset_by_public_id(&request.tenant_id, public_id)
            .await
    }

    pub async fn read_asset_by_code(
        &self,
        request: &RequestContext,
        code: &RecordCode,
    ) -> Result<Option<AssetEntry>, Denial> {
        admit_read(&self.activation, request)?;
        self.store.get_asset_by_code(&request.tenant_id, code).await
    }

    pub async fn read_promotion_page(
        &self,
        request: &RequestContext,
        filter: &PromotionFilter,
        page: u64,
        page_size: u64,
    ) -> Result<RecordPage<PromotionEntry>, Denial> {
        admit_read(&self.activation, request)?;
        let page_size = page_size.clamp(1, MAX_PAGE_SIZE);
        let page = page.max(1);
        let offset = (page - 1).saturating_mul(page_size);
        let entries = self
            .store
            .list_promotions(&request.tenant_id, filter, page_size, offset)
            .await?;
        let total = self
            .store
            .count_promotions(&request.tenant_id, filter)
            .await?;
        Ok(RecordPage { entries, total })
    }

    pub async fn read_promotion(
        &self,
        request: &RequestContext,
        public_id: PublicId,
    ) -> Result<Option<PromotionEntry>, Denial> {
        admit_read(&self.activation, request)?;
        self.store
            .get_promotion_by_public_id(&request.tenant_id, public_id)
            .await
    }

    pub async fn read_promotion_by_code(
        &self,
        request: &RequestContext,
        code: &RecordCode,
    ) -> Result<Option<PromotionEntry>, Denial> {
        admit_read(&self.activation, request)?;
        self.store
            .get_promotion_by_code(&request.tenant_id, code)
            .await
    }
}

/// One page of a tenant's record registry plus the total under the same
/// filter. Entries arrive ordered by code.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RecordPage<T> {
    pub entries: Vec<T>,
    pub total: u64,
}

impl ResearchCell<crate::store::MemoryStore> {
    pub fn capability_id() -> &'static str {
        RESEARCH_CAPABILITY
    }
}

use crate::types::AuditRow;

#[cfg(test)]
mod tests {
    use std::collections::{BTreeMap, BTreeSet};

    use bij_kernel::{
        Activation, ActorId, CapabilityId, CellTypeId, IdempotencyKey, InstanceId, RequestContext,
        ShardId, TenantId,
    };

    use super::*;
    use crate::store::MemoryStore;
    use crate::types::{AssetRegister, PromotionRegister, PublicId};

    fn setup() -> (ResearchCell<MemoryStore>, RequestContext) {
        let tenant = TenantId::parse("tenant.00").unwrap();
        let shard = ShardId::parse("shard.00").unwrap();
        let capability = CapabilityId::parse(RESEARCH_CAPABILITY).unwrap();
        let activation = Activation {
            cell_type_id: CellTypeId::parse(crate::CELL_TYPE_ID).unwrap(),
            instance_id: InstanceId::parse("instance.research.0").unwrap(),
            shard_id: shard.clone(),
            owned_capabilities: BTreeSet::from([capability.clone()]),
            tenant_home: BTreeMap::from([(tenant.clone(), shard)]),
            writer: true,
            epoch: 1,
            lease_expires_at: 1_000,
            autonomy_deadline: 900,
            control_plane_reachable: true,
            authority_ambiguous: false,
        };
        let request = RequestContext {
            tenant_id: tenant,
            actor_id: ActorId::parse("actor.1").unwrap(),
            capability_id: capability,
            permission: crate::RESEARCH_WRITE_PERMISSION.into(),
            data_scopes: BTreeSet::from(["organization".into()]),
            epoch: 1,
            now_secs: 10,
        };
        (
            ResearchCell::new(activation, MemoryStore::default()),
            request,
        )
    }

    fn asset_command(key: &str, code: &str) -> AssetRegister {
        AssetRegister::parse(
            PublicId::new_uuid7(),
            code,
            "Kharif 2024 yield dataset",
            Some("Plot-level yields".into()),
            "dataset",
            Some("CC-BY-4.0".into()),
            None,
            vec!["Dr. Rao".into()],
            vec!["yield".into(), "kharif".into()],
            Some("v1".into()),
            Some("BrAPI v2.1".into()),
            vec!["01999999-0000-7000-8000-000000000001".into()],
            IdempotencyKey::parse(key).unwrap(),
        )
        .unwrap()
    }

    fn promotion_command(key: &str, code: &str, asset_ref: PublicId) -> PromotionRegister {
        PromotionRegister::parse(
            PublicId::new_uuid7(),
            code,
            "Publish v1",
            asset_ref,
            "approve",
            Some("Reviewed by curator".into()),
            IdempotencyKey::parse(key).unwrap(),
        )
        .unwrap()
    }

    async fn asset_id(cell: &mut ResearchCell<MemoryStore>, request: &RequestContext) -> PublicId {
        match cell
            .register_asset(request, asset_command("chain-a-0001", "FAIR-24-001"))
            .await
            .unwrap()
        {
            RegisterOutcome::Applied(entry) => entry.public_id,
            RegisterOutcome::Replayed(_) => panic!("fresh asset must apply"),
        }
    }

    #[tokio::test]
    async fn accepted_chain_lands_two_records_and_audits() {
        let (mut cell, request) = setup();
        let asset_id = asset_id(&mut cell, &request).await;
        let outcome = cell
            .register_promotion(
                &request,
                promotion_command("chain-p-0001", "PUB-1", asset_id),
            )
            .await
            .unwrap();
        let entry = match outcome {
            RegisterOutcome::Applied(entry) => entry,
            RegisterOutcome::Replayed(_) => panic!("fresh promotion must apply"),
        };
        // The decision is stored verbatim; no workflow state is invented.
        assert_eq!(entry.decision, "approve");
        assert_eq!(entry.asset_ref, asset_id);
        assert_eq!(cell.store().audit_count(), 2);
    }

    #[tokio::test]
    async fn replay_returns_existing_without_second_audit() {
        let (mut cell, request) = setup();
        let first = cell
            .register_asset(&request, asset_command("asset-0001", "FAIR-24-001"))
            .await
            .unwrap();
        let second = cell
            .register_asset(&request, asset_command("asset-0001", "FAIR-24-001"))
            .await
            .unwrap();
        assert!(matches!(first, RegisterOutcome::Applied(_)));
        assert!(matches!(second, RegisterOutcome::Replayed(_)));
        assert_eq!(cell.store().audit_count(), 1);
    }

    #[tokio::test]
    async fn conflicting_payload_same_key_fails_closed() {
        let (mut cell, request) = setup();
        cell.register_asset(&request, asset_command("asset-0001", "FAIR-24-001"))
            .await
            .unwrap();
        let mut conflicting = asset_command("asset-0001", "FAIR-24-001");
        conflicting.title = "Rabi 2024 yield dataset".into();
        assert_eq!(
            cell.register_asset(&request, conflicting)
                .await
                .unwrap_err(),
            Denial::IdempotencyConflict
        );
        assert_eq!(cell.store().audit_count(), 1);
    }

    #[tokio::test]
    async fn duplicate_code_is_identity_collision() {
        let (mut cell, request) = setup();
        cell.register_asset(&request, asset_command("asset-0001", "FAIR-24-001"))
            .await
            .unwrap();
        let colliding = asset_command("asset-0002", "FAIR-24-001");
        assert_eq!(
            cell.register_asset(&request, colliding).await.unwrap_err(),
            Denial::InvalidInput
        );
        let duplicate = asset_command("asset-0003", "FAIR-24-001");
        assert_eq!(
            cell.register_asset(&request, duplicate).await.unwrap_err(),
            Denial::InvalidInput
        );
        assert_eq!(cell.store().audit_count(), 1);
    }

    #[tokio::test]
    async fn promotion_with_missing_asset_is_denied() {
        let (mut cell, request) = setup();
        let missing = PublicId::new_uuid7();
        assert_eq!(
            cell.register_promotion(
                &request,
                promotion_command("promo-miss-01", "PUB-X", missing)
            )
            .await
            .unwrap_err(),
            Denial::InvalidInput
        );
        // A promotion that survives the gate applies.
        let asset_id = asset_id(&mut cell, &request).await;
        assert!(
            cell.register_promotion(
                &request,
                promotion_command("promo-okay-01", "PUB-Y", asset_id)
            )
            .await
            .is_ok()
        );
        assert_eq!(cell.store().audit_count(), 2);
    }

    #[tokio::test]
    async fn cross_tenant_write_denied() {
        let (mut cell, mut request) = setup();
        request.tenant_id = TenantId::parse("tenant.99").unwrap();
        assert_eq!(
            cell.register_asset(&request, asset_command("asset-0001", "FAIR-24-001"))
                .await
                .unwrap_err(),
            Denial::TenantScope
        );
        assert_eq!(cell.store().audit_count(), 0);
    }

    #[tokio::test]
    async fn non_writer_denied() {
        let (mut cell, request) = setup();
        cell.activation.writer = false;
        assert_eq!(
            cell.register_asset(&request, asset_command("asset-0001", "FAIR-24-001"))
                .await
                .unwrap_err(),
            Denial::NotWriter
        );
    }

    #[tokio::test]
    async fn tenant_reads_own_registry_only() {
        let (mut cell, request) = setup();
        let command = asset_command("asset-0001", "FAIR-24-001");
        let public_id = command.public_id;
        cell.register_asset(&request, command).await.unwrap();

        let page = cell
            .read_asset_page(&request, &RecordFilter::default(), 1, 50)
            .await
            .unwrap();
        assert_eq!(page.entries.len(), 1);
        assert_eq!(page.total, 1);
        assert!(
            cell.read_asset(&request, public_id)
                .await
                .unwrap()
                .is_some()
        );
        assert!(
            cell.read_asset_by_code(&request, &RecordCode::parse("FAIR-24-001").unwrap())
                .await
                .unwrap()
                .is_some()
        );

        let mut foreign = request.clone();
        foreign.tenant_id = TenantId::parse("tenant.99").unwrap();
        assert_eq!(
            cell.read_asset_page(&foreign, &RecordFilter::default(), 1, 50)
                .await
                .unwrap_err(),
            Denial::TenantScope
        );
    }

    #[tokio::test]
    async fn list_orders_by_code_and_filters_by_prefix() {
        let (mut cell, request) = setup();
        cell.register_asset(&request, asset_command("a-ord-0001", "ZZ-9"))
            .await
            .unwrap();
        cell.register_asset(&request, asset_command("a-ord-0002", "AA-1"))
            .await
            .unwrap();
        cell.register_asset(&request, asset_command("a-ord-0003", "MM-5"))
            .await
            .unwrap();

        let page = cell
            .read_asset_page(&request, &RecordFilter::default(), 1, 50)
            .await
            .unwrap();
        let codes: Vec<_> = page
            .entries
            .iter()
            .map(|entry| entry.code.as_str().to_owned())
            .collect();
        assert_eq!(codes, vec!["AA-1", "MM-5", "ZZ-9"]);

        let filtered = cell
            .read_asset_page(
                &request,
                &RecordFilter {
                    search: Some("MM".into()),
                },
                1,
                50,
            )
            .await
            .unwrap();
        assert_eq!(filtered.total, 1);
        assert_eq!(filtered.entries[0].code.as_str(), "MM-5");
    }

    #[tokio::test]
    async fn promotion_list_filters_by_asset_code() {
        let (mut cell, request) = setup();
        let asset_id = asset_id(&mut cell, &request).await;
        cell.register_asset(&request, asset_command("asset-o-0002", "FAIR-24-002"))
            .await
            .unwrap();
        let asset2_id = cell
            .read_asset_by_code(&request, &RecordCode::parse("FAIR-24-002").unwrap())
            .await
            .unwrap()
            .unwrap()
            .public_id;
        cell.register_promotion(&request, promotion_command("promo-f-01", "PUB-A", asset_id))
            .await
            .unwrap();
        cell.register_promotion(
            &request,
            promotion_command("promo-f-02", "PUB-B", asset2_id),
        )
        .await
        .unwrap();

        let filtered = cell
            .read_promotion_page(
                &request,
                &PromotionFilter {
                    search: None,
                    asset_code: Some("FAIR-24-002".into()),
                },
                1,
                50,
            )
            .await
            .unwrap();
        assert_eq!(filtered.total, 1);
        assert_eq!(filtered.entries[0].code.as_str(), "PUB-B");
    }
}
