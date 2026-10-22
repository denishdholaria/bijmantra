use bij_kernel::{Activation, Denial, RequestContext, admit_read, admit_write};

use crate::store::{CommitOutcome, SeedlotStore};
use crate::types::{
    AdjustmentType, AuditRow, LedgerEntry, LotId, OutboxItem, PublicId,
    SEEDLOT_ADJUSTED_EVENT_KIND, SEEDLOT_CAPABILITY, SEEDLOT_OUTBOX_SCHEMA, SeedlotAdjust,
    SeedlotAdjustedEvent,
};

const LEDGER_SCHEMA: &str = "s18-ledger-schema-1";
const MAX_PAGE_SIZE: u64 = 200;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AdjustOutcome {
    Applied(LedgerEntry),
    Replayed(LedgerEntry),
}

pub struct SeedlotCell<S> {
    activation: Activation,
    store: S,
}

impl<S: SeedlotStore> SeedlotCell<S> {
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

    pub async fn adjust(
        &mut self,
        request: &RequestContext,
        command: SeedlotAdjust,
    ) -> Result<AdjustOutcome, Denial> {
        if command.reason.trim().is_empty() {
            return Err(Denial::InvalidInput);
        }
        admit_write(&self.activation, request)?;

        let audit = AuditRow {
            tenant_id: request.tenant_id.clone(),
            actor_id: request.actor_id.to_string(),
            action: SEEDLOT_ADJUSTED_EVENT_KIND.into(),
            public_id: command.public_id,
            local_append: true,
        };
        let payload = serde_json::to_value(SeedlotAdjustedEvent {
            public_id: command.public_id,
            tenant_id: request.tenant_id.clone(),
            lot_id: command.lot_id.clone(),
            quantity_scaled: command.quantity.scaled(),
            unit: command.unit,
            adjustment_type: command.adjustment_type,
            actor_id: request.actor_id.to_string(),
            reason: command.reason.clone(),
        })
        .map_err(|_| Denial::Storage)?;
        let outbox = OutboxItem {
            tenant_id: request.tenant_id.clone(),
            public_id: command.public_id,
            kind: SEEDLOT_ADJUSTED_EVENT_KIND.into(),
            schema_version: SEEDLOT_OUTBOX_SCHEMA.into(),
            position: 0,
            drained: false,
            payload,
        };
        let entry = LedgerEntry {
            public_id: command.public_id,
            tenant_id: request.tenant_id.clone(),
            lot_id: command.lot_id.clone(),
            quantity: command.quantity,
            unit: command.unit,
            adjustment_type: command.adjustment_type,
            idempotency_key: command.idempotency_key.clone(),
            actor_id: request.actor_id.to_string(),
            reason: command.reason.clone(),
            sequence: 0,
            schema_version: LEDGER_SCHEMA.into(),
        };

        let committed = match self.store.commit_once(entry, audit, outbox).await? {
            CommitOutcome::Applied(committed) => committed,
            CommitOutcome::Replayed(existing) => return Ok(AdjustOutcome::Replayed(existing)),
        };
        Ok(AdjustOutcome::Applied(committed))
    }

    pub async fn read_lot_page(
        &self,
        request: &RequestContext,
        lot: &LotId,
        filter: Option<AdjustmentType>,
        page: u64,
        page_size: u64,
    ) -> Result<LotPage, Denial> {
        admit_read(&self.activation, request)?;
        let page_size = page_size.clamp(1, MAX_PAGE_SIZE);
        let page = page.max(1);
        let offset = (page - 1).saturating_mul(page_size);
        let entries = self
            .store
            .list_for_lot(&request.tenant_id, lot, filter, page_size, offset)
            .await?;
        let total = self
            .store
            .count_for_lot(&request.tenant_id, lot, filter)
            .await?;
        Ok(LotPage { entries, total })
    }

    pub async fn read_adjustment(
        &self,
        request: &RequestContext,
        public_id: PublicId,
    ) -> Result<Option<LedgerEntry>, Denial> {
        admit_read(&self.activation, request)?;
        self.store
            .get_by_public_id(&request.tenant_id, public_id)
            .await
    }
}

/// One page of a lot's ledger plus the total under the same filter.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LotPage {
    pub entries: Vec<LedgerEntry>,
    pub total: u64,
}

impl SeedlotCell<crate::store::MemoryStore> {
    pub fn capability_id() -> &'static str {
        SEEDLOT_CAPABILITY
    }
}

#[cfg(test)]
mod tests {
    use std::collections::{BTreeMap, BTreeSet};

    use bij_kernel::{
        Activation, ActorId, CapabilityId, CellTypeId, IdempotencyKey, InstanceId, RequestContext,
        ShardId, TenantId,
    };

    use super::*;
    use crate::store::MemoryStore;
    use crate::types::{AdjustmentType, AdjustmentUnit, PublicId, Quantity};

    fn setup() -> (SeedlotCell<MemoryStore>, RequestContext, SeedlotAdjust) {
        let tenant = TenantId::parse("tenant.00").unwrap();
        let shard = ShardId::parse("shard.00").unwrap();
        let capability = CapabilityId::parse(SEEDLOT_CAPABILITY).unwrap();
        let activation = Activation {
            cell_type_id: CellTypeId::parse(crate::CELL_TYPE_ID).unwrap(),
            instance_id: InstanceId::parse("instance.seedlot.0").unwrap(),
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
            permission: crate::SEEDLOT_WRITE_PERMISSION.into(),
            data_scopes: BTreeSet::from(["organization".into(), "lot".into()]),
            epoch: 1,
            now_secs: 10,
        };
        let command = SeedlotAdjust {
            public_id: PublicId::new_uuid7(),
            lot_id: LotId::parse("lot.alpha").unwrap(),
            quantity: Quantity::from_scaled(2_500_000).unwrap(),
            unit: AdjustmentUnit::Grams,
            adjustment_type: AdjustmentType::Increase,
            idempotency_key: IdempotencyKey::parse("adjust-01").unwrap(),
            reason: "intake".into(),
        };
        (
            SeedlotCell::new(activation, MemoryStore::default()),
            request,
            command,
        )
    }

    #[tokio::test]
    async fn accepted_write_lands_three_rows() {
        let (mut cell, request, command) = setup();
        let outcome = cell.adjust(&request, command).await.unwrap();
        assert!(matches!(outcome, AdjustOutcome::Applied(_)));
        assert_eq!(cell.store().audit_count(), 1);
        assert_eq!(cell.store().outbox_undrained(), 1);
    }

    #[tokio::test]
    async fn replay_returns_existing_without_second_audit() {
        let (mut cell, request, command) = setup();
        let first = cell.adjust(&request, command.clone()).await.unwrap();
        let second = cell.adjust(&request, command).await.unwrap();
        assert!(matches!(first, AdjustOutcome::Applied(_)));
        assert!(matches!(second, AdjustOutcome::Replayed(_)));
        assert_eq!(cell.store().audit_count(), 1);
    }

    #[tokio::test]
    async fn conflicting_payload_same_key_fails_closed() {
        let (mut cell, request, mut command) = setup();
        cell.adjust(&request, command.clone()).await.unwrap();
        command.quantity = Quantity::from_scaled(1_000_000).unwrap();
        assert_eq!(
            cell.adjust(&request, command).await.unwrap_err(),
            Denial::IdempotencyConflict
        );
        assert_eq!(cell.store().audit_count(), 1);
    }

    #[tokio::test]
    async fn cross_tenant_write_denied() {
        let (mut cell, mut request, command) = setup();
        request.tenant_id = TenantId::parse("tenant.99").unwrap();
        assert_eq!(
            cell.adjust(&request, command).await.unwrap_err(),
            Denial::TenantScope
        );
        assert_eq!(cell.store().audit_count(), 0);
    }

    #[tokio::test]
    async fn non_writer_denied() {
        let (mut cell, request, command) = setup();
        cell.activation.writer = false;
        assert_eq!(
            cell.adjust(&request, command).await.unwrap_err(),
            Denial::NotWriter
        );
    }

    #[tokio::test]
    async fn tenant_can_read_own_lot_only() {
        let (mut cell, request, command) = setup();
        let lot = command.lot_id.clone();
        let public_id = command.public_id;
        cell.adjust(&request, command).await.unwrap();
        let page = cell
            .read_lot_page(&request, &lot, None, 1, 50)
            .await
            .unwrap();
        assert_eq!(page.entries.len(), 1);
        assert_eq!(page.total, 1);
        let detail = cell.read_adjustment(&request, public_id).await.unwrap();
        assert!(detail.is_some());

        let mut foreign = request.clone();
        foreign.tenant_id = TenantId::parse("tenant.99").unwrap();
        assert_eq!(
            cell.read_lot_page(&foreign, &lot, None, 1, 50)
                .await
                .unwrap_err(),
            Denial::TenantScope
        );
    }
}
