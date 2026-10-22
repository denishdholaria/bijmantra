use bij_kernel::{Activation, Denial, RequestContext, admit_read, admit_write};

use crate::store::{CommitOutcome, TrialStore};
use crate::types::{
    AuditRow, LOCATION_REGISTERED_ACTION, LocationEntry, LocationRegister,
    PROGRAM_REGISTERED_ACTION, ProgramEntry, ProgramRegister, RecordFilter,
    SEASON_REGISTERED_ACTION, STUDY_REGISTERED_ACTION, SeasonEntry, SeasonRegister, StudyEntry,
    StudyFilter, StudyRegister, TRIAL_CAPABILITY, TRIAL_REGISTERED_ACTION, TRIAL_SCHEMA, TrialCode,
    TrialEntry, TrialRegister,
};

const MAX_PAGE_SIZE: u64 = 200;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RegisterOutcome<T> {
    Applied(T),
    Replayed(T),
}

pub struct TrialCell<S> {
    activation: Activation,
    store: S,
}

impl<S: TrialStore> TrialCell<S> {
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

    pub async fn register_program(
        &mut self,
        request: &RequestContext,
        command: ProgramRegister,
    ) -> Result<RegisterOutcome<ProgramEntry>, Denial> {
        admit_write(&self.activation, request)?;
        let audit = Self::audit(request, PROGRAM_REGISTERED_ACTION, command.public_id);
        let entry = ProgramEntry {
            public_id: command.public_id,
            tenant_id: request.tenant_id.clone(),
            code: command.code.clone(),
            name: command.name.clone(),
            objective: command.objective.clone(),
            lead_person: command.lead_person.clone(),
            idempotency_key: command.idempotency_key.clone(),
            actor_id: request.actor_id.to_string(),
            schema_version: TRIAL_SCHEMA.into(),
        };
        match self.store.register_program_once(entry, audit).await? {
            CommitOutcome::Applied(committed) => Ok(RegisterOutcome::Applied(committed)),
            CommitOutcome::Replayed(existing) => Ok(RegisterOutcome::Replayed(existing)),
        }
    }

    pub async fn register_location(
        &mut self,
        request: &RequestContext,
        command: LocationRegister,
    ) -> Result<RegisterOutcome<LocationEntry>, Denial> {
        admit_write(&self.activation, request)?;
        let audit = Self::audit(request, LOCATION_REGISTERED_ACTION, command.public_id);
        let entry = LocationEntry {
            public_id: command.public_id,
            tenant_id: request.tenant_id.clone(),
            code: command.code.clone(),
            name: command.name.clone(),
            location_type: command.location_type.clone(),
            country_code: command.country_code.clone(),
            idempotency_key: command.idempotency_key.clone(),
            actor_id: request.actor_id.to_string(),
            schema_version: TRIAL_SCHEMA.into(),
        };
        match self.store.register_location_once(entry, audit).await? {
            CommitOutcome::Applied(committed) => Ok(RegisterOutcome::Applied(committed)),
            CommitOutcome::Replayed(existing) => Ok(RegisterOutcome::Replayed(existing)),
        }
    }

    pub async fn register_season(
        &mut self,
        request: &RequestContext,
        command: SeasonRegister,
    ) -> Result<RegisterOutcome<SeasonEntry>, Denial> {
        admit_write(&self.activation, request)?;
        let audit = Self::audit(request, SEASON_REGISTERED_ACTION, command.public_id);
        let entry = SeasonEntry {
            public_id: command.public_id,
            tenant_id: request.tenant_id.clone(),
            code: command.code.clone(),
            name: command.name.clone(),
            year: command.year,
            idempotency_key: command.idempotency_key.clone(),
            actor_id: request.actor_id.to_string(),
            schema_version: TRIAL_SCHEMA.into(),
        };
        match self.store.register_season_once(entry, audit).await? {
            CommitOutcome::Applied(committed) => Ok(RegisterOutcome::Applied(committed)),
            CommitOutcome::Replayed(existing) => Ok(RegisterOutcome::Replayed(existing)),
        }
    }

    pub async fn register_trial(
        &mut self,
        request: &RequestContext,
        command: TrialRegister,
    ) -> Result<RegisterOutcome<TrialEntry>, Denial> {
        admit_write(&self.activation, request)?;
        // The program ref must exist in-tenant. Stored opaque; this is an
        // existence gate, not a join and not a resolution.
        if !self
            .store
            .program_exists(&request.tenant_id, command.program_id)
            .await?
        {
            return Err(Denial::InvalidInput);
        }
        let audit = Self::audit(request, TRIAL_REGISTERED_ACTION, command.public_id);
        let entry = TrialEntry {
            public_id: command.public_id,
            tenant_id: request.tenant_id.clone(),
            code: command.code.clone(),
            name: command.name.clone(),
            program_id: command.program_id,
            description: command.description.clone(),
            idempotency_key: command.idempotency_key.clone(),
            actor_id: request.actor_id.to_string(),
            schema_version: TRIAL_SCHEMA.into(),
        };
        match self.store.register_trial_once(entry, audit).await? {
            CommitOutcome::Applied(committed) => Ok(RegisterOutcome::Applied(committed)),
            CommitOutcome::Replayed(existing) => Ok(RegisterOutcome::Replayed(existing)),
        }
    }

    pub async fn register_study(
        &mut self,
        request: &RequestContext,
        command: StudyRegister,
    ) -> Result<RegisterOutcome<StudyEntry>, Denial> {
        admit_write(&self.activation, request)?;
        // Component refs must exist in-tenant. Stored opaque; this is an
        // existence gate, not a join and not a resolution.
        if !self
            .store
            .trial_exists(&request.tenant_id, command.trial_id)
            .await?
        {
            return Err(Denial::InvalidInput);
        }
        if !self
            .store
            .location_exists(&request.tenant_id, command.location_id)
            .await?
        {
            return Err(Denial::InvalidInput);
        }
        if !self
            .store
            .season_exists(&request.tenant_id, command.season_id)
            .await?
        {
            return Err(Denial::InvalidInput);
        }
        let audit = Self::audit(request, STUDY_REGISTERED_ACTION, command.public_id);
        let entry = StudyEntry {
            public_id: command.public_id,
            tenant_id: request.tenant_id.clone(),
            code: command.code.clone(),
            name: command.name.clone(),
            trial_id: command.trial_id,
            location_id: command.location_id,
            season_id: command.season_id,
            study_type: command.study_type.clone(),
            description: command.description.clone(),
            layout_refs: command.layout_refs.clone(),
            idempotency_key: command.idempotency_key.clone(),
            actor_id: request.actor_id.to_string(),
            schema_version: TRIAL_SCHEMA.into(),
        };
        match self.store.register_study_once(entry, audit).await? {
            CommitOutcome::Applied(committed) => Ok(RegisterOutcome::Applied(committed)),
            CommitOutcome::Replayed(existing) => Ok(RegisterOutcome::Replayed(existing)),
        }
    }

    pub async fn read_program_page(
        &self,
        request: &RequestContext,
        filter: &RecordFilter,
        page: u64,
        page_size: u64,
    ) -> Result<RecordPage<ProgramEntry>, Denial> {
        admit_read(&self.activation, request)?;
        let page_size = page_size.clamp(1, MAX_PAGE_SIZE);
        let page = page.max(1);
        let offset = (page - 1).saturating_mul(page_size);
        let entries = self
            .store
            .list_programs(&request.tenant_id, filter, page_size, offset)
            .await?;
        let total = self
            .store
            .count_programs(&request.tenant_id, filter)
            .await?;
        Ok(RecordPage { entries, total })
    }

    pub async fn read_program(
        &self,
        request: &RequestContext,
        public_id: crate::types::PublicId,
    ) -> Result<Option<ProgramEntry>, Denial> {
        admit_read(&self.activation, request)?;
        self.store
            .get_program_by_public_id(&request.tenant_id, public_id)
            .await
    }

    pub async fn read_program_by_code(
        &self,
        request: &RequestContext,
        code: &TrialCode,
    ) -> Result<Option<ProgramEntry>, Denial> {
        admit_read(&self.activation, request)?;
        self.store
            .get_program_by_code(&request.tenant_id, code)
            .await
    }

    pub async fn read_location_page(
        &self,
        request: &RequestContext,
        filter: &RecordFilter,
        page: u64,
        page_size: u64,
    ) -> Result<RecordPage<LocationEntry>, Denial> {
        admit_read(&self.activation, request)?;
        let page_size = page_size.clamp(1, MAX_PAGE_SIZE);
        let page = page.max(1);
        let offset = (page - 1).saturating_mul(page_size);
        let entries = self
            .store
            .list_locations(&request.tenant_id, filter, page_size, offset)
            .await?;
        let total = self
            .store
            .count_locations(&request.tenant_id, filter)
            .await?;
        Ok(RecordPage { entries, total })
    }

    pub async fn read_location(
        &self,
        request: &RequestContext,
        public_id: crate::types::PublicId,
    ) -> Result<Option<LocationEntry>, Denial> {
        admit_read(&self.activation, request)?;
        self.store
            .get_location_by_public_id(&request.tenant_id, public_id)
            .await
    }

    pub async fn read_location_by_code(
        &self,
        request: &RequestContext,
        code: &TrialCode,
    ) -> Result<Option<LocationEntry>, Denial> {
        admit_read(&self.activation, request)?;
        self.store
            .get_location_by_code(&request.tenant_id, code)
            .await
    }

    pub async fn read_season_page(
        &self,
        request: &RequestContext,
        filter: &RecordFilter,
        page: u64,
        page_size: u64,
    ) -> Result<RecordPage<SeasonEntry>, Denial> {
        admit_read(&self.activation, request)?;
        let page_size = page_size.clamp(1, MAX_PAGE_SIZE);
        let page = page.max(1);
        let offset = (page - 1).saturating_mul(page_size);
        let entries = self
            .store
            .list_seasons(&request.tenant_id, filter, page_size, offset)
            .await?;
        let total = self.store.count_seasons(&request.tenant_id, filter).await?;
        Ok(RecordPage { entries, total })
    }

    pub async fn read_season(
        &self,
        request: &RequestContext,
        public_id: crate::types::PublicId,
    ) -> Result<Option<SeasonEntry>, Denial> {
        admit_read(&self.activation, request)?;
        self.store
            .get_season_by_public_id(&request.tenant_id, public_id)
            .await
    }

    pub async fn read_season_by_code(
        &self,
        request: &RequestContext,
        code: &TrialCode,
    ) -> Result<Option<SeasonEntry>, Denial> {
        admit_read(&self.activation, request)?;
        self.store
            .get_season_by_code(&request.tenant_id, code)
            .await
    }

    pub async fn read_trial_page(
        &self,
        request: &RequestContext,
        filter: &RecordFilter,
        page: u64,
        page_size: u64,
    ) -> Result<RecordPage<TrialEntry>, Denial> {
        admit_read(&self.activation, request)?;
        let page_size = page_size.clamp(1, MAX_PAGE_SIZE);
        let page = page.max(1);
        let offset = (page - 1).saturating_mul(page_size);
        let entries = self
            .store
            .list_trials(&request.tenant_id, filter, page_size, offset)
            .await?;
        let total = self.store.count_trials(&request.tenant_id, filter).await?;
        Ok(RecordPage { entries, total })
    }

    pub async fn read_trial(
        &self,
        request: &RequestContext,
        public_id: crate::types::PublicId,
    ) -> Result<Option<TrialEntry>, Denial> {
        admit_read(&self.activation, request)?;
        self.store
            .get_trial_by_public_id(&request.tenant_id, public_id)
            .await
    }

    pub async fn read_trial_by_code(
        &self,
        request: &RequestContext,
        code: &TrialCode,
    ) -> Result<Option<TrialEntry>, Denial> {
        admit_read(&self.activation, request)?;
        self.store.get_trial_by_code(&request.tenant_id, code).await
    }

    pub async fn read_study_page(
        &self,
        request: &RequestContext,
        filter: &StudyFilter,
        page: u64,
        page_size: u64,
    ) -> Result<RecordPage<StudyEntry>, Denial> {
        admit_read(&self.activation, request)?;
        let page_size = page_size.clamp(1, MAX_PAGE_SIZE);
        let page = page.max(1);
        let offset = (page - 1).saturating_mul(page_size);
        let entries = self
            .store
            .list_studies(&request.tenant_id, filter, page_size, offset)
            .await?;
        let total = self.store.count_studies(&request.tenant_id, filter).await?;
        Ok(RecordPage { entries, total })
    }

    pub async fn read_study(
        &self,
        request: &RequestContext,
        public_id: crate::types::PublicId,
    ) -> Result<Option<StudyEntry>, Denial> {
        admit_read(&self.activation, request)?;
        self.store
            .get_study_by_public_id(&request.tenant_id, public_id)
            .await
    }

    pub async fn read_study_by_code(
        &self,
        request: &RequestContext,
        code: &TrialCode,
    ) -> Result<Option<StudyEntry>, Denial> {
        admit_read(&self.activation, request)?;
        self.store.get_study_by_code(&request.tenant_id, code).await
    }
}

/// One page of a tenant's record registry plus the total under the same
/// filter. Entries arrive ordered by code.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RecordPage<T> {
    pub entries: Vec<T>,
    pub total: u64,
}

impl TrialCell<crate::store::MemoryStore> {
    pub fn capability_id() -> &'static str {
        TRIAL_CAPABILITY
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
        LocationRegister, ProgramRegister, PublicId, SeasonRegister, StudyRegister, TrialRegister,
    };

    fn setup() -> (TrialCell<MemoryStore>, RequestContext) {
        let tenant = TenantId::parse("tenant.00").unwrap();
        let shard = ShardId::parse("shard.00").unwrap();
        let capability = CapabilityId::parse(TRIAL_CAPABILITY).unwrap();
        let activation = Activation {
            cell_type_id: CellTypeId::parse(crate::CELL_TYPE_ID).unwrap(),
            instance_id: InstanceId::parse("instance.trial.0").unwrap(),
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
            permission: crate::TRIAL_WRITE_PERMISSION.into(),
            data_scopes: BTreeSet::from(["organization".into()]),
            epoch: 1,
            now_secs: 10,
        };
        (TrialCell::new(activation, MemoryStore::default()), request)
    }

    fn program_command(key: &str, code: &str) -> ProgramRegister {
        ProgramRegister::parse(
            PublicId::new_uuid7(),
            code,
            "Rainfed Rice Program",
            Some("Drought tolerance".into()),
            Some("Dr. Rao".into()),
            IdempotencyKey::parse(key).unwrap(),
        )
        .unwrap()
    }

    fn location_command(key: &str, code: &str) -> LocationRegister {
        LocationRegister::parse(
            PublicId::new_uuid7(),
            code,
            "Hyderabad Station",
            Some("research station".into()),
            Some("IND".into()),
            IdempotencyKey::parse(key).unwrap(),
        )
        .unwrap()
    }

    fn season_command(key: &str, code: &str) -> SeasonRegister {
        SeasonRegister::parse(
            PublicId::new_uuid7(),
            code,
            "Kharif 2024",
            Some(2024),
            IdempotencyKey::parse(key).unwrap(),
        )
        .unwrap()
    }

    fn trial_command(key: &str, code: &str, program_id: PublicId) -> TrialRegister {
        TrialRegister::parse(
            PublicId::new_uuid7(),
            code,
            "Drought trial 2024",
            program_id,
            Some("Multi-location screening".into()),
            IdempotencyKey::parse(key).unwrap(),
        )
        .unwrap()
    }

    async fn chain(
        cell: &mut TrialCell<MemoryStore>,
        request: &RequestContext,
    ) -> (PublicId, PublicId, PublicId, PublicId) {
        let program_id = match cell
            .register_program(request, program_command("chain-p-01", "PRG"))
            .await
            .unwrap()
        {
            RegisterOutcome::Applied(entry) => entry.public_id,
            RegisterOutcome::Replayed(_) => panic!("fresh program must apply"),
        };
        let location_id = match cell
            .register_location(request, location_command("chain-l-01", "HYD"))
            .await
            .unwrap()
        {
            RegisterOutcome::Applied(entry) => entry.public_id,
            RegisterOutcome::Replayed(_) => panic!("fresh location must apply"),
        };
        let season_id = match cell
            .register_season(request, season_command("chain-s-01", "K24"))
            .await
            .unwrap()
        {
            RegisterOutcome::Applied(entry) => entry.public_id,
            RegisterOutcome::Replayed(_) => panic!("fresh season must apply"),
        };
        let trial_id = match cell
            .register_trial(request, trial_command("chain-t-01", "T24", program_id))
            .await
            .unwrap()
        {
            RegisterOutcome::Applied(entry) => entry.public_id,
            RegisterOutcome::Replayed(_) => panic!("fresh trial must apply"),
        };
        (program_id, location_id, season_id, trial_id)
    }

    fn study_command(
        key: &str,
        code: &str,
        trial_id: PublicId,
        location_id: PublicId,
        season_id: PublicId,
    ) -> StudyRegister {
        StudyRegister::parse(
            PublicId::new_uuid7(),
            code,
            "Hyderabad kharif study",
            trial_id,
            location_id,
            season_id,
            Some("phenotyping".into()),
            None,
            vec!["LAYOUT-1".into()],
            IdempotencyKey::parse(key).unwrap(),
        )
        .unwrap()
    }

    #[tokio::test]
    async fn accepted_chain_lands_five_records_and_audits() {
        let (mut cell, request) = setup();
        let (program_id, location_id, season_id, trial_id) = chain(&mut cell, &request).await;
        let outcome = cell
            .register_study(
                &request,
                study_command("study-01", "ST24-HYD", trial_id, location_id, season_id),
            )
            .await
            .unwrap();
        assert!(matches!(outcome, RegisterOutcome::Applied(_)));
        assert_eq!(cell.store().audit_count(), 5);
        let _ = program_id;
    }

    #[tokio::test]
    async fn replay_returns_existing_without_second_audit() {
        let (mut cell, request) = setup();
        let first = cell
            .register_program(&request, program_command("program-01", "PRG"))
            .await
            .unwrap();
        let second = cell
            .register_program(&request, program_command("program-01", "PRG"))
            .await
            .unwrap();
        assert!(matches!(first, RegisterOutcome::Applied(_)));
        assert!(matches!(second, RegisterOutcome::Replayed(_)));
        assert_eq!(cell.store().audit_count(), 1);
    }

    #[tokio::test]
    async fn conflicting_payload_same_key_fails_closed() {
        let (mut cell, request) = setup();
        cell.register_program(&request, program_command("program-01", "PRG"))
            .await
            .unwrap();
        let mut conflicting = program_command("program-01", "PRG");
        conflicting.name = "Irrigated Wheat Program".into();
        assert_eq!(
            cell.register_program(&request, conflicting)
                .await
                .unwrap_err(),
            Denial::IdempotencyConflict
        );
        assert_eq!(cell.store().audit_count(), 1);
    }

    #[tokio::test]
    async fn duplicate_code_is_identity_collision() {
        let (mut cell, request) = setup();
        cell.register_program(&request, program_command("program-01", "PRG"))
            .await
            .unwrap();
        let colliding = program_command("program-02", "PRG");
        assert_eq!(
            cell.register_program(&request, colliding)
                .await
                .unwrap_err(),
            Denial::InvalidInput
        );
        let duplicate = program_command("program-03", "PRG");
        assert_eq!(
            cell.register_program(&request, duplicate)
                .await
                .unwrap_err(),
            Denial::InvalidInput
        );
        assert_eq!(cell.store().audit_count(), 1);
    }

    #[tokio::test]
    async fn missing_refs_are_denied() {
        let (mut cell, request) = setup();
        let (program_id, location_id, season_id, trial_id) = chain(&mut cell, &request).await;
        let missing = PublicId::new_uuid7();
        // Trial with an unknown program.
        assert_eq!(
            cell.register_trial(&request, trial_command("t-miss-01", "TX", missing))
                .await
                .unwrap_err(),
            Denial::InvalidInput
        );
        // Study with each unknown component in turn.
        for (key, code, trial, location, season) in [
            ("s-miss-01", "SX1", missing, location_id, season_id),
            ("s-miss-02", "SX2", trial_id, missing, season_id),
            ("s-miss-03", "SX3", trial_id, location_id, missing),
        ] {
            assert_eq!(
                cell.register_study(&request, study_command(key, code, trial, location, season))
                    .await
                    .unwrap_err(),
                Denial::InvalidInput
            );
        }
        // All refs present: applies.
        assert!(
            cell.register_study(
                &request,
                study_command("s-okay-001", "S-OK", trial_id, location_id, season_id)
            )
            .await
            .is_ok()
        );
        assert_eq!(cell.store().audit_count(), 5);
        let _ = program_id;
    }

    #[tokio::test]
    async fn cross_tenant_write_denied() {
        let (mut cell, mut request) = setup();
        request.tenant_id = TenantId::parse("tenant.99").unwrap();
        assert_eq!(
            cell.register_program(&request, program_command("program-01", "PRG"))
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
            cell.register_program(&request, program_command("program-01", "PRG"))
                .await
                .unwrap_err(),
            Denial::NotWriter
        );
    }

    #[tokio::test]
    async fn tenant_reads_own_registry_only() {
        let (mut cell, request) = setup();
        let command = program_command("program-01", "PRG");
        let public_id = command.public_id;
        cell.register_program(&request, command).await.unwrap();

        let page = cell
            .read_program_page(&request, &RecordFilter::default(), 1, 50)
            .await
            .unwrap();
        assert_eq!(page.entries.len(), 1);
        assert_eq!(page.total, 1);
        assert!(
            cell.read_program(&request, public_id)
                .await
                .unwrap()
                .is_some()
        );
        assert!(
            cell.read_program_by_code(&request, &TrialCode::parse("PRG").unwrap())
                .await
                .unwrap()
                .is_some()
        );

        let mut foreign = request.clone();
        foreign.tenant_id = TenantId::parse("tenant.99").unwrap();
        assert_eq!(
            cell.read_program_page(&foreign, &RecordFilter::default(), 1, 50)
                .await
                .unwrap_err(),
            Denial::TenantScope
        );
    }

    #[tokio::test]
    async fn list_orders_by_code_and_filters_by_prefix() {
        let (mut cell, request) = setup();
        cell.register_program(&request, program_command("p-ord-01", "ZZ-9"))
            .await
            .unwrap();
        cell.register_program(&request, program_command("p-ord-02", "AA-1"))
            .await
            .unwrap();
        cell.register_program(&request, program_command("p-ord-03", "MM-5"))
            .await
            .unwrap();

        let page = cell
            .read_program_page(&request, &RecordFilter::default(), 1, 50)
            .await
            .unwrap();
        let codes: Vec<_> = page
            .entries
            .iter()
            .map(|entry| entry.code.as_str().to_owned())
            .collect();
        assert_eq!(codes, vec!["AA-1", "MM-5", "ZZ-9"]);

        let filtered = cell
            .read_program_page(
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
    async fn study_list_filters_by_trial_code() {
        let (mut cell, request) = setup();
        let (program_id, location_id, season_id, trial_id) = chain(&mut cell, &request).await;
        cell.register_trial(&request, trial_command("trial-o-02", "T2", program_id))
            .await
            .unwrap();
        let trial2_id = cell
            .read_trial_by_code(&request, &TrialCode::parse("T2").unwrap())
            .await
            .unwrap()
            .unwrap()
            .public_id;
        cell.register_study(
            &request,
            study_command("study-f-01", "S-T24", trial_id, location_id, season_id),
        )
        .await
        .unwrap();
        cell.register_study(
            &request,
            study_command("study-f-02", "S-T2", trial2_id, location_id, season_id),
        )
        .await
        .unwrap();

        let filtered = cell
            .read_study_page(
                &request,
                &StudyFilter {
                    search: None,
                    trial_code: Some("T2".into()),
                },
                1,
                50,
            )
            .await
            .unwrap();
        assert_eq!(filtered.total, 1);
        assert_eq!(filtered.entries[0].code.as_str(), "S-T2");
    }
}
