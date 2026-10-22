use bij_kernel::{Activation, Denial, RequestContext, admit_read, admit_write};

use crate::store::{CommitOutcome, PhenotypeStore};
use crate::types::{
    AuditRow, OBSERVATION_REGISTERED_ACTION, ObservationEntry, ObservationFilter,
    ObservationRegister, PHENOTYPE_CAPABILITY, PHENOTYPE_SCHEMA, RecordCode, RecordFilter,
    UNIT_REGISTERED_ACTION, UnitEntry, UnitRegister,
};

const MAX_PAGE_SIZE: u64 = 200;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RegisterOutcome<T> {
    Applied(T),
    Replayed(T),
}

pub struct PhenotypeCell<S> {
    activation: Activation,
    store: S,
}

impl<S: PhenotypeStore> PhenotypeCell<S> {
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

    pub async fn register_unit(
        &mut self,
        request: &RequestContext,
        command: UnitRegister,
    ) -> Result<RegisterOutcome<UnitEntry>, Denial> {
        admit_write(&self.activation, request)?;
        let audit = Self::audit(request, UNIT_REGISTERED_ACTION, command.public_id);
        let entry = UnitEntry {
            public_id: command.public_id,
            tenant_id: request.tenant_id.clone(),
            code: command.code.clone(),
            name: command.name.clone(),
            level: command.level.clone(),
            germplasm_ref: command.germplasm_ref,
            study_ref: command.study_ref,
            idempotency_key: command.idempotency_key.clone(),
            actor_id: request.actor_id.to_string(),
            schema_version: PHENOTYPE_SCHEMA.into(),
        };
        match self.store.register_unit_once(entry, audit).await? {
            CommitOutcome::Applied(committed) => Ok(RegisterOutcome::Applied(committed)),
            CommitOutcome::Replayed(existing) => Ok(RegisterOutcome::Replayed(existing)),
        }
    }

    pub async fn register_observation(
        &mut self,
        request: &RequestContext,
        command: ObservationRegister,
    ) -> Result<RegisterOutcome<ObservationEntry>, Denial> {
        admit_write(&self.activation, request)?;
        // The unit ref must exist in-tenant. Variable, germplasm, and study
        // refs live in other cells and stay opaque by invariant.
        if !self
            .store
            .unit_exists(&request.tenant_id, command.unit_ref)
            .await?
        {
            return Err(Denial::InvalidInput);
        }
        let audit = Self::audit(request, OBSERVATION_REGISTERED_ACTION, command.public_id);
        let entry = ObservationEntry {
            public_id: command.public_id,
            tenant_id: request.tenant_id.clone(),
            code: command.code.clone(),
            variable_ref: command.variable_ref,
            unit_ref: command.unit_ref,
            value: command.value.clone(),
            observed_at: command.observed_at.clone(),
            idempotency_key: command.idempotency_key.clone(),
            actor_id: request.actor_id.to_string(),
            schema_version: PHENOTYPE_SCHEMA.into(),
        };
        match self.store.register_observation_once(entry, audit).await? {
            CommitOutcome::Applied(committed) => Ok(RegisterOutcome::Applied(committed)),
            CommitOutcome::Replayed(existing) => Ok(RegisterOutcome::Replayed(existing)),
        }
    }

    pub async fn read_unit_page(
        &self,
        request: &RequestContext,
        filter: &RecordFilter,
        page: u64,
        page_size: u64,
    ) -> Result<RecordPage<UnitEntry>, Denial> {
        admit_read(&self.activation, request)?;
        let page_size = page_size.clamp(1, MAX_PAGE_SIZE);
        let page = page.max(1);
        let offset = (page - 1).saturating_mul(page_size);
        let entries = self
            .store
            .list_units(&request.tenant_id, filter, page_size, offset)
            .await?;
        let total = self.store.count_units(&request.tenant_id, filter).await?;
        Ok(RecordPage { entries, total })
    }

    pub async fn read_unit(
        &self,
        request: &RequestContext,
        public_id: crate::types::PublicId,
    ) -> Result<Option<UnitEntry>, Denial> {
        admit_read(&self.activation, request)?;
        self.store
            .get_unit_by_public_id(&request.tenant_id, public_id)
            .await
    }

    pub async fn read_unit_by_code(
        &self,
        request: &RequestContext,
        code: &RecordCode,
    ) -> Result<Option<UnitEntry>, Denial> {
        admit_read(&self.activation, request)?;
        self.store.get_unit_by_code(&request.tenant_id, code).await
    }

    pub async fn read_observation_page(
        &self,
        request: &RequestContext,
        filter: &ObservationFilter,
        page: u64,
        page_size: u64,
    ) -> Result<RecordPage<ObservationEntry>, Denial> {
        admit_read(&self.activation, request)?;
        let page_size = page_size.clamp(1, MAX_PAGE_SIZE);
        let page = page.max(1);
        let offset = (page - 1).saturating_mul(page_size);
        let entries = self
            .store
            .list_observations(&request.tenant_id, filter, page_size, offset)
            .await?;
        let total = self
            .store
            .count_observations(&request.tenant_id, filter)
            .await?;
        Ok(RecordPage { entries, total })
    }

    pub async fn read_observation(
        &self,
        request: &RequestContext,
        public_id: crate::types::PublicId,
    ) -> Result<Option<ObservationEntry>, Denial> {
        admit_read(&self.activation, request)?;
        self.store
            .get_observation_by_public_id(&request.tenant_id, public_id)
            .await
    }

    pub async fn read_observation_by_code(
        &self,
        request: &RequestContext,
        code: &RecordCode,
    ) -> Result<Option<ObservationEntry>, Denial> {
        admit_read(&self.activation, request)?;
        self.store
            .get_observation_by_code(&request.tenant_id, code)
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

impl PhenotypeCell<crate::store::MemoryStore> {
    pub fn capability_id() -> &'static str {
        PHENOTYPE_CAPABILITY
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
    use crate::types::{
        ObservationFilter, ObservationRegister, PublicId, RecordFilter, UnitRegister,
    };

    fn setup() -> (PhenotypeCell<MemoryStore>, RequestContext) {
        let tenant = TenantId::parse("tenant.00").unwrap();
        let shard = ShardId::parse("shard.00").unwrap();
        let capability = CapabilityId::parse(PHENOTYPE_CAPABILITY).unwrap();
        let activation = Activation {
            cell_type_id: CellTypeId::parse(crate::CELL_TYPE_ID).unwrap(),
            instance_id: InstanceId::parse("instance.phenotype.0").unwrap(),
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
            permission: crate::PHENOTYPE_WRITE_PERMISSION.into(),
            data_scopes: BTreeSet::from(["organization".into()]),
            epoch: 1,
            now_secs: 10,
        };
        (
            PhenotypeCell::new(activation, MemoryStore::default()),
            request,
        )
    }

    fn unit_command(key: &str, code: &str) -> UnitRegister {
        UnitRegister::parse(
            PublicId::new_uuid7(),
            code,
            "Northwest plot 12",
            Some("plot".into()),
            None,
            None,
            IdempotencyKey::parse(key).unwrap(),
        )
        .unwrap()
    }

    fn observation_command(
        key: &str,
        code: &str,
        variable_ref: PublicId,
        unit_ref: PublicId,
    ) -> ObservationRegister {
        ObservationRegister::parse(
            PublicId::new_uuid7(),
            code,
            variable_ref.as_uuid().to_string(),
            unit_ref.as_uuid().to_string(),
            "12.5",
            Some("2024-06-15T08:30:00Z".into()),
            IdempotencyKey::parse(key).unwrap(),
        )
        .unwrap()
    }

    async fn unit_id(cell: &mut PhenotypeCell<MemoryStore>, request: &RequestContext) -> PublicId {
        match cell
            .register_unit(request, unit_command("unit-chain-01", "PLOT-12"))
            .await
            .unwrap()
        {
            RegisterOutcome::Applied(entry) => entry.public_id,
            RegisterOutcome::Replayed(_) => panic!("fresh unit must apply"),
        }
    }

    #[tokio::test]
    async fn accepted_chain_lands_two_records_and_audits() {
        let (mut cell, request) = setup();
        let unit_id = unit_id(&mut cell, &request).await;
        let variable_ref = PublicId::new_uuid7();
        let outcome = cell
            .register_observation(
                &request,
                observation_command("obs-reg-01", "OBS-1", variable_ref, unit_id),
            )
            .await
            .unwrap();
        let entry = match outcome {
            RegisterOutcome::Applied(entry) => entry,
            RegisterOutcome::Replayed(_) => panic!("fresh observation must apply"),
        };
        // The cell stores the value and timestamp byte-identical, unparsed.
        assert_eq!(entry.value, "12.5");
        assert_eq!(entry.observed_at, Some("2024-06-15T08:30:00Z".into()));
        assert_eq!(entry.variable_ref, variable_ref);
        assert_eq!(cell.store().audit_count(), 2);
    }

    #[tokio::test]
    async fn replay_returns_existing_without_second_audit() {
        let (mut cell, request) = setup();
        let first = cell
            .register_unit(&request, unit_command("unit-reg-01", "PLOT-12"))
            .await
            .unwrap();
        let second = cell
            .register_unit(&request, unit_command("unit-reg-01", "PLOT-12"))
            .await
            .unwrap();
        assert!(matches!(first, RegisterOutcome::Applied(_)));
        assert!(matches!(second, RegisterOutcome::Replayed(_)));
        assert_eq!(cell.store().audit_count(), 1);
    }

    #[tokio::test]
    async fn conflicting_payload_same_key_fails_closed() {
        let (mut cell, request) = setup();
        cell.register_unit(&request, unit_command("unit-reg-01", "PLOT-12"))
            .await
            .unwrap();
        let mut conflicting = unit_command("unit-reg-01", "PLOT-12");
        conflicting.name = "Southeast plot 3".into();
        assert_eq!(
            cell.register_unit(&request, conflicting).await.unwrap_err(),
            Denial::IdempotencyConflict
        );
        assert_eq!(cell.store().audit_count(), 1);
    }

    #[tokio::test]
    async fn duplicate_code_is_identity_collision() {
        let (mut cell, request) = setup();
        cell.register_unit(&request, unit_command("unit-reg-01", "PLOT-12"))
            .await
            .unwrap();
        let colliding = unit_command("unit-reg-02", "PLOT-12");
        assert_eq!(
            cell.register_unit(&request, colliding).await.unwrap_err(),
            Denial::InvalidInput
        );
        let duplicate = unit_command("unit-reg-03", "PLOT-12");
        assert_eq!(
            cell.register_unit(&request, duplicate).await.unwrap_err(),
            Denial::InvalidInput
        );
        assert_eq!(cell.store().audit_count(), 1);
    }

    #[tokio::test]
    async fn observation_with_missing_unit_is_denied() {
        let (mut cell, request) = setup();
        let missing = PublicId::new_uuid7();
        let variable_ref = PublicId::new_uuid7();
        assert_eq!(
            cell.register_observation(
                &request,
                observation_command("obs-miss-01", "OBS-X", variable_ref, missing)
            )
            .await
            .unwrap_err(),
            Denial::InvalidInput
        );
        // A missing *variable* ref is not checked: cross-cell refs stay
        // opaque by invariant. The unit existing is enough to apply.
        let unit_id = unit_id(&mut cell, &request).await;
        assert!(
            cell.register_observation(
                &request,
                observation_command("obs-okay-01", "OBS-Y", missing, unit_id)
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
            cell.register_unit(&request, unit_command("unit-reg-01", "PLOT-12"))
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
            cell.register_unit(&request, unit_command("unit-reg-01", "PLOT-12"))
                .await
                .unwrap_err(),
            Denial::NotWriter
        );
    }

    #[tokio::test]
    async fn tenant_reads_own_registry_only() {
        let (mut cell, request) = setup();
        let command = unit_command("unit-reg-01", "PLOT-12");
        let public_id = command.public_id;
        cell.register_unit(&request, command).await.unwrap();

        let page = cell
            .read_unit_page(&request, &RecordFilter::default(), 1, 50)
            .await
            .unwrap();
        assert_eq!(page.entries.len(), 1);
        assert_eq!(page.total, 1);
        assert!(cell.read_unit(&request, public_id).await.unwrap().is_some());
        assert!(
            cell.read_unit_by_code(&request, &RecordCode::parse("PLOT-12").unwrap())
                .await
                .unwrap()
                .is_some()
        );

        let mut foreign = request.clone();
        foreign.tenant_id = TenantId::parse("tenant.99").unwrap();
        assert_eq!(
            cell.read_unit_page(&foreign, &RecordFilter::default(), 1, 50)
                .await
                .unwrap_err(),
            Denial::TenantScope
        );
    }

    #[tokio::test]
    async fn list_orders_by_code_and_filters_by_prefix() {
        let (mut cell, request) = setup();
        cell.register_unit(&request, unit_command("u-ord-01", "ZZ-9"))
            .await
            .unwrap();
        cell.register_unit(&request, unit_command("u-ord-02", "AA-1"))
            .await
            .unwrap();
        cell.register_unit(&request, unit_command("u-ord-03", "MM-5"))
            .await
            .unwrap();

        let page = cell
            .read_unit_page(&request, &RecordFilter::default(), 1, 50)
            .await
            .unwrap();
        let codes: Vec<_> = page
            .entries
            .iter()
            .map(|entry| entry.code.as_str().to_owned())
            .collect();
        assert_eq!(codes, vec!["AA-1", "MM-5", "ZZ-9"]);

        let filtered = cell
            .read_unit_page(
                &request,
                &RecordFilter {
                    search: Some("MM".into()),
                    study_ref: None,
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
    async fn observation_list_filters_by_unit_and_variable() {
        let (mut cell, request) = setup();
        let unit_a = unit_id(&mut cell, &request).await;
        let unit_b = match cell
            .register_unit(&request, unit_command("unit-f-02", "PLOT-13"))
            .await
            .unwrap()
        {
            RegisterOutcome::Applied(entry) => entry.public_id,
            RegisterOutcome::Replayed(_) => panic!("fresh unit must apply"),
        };
        let variable_a = PublicId::new_uuid7();
        let variable_b = PublicId::new_uuid7();
        cell.register_observation(
            &request,
            observation_command("obs-f-01", "OBS-A", variable_a, unit_a),
        )
        .await
        .unwrap();
        cell.register_observation(
            &request,
            observation_command("obs-f-02", "OBS-B", variable_b, unit_b),
        )
        .await
        .unwrap();

        let by_unit = cell
            .read_observation_page(
                &request,
                &ObservationFilter {
                    search: None,
                    unit_code: Some("PLOT-13".into()),
                    variable_ref: None,
                },
                1,
                50,
            )
            .await
            .unwrap();
        assert_eq!(by_unit.total, 1);
        assert_eq!(by_unit.entries[0].code.as_str(), "OBS-B");

        let by_variable = cell
            .read_observation_page(
                &request,
                &ObservationFilter {
                    search: None,
                    unit_code: None,
                    variable_ref: Some(variable_a.to_string()),
                },
                1,
                50,
            )
            .await
            .unwrap();
        assert_eq!(by_variable.total, 1);
        assert_eq!(by_variable.entries[0].code.as_str(), "OBS-A");
    }

    #[tokio::test]
    async fn unit_list_filters_by_study_ref_exact() {
        use crate::types::RecordFilter;

        let (mut cell, request) = setup();
        let study_a = PublicId::new_uuid7();
        let study_b = PublicId::new_uuid7();
        for (key, code, study) in [
            ("unit-study-f-01", "PLOT-A", Some(study_a)),
            ("unit-study-f-02", "PLOT-B", Some(study_b)),
            ("unit-study-f-03", "PLOT-C", None),
        ] {
            let mut command = unit_command(key, code);
            command.study_ref = study;
            cell.register_unit(&request, command).await.unwrap();
        }

        // Exact match on the stored opaque ref.
        let page = cell
            .read_unit_page(
                &request,
                &RecordFilter {
                    search: None,
                    study_ref: Some(study_a.to_string()),
                },
                1,
                50,
            )
            .await
            .unwrap();
        assert_eq!(page.total, 1);
        assert_eq!(page.entries[0].code.as_str(), "PLOT-A");

        // Unknown ref matches nothing, without error.
        let page = cell
            .read_unit_page(
                &request,
                &RecordFilter {
                    search: None,
                    study_ref: Some(PublicId::new_uuid7().to_string()),
                },
                1,
                50,
            )
            .await
            .unwrap();
        assert_eq!(page.total, 0);

        // Units without a study ref never match a present filter, and the
        // filter composes with the literal search.
        let page = cell
            .read_unit_page(
                &request,
                &RecordFilter {
                    search: Some("PLOT-".into()),
                    study_ref: Some(study_b.to_string()),
                },
                1,
                50,
            )
            .await
            .unwrap();
        assert_eq!(page.total, 1);
        assert_eq!(page.entries[0].code.as_str(), "PLOT-B");

        // Absent filter keeps the unfiltered registry (additive change).
        let page = cell
            .read_unit_page(&request, &RecordFilter::default(), 1, 50)
            .await
            .unwrap();
        assert_eq!(page.total, 3);
    }
}
