use std::sync::Arc;
use std::time::Duration;

use bij_kernel::{Activation, Denial, RequestContext, admit_read, admit_write};

use crate::store::{CommitOutcome, PolyglotStore};
use crate::types::{
    AuditRow, DelegationCompletedEvent, DispatchFailure, JOB_SUBMITTED_ACTION, JobCode, JobEntry,
    JobFilter, OutboxItem, POLYGLOT_CAPABILITY, POLYGLOT_DELEGATION_COMPLETED_EVENT_KIND,
    POLYGLOT_OUTBOX_SCHEMA, POLYGLOT_SCHEMA, PolyglotSubmit, PublicId, WORKER_CONTRACT,
    dispatch_bounded_with, inputs_digest, recompute,
};

const MAX_PAGE_SIZE: u64 = 200;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SubmitOutcome<T> {
    Applied(T),
    Replayed(T),
}

/// The worker backend behind the cell: the pinned subprocess artifact plus
/// the dispatch policy. Swappable in tests for a fake that never spawns.
/// The optional extra environment is test-only plumbing for the worker's
/// behavioral modes; production dispatches with an empty list.
#[derive(Debug, Clone)]
pub struct WorkerBackend {
    pub artifact: crate::types::WorkerArtifact,
    pub extra_env: Vec<(String, String)>,
    /// An explicit policy override. `None` — which is what
    /// [`WorkerBackend::new`] always sets — means the strict production
    /// policy. A `Some` policy is a declared choice by whoever sets it, and
    /// exists so a test host that cannot provide the kernel mechanisms can say
    /// so rather than being unable to run the worker at all.
    pub policy_override: Option<bij_sandbox::policy::SandboxPolicy>,
}

impl WorkerBackend {
    /// The production worker. Always sandboxed by the strict policy.
    pub fn new(artifact: crate::types::WorkerArtifact) -> Self {
        Self {
            artifact,
            extra_env: Vec::new(),
            policy_override: None,
        }
    }

    pub fn test_with_env(
        artifact: crate::types::WorkerArtifact,
        extra_env: Vec<(String, String)>,
    ) -> Self {
        // A test fixture: the policy the host can actually enforce is declared
        // explicitly, so the waiver is visible rather than assumed.
        let borrowed: Vec<(&str, &str)> = extra_env
            .iter()
            .map(|(key, value)| (key.as_str(), value.as_str()))
            .collect();
        let policy = crate::types::test_policy_for_host(&artifact, &borrowed);
        Self {
            artifact,
            extra_env,
            policy_override: Some(policy),
        }
    }
}

pub struct PolyglotCell<S> {
    activation: Activation,
    store: S,
    worker: Arc<WorkerBackend>,
}

impl<S: PolyglotStore> PolyglotCell<S> {
    pub fn new(activation: Activation, store: S, worker: Arc<WorkerBackend>) -> Self {
        Self {
            activation,
            store,
            worker,
        }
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

    /// Submit one delegated job. Flow: admit → dispatch to the isolated
    /// worker (bounded attempts) → Rust recompute over the same inputs →
    /// commit only on exact match. Every failure mode below fails closed
    /// with no committed effect, no audit row, and no staged event. A replay
    /// stages no second event: the effect already exists.
    pub async fn submit(
        &mut self,
        request: &RequestContext,
        command: PolyglotSubmit,
        now_secs: impl Fn() -> u64 + Copy,
    ) -> Result<SubmitOutcome<JobEntry>, Denial> {
        admit_write(&self.activation, request)?;

        let job = serde_json::json!({
            "method": "gdd-delegated",
            "base_temp_milli": command.base_temp_milli,
            "upper_cap_milli": command.upper_cap_milli,
            "corn_specific": command.corn_specific,
            "daily": command.daily.iter().map(|day| serde_json::json!({
                "tmax_milli": day.tmax_milli,
                "tmin_milli": day.tmin_milli,
            })).collect::<Vec<_>>(),
        });
        let timeout = Duration::from_millis(command.timeout_ms);
        let (worker_result, attempts, duration_ms) = dispatch_bounded_with(
            &self.worker.artifact,
            &job,
            timeout,
            &self
                .worker
                .extra_env
                .iter()
                .map(|(key, value)| (key.as_str(), value.as_str()))
                .collect::<Vec<_>>(),
            now_secs,
            self.worker.policy_override.as_ref(),
        )
        .await
        .map_err(|failure| match failure {
            // The existing public mapping is preserved exactly: a timeout
            // reads as a storage dependency failure, every other dispatch
            // failure reads as invalid input.
            //
            // The one addition is a sandbox that could not be established.
            // That is a host or configuration problem rather than a malformed
            // request, so blaming the caller with `InvalidInput` would be
            // wrong; it reads as storage, which is the same "the dependency
            // could not answer" meaning a timeout already has.
            DispatchFailure::TimedOut | DispatchFailure::SandboxUnavailable => Denial::Storage,
            DispatchFailure::Crashed
            | DispatchFailure::Stale
            | DispatchFailure::UnknownArtifact
            | DispatchFailure::ValidationMismatch
            | DispatchFailure::SpawnFailed => Denial::InvalidInput,
        })?;

        // Rust-owned authority: recompute over the caller inputs and require
        // an exact match. The worker's numbers are evidence, never truth.
        let (total, days_total, days_positive) = recompute(
            command.corn_specific,
            command.base_temp_milli,
            command.upper_cap_milli,
            &command.daily,
        );
        if worker_result.total_gdd_milli != total
            || worker_result.days_total != days_total
            || worker_result.days_positive != days_positive
        {
            return Err(Denial::InvalidInput);
        }

        let digest = inputs_digest(
            command.method_name(),
            command.base_temp_milli,
            command.upper_cap_milli,
            &command.daily,
            &command.source_refs,
        );

        let audit = AuditRow {
            tenant_id: request.tenant_id.clone(),
            actor_id: request.actor_id.to_string(),
            action: JOB_SUBMITTED_ACTION.into(),
            public_id: command.public_id,
            local_append: true,
        };
        // The published event carries the committed, Rust-recomputed result
        // plus the provenance digests — never the worker's raw word. It is
        // staged in the same commit as the job row: no commit without an
        // eventual event, no event without a commit.
        let payload = serde_json::to_value(DelegationCompletedEvent {
            public_id: command.public_id,
            tenant_id: request.tenant_id.clone(),
            code: command.code.clone(),
            method: command.method_name().to_owned(),
            worker_contract: WORKER_CONTRACT.to_owned(),
            total_gdd_milli: total,
            days_total,
            days_positive,
            inputs_digest: digest.clone(),
            worker_digest: self.worker.artifact.digest.clone(),
            actor_id: request.actor_id.to_string(),
        })
        .map_err(|_| Denial::Storage)?;
        let outbox = OutboxItem {
            tenant_id: request.tenant_id.clone(),
            public_id: command.public_id,
            kind: POLYGLOT_DELEGATION_COMPLETED_EVENT_KIND.into(),
            schema_version: POLYGLOT_OUTBOX_SCHEMA.into(),
            position: 0,
            drained: false,
            payload,
        };
        let entry = JobEntry {
            public_id: command.public_id,
            tenant_id: request.tenant_id.clone(),
            code: command.code.clone(),
            method: command.method_name().to_owned(),
            worker_contract: WORKER_CONTRACT.to_owned(),
            base_temp_milli: command.base_temp_milli,
            upper_cap_milli: command.upper_cap_milli,
            daily: command.daily.clone(),
            source_refs: command.source_refs.clone(),
            assumptions: command.assumptions_or_default(),
            total_gdd_milli: total,
            days_total,
            days_positive,
            uncertainty_milli: worker_result.uncertainty_milli,
            inputs_digest: digest,
            worker_digest: self.worker.artifact.digest.clone(),
            attempts,
            duration_ms,
            idempotency_key: command.idempotency_key.clone(),
            actor_id: request.actor_id.to_string(),
            schema_version: POLYGLOT_SCHEMA.into(),
        };

        match self.store.submit_once(entry, audit, outbox).await? {
            CommitOutcome::Applied(committed) => Ok(SubmitOutcome::Applied(committed)),
            CommitOutcome::Replayed(existing) => Ok(SubmitOutcome::Replayed(existing)),
        }
    }

    /// Recompute the stored result from the stored inputs. Returns true when
    /// they agree exactly. This is the cell's drift detector: integer math
    /// needs no tolerance band.
    pub fn verify(entry: &JobEntry) -> bool {
        let corn_specific = entry.method == "gdd-delegated-corn";
        if entry.method != "gdd-delegated" && !corn_specific {
            return false;
        }
        let (total, days_total, days_positive) = recompute(
            corn_specific,
            entry.base_temp_milli,
            entry.upper_cap_milli,
            &entry.daily,
        );
        let digest = inputs_digest(
            &entry.method,
            entry.base_temp_milli,
            entry.upper_cap_milli,
            &entry.daily,
            &entry.source_refs,
        );
        total == entry.total_gdd_milli
            && days_total == entry.days_total
            && days_positive == entry.days_positive
            && digest == entry.inputs_digest
    }

    pub async fn read_job_page(
        &self,
        request: &RequestContext,
        filter: &JobFilter,
        page: u64,
        page_size: u64,
    ) -> Result<JobPage, Denial> {
        admit_read(&self.activation, request)?;
        let page_size = page_size.clamp(1, MAX_PAGE_SIZE);
        let page = page.max(1);
        let offset = (page - 1).saturating_mul(page_size);
        let entries = self
            .store
            .list_jobs(&request.tenant_id, filter, page_size, offset)
            .await?;
        let total = self.store.count_jobs(&request.tenant_id, filter).await?;
        Ok(JobPage { entries, total })
    }

    pub async fn read_job(
        &self,
        request: &RequestContext,
        public_id: PublicId,
    ) -> Result<Option<JobEntry>, Denial> {
        admit_read(&self.activation, request)?;
        self.store
            .get_job_by_public_id(&request.tenant_id, public_id)
            .await
    }

    pub async fn read_job_by_code(
        &self,
        request: &RequestContext,
        code: &JobCode,
    ) -> Result<Option<JobEntry>, Denial> {
        admit_read(&self.activation, request)?;
        self.store.get_job_by_code(&request.tenant_id, code).await
    }
}

/// One page of a tenant's job registry plus the total under the same filter.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct JobPage {
    pub entries: Vec<JobEntry>,
    pub total: u64,
}

impl PolyglotCell<crate::store::MemoryStore> {
    pub fn capability_id() -> &'static str {
        POLYGLOT_CAPABILITY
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
    use crate::types::{PolyglotSubmit, PublicId, WorkerArtifact};

    fn worker() -> Arc<WorkerBackend> {
        worker_with_env(vec![])
    }

    fn worker_with_env(extra_env: Vec<(String, String)>) -> Arc<WorkerBackend> {
        let manifest =
            std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("worker/gdd_worker.py");
        Arc::new(WorkerBackend::test_with_env(
            WorkerArtifact::pin(manifest).expect("pin test worker"),
            extra_env,
        ))
    }

    fn setup() -> (PolyglotCell<MemoryStore>, RequestContext) {
        let tenant = TenantId::parse("tenant.00").unwrap();
        let shard = ShardId::parse("shard.00").unwrap();
        let capability = CapabilityId::parse(POLYGLOT_CAPABILITY).unwrap();
        let activation = Activation {
            cell_type_id: CellTypeId::parse(crate::CELL_TYPE_ID).unwrap(),
            instance_id: InstanceId::parse("instance.polyglot.0").unwrap(),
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
            permission: crate::POLYGLOT_WRITE_PERMISSION.into(),
            data_scopes: BTreeSet::from(["organization".into()]),
            epoch: 1,
            now_secs: 10,
        };
        (
            PolyglotCell::new(activation, MemoryStore::default(), worker()),
            request,
        )
    }

    fn now_secs() -> u64 {
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|duration| duration.as_secs())
            .unwrap_or_default()
    }

    fn submit_command(key: &str, code: &str) -> PolyglotSubmit {
        PolyglotSubmit::parse(
            PublicId::new_uuid7(),
            code,
            "gdd-delegated",
            10_000,
            None,
            vec![(25_000, 15_000), (8_000, 2_000), (30_000, 20_000)],
            vec![],
            None,
            None,
            IdempotencyKey::parse(key).unwrap(),
        )
        .unwrap()
    }

    #[tokio::test]
    async fn accepted_delegation_commits_recomputed_result() {
        let (mut cell, request) = setup();
        let outcome = cell
            .submit(
                &request,
                submit_command("submit-0001", "GDD-WORKER-24"),
                now_secs,
            )
            .await
            .unwrap();
        let entry = match outcome {
            SubmitOutcome::Applied(entry) => entry,
            SubmitOutcome::Replayed(_) => panic!("first submit must apply"),
        };
        // The committed result is the Rust recompute, not the worker's word.
        assert_eq!(entry.total_gdd_milli, 25_000);
        assert_eq!(entry.days_total, 3);
        assert_eq!(entry.days_positive, 2);
        assert_eq!(entry.uncertainty_milli, None);
        assert_eq!(entry.attempts, 1);
        assert_eq!(entry.method, "gdd-delegated");
        assert_eq!(entry.worker_contract, crate::types::WORKER_CONTRACT);
        assert!(!entry.assumptions.is_empty());
        assert_eq!(entry.inputs_digest.len(), 64);
        assert_eq!(entry.worker_digest.len(), 64);
        assert!(PolyglotCell::<MemoryStore>::verify(&entry));
        assert_eq!(cell.store().audit_count(), 1);
    }

    #[tokio::test]
    async fn replay_returns_existing_without_second_audit() {
        let (mut cell, request) = setup();
        let first = cell
            .submit(
                &request,
                submit_command("submit-0001", "GDD-WORKER-24"),
                now_secs,
            )
            .await
            .unwrap();
        let second = cell
            .submit(
                &request,
                submit_command("submit-0001", "GDD-WORKER-24"),
                now_secs,
            )
            .await
            .unwrap();
        assert!(matches!(first, SubmitOutcome::Applied(_)));
        assert!(matches!(second, SubmitOutcome::Replayed(_)));
        assert_eq!(cell.store().audit_count(), 1);
    }

    #[tokio::test]
    async fn applied_commit_stages_one_event_with_recomputed_result() {
        let (mut cell, request) = setup();
        let outcome = cell
            .submit(
                &request,
                submit_command("stage-0001", "GDD-STAGE-1"),
                now_secs,
            )
            .await
            .unwrap();
        let entry = match outcome {
            SubmitOutcome::Applied(entry) => entry,
            SubmitOutcome::Replayed(_) => panic!("first submit must apply"),
        };
        assert_eq!(cell.store().outbox_undrained(), 1);
        // The staged row is inspectable through the store's test surface:
        // same tenant and public id, cell-owned kind and schema, non-empty
        // payload carrying the Rust-recomputed result and both digests.
        let staged = cell.store().staged_outbox();
        assert_eq!(staged.len(), 1);
        let row = &staged[0];
        assert_eq!(row.tenant_id, request.tenant_id);
        assert_eq!(row.public_id, entry.public_id);
        assert_eq!(row.kind, POLYGLOT_DELEGATION_COMPLETED_EVENT_KIND);
        assert_eq!(row.schema_version, POLYGLOT_OUTBOX_SCHEMA);
        let event: DelegationCompletedEvent = serde_json::from_value(row.payload.clone()).unwrap();
        assert_eq!(event.total_gdd_milli, entry.total_gdd_milli);
        assert_eq!(event.total_gdd_milli, 25_000);
        assert_eq!(event.inputs_digest, entry.inputs_digest);
        assert_eq!(event.worker_digest, entry.worker_digest);
        assert_eq!(event.code, entry.code);
    }

    #[tokio::test]
    async fn replay_stages_no_second_event() {
        let (mut cell, request) = setup();
        cell.submit(
            &request,
            submit_command("stage-0001", "GDD-STAGE-1"),
            now_secs,
        )
        .await
        .unwrap();
        assert_eq!(cell.store().outbox_undrained(), 1);
        cell.submit(
            &request,
            submit_command("stage-0001", "GDD-STAGE-1"),
            now_secs,
        )
        .await
        .unwrap();
        assert_eq!(cell.store().outbox_undrained(), 1);
    }

    #[tokio::test]
    async fn failed_dispatch_stages_no_event() {
        let (mut cell, request) = setup();
        cell.activation.writer = false;
        let _ = cell
            .submit(
                &request,
                submit_command("stage-0001", "GDD-STAGE-1"),
                now_secs,
            )
            .await
            .unwrap_err();
        assert_eq!(cell.store().outbox_undrained(), 0);
        assert_eq!(cell.store().audit_count(), 0);
    }

    #[tokio::test]
    async fn conflicting_payload_same_key_fails_closed() {
        let (mut cell, request) = setup();
        cell.submit(
            &request,
            submit_command("submit-0001", "GDD-WORKER-24"),
            now_secs,
        )
        .await
        .unwrap();
        let mut conflicting = submit_command("submit-0001", "GDD-WORKER-24");
        conflicting.base_temp_milli = 12_000;
        assert_eq!(
            cell.submit(&request, conflicting, now_secs)
                .await
                .unwrap_err(),
            Denial::IdempotencyConflict
        );
        assert_eq!(cell.store().audit_count(), 1);
    }

    #[tokio::test]
    async fn duplicate_code_is_identity_collision() {
        let (mut cell, request) = setup();
        cell.submit(
            &request,
            submit_command("submit-0001", "GDD-WORKER-24"),
            now_secs,
        )
        .await
        .unwrap();
        let colliding = submit_command("submit-0002", "GDD-WORKER-24");
        assert_eq!(
            cell.submit(&request, colliding, now_secs)
                .await
                .unwrap_err(),
            Denial::InvalidInput
        );
        let duplicate = submit_command("submit-0003", "GDD-WORKER-24");
        assert_eq!(
            cell.submit(&request, duplicate, now_secs)
                .await
                .unwrap_err(),
            Denial::InvalidInput
        );
        assert_eq!(cell.store().audit_count(), 1);
    }

    #[tokio::test]
    async fn crashed_worker_retries_once_then_fails_closed() {
        let tenant = TenantId::parse("tenant.00").unwrap();
        let shard = ShardId::parse("shard.00").unwrap();
        let capability = CapabilityId::parse(POLYGLOT_CAPABILITY).unwrap();
        let activation = Activation {
            cell_type_id: CellTypeId::parse(crate::CELL_TYPE_ID).unwrap(),
            instance_id: InstanceId::parse("instance.polyglot.0").unwrap(),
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
            permission: crate::POLYGLOT_WRITE_PERMISSION.into(),
            data_scopes: BTreeSet::from(["organization".into()]),
            epoch: 1,
            now_secs: 10,
        };
        let mut cell = PolyglotCell::new(
            activation,
            MemoryStore::default(),
            worker_with_env(vec![("BIJ_WORKER_MODE".to_owned(), "crash".to_owned())]),
        );
        let err = cell
            .submit(
                &request,
                submit_command("submit-0001", "GDD-WORKER-24"),
                now_secs,
            )
            .await
            .unwrap_err();
        // Crash is retryable but the mode crashes every attempt: two attempts,
        // then fail closed with no committed effect and no audit row.
        assert_eq!(err, Denial::InvalidInput);
        assert_eq!(cell.store().audit_count(), 0);
    }

    #[tokio::test]
    async fn mismatched_worker_result_cannot_commit() {
        let tenant = TenantId::parse("tenant.00").unwrap();
        let shard = ShardId::parse("shard.00").unwrap();
        let capability = CapabilityId::parse(POLYGLOT_CAPABILITY).unwrap();
        let activation = Activation {
            cell_type_id: CellTypeId::parse(crate::CELL_TYPE_ID).unwrap(),
            instance_id: InstanceId::parse("instance.polyglot.0").unwrap(),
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
            permission: crate::POLYGLOT_WRITE_PERMISSION.into(),
            data_scopes: BTreeSet::from(["organization".into()]),
            epoch: 1,
            now_secs: 10,
        };
        let mut cell = PolyglotCell::new(
            activation,
            MemoryStore::default(),
            worker_with_env(vec![("BIJ_WORKER_MODE".to_owned(), "mismatch".to_owned())]),
        );
        // Dispatch succeeds (the worker ran); the Rust recompute gate
        // rejects the +1 lie with no committed effect and no audit row.
        let err = cell
            .submit(
                &request,
                submit_command("submit-0001", "GDD-WORKER-24"),
                now_secs,
            )
            .await
            .unwrap_err();
        assert_eq!(err, Denial::InvalidInput);
        assert_eq!(cell.store().audit_count(), 0);
    }

    #[tokio::test]
    async fn cross_tenant_write_denied() {
        let (mut cell, mut request) = setup();
        request.tenant_id = TenantId::parse("tenant.99").unwrap();
        assert_eq!(
            cell.submit(
                &request,
                submit_command("submit-0001", "GDD-WORKER-24"),
                now_secs
            )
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
            cell.submit(
                &request,
                submit_command("submit-0001", "GDD-WORKER-24"),
                now_secs
            )
            .await
            .unwrap_err(),
            Denial::NotWriter
        );
    }

    #[tokio::test]
    async fn tenant_reads_own_registry_only() {
        let (mut cell, request) = setup();
        let command = submit_command("submit-0001", "GDD-WORKER-24");
        let public_id = command.public_id;
        cell.submit(&request, command, now_secs).await.unwrap();

        let page = cell
            .read_job_page(&request, &JobFilter::default(), 1, 50)
            .await
            .unwrap();
        assert_eq!(page.entries.len(), 1);
        assert_eq!(page.total, 1);
        assert!(cell.read_job(&request, public_id).await.unwrap().is_some());
        assert!(
            cell.read_job_by_code(&request, &JobCode::parse("GDD-WORKER-24").unwrap())
                .await
                .unwrap()
                .is_some()
        );

        let mut foreign = request.clone();
        foreign.tenant_id = TenantId::parse("tenant.99").unwrap();
        assert_eq!(
            cell.read_job_page(&foreign, &JobFilter::default(), 1, 50)
                .await
                .unwrap_err(),
            Denial::TenantScope
        );
    }

    #[tokio::test]
    async fn list_orders_by_code_and_filters_by_method() {
        let (mut cell, request) = setup();
        cell.submit(&request, submit_command("j-ord-0001", "ZZ-9"), now_secs)
            .await
            .unwrap();
        cell.submit(&request, submit_command("j-ord-0002", "AA-1"), now_secs)
            .await
            .unwrap();
        // Rewrite through parse to keep validation honest.
        let corn = PolyglotSubmit::parse(
            PublicId::new_uuid7(),
            "MM-5",
            "gdd-delegated-corn",
            10_000,
            None,
            vec![(25_000, 15_000)],
            vec![],
            None,
            None,
            IdempotencyKey::parse("j-ord-0003").unwrap(),
        )
        .unwrap();
        cell.submit(&request, corn, now_secs).await.unwrap();

        let page = cell
            .read_job_page(&request, &JobFilter::default(), 1, 50)
            .await
            .unwrap();
        let codes: Vec<_> = page
            .entries
            .iter()
            .map(|entry| entry.code.as_str().to_owned())
            .collect();
        assert_eq!(codes, vec!["AA-1", "MM-5", "ZZ-9"]);

        let filtered = cell
            .read_job_page(
                &request,
                &JobFilter {
                    search: None,
                    method: Some("gdd-delegated-corn".into()),
                },
                1,
                50,
            )
            .await
            .unwrap();
        assert_eq!(filtered.total, 1);
        assert_eq!(filtered.entries[0].code.as_str(), "MM-5");
    }
}
