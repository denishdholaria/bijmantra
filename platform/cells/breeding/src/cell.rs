use bij_kernel::{Activation, Denial, RequestContext, admit_read, admit_write};

use crate::lineage::{
    LineageResolution, LineageStatus, LineageTriple, MAX_EXPANDED_INDIVIDUALS, MAX_EXPANSION_DEPTH,
    canonical_order, validate_request,
};
use crate::store::{BreedingStore, CommitOutcome};
use crate::types::{
    AuditRow, BREEDING_CAPABILITY, BREEDING_SCHEMA, CROSS_REGISTERED_ACTION, CrossEntry,
    CrossFilter, CrossRegister, PLANNED_CROSS_REGISTERED_ACTION, PROGENY_REGISTERED_ACTION,
    PROJECT_REGISTERED_ACTION, PlannedCrossEntry, PlannedCrossRegister, ProgenyEntry,
    ProgenyRegister, ProjectEntry, ProjectRegister, PublicId, RecordCode, RecordFilter,
    SELECTION_REGISTERED_ACTION, SelectionEntry, SelectionRegister,
};

const MAX_PAGE_SIZE: u64 = 200;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RegisterOutcome<T> {
    Applied(T),
    Replayed(T),
}

pub struct BreedingCell<S> {
    activation: Activation,
    store: S,
}

impl<S: BreedingStore> BreedingCell<S> {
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

    pub async fn register_project(
        &mut self,
        request: &RequestContext,
        command: ProjectRegister,
    ) -> Result<RegisterOutcome<ProjectEntry>, Denial> {
        admit_write(&self.activation, request)?;
        let audit = Self::audit(request, PROJECT_REGISTERED_ACTION, command.public_id);
        let entry = ProjectEntry {
            public_id: command.public_id,
            tenant_id: request.tenant_id.clone(),
            code: command.code.clone(),
            name: command.name.clone(),
            description: command.description.clone(),
            crossing_year: command.crossing_year,
            idempotency_key: command.idempotency_key.clone(),
            actor_id: request.actor_id.to_string(),
            schema_version: BREEDING_SCHEMA.into(),
        };
        match self.store.register_project_once(entry, audit).await? {
            CommitOutcome::Applied(committed) => Ok(RegisterOutcome::Applied(committed)),
            CommitOutcome::Replayed(existing) => Ok(RegisterOutcome::Replayed(existing)),
        }
    }

    pub async fn register_planned_cross(
        &mut self,
        request: &RequestContext,
        command: PlannedCrossRegister,
    ) -> Result<RegisterOutcome<PlannedCrossEntry>, Denial> {
        admit_write(&self.activation, request)?;
        // The project ref must exist in-tenant. Parents live in other cells
        // and stay opaque by invariant.
        if !self
            .store
            .project_exists(&request.tenant_id, command.project_ref)
            .await?
        {
            return Err(Denial::InvalidInput);
        }
        let audit = Self::audit(request, PLANNED_CROSS_REGISTERED_ACTION, command.public_id);
        let entry = PlannedCrossEntry {
            public_id: command.public_id,
            tenant_id: request.tenant_id.clone(),
            code: command.code.clone(),
            name: command.name.clone(),
            project_ref: command.project_ref,
            female_parent: command.female_parent,
            male_parent: command.male_parent,
            crossing_method: command.crossing_method.clone(),
            idempotency_key: command.idempotency_key.clone(),
            actor_id: request.actor_id.to_string(),
            schema_version: BREEDING_SCHEMA.into(),
        };
        match self.store.register_planned_cross_once(entry, audit).await? {
            CommitOutcome::Applied(committed) => Ok(RegisterOutcome::Applied(committed)),
            CommitOutcome::Replayed(existing) => Ok(RegisterOutcome::Replayed(existing)),
        }
    }

    pub async fn register_cross(
        &mut self,
        request: &RequestContext,
        command: CrossRegister,
    ) -> Result<RegisterOutcome<CrossEntry>, Denial> {
        admit_write(&self.activation, request)?;
        // Project ref must exist in-tenant; the optional planned-cross link
        // must exist in-tenant when present. Parents stay opaque.
        if !self
            .store
            .project_exists(&request.tenant_id, command.project_ref)
            .await?
        {
            return Err(Denial::InvalidInput);
        }
        if let Some(planned) = command.planned_cross_ref
            && !self
                .store
                .planned_cross_exists(&request.tenant_id, planned)
                .await?
        {
            return Err(Denial::InvalidInput);
        }
        let audit = Self::audit(request, CROSS_REGISTERED_ACTION, command.public_id);
        let entry = CrossEntry {
            public_id: command.public_id,
            tenant_id: request.tenant_id.clone(),
            code: command.code.clone(),
            name: command.name.clone(),
            project_ref: command.project_ref,
            planned_cross_ref: command.planned_cross_ref,
            female_parent: command.female_parent,
            male_parent: command.male_parent,
            cross_type: command.cross_type.clone(),
            generation: command.generation.clone(),
            idempotency_key: command.idempotency_key.clone(),
            actor_id: request.actor_id.to_string(),
            schema_version: BREEDING_SCHEMA.into(),
        };
        match self.store.register_cross_once(entry, audit).await? {
            CommitOutcome::Applied(committed) => Ok(RegisterOutcome::Applied(committed)),
            CommitOutcome::Replayed(existing) => Ok(RegisterOutcome::Replayed(existing)),
        }
    }

    pub async fn register_selection(
        &mut self,
        request: &RequestContext,
        command: SelectionRegister,
    ) -> Result<RegisterOutcome<SelectionEntry>, Denial> {
        admit_write(&self.activation, request)?;
        // Subject and trial refs live in other cells: stored opaque, never
        // checked. No existence gate here by invariant.
        let audit = Self::audit(request, SELECTION_REGISTERED_ACTION, command.public_id);
        let entry = SelectionEntry {
            public_id: command.public_id,
            tenant_id: request.tenant_id.clone(),
            code: command.code.clone(),
            name: command.name.clone(),
            subject_ref: command.subject_ref,
            decision: command.decision.clone(),
            trial_ref: command.trial_ref,
            notes: command.notes.clone(),
            idempotency_key: command.idempotency_key.clone(),
            actor_id: request.actor_id.to_string(),
            schema_version: BREEDING_SCHEMA.into(),
        };
        match self.store.register_selection_once(entry, audit).await? {
            CommitOutcome::Applied(committed) => Ok(RegisterOutcome::Applied(committed)),
            CommitOutcome::Replayed(existing) => Ok(RegisterOutcome::Replayed(existing)),
        }
    }

    pub async fn read_project_page(
        &self,
        request: &RequestContext,
        filter: &RecordFilter,
        page: u64,
        page_size: u64,
    ) -> Result<RecordPage<ProjectEntry>, Denial> {
        admit_read(&self.activation, request)?;
        let page_size = page_size.clamp(1, MAX_PAGE_SIZE);
        let page = page.max(1);
        let offset = (page - 1).saturating_mul(page_size);
        let entries = self
            .store
            .list_projects(&request.tenant_id, filter, page_size, offset)
            .await?;
        let total = self
            .store
            .count_projects(&request.tenant_id, filter)
            .await?;
        Ok(RecordPage { entries, total })
    }

    pub async fn read_project(
        &self,
        request: &RequestContext,
        public_id: PublicId,
    ) -> Result<Option<ProjectEntry>, Denial> {
        admit_read(&self.activation, request)?;
        self.store
            .get_project_by_public_id(&request.tenant_id, public_id)
            .await
    }

    pub async fn read_project_by_code(
        &self,
        request: &RequestContext,
        code: &RecordCode,
    ) -> Result<Option<ProjectEntry>, Denial> {
        admit_read(&self.activation, request)?;
        self.store
            .get_project_by_code(&request.tenant_id, code)
            .await
    }

    pub async fn read_planned_cross_page(
        &self,
        request: &RequestContext,
        filter: &RecordFilter,
        page: u64,
        page_size: u64,
    ) -> Result<RecordPage<PlannedCrossEntry>, Denial> {
        admit_read(&self.activation, request)?;
        let page_size = page_size.clamp(1, MAX_PAGE_SIZE);
        let page = page.max(1);
        let offset = (page - 1).saturating_mul(page_size);
        let entries = self
            .store
            .list_planned_crosses(&request.tenant_id, filter, page_size, offset)
            .await?;
        let total = self
            .store
            .count_planned_crosses(&request.tenant_id, filter)
            .await?;
        Ok(RecordPage { entries, total })
    }

    pub async fn read_planned_cross(
        &self,
        request: &RequestContext,
        public_id: PublicId,
    ) -> Result<Option<PlannedCrossEntry>, Denial> {
        admit_read(&self.activation, request)?;
        self.store
            .get_planned_cross_by_public_id(&request.tenant_id, public_id)
            .await
    }

    pub async fn read_planned_cross_by_code(
        &self,
        request: &RequestContext,
        code: &RecordCode,
    ) -> Result<Option<PlannedCrossEntry>, Denial> {
        admit_read(&self.activation, request)?;
        self.store
            .get_planned_cross_by_code(&request.tenant_id, code)
            .await
    }

    pub async fn read_cross_page(
        &self,
        request: &RequestContext,
        filter: &CrossFilter,
        page: u64,
        page_size: u64,
    ) -> Result<RecordPage<CrossEntry>, Denial> {
        admit_read(&self.activation, request)?;
        let page_size = page_size.clamp(1, MAX_PAGE_SIZE);
        let page = page.max(1);
        let offset = (page - 1).saturating_mul(page_size);
        let entries = self
            .store
            .list_crosses(&request.tenant_id, filter, page_size, offset)
            .await?;
        let total = self.store.count_crosses(&request.tenant_id, filter).await?;
        Ok(RecordPage { entries, total })
    }

    pub async fn read_cross(
        &self,
        request: &RequestContext,
        public_id: PublicId,
    ) -> Result<Option<CrossEntry>, Denial> {
        admit_read(&self.activation, request)?;
        self.store
            .get_cross_by_public_id(&request.tenant_id, public_id)
            .await
    }

    pub async fn read_cross_by_code(
        &self,
        request: &RequestContext,
        code: &RecordCode,
    ) -> Result<Option<CrossEntry>, Denial> {
        admit_read(&self.activation, request)?;
        self.store.get_cross_by_code(&request.tenant_id, code).await
    }

    pub async fn read_selection_page(
        &self,
        request: &RequestContext,
        filter: &RecordFilter,
        page: u64,
        page_size: u64,
    ) -> Result<RecordPage<SelectionEntry>, Denial> {
        admit_read(&self.activation, request)?;
        let page_size = page_size.clamp(1, MAX_PAGE_SIZE);
        let page = page.max(1);
        let offset = (page - 1).saturating_mul(page_size);
        let entries = self
            .store
            .list_selections(&request.tenant_id, filter, page_size, offset)
            .await?;
        let total = self
            .store
            .count_selections(&request.tenant_id, filter)
            .await?;
        Ok(RecordPage { entries, total })
    }

    pub async fn read_selection(
        &self,
        request: &RequestContext,
        public_id: PublicId,
    ) -> Result<Option<SelectionEntry>, Denial> {
        admit_read(&self.activation, request)?;
        self.store
            .get_selection_by_public_id(&request.tenant_id, public_id)
            .await
    }

    pub async fn read_selection_by_code(
        &self,
        request: &RequestContext,
        code: &RecordCode,
    ) -> Result<Option<SelectionEntry>, Denial> {
        admit_read(&self.activation, request)?;
        self.store
            .get_selection_by_code(&request.tenant_id, code)
            .await
    }

    pub async fn register_progeny(
        &mut self,
        request: &RequestContext,
        command: ProgenyRegister,
    ) -> Result<RegisterOutcome<ProgenyEntry>, Denial> {
        admit_write(&self.activation, request)?;
        // The producing cross must be an actual in-tenant cross. Planned
        // crosses live in another table and cannot satisfy this gate, so
        // a planned mating is never parentage evidence. The individual
        // ref lives in another cell: stored opaque, never checked.
        if !self
            .store
            .cross_exists(&request.tenant_id, command.cross_ref)
            .await?
        {
            return Err(Denial::InvalidInput);
        }
        let audit = Self::audit(request, PROGENY_REGISTERED_ACTION, command.public_id);
        let entry = ProgenyEntry {
            public_id: command.public_id,
            tenant_id: request.tenant_id.clone(),
            code: command.code.clone(),
            name: command.name.clone(),
            cross_ref: command.cross_ref,
            individual_ref: command.individual_ref,
            idempotency_key: command.idempotency_key.clone(),
            actor_id: request.actor_id.to_string(),
            schema_version: BREEDING_SCHEMA.into(),
        };
        match self.store.register_progeny_once(entry, audit).await? {
            CommitOutcome::Applied(committed) => Ok(RegisterOutcome::Applied(committed)),
            CommitOutcome::Replayed(existing) => Ok(RegisterOutcome::Replayed(existing)),
        }
    }

    /// Resolve pedigree lineage for an analysis population from owned
    /// domain facts, expanding the full ancestor closure. A pure domain
    /// read: admit, tenant-scoped progeny and cross reads, structural
    /// validation, canonical ordering. No storage, no mathematics.
    ///
    /// Sexed-role mapping, stated once: sire = the producing cross's
    /// `male_parent`, dam = its `female_parent`.
    ///
    /// Expansion rule: every referenced parent with a visible progeny
    /// row is resolved recursively through its own actual cross (Case A);
    /// parents without one are founder endpoints (Case B). A visible
    /// progeny row whose cross is unreadable in-tenant fails closed
    /// (Cases C/D) — never a founder, never a leak. Budgets bound the
    /// work: total individuals and generations are capped explicitly,
    /// exhaustion failing as `InvalidInput`, never by truncation.
    pub async fn resolve_pedigree_lineage(
        &self,
        request: &RequestContext,
        individuals: Vec<PublicId>,
    ) -> Result<LineageResolution, Denial> {
        admit_read(&self.activation, request)?;
        validate_request(&individuals)?;
        use std::collections::{BTreeMap, BTreeSet};
        // BFS over authoritative records only. `depth` counts generations
        // from the analysis set; `visited` doubles as the cycle guard
        // (no recursion, no stack to overflow) and the dedup set (a
        // shared ancestor is recorded exactly once).
        let mut pending: BTreeMap<uuid::Uuid, u32> = BTreeMap::new();
        for individual in &individuals {
            pending.insert(individual.as_uuid(), 0);
        }
        let mut visited: BTreeSet<uuid::Uuid> = BTreeSet::new();
        let mut triples: BTreeMap<uuid::Uuid, LineageTriple> = BTreeMap::new();
        while let Some((&next, &depth)) = pending.iter().next() {
            pending.remove(&next);
            if !visited.insert(next) {
                continue;
            }
            if triples.len() >= MAX_EXPANDED_INDIVIDUALS {
                return Err(Denial::InvalidInput);
            }
            let individual = PublicId::try_from(next).map_err(|_| Denial::InvalidInput)?;
            let progeny = self
                .store
                .get_progeny_by_individual(&request.tenant_id, individual)
                .await?;
            let Some(progeny) = progeny else {
                // No progeny row: unknown founder, never a failure.
                // Cross-tenant rows are invisible to the tenant-scoped
                // read above, so they resolve as founders by the same
                // rule — no cross-tenant record is ever read.
                triples.insert(
                    next,
                    LineageTriple {
                        individual,
                        sire: None,
                        dam: None,
                        cross_ref: None,
                    },
                );
                continue;
            };
            // A visible progeny row whose cross cannot be read in-tenant
            // is a lineage defect (dangling or cross-tenant backing),
            // never a silent founder.
            let cross = self
                .store
                .get_cross_by_public_id(&request.tenant_id, progeny.cross_ref)
                .await?
                .ok_or(Denial::InvalidInput)?;
            if cross.male_parent == individual || cross.female_parent == individual {
                return Err(Denial::InvalidInput);
            }
            if depth >= MAX_EXPANSION_DEPTH {
                return Err(Denial::InvalidInput);
            }
            triples.insert(
                next,
                LineageTriple {
                    individual,
                    sire: Some(cross.male_parent),
                    dam: Some(cross.female_parent),
                    cross_ref: Some(progeny.cross_ref),
                },
            );
            // Queue unvisited parents for the next generation. A shared
            // ancestor is queued once (visited set); selfing (sire ==
            // dam) queues one entry, not two.
            for parent in [cross.male_parent, cross.female_parent] {
                let uuid = parent.as_uuid();
                if !visited.contains(&uuid) && !pending.contains_key(&uuid) {
                    if triples.len() + pending.len() >= MAX_EXPANDED_INDIVIDUALS {
                        return Err(Denial::InvalidInput);
                    }
                    pending.insert(uuid, depth + 1);
                }
            }
        }
        let ordered = canonical_order(triples.into_values().collect())?;
        let requested: BTreeSet<uuid::Uuid> = individuals.iter().map(|id| id.as_uuid()).collect();
        let observed = ordered
            .iter()
            .map(|triple| requested.contains(&triple.individual.as_uuid()))
            .collect();
        let status = if ordered
            .iter()
            .any(|triple| triple.sire.is_some() || triple.dam.is_some())
        {
            LineageStatus::Available
        } else {
            LineageStatus::NoPedigree
        };
        if status == LineageStatus::NoPedigree {
            return Ok(LineageResolution {
                status,
                triples: Vec::new(),
                observed: Vec::new(),
            });
        }
        Ok(LineageResolution {
            status,
            triples: ordered,
            observed,
        })
    }
}

/// One page of a tenant's record registry plus the total under the same
/// filter. Entries arrive ordered by code.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RecordPage<T> {
    pub entries: Vec<T>,
    pub total: u64,
}

impl BreedingCell<crate::store::MemoryStore> {
    pub fn capability_id() -> &'static str {
        BREEDING_CAPABILITY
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
    use crate::lineage::MAX_LINEAGE_INDIVIDUALS;
    use crate::store::MemoryStore;
    use crate::types::{
        CrossRegister, PlannedCrossRegister, ProgenyRegister, ProjectRegister, PublicId,
        SelectionRegister,
    };

    fn setup() -> (BreedingCell<MemoryStore>, RequestContext) {
        let tenant = TenantId::parse("tenant.00").unwrap();
        let shard = ShardId::parse("shard.00").unwrap();
        let capability = CapabilityId::parse(BREEDING_CAPABILITY).unwrap();
        let activation = Activation {
            cell_type_id: CellTypeId::parse(crate::CELL_TYPE_ID).unwrap(),
            instance_id: InstanceId::parse("instance.breeding.0").unwrap(),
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
            permission: crate::BREEDING_WRITE_PERMISSION.into(),
            data_scopes: BTreeSet::from(["organization".into()]),
            epoch: 1,
            now_secs: 10,
        };
        (
            BreedingCell::new(activation, MemoryStore::default()),
            request,
        )
    }

    fn project_command(key: &str, code: &str) -> ProjectRegister {
        ProjectRegister::parse(
            PublicId::new_uuid7(),
            code,
            "Rainfed crossing block",
            None,
            Some(2024),
            IdempotencyKey::parse(key).unwrap(),
        )
        .unwrap()
    }

    fn parent_pair() -> (String, String) {
        (
            "01999999-0000-7000-8000-000000000001".to_owned(),
            "01999999-0000-7000-8000-000000000002".to_owned(),
        )
    }

    fn planned_command(key: &str, code: &str, project_ref: PublicId) -> PlannedCrossRegister {
        let (female, male) = parent_pair();
        PlannedCrossRegister::parse(
            PublicId::new_uuid7(),
            code,
            "IR8 x Peta",
            project_ref,
            female,
            male,
            Some("hand emasculation".into()),
            IdempotencyKey::parse(key).unwrap(),
        )
        .unwrap()
    }

    fn cross_command(
        key: &str,
        code: &str,
        project_ref: PublicId,
        planned: Option<PublicId>,
    ) -> CrossRegister {
        let (female, male) = parent_pair();
        CrossRegister::parse(
            PublicId::new_uuid7(),
            code,
            "IR8 x Peta F1",
            project_ref,
            planned.map(|id| id.to_string()),
            female,
            male,
            Some("biparental".into()),
            Some("F1".into()),
            IdempotencyKey::parse(key).unwrap(),
        )
        .unwrap()
    }

    fn selection_command(key: &str, code: &str) -> SelectionRegister {
        SelectionRegister::parse(
            PublicId::new_uuid7(),
            code,
            "Advance row 12",
            "01999999-0000-7000-8000-000000000003",
            "advance",
            None,
            Some("vigorous stand".into()),
            IdempotencyKey::parse(key).unwrap(),
        )
        .unwrap()
    }

    async fn project_id(
        cell: &mut BreedingCell<MemoryStore>,
        request: &RequestContext,
    ) -> PublicId {
        match cell
            .register_project(request, project_command("chain-p-0001", "CB-24"))
            .await
            .unwrap()
        {
            RegisterOutcome::Applied(entry) => entry.public_id,
            RegisterOutcome::Replayed(_) => panic!("fresh project must apply"),
        }
    }

    #[tokio::test]
    async fn accepted_chain_lands_four_records_and_audits() {
        let (mut cell, request) = setup();
        let project_id = project_id(&mut cell, &request).await;
        let planned_id = match cell
            .register_planned_cross(&request, planned_command("chain-pc-01", "PC-1", project_id))
            .await
            .unwrap()
        {
            RegisterOutcome::Applied(entry) => entry.public_id,
            RegisterOutcome::Replayed(_) => panic!("fresh plan must apply"),
        };
        let cross_outcome = cell
            .register_cross(
                &request,
                cross_command("chain-c-0001", "X-1", project_id, Some(planned_id)),
            )
            .await
            .unwrap();
        let entry = match cross_outcome {
            RegisterOutcome::Applied(entry) => entry,
            RegisterOutcome::Replayed(_) => panic!("fresh cross must apply"),
        };
        // The execution link is stored opaque on the cross record.
        assert_eq!(entry.planned_cross_ref, Some(planned_id));
        let selection = cell
            .register_selection(&request, selection_command("chain-s-0001", "SEL-1"))
            .await
            .unwrap();
        assert!(matches!(selection, RegisterOutcome::Applied(_)));
        assert_eq!(cell.store().audit_count(), 4);
    }

    #[tokio::test]
    async fn replay_returns_existing_without_second_audit() {
        let (mut cell, request) = setup();
        let first = cell
            .register_project(&request, project_command("project-01", "CB-24"))
            .await
            .unwrap();
        let second = cell
            .register_project(&request, project_command("project-01", "CB-24"))
            .await
            .unwrap();
        assert!(matches!(first, RegisterOutcome::Applied(_)));
        assert!(matches!(second, RegisterOutcome::Replayed(_)));
        assert_eq!(cell.store().audit_count(), 1);
    }

    #[tokio::test]
    async fn conflicting_payload_same_key_fails_closed() {
        let (mut cell, request) = setup();
        cell.register_project(&request, project_command("project-01", "CB-24"))
            .await
            .unwrap();
        let mut conflicting = project_command("project-01", "CB-24");
        conflicting.name = "Irrigated crossing block".into();
        assert_eq!(
            cell.register_project(&request, conflicting)
                .await
                .unwrap_err(),
            Denial::IdempotencyConflict
        );
        assert_eq!(cell.store().audit_count(), 1);
    }

    #[tokio::test]
    async fn duplicate_code_is_identity_collision() {
        let (mut cell, request) = setup();
        cell.register_project(&request, project_command("project-01", "CB-24"))
            .await
            .unwrap();
        let colliding = project_command("project-02", "CB-24");
        assert_eq!(
            cell.register_project(&request, colliding)
                .await
                .unwrap_err(),
            Denial::InvalidInput
        );
        let duplicate = project_command("project-03", "CB-24");
        assert_eq!(
            cell.register_project(&request, duplicate)
                .await
                .unwrap_err(),
            Denial::InvalidInput
        );
        assert_eq!(cell.store().audit_count(), 1);
    }

    #[tokio::test]
    async fn missing_refs_are_denied() {
        let (mut cell, request) = setup();
        let missing = PublicId::new_uuid7();
        let project_id = project_id(&mut cell, &request).await;
        // Planned cross with an unknown project.
        assert_eq!(
            cell.register_planned_cross(&request, planned_command("pc-miss-01", "PC-X", missing))
                .await
                .unwrap_err(),
            Denial::InvalidInput
        );
        // Cross with an unknown project.
        assert_eq!(
            cell.register_cross(&request, cross_command("c-miss-0001", "X-X", missing, None))
                .await
                .unwrap_err(),
            Denial::InvalidInput
        );
        // Cross with an unknown planned-cross link.
        assert_eq!(
            cell.register_cross(
                &request,
                cross_command("c-miss-0002", "X-Y", project_id, Some(missing))
            )
            .await
            .unwrap_err(),
            Denial::InvalidInput
        );
        // Selections need no existence gate: subject and trial refs stay
        // opaque by invariant, so this applies.
        assert!(
            cell.register_selection(&request, selection_command("s-okay-0001", "SEL-X"))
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
            cell.register_project(&request, project_command("project-01", "CB-24"))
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
            cell.register_project(&request, project_command("project-01", "CB-24"))
                .await
                .unwrap_err(),
            Denial::NotWriter
        );
    }

    #[tokio::test]
    async fn tenant_reads_own_registry_only() {
        let (mut cell, request) = setup();
        let command = project_command("project-01", "CB-24");
        let public_id = command.public_id;
        cell.register_project(&request, command).await.unwrap();

        let page = cell
            .read_project_page(&request, &RecordFilter::default(), 1, 50)
            .await
            .unwrap();
        assert_eq!(page.entries.len(), 1);
        assert_eq!(page.total, 1);
        assert!(
            cell.read_project(&request, public_id)
                .await
                .unwrap()
                .is_some()
        );
        assert!(
            cell.read_project_by_code(&request, &RecordCode::parse("CB-24").unwrap())
                .await
                .unwrap()
                .is_some()
        );

        let mut foreign = request.clone();
        foreign.tenant_id = TenantId::parse("tenant.99").unwrap();
        assert_eq!(
            cell.read_project_page(&foreign, &RecordFilter::default(), 1, 50)
                .await
                .unwrap_err(),
            Denial::TenantScope
        );
    }

    #[tokio::test]
    async fn list_orders_by_code_and_filters_by_prefix() {
        let (mut cell, request) = setup();
        cell.register_project(&request, project_command("p-ord-0001", "ZZ-9"))
            .await
            .unwrap();
        cell.register_project(&request, project_command("p-ord-0002", "AA-1"))
            .await
            .unwrap();
        cell.register_project(&request, project_command("p-ord-0003", "MM-5"))
            .await
            .unwrap();

        let page = cell
            .read_project_page(&request, &RecordFilter::default(), 1, 50)
            .await
            .unwrap();
        let codes: Vec<_> = page
            .entries
            .iter()
            .map(|entry| entry.code.as_str().to_owned())
            .collect();
        assert_eq!(codes, vec!["AA-1", "MM-5", "ZZ-9"]);

        let filtered = cell
            .read_project_page(
                &request,
                &RecordFilter {
                    search: Some("MM".into()),
                    subject_ref: None,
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
    async fn cross_list_filters_by_project_code() {
        let (mut cell, request) = setup();
        let project_id = project_id(&mut cell, &request).await;
        cell.register_project(&request, project_command("project-o-02", "CB-25"))
            .await
            .unwrap();
        let project2_id = cell
            .read_project_by_code(&request, &RecordCode::parse("CB-25").unwrap())
            .await
            .unwrap()
            .unwrap()
            .public_id;
        cell.register_cross(
            &request,
            cross_command("cross-f-01", "X-CB24", project_id, None),
        )
        .await
        .unwrap();
        cell.register_cross(
            &request,
            cross_command("cross-f-02", "X-CB25", project2_id, None),
        )
        .await
        .unwrap();

        let filtered = cell
            .read_cross_page(
                &request,
                &CrossFilter {
                    search: None,
                    project_code: Some("CB-25".into()),
                },
                1,
                50,
            )
            .await
            .unwrap();
        assert_eq!(filtered.total, 1);
        assert_eq!(filtered.entries[0].code.as_str(), "X-CB25");
    }

    #[tokio::test]
    async fn selection_list_filters_by_subject_ref_exact() {
        let (mut cell, request) = setup();
        let subject = PublicId::new_uuid7();
        let other = PublicId::new_uuid7();
        let mut first = selection_command("subj-s-01", "SEL-A");
        first.subject_ref = subject;
        cell.register_selection(&request, first).await.unwrap();
        let mut second = selection_command("subj-s-02", "SEL-B");
        second.subject_ref = other;
        cell.register_selection(&request, second).await.unwrap();

        // Exact opaque match: only the subject's own verdict.
        let filtered = cell
            .read_selection_page(
                &request,
                &RecordFilter {
                    search: None,
                    subject_ref: Some(subject.to_string()),
                },
                1,
                50,
            )
            .await
            .unwrap();
        assert_eq!(filtered.total, 1);
        assert_eq!(filtered.entries[0].code.as_str(), "SEL-A");

        // Malformed subjects match nothing; they never error the filter.
        let garbage = cell
            .read_selection_page(
                &request,
                &RecordFilter {
                    search: None,
                    subject_ref: Some("not-a-uuid".into()),
                },
                1,
                50,
            )
            .await
            .unwrap();
        assert_eq!(garbage.total, 0);

        // Unknown well-formed subject matches nothing.
        let unknown = cell
            .read_selection_page(
                &request,
                &RecordFilter {
                    search: None,
                    subject_ref: Some(PublicId::new_uuid7().to_string()),
                },
                1,
                50,
            )
            .await
            .unwrap();
        assert_eq!(unknown.total, 0);

        // No subject: the whole registry, search semantics unchanged.
        let all = cell
            .read_selection_page(&request, &RecordFilter::default(), 1, 50)
            .await
            .unwrap();
        assert_eq!(all.total, 2);
    }

    fn progeny_command(
        key: &str,
        code: &str,
        cross_ref: PublicId,
        individual: &str,
    ) -> ProgenyRegister {
        ProgenyRegister::parse(
            PublicId::new_uuid7(),
            code,
            format!("progeny {code}"),
            cross_ref,
            individual,
            IdempotencyKey::parse(key).unwrap(),
        )
        .unwrap()
    }

    async fn cross_id(cell: &mut BreedingCell<MemoryStore>, request: &RequestContext) -> PublicId {
        let project_id = project_id(cell, request).await;
        match cell
            .register_cross(
                request,
                cross_command("lin-c-0001", "LX-1", project_id, None),
            )
            .await
            .unwrap()
        {
            RegisterOutcome::Applied(entry) => entry.public_id,
            RegisterOutcome::Replayed(_) => panic!("fresh cross must apply"),
        }
    }

    #[tokio::test]
    async fn progeny_registers_replays_and_rejects() {
        let (mut cell, request) = setup();
        let project = project_id(&mut cell, &request).await;
        let cross = match cell
            .register_cross(&request, cross_command("lin-c-0001", "LX-1", project, None))
            .await
            .unwrap()
        {
            RegisterOutcome::Applied(entry) => entry.public_id,
            RegisterOutcome::Replayed(_) => panic!("fresh cross must apply"),
        };
        let kid = PublicId::new_uuid7();
        let applied = cell
            .register_progeny(
                &request,
                progeny_command("lin-p-01", "PG-1", cross, &kid.to_string()),
            )
            .await
            .unwrap();
        assert!(matches!(applied, RegisterOutcome::Applied(_)));
        // Identical resubmit replays without a second audit row.
        let replayed = cell
            .register_progeny(
                &request,
                progeny_command("lin-p-01", "PG-1", cross, &kid.to_string()),
            )
            .await
            .unwrap();
        assert!(matches!(replayed, RegisterOutcome::Replayed(_)));
        // A second cross claiming the same offspring is an identity
        // collision, never a merge.
        let rival_cross = match cell
            .register_cross(&request, cross_command("lin-c-0002", "LX-2", project, None))
            .await
            .unwrap()
        {
            RegisterOutcome::Applied(entry) => entry.public_id,
            RegisterOutcome::Replayed(_) => panic!("fresh cross must apply"),
        };
        assert_eq!(
            cell.register_progeny(
                &request,
                progeny_command("lin-p-02", "PG-2", rival_cross, &kid.to_string())
            )
            .await
            .unwrap_err(),
            Denial::InvalidInput
        );
        // A reused code with a different payload is also a collision.
        assert_eq!(
            cell.register_progeny(
                &request,
                progeny_command(
                    "lin-p-03",
                    "PG-1",
                    cross,
                    &PublicId::new_uuid7().to_string()
                )
            )
            .await
            .unwrap_err(),
            Denial::InvalidInput
        );
        // Dangling cross reference fails closed.
        assert_eq!(
            cell.register_progeny(
                &request,
                progeny_command(
                    "lin-p-04",
                    "PG-9",
                    PublicId::new_uuid7(),
                    &PublicId::new_uuid7().to_string()
                )
            )
            .await
            .unwrap_err(),
            Denial::InvalidInput
        );
    }

    #[tokio::test]
    async fn lineage_trio_resolves_in_canonical_order() {
        let (mut cell, request) = setup();
        let cross = cross_id(&mut cell, &request).await;
        // Cross LX-1 carries fixed test parents: female
        // ...0001 (dam), male ...0002 (sire) via parent_pair().
        let (f1, f2) = (
            PublicId::parse("01999999-0000-7000-8000-000000000001").unwrap(),
            PublicId::parse("01999999-0000-7000-8000-000000000002").unwrap(),
        );
        let kid = PublicId::new_uuid7();
        cell.register_progeny(
            &request,
            progeny_command("lin-t-01", "PT-1", cross, &kid.to_string()),
        )
        .await
        .unwrap();
        // Requested offspring-first: resolution still orders parents first.
        let resolved = cell
            .resolve_pedigree_lineage(&request, vec![kid, f1, f2])
            .await
            .unwrap();
        assert_eq!(resolved.status, LineageStatus::Available);
        assert_eq!(resolved.triples.len(), 3);
        let pos = |wanted: PublicId| {
            resolved
                .triples
                .iter()
                .position(|triple| triple.individual == wanted)
                .unwrap()
        };
        assert!(pos(f1) < pos(kid) && pos(f2) < pos(kid));
        let kid_triple = &resolved.triples[pos(kid)];
        // Sexed-role mapping: sire = male_parent, dam = female_parent.
        assert_eq!(kid_triple.sire, Some(f2));
        assert_eq!(kid_triple.dam, Some(f1));
        assert_eq!(kid_triple.cross_ref, Some(cross));
        // Founders carry no parents and no cross.
        assert_eq!(resolved.triples[pos(f1)].sire, None);
        assert_eq!(resolved.triples[pos(f1)].cross_ref, None);
        // Shuffled input resolves identically (row-order independence).
        let shuffled = cell
            .resolve_pedigree_lineage(&request, vec![f2, kid, f1])
            .await
            .unwrap();
        assert_eq!(shuffled, resolved);
    }

    #[tokio::test]
    async fn lineage_no_pedigree_is_explicit_not_an_error() {
        let (cell, request) = setup();
        let resolved = cell
            .resolve_pedigree_lineage(&request, vec![PublicId::new_uuid7(), PublicId::new_uuid7()])
            .await
            .unwrap();
        assert_eq!(resolved.status, LineageStatus::NoPedigree);
        assert!(resolved.triples.is_empty());
    }

    #[tokio::test]
    async fn lineage_malformed_requests_fail_closed() {
        let (cell, request) = setup();
        assert_eq!(
            cell.resolve_pedigree_lineage(&request, vec![])
                .await
                .unwrap_err(),
            Denial::InvalidInput
        );
        let dup = PublicId::new_uuid7();
        assert_eq!(
            cell.resolve_pedigree_lineage(&request, vec![dup, dup])
                .await
                .unwrap_err(),
            Denial::InvalidInput
        );
        let big = (0..=MAX_LINEAGE_INDIVIDUALS)
            .map(|_| PublicId::new_uuid7())
            .collect::<Vec<_>>();
        assert_eq!(
            cell.resolve_pedigree_lineage(&request, big)
                .await
                .unwrap_err(),
            Denial::InvalidInput
        );
    }

    #[tokio::test]
    async fn lineage_self_parent_and_cycle_are_fatal() {
        let (mut cell, request) = setup();
        let project = project_id(&mut cell, &request).await;
        // Selfing cross: offspring names its own individual as male parent
        // through a second cross... simplest direct case: progeny whose
        // cross has the offspring itself as a parent.
        let ego = PublicId::new_uuid7();
        let selfed_cross = match cell
            .register_cross(
                &request,
                CrossRegister::parse(
                    PublicId::new_uuid7(),
                    "LX-SELF",
                    "selfed",
                    project,
                    None,
                    ego.to_string(),                        // female
                    "01999999-0000-7000-8000-000000000002", // male
                    None,
                    None,
                    IdempotencyKey::parse("lin-s-01").unwrap(),
                )
                .unwrap(),
            )
            .await
            .unwrap()
        {
            RegisterOutcome::Applied(entry) => entry.public_id,
            RegisterOutcome::Replayed(_) => panic!("fresh cross must apply"),
        };
        cell.register_progeny(
            &request,
            progeny_command("lin-s-02", "PS-1", selfed_cross, &ego.to_string()),
        )
        .await
        .unwrap();
        // Ego is its own dam (female parent): fatal, no founder fallback.
        assert_eq!(
            cell.resolve_pedigree_lineage(&request, vec![ego])
                .await
                .unwrap_err(),
            Denial::InvalidInput
        );
        // Two-person cycle A -> B -> A across two actual crosses.
        let (a, b) = (PublicId::new_uuid7(), PublicId::new_uuid7());
        for (key, code, female, male, kid) in [
            (
                "lin-c-01",
                "LC-A",
                "01999999-0000-7000-8000-000000000001",
                b.to_string(),
                a,
            ),
            (
                "lin-c-02",
                "LC-B",
                "01999999-0000-7000-8000-000000000001",
                a.to_string(),
                b,
            ),
        ] {
            let cross = match cell
                .register_cross(
                    &request,
                    CrossRegister::parse(
                        PublicId::new_uuid7(),
                        code,
                        code,
                        project,
                        None,
                        female,
                        male,
                        None,
                        None,
                        IdempotencyKey::parse(key).unwrap(),
                    )
                    .unwrap(),
                )
                .await
                .unwrap()
            {
                RegisterOutcome::Applied(entry) => entry.public_id,
                RegisterOutcome::Replayed(_) => panic!("fresh cross must apply"),
            };
            cell.register_progeny(
                &request,
                progeny_command(key, code, cross, &kid.to_string()),
            )
            .await
            .unwrap();
        }
        assert_eq!(
            cell.resolve_pedigree_lineage(&request, vec![a, b])
                .await
                .unwrap_err(),
            Denial::InvalidInput
        );
    }

    #[tokio::test]
    async fn lineage_cross_tenant_call_is_an_authorization_failure() {
        let (mut cell, request) = setup();
        let cross = cross_id(&mut cell, &request).await;
        let kid = PublicId::new_uuid7();
        cell.register_progeny(
            &request,
            progeny_command("lin-x-01", "PX-1", cross, &kid.to_string()),
        )
        .await
        .unwrap();
        // A foreign tenant is denied at admission before any store read:
        // cross-tenant lineage is an explicit authorization failure,
        // never a silent founder and never a cross-tenant read. Row-level
        // invisibility (RLS + tenant-scoped queries) remains as
        // defense-in-depth underneath.
        let mut foreign = request.clone();
        foreign.tenant_id = TenantId::parse("tenant.99").unwrap();
        assert_eq!(
            cell.resolve_pedigree_lineage(&foreign, vec![kid])
                .await
                .unwrap_err(),
            Denial::TenantScope
        );
    }

    /// Register a cross with chosen parents (female, male) instead of the
    /// fixed `parent_pair` fixture, for multi-generation pedigrees.
    fn cross_with_parents(
        key: &str,
        code: &str,
        project_ref: PublicId,
        female: &str,
        male: &str,
    ) -> CrossRegister {
        CrossRegister::parse(
            PublicId::new_uuid7(),
            code,
            "multi-generation cross",
            project_ref,
            None,
            female,
            male,
            Some("biparental".into()),
            Some("F1".into()),
            IdempotencyKey::parse(key).unwrap(),
        )
        .unwrap()
    }

    async fn register_cross_with(
        cell: &mut BreedingCell<MemoryStore>,
        request: &RequestContext,
        project: PublicId,
        key: &str,
        code: &str,
        female: &str,
        male: &str,
    ) -> PublicId {
        match cell
            .register_cross(
                request,
                cross_with_parents(key, code, project, female, male),
            )
            .await
            .unwrap()
        {
            RegisterOutcome::Applied(entry) => entry.public_id,
            RegisterOutcome::Replayed(_) => panic!("fresh cross must apply"),
        }
    }

    async fn register_progeny_for(
        cell: &mut BreedingCell<MemoryStore>,
        request: &RequestContext,
        key: &str,
        code: &str,
        cross: PublicId,
        individual: PublicId,
    ) {
        cell.register_progeny(
            request,
            progeny_command(key, code, cross, &individual.to_string()),
        )
        .await
        .unwrap();
    }

    fn triple_of(resolved: &LineageResolution, wanted: PublicId) -> &LineageTriple {
        resolved
            .triples
            .iter()
            .find(|triple| triple.individual == wanted)
            .expect("triple present")
    }

    fn observed_of(resolved: &LineageResolution, wanted: PublicId) -> bool {
        let pos = resolved
            .triples
            .iter()
            .position(|triple| triple.individual == wanted)
            .expect("triple present");
        resolved.observed[pos]
    }

    #[tokio::test]
    async fn expansion_two_level_ancestry_marks_observed() {
        // Grandparents A,B -> P; C,D -> Q; P,Q -> X. Request [X].
        let (mut cell, request) = setup();
        let project = project_id(&mut cell, &request).await;
        let (a, b, c, d, p, q, x) = (
            PublicId::new_uuid7(),
            PublicId::new_uuid7(),
            PublicId::new_uuid7(),
            PublicId::new_uuid7(),
            PublicId::new_uuid7(),
            PublicId::new_uuid7(),
            PublicId::new_uuid7(),
        );
        let cross_p = register_cross_with(
            &mut cell,
            &request,
            project,
            "exp2-c-p",
            "EXP2-P",
            &a.to_string(),
            &b.to_string(),
        )
        .await;
        let cross_q = register_cross_with(
            &mut cell,
            &request,
            project,
            "exp2-c-q",
            "EXP2-Q",
            &c.to_string(),
            &d.to_string(),
        )
        .await;
        let cross_x = register_cross_with(
            &mut cell,
            &request,
            project,
            "exp2-c-x",
            "EXP2-X",
            &p.to_string(),
            &q.to_string(),
        )
        .await;
        register_progeny_for(&mut cell, &request, "exp2-p-p", "EXP2-PP", cross_p, p).await;
        register_progeny_for(&mut cell, &request, "exp2-p-q", "EXP2-QQ", cross_q, q).await;
        register_progeny_for(&mut cell, &request, "exp2-p-x", "EXP2-XX", cross_x, x).await;

        let resolved = cell
            .resolve_pedigree_lineage(&request, vec![x])
            .await
            .unwrap();
        assert_eq!(resolved.status, LineageStatus::Available);
        // Full closure, each exactly once: 4 grandparents + 2 parents + X.
        assert_eq!(resolved.triples.len(), 7);
        let ids: std::collections::BTreeSet<uuid::Uuid> = resolved
            .triples
            .iter()
            .map(|triple| triple.individual.as_uuid())
            .collect();
        assert_eq!(ids.len(), 7);
        // Sexed-role mapping through two generations.
        assert_eq!(triple_of(&resolved, p).dam, Some(a));
        assert_eq!(triple_of(&resolved, p).sire, Some(b));
        assert_eq!(triple_of(&resolved, x).dam, Some(p));
        assert_eq!(triple_of(&resolved, x).sire, Some(q));
        assert_eq!(triple_of(&resolved, x).cross_ref, Some(cross_x));
        // Grandparents are founder endpoints.
        assert_eq!(triple_of(&resolved, a).sire, None);
        // Parents precede offspring everywhere (Kahn over the closure).
        let pos = |wanted: PublicId| {
            resolved
                .triples
                .iter()
                .position(|triple| triple.individual == wanted)
                .unwrap()
        };
        for (parent, kid) in [(a, p), (b, p), (c, q), (d, q), (p, x), (q, x)] {
            assert!(pos(parent) < pos(kid), "parent must precede offspring");
        }
        // Only the requested individual is observed; ancestors are not.
        assert!(observed_of(&resolved, x));
        for ancestor in [a, b, c, d, p, q] {
            assert!(!observed_of(&resolved, ancestor));
        }
        // Deterministic reread.
        let again = cell
            .resolve_pedigree_lineage(&request, vec![x])
            .await
            .unwrap();
        assert_eq!(again, resolved);
    }

    #[tokio::test]
    async fn expansion_shared_ancestor_appears_once() {
        // Full-sib mating: A x B -> P and A x B -> Q; P x Q -> X.
        // Ancestor A is reachable three ways but recorded once.
        let (mut cell, request) = setup();
        let project = project_id(&mut cell, &request).await;
        let (a, b, p, q, x) = (
            PublicId::new_uuid7(),
            PublicId::new_uuid7(),
            PublicId::new_uuid7(),
            PublicId::new_uuid7(),
            PublicId::new_uuid7(),
        );
        for (key, code, kid) in [("sh-cross-p", "SH-P", p), ("sh-cross-q", "SH-Q", q)] {
            let cross = register_cross_with(
                &mut cell,
                &request,
                project,
                key,
                code,
                &a.to_string(),
                &b.to_string(),
            )
            .await;
            register_progeny_for(&mut cell, &request, key, code, cross, kid).await;
        }
        let cross_x = register_cross_with(
            &mut cell,
            &request,
            project,
            "sh-cross-x",
            "SH-X",
            &p.to_string(),
            &q.to_string(),
        )
        .await;
        register_progeny_for(&mut cell, &request, "sh-prog-x", "SH-XX", cross_x, x).await;

        let resolved = cell
            .resolve_pedigree_lineage(&request, vec![x])
            .await
            .unwrap();
        assert_eq!(resolved.triples.len(), 5);
        let count_a = resolved
            .triples
            .iter()
            .filter(|triple| triple.individual == a)
            .count();
        assert_eq!(count_a, 1, "shared ancestor recorded exactly once");
    }

    #[tokio::test]
    async fn expansion_multiple_roots_share_ancestors() {
        // X1 = P x Q, X2 = P x R. Request [X1, X2] and [X2, X1]: same
        // closure, P recorded once, order independent of request order.
        let (mut cell, request) = setup();
        let project = project_id(&mut cell, &request).await;
        let (a, b, c, d, p, q, r, x1, x2) = (
            PublicId::new_uuid7(),
            PublicId::new_uuid7(),
            PublicId::new_uuid7(),
            PublicId::new_uuid7(),
            PublicId::new_uuid7(),
            PublicId::new_uuid7(),
            PublicId::new_uuid7(),
            PublicId::new_uuid7(),
            PublicId::new_uuid7(),
        );
        let mk = [
            ("mr-cross-p", "MR-P", a, b, p),
            ("mr-cross-q", "MR-Q", c, d, q),
            ("mr-cross-r", "MR-R", a, c, r),
            ("mr-cross-x1", "MR-X1", p, q, x1),
            ("mr-cross-x2", "MR-X2", p, r, x2),
        ];
        for (key, code, female, male, kid) in mk {
            let cross = register_cross_with(
                &mut cell,
                &request,
                project,
                key,
                code,
                &female.to_string(),
                &male.to_string(),
            )
            .await;
            register_progeny_for(&mut cell, &request, key, code, cross, kid).await;
        }

        let forward = cell
            .resolve_pedigree_lineage(&request, vec![x1, x2])
            .await
            .unwrap();
        let backward = cell
            .resolve_pedigree_lineage(&request, vec![x2, x1])
            .await
            .unwrap();
        assert_eq!(forward, backward);
        // A reachable via P and via R; C via Q and via R: each once.
        assert_eq!(forward.triples.len(), 9);
        assert!(observed_of(&forward, x1) && observed_of(&forward, x2));
        assert!(!observed_of(&forward, p));
    }

    #[tokio::test]
    async fn expansion_selfing_is_accepted_self_reference_is_fatal() {
        // Legitimate selfing: S x S -> P. Sire == dam is one parent
        // entry, accepted; the offspring is distinct from both.
        let (mut cell, request) = setup();
        let project = project_id(&mut cell, &request).await;
        let (s, p) = (PublicId::new_uuid7(), PublicId::new_uuid7());
        let cross = register_cross_with(
            &mut cell,
            &request,
            project,
            "sf-cross-01",
            "SF-1",
            &s.to_string(),
            &s.to_string(),
        )
        .await;
        register_progeny_for(&mut cell, &request, "sf-prog-01", "SF-P1", cross, p).await;
        let resolved = cell
            .resolve_pedigree_lineage(&request, vec![p])
            .await
            .unwrap();
        assert_eq!(resolved.status, LineageStatus::Available);
        let triple = triple_of(&resolved, p);
        assert_eq!(triple.sire, Some(s));
        assert_eq!(triple.dam, Some(s));
        // Self-reference through expansion stays fatal: B's sire is A,
        // A's sire is B (two-node cycle discovered below the request).
        let (a, b) = (PublicId::new_uuid7(), PublicId::new_uuid7());
        let cross_a = register_cross_with(
            &mut cell,
            &request,
            project,
            "sf-cross-a",
            "SF-A",
            &b.to_string(),
            &s.to_string(),
        )
        .await;
        register_progeny_for(&mut cell, &request, "sf-prog-a", "SF-PA", cross_a, a).await;
        let cross_b = register_cross_with(
            &mut cell,
            &request,
            project,
            "sf-cross-b",
            "SF-B",
            &a.to_string(),
            &s.to_string(),
        )
        .await;
        register_progeny_for(&mut cell, &request, "sf-prog-b", "SF-PB", cross_b, b).await;
        assert_eq!(
            cell.resolve_pedigree_lineage(&request, vec![b])
                .await
                .unwrap_err(),
            Denial::InvalidInput
        );
    }

    #[tokio::test]
    async fn expansion_longer_cycle_is_fatal() {
        // Three-node cycle A -> B -> C -> A, requested at C: expansion
        // terminates via the visited set, Kahn cannot complete, explicit
        // error — never silent truncation or founder conversion.
        let (mut cell, request) = setup();
        let project = project_id(&mut cell, &request).await;
        let (a, b, c, f) = (
            PublicId::new_uuid7(),
            PublicId::new_uuid7(),
            PublicId::new_uuid7(),
            PublicId::new_uuid7(),
        );
        // A is offspring of (B, F); B of (C, F); C of (A, F).
        for (key, code, female, male, kid) in [
            ("lc-cross-a", "LC-A", b, f, a),
            ("lc-cross-b", "LC-B", c, f, b),
            ("lc-cross-c", "LC-C", a, f, c),
        ] {
            let cross = register_cross_with(
                &mut cell,
                &request,
                project,
                key,
                code,
                &female.to_string(),
                &male.to_string(),
            )
            .await;
            register_progeny_for(&mut cell, &request, key, code, cross, kid).await;
        }
        assert_eq!(
            cell.resolve_pedigree_lineage(&request, vec![c])
                .await
                .unwrap_err(),
            Denial::InvalidInput
        );
    }

    #[tokio::test]
    async fn expansion_total_budget_exceeded_fails_explicitly() {
        // 150 offspring from 150 distinct founder pairs, all requested:
        // 450 individuals at depth 1, over the 200 total cap. Must fail
        // closed instead of truncating the pedigree the science would
        // consume. (Depth stays 1, isolating the total cap from the
        // depth guard pinned below.)
        let (mut cell, request) = setup();
        let project = project_id(&mut cell, &request).await;
        let mut kids = Vec::new();
        for index in 0..150 {
            let (f1, f2, kid) = (
                PublicId::new_uuid7(),
                PublicId::new_uuid7(),
                PublicId::new_uuid7(),
            );
            let code = format!("BD-{index:03}");
            let cross = register_cross_with(
                &mut cell,
                &request,
                project,
                &format!("bd-c-{index:03}"),
                &code,
                &f1.to_string(),
                &f2.to_string(),
            )
            .await;
            register_progeny_for(
                &mut cell,
                &request,
                &format!("bd-p-{index:03}"),
                &code,
                cross,
                kid,
            )
            .await;
            kids.push(kid);
        }
        assert_eq!(
            cell.resolve_pedigree_lineage(&request, kids)
                .await
                .unwrap_err(),
            Denial::InvalidInput
        );
    }

    #[tokio::test]
    async fn expansion_depth_budget_exceeded_fails_explicitly() {
        // A chain deeper than MAX_EXPANSION_DEPTH generations fails even
        // when the total population fits: the depth guard bounds
        // recursion work independently of the population cap.
        use crate::lineage::MAX_EXPANSION_DEPTH;
        let (mut cell, request) = setup();
        let project = project_id(&mut cell, &request).await;
        let founder = PublicId::new_uuid7();
        let mut child = founder;
        for index in 0..=MAX_EXPANSION_DEPTH {
            let next = PublicId::new_uuid7();
            let code = format!("DD-{index:03}");
            let cross = register_cross_with(
                &mut cell,
                &request,
                project,
                &format!("dd-c-{index:03}"),
                &code,
                &child.to_string(),
                &founder.to_string(),
            )
            .await;
            register_progeny_for(
                &mut cell,
                &request,
                &format!("dd-p-{index:03}"),
                &code,
                cross,
                next,
            )
            .await;
            child = next;
        }
        assert_eq!(
            cell.resolve_pedigree_lineage(&request, vec![child])
                .await
                .unwrap_err(),
            Denial::InvalidInput
        );
    }
}
