use bij_kernel::{Activation, Denial, RequestContext, admit_read, admit_write};

use crate::store::{CommitOutcome, OntologyStore};
use crate::types::{
    AuditRow, METHOD_REGISTERED_ACTION, MethodEntry, MethodRegister, ONTOLOGY_CAPABILITY,
    ONTOLOGY_SCHEMA, SCALE_REGISTERED_ACTION, ScaleEntry, ScaleRegister, TRAIT_REGISTERED_ACTION,
    TermCode, TermFilter, TraitEntry, TraitRegister, VARIABLE_REGISTERED_ACTION, VariableEntry,
    VariableFilter, VariableRegister,
};

const MAX_PAGE_SIZE: u64 = 200;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RegisterOutcome<T> {
    Applied(T),
    Replayed(T),
}

pub struct OntologyCell<S> {
    activation: Activation,
    store: S,
}

impl<S: OntologyStore> OntologyCell<S> {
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

    pub async fn register_trait(
        &mut self,
        request: &RequestContext,
        command: TraitRegister,
    ) -> Result<RegisterOutcome<TraitEntry>, Denial> {
        admit_write(&self.activation, request)?;
        let audit = Self::audit(request, TRAIT_REGISTERED_ACTION, command.public_id);
        let entry = TraitEntry {
            public_id: command.public_id,
            tenant_id: request.tenant_id.clone(),
            code: command.code.clone(),
            name: command.name.clone(),
            trait_class: command.trait_class.clone(),
            description: command.description.clone(),
            ontology_refs: command.ontology_refs.clone(),
            idempotency_key: command.idempotency_key.clone(),
            actor_id: request.actor_id.to_string(),
            schema_version: ONTOLOGY_SCHEMA.into(),
        };
        match self.store.register_trait_once(entry, audit).await? {
            CommitOutcome::Applied(committed) => Ok(RegisterOutcome::Applied(committed)),
            CommitOutcome::Replayed(existing) => Ok(RegisterOutcome::Replayed(existing)),
        }
    }

    pub async fn register_scale(
        &mut self,
        request: &RequestContext,
        command: ScaleRegister,
    ) -> Result<RegisterOutcome<ScaleEntry>, Denial> {
        admit_write(&self.activation, request)?;
        let audit = Self::audit(request, SCALE_REGISTERED_ACTION, command.public_id);
        let entry = ScaleEntry {
            public_id: command.public_id,
            tenant_id: request.tenant_id.clone(),
            code: command.code.clone(),
            name: command.name.clone(),
            datatype: command.datatype.clone(),
            decimal_places: command.decimal_places,
            valid_values: command.valid_values.clone(),
            unit: command.unit.clone(),
            idempotency_key: command.idempotency_key.clone(),
            actor_id: request.actor_id.to_string(),
            schema_version: ONTOLOGY_SCHEMA.into(),
        };
        match self.store.register_scale_once(entry, audit).await? {
            CommitOutcome::Applied(committed) => Ok(RegisterOutcome::Applied(committed)),
            CommitOutcome::Replayed(existing) => Ok(RegisterOutcome::Replayed(existing)),
        }
    }

    pub async fn register_method(
        &mut self,
        request: &RequestContext,
        command: MethodRegister,
    ) -> Result<RegisterOutcome<MethodEntry>, Denial> {
        admit_write(&self.activation, request)?;
        let audit = Self::audit(request, METHOD_REGISTERED_ACTION, command.public_id);
        let entry = MethodEntry {
            public_id: command.public_id,
            tenant_id: request.tenant_id.clone(),
            code: command.code.clone(),
            name: command.name.clone(),
            method_class: command.method_class.clone(),
            description: command.description.clone(),
            formula: command.formula.clone(),
            idempotency_key: command.idempotency_key.clone(),
            actor_id: request.actor_id.to_string(),
            schema_version: ONTOLOGY_SCHEMA.into(),
        };
        match self.store.register_method_once(entry, audit).await? {
            CommitOutcome::Applied(committed) => Ok(RegisterOutcome::Applied(committed)),
            CommitOutcome::Replayed(existing) => Ok(RegisterOutcome::Replayed(existing)),
        }
    }

    pub async fn register_variable(
        &mut self,
        request: &RequestContext,
        command: VariableRegister,
    ) -> Result<RegisterOutcome<VariableEntry>, Denial> {
        admit_write(&self.activation, request)?;
        // Component refs must exist in-tenant. The refs are stored opaque;
        // this is an existence gate, not a join and not a resolution.
        if !self
            .store
            .trait_exists(&request.tenant_id, command.trait_id)
            .await?
        {
            return Err(Denial::InvalidInput);
        }
        if !self
            .store
            .method_exists(&request.tenant_id, command.method_id)
            .await?
        {
            return Err(Denial::InvalidInput);
        }
        if !self
            .store
            .scale_exists(&request.tenant_id, command.scale_id)
            .await?
        {
            return Err(Denial::InvalidInput);
        }
        let audit = Self::audit(request, VARIABLE_REGISTERED_ACTION, command.public_id);
        let entry = VariableEntry {
            public_id: command.public_id,
            tenant_id: request.tenant_id.clone(),
            code: command.code.clone(),
            name: command.name.clone(),
            trait_id: command.trait_id,
            method_id: command.method_id,
            scale_id: command.scale_id,
            growth_stage: command.growth_stage.clone(),
            status: command.status.clone(),
            idempotency_key: command.idempotency_key.clone(),
            actor_id: request.actor_id.to_string(),
            schema_version: ONTOLOGY_SCHEMA.into(),
        };
        match self.store.register_variable_once(entry, audit).await? {
            CommitOutcome::Applied(committed) => Ok(RegisterOutcome::Applied(committed)),
            CommitOutcome::Replayed(existing) => Ok(RegisterOutcome::Replayed(existing)),
        }
    }

    pub async fn read_trait_page(
        &self,
        request: &RequestContext,
        filter: &TermFilter,
        page: u64,
        page_size: u64,
    ) -> Result<TermPage<TraitEntry>, Denial> {
        admit_read(&self.activation, request)?;
        let page_size = page_size.clamp(1, MAX_PAGE_SIZE);
        let page = page.max(1);
        let offset = (page - 1).saturating_mul(page_size);
        let entries = self
            .store
            .list_traits(&request.tenant_id, filter, page_size, offset)
            .await?;
        let total = self.store.count_traits(&request.tenant_id, filter).await?;
        Ok(TermPage { entries, total })
    }

    pub async fn read_trait(
        &self,
        request: &RequestContext,
        public_id: crate::types::PublicId,
    ) -> Result<Option<TraitEntry>, Denial> {
        admit_read(&self.activation, request)?;
        self.store
            .get_trait_by_public_id(&request.tenant_id, public_id)
            .await
    }

    pub async fn read_trait_by_code(
        &self,
        request: &RequestContext,
        code: &TermCode,
    ) -> Result<Option<TraitEntry>, Denial> {
        admit_read(&self.activation, request)?;
        self.store.get_trait_by_code(&request.tenant_id, code).await
    }

    pub async fn read_scale_page(
        &self,
        request: &RequestContext,
        filter: &TermFilter,
        page: u64,
        page_size: u64,
    ) -> Result<TermPage<ScaleEntry>, Denial> {
        admit_read(&self.activation, request)?;
        let page_size = page_size.clamp(1, MAX_PAGE_SIZE);
        let page = page.max(1);
        let offset = (page - 1).saturating_mul(page_size);
        let entries = self
            .store
            .list_scales(&request.tenant_id, filter, page_size, offset)
            .await?;
        let total = self.store.count_scales(&request.tenant_id, filter).await?;
        Ok(TermPage { entries, total })
    }

    pub async fn read_scale(
        &self,
        request: &RequestContext,
        public_id: crate::types::PublicId,
    ) -> Result<Option<ScaleEntry>, Denial> {
        admit_read(&self.activation, request)?;
        self.store
            .get_scale_by_public_id(&request.tenant_id, public_id)
            .await
    }

    pub async fn read_scale_by_code(
        &self,
        request: &RequestContext,
        code: &TermCode,
    ) -> Result<Option<ScaleEntry>, Denial> {
        admit_read(&self.activation, request)?;
        self.store.get_scale_by_code(&request.tenant_id, code).await
    }

    pub async fn read_method_page(
        &self,
        request: &RequestContext,
        filter: &TermFilter,
        page: u64,
        page_size: u64,
    ) -> Result<TermPage<MethodEntry>, Denial> {
        admit_read(&self.activation, request)?;
        let page_size = page_size.clamp(1, MAX_PAGE_SIZE);
        let page = page.max(1);
        let offset = (page - 1).saturating_mul(page_size);
        let entries = self
            .store
            .list_methods(&request.tenant_id, filter, page_size, offset)
            .await?;
        let total = self.store.count_methods(&request.tenant_id, filter).await?;
        Ok(TermPage { entries, total })
    }

    pub async fn read_method(
        &self,
        request: &RequestContext,
        public_id: crate::types::PublicId,
    ) -> Result<Option<MethodEntry>, Denial> {
        admit_read(&self.activation, request)?;
        self.store
            .get_method_by_public_id(&request.tenant_id, public_id)
            .await
    }

    pub async fn read_method_by_code(
        &self,
        request: &RequestContext,
        code: &TermCode,
    ) -> Result<Option<MethodEntry>, Denial> {
        admit_read(&self.activation, request)?;
        self.store
            .get_method_by_code(&request.tenant_id, code)
            .await
    }

    pub async fn read_variable_page(
        &self,
        request: &RequestContext,
        filter: &VariableFilter,
        page: u64,
        page_size: u64,
    ) -> Result<TermPage<VariableEntry>, Denial> {
        admit_read(&self.activation, request)?;
        let page_size = page_size.clamp(1, MAX_PAGE_SIZE);
        let page = page.max(1);
        let offset = (page - 1).saturating_mul(page_size);
        let entries = self
            .store
            .list_variables(&request.tenant_id, filter, page_size, offset)
            .await?;
        let total = self
            .store
            .count_variables(&request.tenant_id, filter)
            .await?;
        Ok(TermPage { entries, total })
    }

    pub async fn read_variable(
        &self,
        request: &RequestContext,
        public_id: crate::types::PublicId,
    ) -> Result<Option<VariableEntry>, Denial> {
        admit_read(&self.activation, request)?;
        self.store
            .get_variable_by_public_id(&request.tenant_id, public_id)
            .await
    }

    pub async fn read_variable_by_code(
        &self,
        request: &RequestContext,
        code: &TermCode,
    ) -> Result<Option<VariableEntry>, Denial> {
        admit_read(&self.activation, request)?;
        self.store
            .get_variable_by_code(&request.tenant_id, code)
            .await
    }
}

/// One page of a tenant's term registry plus the total under the same filter.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TermPage<T> {
    pub entries: Vec<T>,
    pub total: u64,
}

impl OntologyCell<crate::store::MemoryStore> {
    pub fn capability_id() -> &'static str {
        ONTOLOGY_CAPABILITY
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
    use crate::types::{MethodRegister, PublicId, ScaleRegister, TraitRegister, VariableRegister};

    fn setup() -> (OntologyCell<MemoryStore>, RequestContext) {
        let tenant = TenantId::parse("tenant.00").unwrap();
        let shard = ShardId::parse("shard.00").unwrap();
        let capability = CapabilityId::parse(ONTOLOGY_CAPABILITY).unwrap();
        let activation = Activation {
            cell_type_id: CellTypeId::parse(crate::CELL_TYPE_ID).unwrap(),
            instance_id: InstanceId::parse("instance.ontology.0").unwrap(),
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
            permission: crate::ONTOLOGY_WRITE_PERMISSION.into(),
            data_scopes: BTreeSet::from(["organization".into()]),
            epoch: 1,
            now_secs: 10,
        };
        (
            OntologyCell::new(activation, MemoryStore::default()),
            request,
        )
    }

    fn trait_command(key: &str, code: &str) -> TraitRegister {
        TraitRegister::parse(
            PublicId::new_uuid7(),
            code,
            "Plant height",
            "Morphological",
            Some("Height of the plant".into()),
            vec!["CO_334:000001".into()],
            IdempotencyKey::parse(key).unwrap(),
        )
        .unwrap()
    }

    fn scale_command(key: &str, code: &str) -> ScaleRegister {
        ScaleRegister::parse(
            PublicId::new_uuid7(),
            code,
            "Centimetres",
            "numeric",
            Some(2),
            None,
            Some("cm".into()),
            IdempotencyKey::parse(key).unwrap(),
        )
        .unwrap()
    }

    fn method_command(key: &str, code: &str) -> MethodRegister {
        MethodRegister::parse(
            PublicId::new_uuid7(),
            code,
            "Measuring tape",
            "Measurement",
            Some("Tape from ground".into()),
            None,
            IdempotencyKey::parse(key).unwrap(),
        )
        .unwrap()
    }

    async fn components(
        cell: &mut OntologyCell<MemoryStore>,
        request: &RequestContext,
    ) -> (PublicId, PublicId, PublicId) {
        let t = match cell
            .register_trait(request, trait_command("comp-t-01", "PH"))
            .await
            .unwrap()
        {
            RegisterOutcome::Applied(entry) => entry.public_id,
            RegisterOutcome::Replayed(_) => panic!("fresh trait must apply"),
        };
        let m = match cell
            .register_method(request, method_command("comp-m-01", "TAPE"))
            .await
            .unwrap()
        {
            RegisterOutcome::Applied(entry) => entry.public_id,
            RegisterOutcome::Replayed(_) => panic!("fresh method must apply"),
        };
        let s = match cell
            .register_scale(request, scale_command("comp-s-01", "CM"))
            .await
            .unwrap()
        {
            RegisterOutcome::Applied(entry) => entry.public_id,
            RegisterOutcome::Replayed(_) => panic!("fresh scale must apply"),
        };
        (t, m, s)
    }

    fn variable_command(
        key: &str,
        code: &str,
        trait_id: PublicId,
        method_id: PublicId,
        scale_id: PublicId,
    ) -> VariableRegister {
        VariableRegister::parse(
            PublicId::new_uuid7(),
            code,
            "Plant height in cm by tape",
            trait_id,
            method_id,
            scale_id,
            Some("Flowering".into()),
            None,
            IdempotencyKey::parse(key).unwrap(),
        )
        .unwrap()
    }

    #[tokio::test]
    async fn accepted_registrations_land_four_rows_and_audits() {
        let (mut cell, request) = setup();
        let (trait_id, method_id, scale_id) = components(&mut cell, &request).await;
        let outcome = cell
            .register_variable(
                &request,
                variable_command("var-reg-01", "PH_CM_TAPE", trait_id, method_id, scale_id),
            )
            .await
            .unwrap();
        assert!(matches!(outcome, RegisterOutcome::Applied(_)));
        assert_eq!(cell.store().audit_count(), 4);
    }

    #[tokio::test]
    async fn replay_returns_existing_without_second_audit() {
        let (mut cell, request) = setup();
        let first = cell
            .register_trait(&request, trait_command("trait-01", "PH"))
            .await
            .unwrap();
        let second = cell
            .register_trait(&request, trait_command("trait-01", "PH"))
            .await
            .unwrap();
        assert!(matches!(first, RegisterOutcome::Applied(_)));
        assert!(matches!(second, RegisterOutcome::Replayed(_)));
        assert_eq!(cell.store().audit_count(), 1);
    }

    #[tokio::test]
    async fn conflicting_payload_same_key_fails_closed() {
        let (mut cell, request) = setup();
        cell.register_trait(&request, trait_command("trait-01", "PH"))
            .await
            .unwrap();
        let mut conflicting = trait_command("trait-01", "PH");
        conflicting.name = "Grain yield".into();
        assert_eq!(
            cell.register_trait(&request, conflicting)
                .await
                .unwrap_err(),
            Denial::IdempotencyConflict
        );
        assert_eq!(cell.store().audit_count(), 1);
    }

    #[tokio::test]
    async fn duplicate_code_is_identity_collision() {
        let (mut cell, request) = setup();
        cell.register_trait(&request, trait_command("trait-01", "PH"))
            .await
            .unwrap();
        let colliding = trait_command("trait-02", "PH");
        assert_eq!(
            cell.register_trait(&request, colliding).await.unwrap_err(),
            Denial::InvalidInput
        );
        let duplicate = trait_command("trait-03", "PH");
        assert_eq!(
            cell.register_trait(&request, duplicate).await.unwrap_err(),
            Denial::InvalidInput
        );
        assert_eq!(cell.store().audit_count(), 1);
    }

    #[tokio::test]
    async fn variable_with_missing_component_is_denied() {
        let (mut cell, request) = setup();
        let (trait_id, method_id, scale_id) = components(&mut cell, &request).await;
        let missing = PublicId::new_uuid7();
        for command in [
            variable_command("var-miss-01", "V1", missing, method_id, scale_id),
            variable_command("var-miss-02", "V2", trait_id, missing, scale_id),
            variable_command("var-miss-03", "V3", trait_id, method_id, missing),
        ] {
            assert_eq!(
                cell.register_variable(&request, command).await.unwrap_err(),
                Denial::InvalidInput
            );
        }
        let missing_variable = cell
            .register_variable(
                &request,
                variable_command("var-ok-01", "V4", trait_id, method_id, scale_id),
            )
            .await;
        assert!(missing_variable.is_ok());
        assert_eq!(cell.store().audit_count(), 4);
    }

    #[tokio::test]
    async fn cross_tenant_write_denied() {
        let (mut cell, mut request) = setup();
        request.tenant_id = TenantId::parse("tenant.99").unwrap();
        assert_eq!(
            cell.register_trait(&request, trait_command("trait-01", "PH"))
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
            cell.register_trait(&request, trait_command("trait-01", "PH"))
                .await
                .unwrap_err(),
            Denial::NotWriter
        );
    }

    #[tokio::test]
    async fn tenant_reads_own_registry_only() {
        let (mut cell, request) = setup();
        let command = trait_command("trait-01", "PH");
        let public_id = command.public_id;
        cell.register_trait(&request, command).await.unwrap();

        let page = cell
            .read_trait_page(&request, &TermFilter::default(), 1, 50)
            .await
            .unwrap();
        assert_eq!(page.entries.len(), 1);
        assert_eq!(page.total, 1);
        assert!(
            cell.read_trait(&request, public_id)
                .await
                .unwrap()
                .is_some()
        );
        assert!(
            cell.read_trait_by_code(&request, &TermCode::parse("PH").unwrap())
                .await
                .unwrap()
                .is_some()
        );

        let mut foreign = request.clone();
        foreign.tenant_id = TenantId::parse("tenant.99").unwrap();
        assert_eq!(
            cell.read_trait_page(&foreign, &TermFilter::default(), 1, 50)
                .await
                .unwrap_err(),
            Denial::TenantScope
        );
    }

    #[tokio::test]
    async fn list_orders_by_code_and_filters_by_prefix() {
        let (mut cell, request) = setup();
        cell.register_trait(&request, trait_command("t-ord-01", "ZZ-9"))
            .await
            .unwrap();
        cell.register_trait(&request, trait_command("t-ord-02", "AA-1"))
            .await
            .unwrap();
        cell.register_trait(&request, trait_command("t-ord-03", "MM-5"))
            .await
            .unwrap();

        let page = cell
            .read_trait_page(&request, &TermFilter::default(), 1, 50)
            .await
            .unwrap();
        let codes: Vec<_> = page
            .entries
            .iter()
            .map(|entry| entry.code.as_str().to_owned())
            .collect();
        assert_eq!(codes, vec!["AA-1", "MM-5", "ZZ-9"]);

        let filtered = cell
            .read_trait_page(
                &request,
                &TermFilter {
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
    async fn variable_list_filters_by_trait_code() {
        let (mut cell, request) = setup();
        let (trait_id, method_id, scale_id) = components(&mut cell, &request).await;
        cell.register_trait(&request, trait_command("trait-gy-01", "GY"))
            .await
            .unwrap();
        let gy_id = cell
            .read_trait_by_code(&request, &TermCode::parse("GY").unwrap())
            .await
            .unwrap()
            .unwrap()
            .public_id;
        cell.register_variable(
            &request,
            variable_command("var-f-01", "V-PH", trait_id, method_id, scale_id),
        )
        .await
        .unwrap();
        cell.register_variable(
            &request,
            variable_command("var-f-02", "V-GY", gy_id, method_id, scale_id),
        )
        .await
        .unwrap();

        let filtered = cell
            .read_variable_page(
                &request,
                &VariableFilter {
                    search: None,
                    trait_code: Some("GY".into()),
                },
                1,
                50,
            )
            .await
            .unwrap();
        assert_eq!(filtered.total, 1);
        assert_eq!(filtered.entries[0].code.as_str(), "V-GY");
    }
}
