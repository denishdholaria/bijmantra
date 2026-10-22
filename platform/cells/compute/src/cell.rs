use bij_kernel::{Activation, Denial, RequestContext, admit_read, admit_write};

use crate::kernel::{GddDay, thermal_time};
use crate::methods::{MethodInputs, ScientificEntry, ScientificSubmit, json_approx_eq};
use crate::store::{CommitOutcome, ComputeStore};
use crate::types::{
    AuditRow, COMPUTE_CAPABILITY, COMPUTE_SCHEMA, ComputeSubmit, JOB_SUBMITTED_ACTION, JobCode,
    JobEntry, JobFilter, PublicId, SCIENTIFIC_JOB_SUBMITTED_ACTION, inputs_digest,
};

const MAX_PAGE_SIZE: u64 = 200;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SubmitOutcome<T> {
    Applied(T),
    Replayed(T),
}

pub struct ComputeCell<S> {
    activation: Activation,
    store: S,
}

impl<S: ComputeStore> ComputeCell<S> {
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

    /// Submit one deterministic job. The kernel runs here, at registration:
    /// the stored result always equals a fresh kernel run over the stored
    /// inputs, so any consumer recomputes the same numbers exactly.
    pub async fn submit(
        &mut self,
        request: &RequestContext,
        command: ComputeSubmit,
    ) -> Result<SubmitOutcome<JobEntry>, Denial> {
        admit_write(&self.activation, request)?;

        let days: Vec<GddDay> = command.daily.iter().map(|day| day.as_gdd_day()).collect();
        let computed = thermal_time(
            command.method,
            command.base_temp_milli,
            command.upper_cap_milli,
            &days,
        );
        let digest = inputs_digest(
            command.method,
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
        let entry = JobEntry {
            public_id: command.public_id,
            tenant_id: request.tenant_id.clone(),
            code: command.code.clone(),
            method: command.method.as_str().to_owned(),
            kernel_version: crate::kernel::KERNEL_VERSION.to_owned(),
            base_temp_milli: command.base_temp_milli,
            upper_cap_milli: command.upper_cap_milli,
            daily: command.daily.clone(),
            source_refs: command.source_refs.clone(),
            assumptions: command.assumptions_or_default(),
            total_gdd_milli: computed.total_gdd_milli,
            days_total: computed.days_total,
            days_positive: computed.days_positive,
            uncertainty_milli: None,
            inputs_digest: digest,
            idempotency_key: command.idempotency_key.clone(),
            actor_id: request.actor_id.to_string(),
            schema_version: COMPUTE_SCHEMA.into(),
        };

        match self.store.submit_once(entry, audit).await? {
            CommitOutcome::Applied(committed) => Ok(SubmitOutcome::Applied(committed)),
            CommitOutcome::Replayed(existing) => Ok(SubmitOutcome::Replayed(existing)),
        }
    }

    /// Recompute the stored result from the stored inputs. Returns true when
    /// they agree exactly. This is the cell's drift detector: integer math
    /// needs no tolerance band.
    pub fn verify(entry: &JobEntry) -> bool {
        use crate::kernel::GddMethod;
        let Some(method) = GddMethod::parse(&entry.method) else {
            return false;
        };
        let days: Vec<GddDay> = entry.daily.iter().map(|day| day.as_gdd_day()).collect();
        let recomputed = thermal_time(method, entry.base_temp_milli, entry.upper_cap_milli, &days);
        let digest = inputs_digest(
            method,
            entry.base_temp_milli,
            entry.upper_cap_milli,
            &entry.daily,
            &entry.source_refs,
        );
        recomputed.total_gdd_milli == entry.total_gdd_milli
            && recomputed.days_total == entry.days_total
            && recomputed.days_positive == entry.days_positive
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

    /// Submit one scientific-method job. The kernel runs here, exactly once,
    /// at registration: the stored result always equals a fresh kernel run
    /// over the stored inputs. Kernel-level invalidity surfaces as
    /// `InvalidInput` before any store interaction, so failed payloads
    /// never reach idempotency resolution or audit.
    pub async fn submit_scientific(
        &mut self,
        request: &RequestContext,
        command: ScientificSubmit,
    ) -> Result<SubmitOutcome<ScientificEntry>, Denial> {
        admit_write(&self.activation, request)?;

        let result = crate::methods::run(&command.inputs).map_err(|_| Denial::InvalidInput)?;
        let digest = crate::methods::inputs_digest(command.method, &command.inputs);
        let inputs_json =
            serde_json::to_value(&command.inputs).map_err(|_| Denial::InvalidInput)?;

        let audit = AuditRow {
            tenant_id: request.tenant_id.clone(),
            actor_id: request.actor_id.to_string(),
            action: SCIENTIFIC_JOB_SUBMITTED_ACTION.into(),
            public_id: command.public_id,
            local_append: true,
        };
        let entry = ScientificEntry {
            public_id: command.public_id,
            tenant_id: request.tenant_id.clone(),
            code: command.code.clone(),
            method: command.method.as_str().to_owned(),
            kernel_version: command.method.kernel_version().to_owned(),
            inputs_digest: digest,
            inputs: inputs_json,
            result,
            source_refs: command.source_refs.clone(),
            assumptions: command.assumptions_or_default(),
            tolerance: ScientificEntry::tolerance_spec(),
            idempotency_key: command.idempotency_key.clone(),
            actor_id: request.actor_id.to_string(),
            schema_version: COMPUTE_SCHEMA.into(),
        };

        match self.store.submit_scientific_once(entry, audit).await? {
            CommitOutcome::Applied(committed) => Ok(SubmitOutcome::Applied(committed)),
            CommitOutcome::Replayed(existing) => Ok(SubmitOutcome::Replayed(existing)),
        }
    }

    /// Recompute the stored result from the stored inputs. Returns true when
    /// they agree within the family tolerance band plus an exact digest
    /// match. This is the float family's drift detector: recomputation is
    /// deterministic, comparison is tolerant.
    pub fn verify_scientific(entry: &ScientificEntry) -> bool {
        let Ok(inputs) = serde_json::from_value::<MethodInputs>(entry.inputs.clone()) else {
            return false;
        };
        if inputs.method().as_str() != entry.method {
            return false;
        }
        let Ok(fresh) = crate::methods::run(&inputs) else {
            return false;
        };
        let digest = crate::methods::inputs_digest(inputs.method(), &inputs);
        json_approx_eq(&fresh, &entry.result) && digest == entry.inputs_digest
    }

    pub async fn read_scientific_job_page(
        &self,
        request: &RequestContext,
        filter: &JobFilter,
        page: u64,
        page_size: u64,
    ) -> Result<ScientificJobPage, Denial> {
        admit_read(&self.activation, request)?;
        let page_size = page_size.clamp(1, MAX_PAGE_SIZE);
        let page = page.max(1);
        let offset = (page - 1).saturating_mul(page_size);
        let entries = self
            .store
            .list_scientific_jobs(&request.tenant_id, filter, page_size, offset)
            .await?;
        let total = self
            .store
            .count_scientific_jobs(&request.tenant_id, filter)
            .await?;
        Ok(ScientificJobPage { entries, total })
    }

    pub async fn read_scientific_job(
        &self,
        request: &RequestContext,
        public_id: PublicId,
    ) -> Result<Option<ScientificEntry>, Denial> {
        admit_read(&self.activation, request)?;
        self.store
            .get_scientific_job_by_public_id(&request.tenant_id, public_id)
            .await
    }

    pub async fn read_scientific_job_by_code(
        &self,
        request: &RequestContext,
        code: &JobCode,
    ) -> Result<Option<ScientificEntry>, Denial> {
        admit_read(&self.activation, request)?;
        self.store
            .get_scientific_job_by_code(&request.tenant_id, code)
            .await
    }
}

/// One page of a tenant's job registry plus the total under the same filter.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct JobPage {
    pub entries: Vec<JobEntry>,
    pub total: u64,
}

/// One page of a tenant's scientific job registry. No `Eq`: entries carry
/// float results.
#[derive(Debug, Clone, PartialEq)]
pub struct ScientificJobPage {
    pub entries: Vec<ScientificEntry>,
    pub total: u64,
}

impl ComputeCell<crate::store::MemoryStore> {
    pub fn capability_id() -> &'static str {
        COMPUTE_CAPABILITY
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
    use crate::types::{ComputeSubmit, PublicId};

    fn setup() -> (ComputeCell<MemoryStore>, RequestContext) {
        let tenant = TenantId::parse("tenant.00").unwrap();
        let shard = ShardId::parse("shard.00").unwrap();
        let capability = CapabilityId::parse(COMPUTE_CAPABILITY).unwrap();
        let activation = Activation {
            cell_type_id: CellTypeId::parse(crate::CELL_TYPE_ID).unwrap(),
            instance_id: InstanceId::parse("instance.compute.0").unwrap(),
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
            permission: crate::COMPUTE_WRITE_PERMISSION.into(),
            data_scopes: BTreeSet::from(["organization".into()]),
            epoch: 1,
            now_secs: 10,
        };
        (
            ComputeCell::new(activation, MemoryStore::default()),
            request,
        )
    }

    fn submit_command(key: &str, code: &str) -> ComputeSubmit {
        ComputeSubmit::parse(
            PublicId::new_uuid7(),
            code,
            "mcmaster-wilhelm",
            10_000,
            None,
            vec![(25_000, 15_000), (8_000, 2_000), (30_000, 20_000)],
            vec![],
            None,
            IdempotencyKey::parse(key).unwrap(),
        )
        .unwrap()
    }

    fn submit_scientific_command(key: &str, code: &str) -> crate::methods::ScientificSubmit {
        use crate::methods::{GenotypeMatrixInput, MethodInputs, ScientificSubmit};
        let inputs = MethodInputs::GrmVanRaden1(GenotypeMatrixInput {
            genotypes: vec![0, 1, 2, 1, 1, 0, 2, 0, 1],
            n_samples: 3,
            n_markers: 3,
        });
        let body = serde_json::to_value(&inputs).unwrap();
        ScientificSubmit::parse(
            PublicId::new_uuid7(),
            code,
            "grm-vanraden1",
            body,
            vec![],
            None,
            IdempotencyKey::parse(key).unwrap(),
        )
        .unwrap()
    }

    #[tokio::test]
    async fn accepted_job_lands_result_and_audit() {
        let (mut cell, request) = setup();
        let outcome = cell
            .submit(&request, submit_command("submit-0001", "GDD-KHARIF-24"))
            .await
            .unwrap();
        let entry = match outcome {
            SubmitOutcome::Applied(entry) => entry,
            SubmitOutcome::Replayed(_) => panic!("first submit must apply"),
        };
        // Kernel hand-computed vector: 10000 + 0 + 15000.
        assert_eq!(entry.total_gdd_milli, 25_000);
        assert_eq!(entry.days_total, 3);
        assert_eq!(entry.days_positive, 2);
        assert_eq!(entry.uncertainty_milli, None);
        assert!(!entry.assumptions.is_empty());
        assert_eq!(entry.inputs_digest.len(), 64);
        assert!(ComputeCell::<MemoryStore>::verify(&entry));
        assert_eq!(cell.store().audit_count(), 1);
    }

    #[tokio::test]
    async fn replay_returns_existing_without_second_audit() {
        let (mut cell, request) = setup();
        let first = cell
            .submit(&request, submit_command("submit-0001", "GDD-KHARIF-24"))
            .await
            .unwrap();
        let second = cell
            .submit(&request, submit_command("submit-0001", "GDD-KHARIF-24"))
            .await
            .unwrap();
        assert!(matches!(first, SubmitOutcome::Applied(_)));
        assert!(matches!(second, SubmitOutcome::Replayed(_)));
        assert_eq!(cell.store().audit_count(), 1);
    }

    #[tokio::test]
    async fn conflicting_payload_same_key_fails_closed() {
        let (mut cell, request) = setup();
        cell.submit(&request, submit_command("submit-0001", "GDD-KHARIF-24"))
            .await
            .unwrap();
        let mut conflicting = submit_command("submit-0001", "GDD-KHARIF-24");
        conflicting.base_temp_milli = 12_000;
        assert_eq!(
            cell.submit(&request, conflicting).await.unwrap_err(),
            Denial::IdempotencyConflict
        );
        assert_eq!(cell.store().audit_count(), 1);
    }

    #[tokio::test]
    async fn duplicate_code_is_identity_collision() {
        let (mut cell, request) = setup();
        cell.submit(&request, submit_command("submit-0001", "GDD-KHARIF-24"))
            .await
            .unwrap();
        let colliding = submit_command("submit-0002", "GDD-KHARIF-24");
        assert_eq!(
            cell.submit(&request, colliding).await.unwrap_err(),
            Denial::InvalidInput
        );
        let duplicate = submit_command("submit-0003", "GDD-KHARIF-24");
        assert_eq!(
            cell.submit(&request, duplicate).await.unwrap_err(),
            Denial::InvalidInput
        );
        assert_eq!(cell.store().audit_count(), 1);
    }

    #[tokio::test]
    async fn cross_tenant_write_denied() {
        let (mut cell, mut request) = setup();
        request.tenant_id = TenantId::parse("tenant.99").unwrap();
        assert_eq!(
            cell.submit(&request, submit_command("submit-0001", "GDD-KHARIF-24"))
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
            cell.submit(&request, submit_command("submit-0001", "GDD-KHARIF-24"))
                .await
                .unwrap_err(),
            Denial::NotWriter
        );
    }

    #[tokio::test]
    async fn tenant_reads_own_registry_only() {
        let (mut cell, request) = setup();
        let command = submit_command("submit-0001", "GDD-KHARIF-24");
        let public_id = command.public_id;
        cell.submit(&request, command).await.unwrap();

        let page = cell
            .read_job_page(&request, &JobFilter::default(), 1, 50)
            .await
            .unwrap();
        assert_eq!(page.entries.len(), 1);
        assert_eq!(page.total, 1);
        assert!(cell.read_job(&request, public_id).await.unwrap().is_some());
        assert!(
            cell.read_job_by_code(&request, &JobCode::parse("GDD-KHARIF-24").unwrap())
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
        cell.submit(&request, submit_command("j-ord-0001", "ZZ-9"))
            .await
            .unwrap();
        cell.submit(&request, submit_command("j-ord-0002", "AA-1"))
            .await
            .unwrap();
        let mut corn = submit_command("j-ord-0003", "MM-5");
        corn.method = crate::kernel::GddMethod::CornSpecific;
        cell.submit(&request, corn).await.unwrap();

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
                    method: Some("corn-specific".into()),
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
    async fn scientific_submit_verifies_and_replays() {
        let (mut cell, request) = setup();
        let outcome = cell
            .submit_scientific(
                &request,
                submit_scientific_command("sci-0001", "GRM-DEMO-1"),
            )
            .await
            .unwrap();
        let entry = match outcome {
            SubmitOutcome::Applied(entry) => entry,
            SubmitOutcome::Replayed(_) => panic!("first submit must apply"),
        };
        assert_eq!(entry.method, "grm-vanraden1");
        assert_eq!(entry.kernel_version, "kinship-1");
        assert_eq!(entry.result["matrix"]["rows"], 3);
        assert!(!entry.assumptions.is_empty());
        assert!(ComputeCell::<MemoryStore>::verify_scientific(&entry));
        assert_eq!(cell.store().audit_count(), 1);

        // Identical replay under the same key returns the stored entry.
        let replayed = cell
            .submit_scientific(
                &request,
                submit_scientific_command("sci-0001", "GRM-DEMO-1"),
            )
            .await
            .unwrap();
        assert!(matches!(replayed, SubmitOutcome::Replayed(_)));

        // Same key, different payload conflicts; same code, fresh key collides.
        let mut conflicting = submit_scientific_command("sci-0001", "GRM-DEMO-1");
        conflicting.code = JobCode::parse("GRM-DEMO-2").unwrap();
        assert_eq!(
            cell.submit_scientific(&request, conflicting)
                .await
                .unwrap_err(),
            Denial::IdempotencyConflict
        );
        let colliding = submit_scientific_command("sci-0002", "GRM-DEMO-1");
        assert_eq!(
            cell.submit_scientific(&request, colliding)
                .await
                .unwrap_err(),
            Denial::InvalidInput
        );

        // Reads serve the scientific registry independently of GDD jobs.
        let page = cell
            .read_scientific_job_page(&request, &JobFilter::default(), 1, 50)
            .await
            .unwrap();
        assert_eq!(page.total, 1);
        let gdd_page = cell
            .read_job_page(&request, &JobFilter::default(), 1, 50)
            .await
            .unwrap();
        assert_eq!(gdd_page.total, 0);
        assert!(
            cell.read_scientific_job_by_code(&request, &JobCode::parse("GRM-DEMO-1").unwrap())
                .await
                .unwrap()
                .is_some()
        );
    }

    #[tokio::test]
    async fn scientific_cross_tenant_write_denied() {
        let (mut cell, mut request) = setup();
        request.tenant_id = TenantId::parse("tenant.99").unwrap();
        assert_eq!(
            cell.submit_scientific(
                &request,
                submit_scientific_command("sci-0001", "GRM-DEMO-1")
            )
            .await
            .unwrap_err(),
            Denial::TenantScope
        );
    }

    #[tokio::test]
    async fn scientific_kernel_invalidity_fails_before_store() {
        use crate::methods::{GenotypeMatrixInput, MethodInputs, ScientificSubmit};
        // Degenerate GRM input parses (parse never executes) but submit
        // rejects with InvalidInput, writing neither job nor audit row.
        let inputs = MethodInputs::GrmVanRaden1(GenotypeMatrixInput {
            genotypes: vec![0, 0, 0, 0],
            n_samples: 2,
            n_markers: 2,
        });
        let body = serde_json::to_value(&inputs).unwrap();
        let command = ScientificSubmit::parse(
            PublicId::new_uuid7(),
            "GRM-DEGEN-1",
            "grm-vanraden1",
            body,
            vec![],
            None,
            IdempotencyKey::parse("sci-degen-01").unwrap(),
        )
        .unwrap();
        let (mut cell, request) = setup();
        assert_eq!(
            cell.submit_scientific(&request, command).await.unwrap_err(),
            Denial::InvalidInput
        );
        assert_eq!(cell.store().audit_count(), 0);
        let page = cell
            .read_scientific_job_page(&request, &JobFilter::default(), 1, 50)
            .await
            .unwrap();
        assert_eq!(page.total, 0);
    }

    #[tokio::test]
    async fn reml_ai_submit_verifies_replays_and_fails_before_store() {
        use crate::methods::{MatrixView, RemlAiInput};
        fn reml_command(key: &str, code: &str) -> crate::methods::ScientificSubmit {
            use crate::methods::{MethodInputs, ScientificSubmit};
            let one_hot = |rows: usize, cols: usize, col_of: fn(usize) -> usize| MatrixView {
                rows,
                cols,
                values_row_major: (0..rows)
                    .flat_map(|i| {
                        let mut row = vec![0.0; cols];
                        row[col_of(i)] = 1.0;
                        row
                    })
                    .collect(),
            };
            let inputs = MethodInputs::RemlAi(RemlAiInput {
                phenotypes: vec![
                    13.2, 10.9, 9.3, 10.8, 9.1, 6.7, 13.1, 11.2, 8.9, 10.9, 8.8, 7.2,
                ],
                fixed_effects: one_hot(12, 2, |i| (i / 3) % 2),
                random_effects: one_hot(12, 3, |i| i % 3),
                relationship: MatrixView {
                    rows: 3,
                    cols: 3,
                    values_row_major: vec![1.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0],
                },
                init_var_a: 1.0,
                init_var_e: 1.0,
                tolerance: 1e-8,
                max_iterations: 100,
            });
            let body = serde_json::to_value(&inputs).unwrap();
            ScientificSubmit::parse(
                PublicId::new_uuid7(),
                code,
                "reml-ai",
                body,
                vec![],
                Some("cell test: identity relationship, data-derived inits".to_owned()),
                IdempotencyKey::parse(key).unwrap(),
            )
            .unwrap()
        }

        let (mut cell, request) = setup();
        let outcome = cell
            .submit_scientific(&request, reml_command("sci-reml-01", "REML-CELL-1"))
            .await
            .unwrap();
        let entry = match outcome {
            SubmitOutcome::Applied(entry) => entry,
            SubmitOutcome::Replayed(_) => panic!("first submit must apply"),
        };
        assert_eq!(entry.method, "reml-ai");
        assert_eq!(entry.kernel_version, "reml-1");
        assert_eq!(entry.result["converged"], true);
        let h2 = entry.result["heritability"].as_f64().unwrap();
        assert!(h2 > 0.9 && h2 < 1.0);
        assert!(entry.assumptions.contains("identity relationship"));
        assert!(ComputeCell::<MemoryStore>::verify_scientific(&entry));
        assert_eq!(cell.store().audit_count(), 1);

        let replayed = cell
            .submit_scientific(&request, reml_command("sci-reml-01", "REML-CELL-1"))
            .await
            .unwrap();
        assert!(matches!(replayed, SubmitOutcome::Replayed(_)));
        assert_eq!(cell.store().audit_count(), 1);

        // Non-convergent REML (one starved iteration) fails with
        // InvalidInput and writes nothing — it never becomes a default.
        let mut starved = reml_command("sci-reml-02", "REML-CELL-2");
        if let crate::methods::MethodInputs::RemlAi(ref mut input) = starved.inputs {
            input.init_var_a = 100.0;
            input.init_var_e = 0.001;
            input.tolerance = 1e-15;
            input.max_iterations = 1;
        }
        assert_eq!(
            cell.submit_scientific(&request, starved).await.unwrap_err(),
            Denial::InvalidInput
        );
        assert_eq!(cell.store().audit_count(), 1);
    }

    #[tokio::test]
    async fn reml_ai_boundary_submit_replays_and_verifies() {
        use crate::methods::{MatrixView, RemlAiInput};
        // Zero between-genotype signal: the constrained optimum sits on
        // the varA = 0 wall. Same 12-observation design as the interior
        // test — only the phenotypes differ.
        fn boundary_command(key: &str, code: &str) -> crate::methods::ScientificSubmit {
            use crate::methods::{MethodInputs, ScientificSubmit};
            let inputs = MethodInputs::RemlAi(RemlAiInput {
                phenotypes: vec![
                    12.0, 10.2, 8.0, 8.0, 9.8, 12.0, 12.0, 10.2, 8.0, 8.0, 9.8, 12.0,
                ],
                fixed_effects: MatrixView {
                    rows: 12,
                    cols: 2,
                    values_row_major: (0..12)
                        .flat_map(|i| {
                            if (i / 3) % 2 == 0 {
                                [1.0, 0.0]
                            } else {
                                [0.0, 1.0]
                            }
                        })
                        .collect(),
                },
                random_effects: MatrixView {
                    rows: 12,
                    cols: 3,
                    values_row_major: (0..12)
                        .flat_map(|i| {
                            let mut row = vec![0.0; 3];
                            row[i % 3] = 1.0;
                            row
                        })
                        .collect(),
                },
                relationship: MatrixView {
                    rows: 3,
                    cols: 3,
                    values_row_major: vec![1.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0],
                },
                init_var_a: 0.5,
                init_var_e: 0.5,
                tolerance: 1e-8,
                max_iterations: 100,
            });
            let body = serde_json::to_value(&inputs).unwrap();
            ScientificSubmit::parse(
                PublicId::new_uuid7(),
                code,
                "reml-ai",
                body,
                vec![],
                Some("cell test: boundary optimum, zero between-genotype signal".to_owned()),
                IdempotencyKey::parse(key).unwrap(),
            )
            .unwrap()
        }

        let (mut cell, request) = setup();
        let outcome = cell
            .submit_scientific(&request, boundary_command("sci-reml-b1", "REML-CELL-B1"))
            .await
            .unwrap();
        let entry = match outcome {
            SubmitOutcome::Applied(entry) => entry,
            SubmitOutcome::Replayed(_) => panic!("first submit must apply"),
        };
        // Exact zero from the certified solve, explicitly marked.
        assert_eq!(entry.result["varA"], 0.0);
        assert_eq!(entry.result["heritability"], 0.0);
        assert_eq!(entry.result["boundarySolution"], true);
        assert!(entry.result["boundaryKktScore"].as_f64().unwrap() <= 0.0);
        assert!(ComputeCell::<MemoryStore>::verify_scientific(&entry));
        assert_eq!(cell.store().audit_count(), 1);

        let replayed = cell
            .submit_scientific(&request, boundary_command("sci-reml-b1", "REML-CELL-B1"))
            .await
            .unwrap();
        assert!(matches!(replayed, SubmitOutcome::Replayed(_)));
        assert_eq!(cell.store().audit_count(), 1);
    }

    #[tokio::test]
    async fn blup_mme_submit_verifies_replays_and_marks_boundary() {
        use crate::methods::{BlupMmeInput, MatrixView, MethodInputs};
        fn blup_command(
            key: &str,
            code: &str,
            phenotypes: Vec<f64>,
            var_a: f64,
        ) -> crate::methods::ScientificSubmit {
            use crate::methods::ScientificSubmit;
            let inputs = MethodInputs::BlupMme(BlupMmeInput {
                phenotypes,
                fixed_effects: MatrixView {
                    rows: 2,
                    cols: 1,
                    values_row_major: vec![1.0, 1.0],
                },
                random_effects: MatrixView {
                    rows: 2,
                    cols: 2,
                    values_row_major: vec![1.0, 0.0, 0.0, 1.0],
                },
                relationship_inverse: MatrixView {
                    rows: 2,
                    cols: 2,
                    values_row_major: vec![1.0, 0.0, 0.0, 1.0],
                },
                a_diagonal: vec![1.0; 2],
                var_a,
                var_e: 1.0,
            });
            let body = serde_json::to_value(&inputs).unwrap();
            ScientificSubmit::parse(
                PublicId::new_uuid7(),
                code,
                "blup-mme",
                body,
                vec![],
                Some("cell test: hand-solved tiny MME".to_owned()),
                IdempotencyKey::parse(key).unwrap(),
            )
            .unwrap()
        }

        let (mut cell, request) = setup();
        // Interior tiny golden: beta=[2.0], u=[0.5,-0.5].
        let outcome = cell
            .submit_scientific(
                &request,
                blup_command("sci-blup-01", "BLUP-CELL-1", vec![3.0, 1.0], 1.0),
            )
            .await
            .unwrap();
        let entry = match outcome {
            SubmitOutcome::Applied(entry) => entry,
            SubmitOutcome::Replayed(_) => panic!("first submit must apply"),
        };
        assert_eq!(entry.method, "blup-mme");
        assert_eq!(entry.kernel_version, "blup-1");
        assert_eq!(entry.result["boundarySolution"], false);
        let beta = entry.result["beta"][0].as_f64().unwrap();
        let u0 = entry.result["breedingValues"][0].as_f64().unwrap();
        let u1 = entry.result["breedingValues"][1].as_f64().unwrap();
        assert!((beta - 2.0).abs() < 1e-9);
        assert!((u0 - 0.5).abs() < 1e-9);
        assert!((u1 + 0.5).abs() < 1e-9);
        // PEV/reliability travel with the stored solution and verify.
        let pev0 = entry.result["predictionErrorVariance"][0].as_f64().unwrap();
        assert!((pev0 - 0.75).abs() < 1e-9);
        let r0 = entry.result["reliability"][0].as_f64().unwrap();
        assert!((r0 - 0.25).abs() < 1e-9);
        assert_eq!(entry.result["reliabilityStatus"], "DEFINED");
        assert!(ComputeCell::<MemoryStore>::verify_scientific(&entry));
        assert_eq!(cell.store().audit_count(), 1);

        let replayed = cell
            .submit_scientific(
                &request,
                blup_command("sci-blup-01", "BLUP-CELL-1", vec![3.0, 1.0], 1.0),
            )
            .await
            .unwrap();
        assert!(matches!(replayed, SubmitOutcome::Replayed(_)));
        assert_eq!(cell.store().audit_count(), 1);

        // Boundary: exact-zero random effects, OLS fixed effect, marked.
        let outcome = cell
            .submit_scientific(
                &request,
                blup_command("sci-blup-02", "BLUP-CELL-2", vec![3.0, 1.0], 0.0),
            )
            .await
            .unwrap();
        let boundary = match outcome {
            SubmitOutcome::Applied(entry) => entry,
            SubmitOutcome::Replayed(_) => panic!("boundary submit must apply"),
        };
        assert_eq!(boundary.result["boundarySolution"], true);
        assert_eq!(boundary.result["breedingValues"][0], 0.0);
        assert_eq!(boundary.result["breedingValues"][1], 0.0);
        assert_eq!(boundary.result["predictionErrorVariance"][0], 0.0);
        assert_eq!(boundary.result["predictionErrorVariance"][1], 0.0);
        assert_eq!(boundary.result["reliability"][0], serde_json::Value::Null);
        assert_eq!(boundary.result["reliability"][1], serde_json::Value::Null);
        assert_eq!(
            boundary.result["reliabilityStatus"],
            "UNDEFINED_ZERO_GENETIC_VARIANCE"
        );
        assert!((boundary.result["beta"][0].as_f64().unwrap() - 2.0).abs() < 1e-9);
        assert!(ComputeCell::<MemoryStore>::verify_scientific(&boundary));

        // Singular model fails before any store touch beyond the two jobs.
        let mut bad = blup_command("sci-blup-03", "BLUP-CELL-3", vec![3.0, 1.0], 1.0);
        if let crate::methods::MethodInputs::BlupMme(ref mut input) = bad.inputs {
            input.fixed_effects = MatrixView {
                rows: 2,
                cols: 2,
                values_row_major: vec![1.0, 1.0, 1.0, 1.0],
            };
        }
        assert_eq!(
            cell.submit_scientific(&request, bad).await.unwrap_err(),
            Denial::InvalidInput
        );
        assert_eq!(cell.store().audit_count(), 2);
    }

    #[tokio::test]
    async fn pedigree_relationship_submit_verifies_replays_and_rejects() {
        use crate::methods::{MethodInputs, PedigreeInput};
        fn pedigree_command(
            key: &str,
            code: &str,
            individuals: Vec<&str>,
            sires: Vec<Option<&str>>,
            dams: Vec<Option<&str>>,
        ) -> crate::methods::ScientificSubmit {
            use crate::methods::ScientificSubmit;
            let owned = |ids: Vec<&str>| ids.into_iter().map(str::to_owned).collect::<Vec<_>>();
            let owned_opt = |ids: Vec<Option<&str>>| {
                ids.into_iter()
                    .map(|id| id.map(str::to_owned))
                    .collect::<Vec<_>>()
            };
            let inputs = MethodInputs::PedigreeRelationship(PedigreeInput {
                individuals: owned(individuals),
                sires: owned_opt(sires),
                dams: owned_opt(dams),
            });
            let body = serde_json::to_value(&inputs).unwrap();
            ScientificSubmit::parse(
                PublicId::new_uuid7(),
                code,
                "pedigree-relationship",
                body,
                vec![],
                Some("cell test: trio pedigree".to_owned()),
                IdempotencyKey::parse(key).unwrap(),
            )
            .unwrap()
        }

        let (mut cell, request) = setup();
        let outcome = cell
            .submit_scientific(
                &request,
                pedigree_command(
                    "sci-ped-01",
                    "PED-CELL-1",
                    vec!["P1", "P2", "C"],
                    vec![None, None, Some("P1")],
                    vec![None, None, Some("P2")],
                ),
            )
            .await
            .unwrap();
        let entry = match outcome {
            SubmitOutcome::Applied(entry) => entry,
            SubmitOutcome::Replayed(_) => panic!("first submit must apply"),
        };
        assert_eq!(entry.method, "pedigree-relationship");
        assert_eq!(entry.kernel_version, "pedigree-1");
        let inv = entry.result["relationshipInverse"].clone();
        assert_eq!(inv["rows"], 3);
        let values: Vec<f64> = inv["valuesRowMajor"]
            .as_array()
            .unwrap()
            .iter()
            .map(|v| v.as_f64().unwrap())
            .collect();
        assert_eq!(
            values,
            vec![1.5, 0.5, -1.0, 0.5, 1.5, -1.0, -1.0, -1.0, 2.0]
        );
        // The canonical A ships beside the derived inverse (trio golden),
        // so downstream REML and BLUP share this one stored computation.
        let a_values: Vec<f64> = entry.result["relationship"]["valuesRowMajor"]
            .as_array()
            .unwrap()
            .iter()
            .map(|v| v.as_f64().unwrap())
            .collect();
        assert_eq!(a_values, vec![1.0, 0.0, 0.5, 0.0, 1.0, 0.5, 0.5, 0.5, 1.0]);
        assert!(ComputeCell::<MemoryStore>::verify_scientific(&entry));
        assert_eq!(cell.store().audit_count(), 1);

        let replayed = cell
            .submit_scientific(
                &request,
                pedigree_command(
                    "sci-ped-01",
                    "PED-CELL-1",
                    vec!["P1", "P2", "C"],
                    vec![None, None, Some("P1")],
                    vec![None, None, Some("P2")],
                ),
            )
            .await
            .unwrap();
        assert!(matches!(replayed, SubmitOutcome::Replayed(_)));
        assert_eq!(cell.store().audit_count(), 1);

        // Cycle fails before any store touch.
        let cyclic = pedigree_command(
            "sci-ped-02",
            "PED-CELL-2",
            vec!["A", "B"],
            vec![Some("B"), Some("A")],
            vec![None, None],
        );
        assert_eq!(
            cell.submit_scientific(&request, cyclic).await.unwrap_err(),
            Denial::InvalidInput
        );
        assert_eq!(cell.store().audit_count(), 1);
    }
}
