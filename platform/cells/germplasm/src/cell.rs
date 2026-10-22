use bij_kernel::{Activation, Denial, RequestContext, admit_read, admit_write};

use crate::store::{CommitOutcome, GermplasmStore};
use crate::types::{
    ACCESSION_REGISTERED_ACTION, AccessionEntry, AccessionFilter, AccessionNumber, AuditRow,
    FilterValues, GERMPLASM_CAPABILITY, GermplasmRegister, PublicId,
};

const ACCESSION_SCHEMA: &str = "germplasm-accession-1";
const MAX_PAGE_SIZE: u64 = 200;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RegisterOutcome {
    Applied(AccessionEntry),
    Replayed(AccessionEntry),
}

pub struct GermplasmCell<S> {
    activation: Activation,
    store: S,
}

impl<S: GermplasmStore> GermplasmCell<S> {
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

    pub async fn register(
        &mut self,
        request: &RequestContext,
        command: GermplasmRegister,
    ) -> Result<RegisterOutcome, Denial> {
        admit_write(&self.activation, request)?;

        let audit = AuditRow {
            tenant_id: request.tenant_id.clone(),
            actor_id: request.actor_id.to_string(),
            action: ACCESSION_REGISTERED_ACTION.into(),
            public_id: command.public_id,
            local_append: true,
        };
        let entry = AccessionEntry {
            public_id: command.public_id,
            tenant_id: request.tenant_id.clone(),
            accession_number: command.accession_number.clone(),
            accession_name: command.accession_name.clone(),
            genus: command.genus.clone(),
            species: command.species.clone(),
            subtaxa: command.subtaxa.clone(),
            institute_code: command.institute_code.clone(),
            origin_country: command.origin_country.clone(),
            acquisition_date: command.acquisition_date.clone(),
            biological_status: command.biological_status.clone(),
            storage_type: command.storage_type.clone(),
            pedigree_refs: command.pedigree_refs.clone(),
            idempotency_key: command.idempotency_key.clone(),
            actor_id: request.actor_id.to_string(),
            schema_version: ACCESSION_SCHEMA.into(),
        };

        let committed = match self.store.register_once(entry, audit).await? {
            CommitOutcome::Applied(committed) => committed,
            CommitOutcome::Replayed(existing) => return Ok(RegisterOutcome::Replayed(existing)),
        };
        Ok(RegisterOutcome::Applied(committed))
    }

    pub async fn read_accession_page(
        &self,
        request: &RequestContext,
        filter: &AccessionFilter,
        page: u64,
        page_size: u64,
    ) -> Result<AccessionPage, Denial> {
        admit_read(&self.activation, request)?;
        let page_size = page_size.clamp(1, MAX_PAGE_SIZE);
        let page = page.max(1);
        let offset = (page - 1).saturating_mul(page_size);
        let entries = self
            .store
            .list_accessions(&request.tenant_id, filter, page_size, offset)
            .await?;
        let total = self
            .store
            .count_accessions(&request.tenant_id, filter)
            .await?;
        Ok(AccessionPage { entries, total })
    }

    pub async fn read_accession(
        &self,
        request: &RequestContext,
        public_id: PublicId,
    ) -> Result<Option<AccessionEntry>, Denial> {
        admit_read(&self.activation, request)?;
        self.store
            .get_by_public_id(&request.tenant_id, public_id)
            .await
    }

    pub async fn read_by_number(
        &self,
        request: &RequestContext,
        number: &AccessionNumber,
    ) -> Result<Option<AccessionEntry>, Denial> {
        admit_read(&self.activation, request)?;
        self.store
            .get_by_accession_number(&request.tenant_id, number)
            .await
    }

    /// Tenant-scoped discovery value lists (distinct genus, species, origins,
    /// institutes). Read-gated like every other read; feeds filter controls.
    pub async fn read_filter_values(
        &self,
        request: &RequestContext,
    ) -> Result<FilterValues, Denial> {
        admit_read(&self.activation, request)?;
        self.store.distinct_filter_values(&request.tenant_id).await
    }
}

/// One page of the tenant's accession registry plus the total under the same
/// filter. Entries arrive ordered by accession number.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AccessionPage {
    pub entries: Vec<AccessionEntry>,
    pub total: u64,
}

impl GermplasmCell<crate::store::MemoryStore> {
    pub fn capability_id() -> &'static str {
        GERMPLASM_CAPABILITY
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
    use crate::types::PublicId;

    fn register_command(key: &str, number: &str) -> GermplasmRegister {
        GermplasmRegister::parse(
            PublicId::new_uuid7(),
            number,
            Some("IR64".into()),
            "Oryza",
            "sativa",
            None,
            Some("IRRI".into()),
            Some("PHL".into()),
            Some("19680101".into()),
            Some("400".into()),
            Some("10".into()),
            vec!["IR8".into(), "Peta".into()],
            IdempotencyKey::parse(key).unwrap(),
        )
        .unwrap()
    }

    fn setup() -> (GermplasmCell<MemoryStore>, RequestContext) {
        let tenant = TenantId::parse("tenant.00").unwrap();
        let shard = ShardId::parse("shard.00").unwrap();
        let capability = CapabilityId::parse(GERMPLASM_CAPABILITY).unwrap();
        let activation = Activation {
            cell_type_id: CellTypeId::parse(crate::CELL_TYPE_ID).unwrap(),
            instance_id: InstanceId::parse("instance.germplasm.0").unwrap(),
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
            permission: crate::GERMPLASM_WRITE_PERMISSION.into(),
            data_scopes: BTreeSet::from(["organization".into()]),
            epoch: 1,
            now_secs: 10,
        };
        (
            GermplasmCell::new(activation, MemoryStore::default()),
            request,
        )
    }

    #[tokio::test]
    async fn accepted_registration_lands_accession_and_audit() {
        let (mut cell, request) = setup();
        let outcome = cell
            .register(&request, register_command("register-01", "IRRI-1001"))
            .await
            .unwrap();
        assert!(matches!(outcome, RegisterOutcome::Applied(_)));
        assert_eq!(cell.store().audit_count(), 1);
    }

    #[tokio::test]
    async fn replay_returns_existing_without_second_audit() {
        let (mut cell, request) = setup();
        let first = cell
            .register(&request, register_command("register-01", "IRRI-1001"))
            .await
            .unwrap();
        let second = cell
            .register(&request, register_command("register-01", "IRRI-1001"))
            .await
            .unwrap();
        assert!(matches!(first, RegisterOutcome::Applied(_)));
        assert!(matches!(second, RegisterOutcome::Replayed(_)));
        assert_eq!(cell.store().audit_count(), 1);
    }

    #[tokio::test]
    async fn conflicting_payload_same_key_fails_closed() {
        let (mut cell, request) = setup();
        cell.register(&request, register_command("register-01", "IRRI-1001"))
            .await
            .unwrap();
        let mut conflicting = register_command("register-01", "IRRI-1001");
        conflicting.species = "glaberrima".into();
        assert_eq!(
            cell.register(&request, conflicting).await.unwrap_err(),
            Denial::IdempotencyConflict
        );
        assert_eq!(cell.store().audit_count(), 1);
    }

    #[tokio::test]
    async fn duplicate_accession_number_is_identity_collision() {
        let (mut cell, request) = setup();
        cell.register(&request, register_command("register-01", "IRRI-1001"))
            .await
            .unwrap();
        // Different idempotency key, same accession number, different
        // passport: never a silent overwrite.
        let mut colliding = register_command("register-02", "IRRI-1001");
        colliding.species = "glaberrima".into();
        assert_eq!(
            cell.register(&request, colliding).await.unwrap_err(),
            Denial::InvalidInput
        );
        // Different key, same number, identical passport: still a duplicate
        // registration, not an implicit replay. Replaying requires the
        // original key.
        let duplicate = register_command("register-03", "IRRI-1001");
        assert_eq!(
            cell.register(&request, duplicate).await.unwrap_err(),
            Denial::InvalidInput
        );
        assert_eq!(cell.store().audit_count(), 1);
    }

    #[tokio::test]
    async fn cross_tenant_write_denied() {
        let (mut cell, mut request) = setup();
        request.tenant_id = TenantId::parse("tenant.99").unwrap();
        assert_eq!(
            cell.register(&request, register_command("register-01", "IRRI-1001"))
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
            cell.register(&request, register_command("register-01", "IRRI-1001"))
                .await
                .unwrap_err(),
            Denial::NotWriter
        );
    }

    #[tokio::test]
    async fn tenant_reads_own_registry_only() {
        let (mut cell, request) = setup();
        let command = register_command("register-01", "IRRI-1001");
        let public_id = command.public_id;
        cell.register(&request, command).await.unwrap();

        let page = cell
            .read_accession_page(&request, &AccessionFilter::default(), 1, 50)
            .await
            .unwrap();
        assert_eq!(page.entries.len(), 1);
        assert_eq!(page.total, 1);
        let detail = cell.read_accession(&request, public_id).await.unwrap();
        assert!(detail.is_some());
        let by_number = cell
            .read_by_number(&request, &AccessionNumber::parse("IRRI-1001").unwrap())
            .await
            .unwrap();
        assert!(by_number.is_some());

        let mut foreign = request.clone();
        foreign.tenant_id = TenantId::parse("tenant.99").unwrap();
        assert_eq!(
            cell.read_accession_page(&foreign, &AccessionFilter::default(), 1, 50)
                .await
                .unwrap_err(),
            Denial::TenantScope
        );
    }

    #[tokio::test]
    async fn list_orders_by_accession_number_and_filters() {
        let (mut cell, request) = setup();
        cell.register(&request, register_command("list-key-01", "ZZ-9"))
            .await
            .unwrap();
        cell.register(&request, register_command("list-key-02", "AA-1"))
            .await
            .unwrap();
        let mut wheat = register_command("list-key-03", "MM-5");
        wheat.genus = "Triticum".into();
        wheat.species = "aestivum".into();
        cell.register(&request, wheat).await.unwrap();

        let page = cell
            .read_accession_page(&request, &AccessionFilter::default(), 1, 50)
            .await
            .unwrap();
        let numbers: Vec<_> = page
            .entries
            .iter()
            .map(|entry| entry.accession_number.as_str().to_owned())
            .collect();
        assert_eq!(numbers, vec!["AA-1", "MM-5", "ZZ-9"]);

        let filtered = cell
            .read_accession_page(
                &request,
                &AccessionFilter {
                    genus: Some("Triticum".into()),
                    ..Default::default()
                },
                1,
                50,
            )
            .await
            .unwrap();
        assert_eq!(filtered.total, 1);
        assert_eq!(filtered.entries[0].accession_number.as_str(), "MM-5");
    }

    /// Discovery slice: substring search, origin filter, value lists.
    fn discovery_command(
        key: &str,
        number: &str,
        name: &str,
        genus: &str,
        species: &str,
        origin: Option<&str>,
        institute: Option<&str>,
    ) -> GermplasmRegister {
        GermplasmRegister::parse(
            PublicId::new_uuid7(),
            number,
            Some(name.into()),
            genus,
            species,
            None,
            institute.map(str::to_owned),
            origin.map(str::to_owned),
            None,
            Some("500".into()),
            None,
            Vec::new(),
            IdempotencyKey::parse(key).unwrap(),
        )
        .unwrap()
    }

    async fn discovery_corpus() -> (GermplasmCell<MemoryStore>, RequestContext) {
        let (mut cell, request) = setup();
        let rows = [
            (
                "d-key-01",
                "DEMO-IRRI-001",
                "IR64",
                "Oryza",
                "sativa",
                Some("PHL"),
                Some("IRRI"),
            ),
            (
                "d-key-02",
                "DEMO-CRRI-001",
                "Swarna",
                "Oryza",
                "sativa",
                Some("IND"),
                Some("CRRI"),
            ),
            (
                "d-key-03",
                "DEMO-MP-001",
                "Sharbati",
                "Triticum",
                "aestivum",
                Some("IND"),
                Some("JNKVV"),
            ),
            (
                "d-key-04",
                "DEMO-UP-001",
                "Sharbati",
                "Triticum",
                "aestivum",
                Some("IND"),
                Some("CSAUAT"),
            ),
        ];
        for (key, number, name, genus, species, origin, institute) in rows {
            cell.register(
                &request,
                discovery_command(key, number, name, genus, species, origin, institute),
            )
            .await
            .unwrap();
        }
        (cell, request)
    }

    fn numbers(page: &super::AccessionPage) -> Vec<String> {
        page.entries
            .iter()
            .map(|entry| entry.accession_number.as_str().to_owned())
            .collect()
    }

    #[tokio::test]
    async fn search_matches_substring_not_just_prefix() {
        let (cell, request) = discovery_corpus().await;
        // Mid-string fragment of the shared DEMO- prefix stem.
        let mid = cell
            .read_accession_page(
                &request,
                &AccessionFilter {
                    search: Some("MO-MP".into()),
                    ..Default::default()
                },
                1,
                50,
            )
            .await
            .unwrap();
        assert_eq!(numbers(&mid), vec!["DEMO-MP-001"]);
        // Name substring (would fail under prefix semantics).
        let name = cell
            .read_accession_page(
                &request,
                &AccessionFilter {
                    search: Some("harbati".into()),
                    ..Default::default()
                },
                1,
                50,
            )
            .await
            .unwrap();
        assert_eq!(numbers(&name), vec!["DEMO-MP-001", "DEMO-UP-001"]);
        // Prefix still works.
        let prefix = cell
            .read_accession_page(
                &request,
                &AccessionFilter {
                    search: Some("DEMO-".into()),
                    ..Default::default()
                },
                1,
                50,
            )
            .await
            .unwrap();
        assert_eq!(prefix.total, 4);
    }

    #[tokio::test]
    async fn search_folds_case_on_both_sides() {
        let (cell, request) = discovery_corpus().await;
        // Lowercase query over uppercase-stored numbers and capitalized names;
        // then the reverse. Either direction must hit the same rows.
        for probe in ["demo-mp-001", "DEMO-mp-001", "Demo-MP-001"] {
            let page = cell
                .read_accession_page(
                    &request,
                    &AccessionFilter {
                        search: Some(probe.into()),
                        ..Default::default()
                    },
                    1,
                    50,
                )
                .await
                .unwrap();
            assert_eq!(page.total, 1, "probe {probe:?} must fold case");
            assert_eq!(page.entries[0].accession_number.as_str(), "DEMO-MP-001");
        }
        for probe in ["sharbati", "SHARBATI", "sHaRbAtI"] {
            let page = cell
                .read_accession_page(
                    &request,
                    &AccessionFilter {
                        search: Some(probe.into()),
                        ..Default::default()
                    },
                    1,
                    50,
                )
                .await
                .unwrap();
            assert_eq!(page.total, 2, "probe {probe:?} must fold case");
        }
    }

    #[tokio::test]
    async fn search_treats_like_metacharacters_literally() {
        let (mut cell, request) = setup();
        cell.register(
            &request,
            discovery_command(
                "meta-key-01",
                "LIT-100_X",
                "Pct%Name",
                "Oryza",
                "sativa",
                None,
                None,
            ),
        )
        .await
        .unwrap();
        // "_" alone hits just LIT-100_X; "%" alone hits just Pct%Name. As
        // wildcards either probe would match every row in the corpus.
        for (probe, expected) in [("0_X", 1), ("_", 1), ("%", 1), ("100%", 0)] {
            let page = cell
                .read_accession_page(
                    &request,
                    &AccessionFilter {
                        search: Some(probe.into()),
                        ..Default::default()
                    },
                    1,
                    50,
                )
                .await
                .unwrap();
            assert_eq!(page.total, expected, "probe {probe:?} must stay literal");
        }
    }

    #[tokio::test]
    async fn origin_filter_combines_with_search_and_taxonomy() {
        let (cell, request) = discovery_corpus().await;
        let page = cell
            .read_accession_page(
                &request,
                &AccessionFilter {
                    origin_country: Some("PHL".into()),
                    ..Default::default()
                },
                1,
                50,
            )
            .await
            .unwrap();
        assert_eq!(numbers(&page), vec!["DEMO-IRRI-001"]);
        let combined = cell
            .read_accession_page(
                &request,
                &AccessionFilter {
                    search: Some("Sharbati".into()),
                    genus: Some("Triticum".into()),
                    species: Some("aestivum".into()),
                    origin_country: Some("IND".into()),
                },
                1,
                50,
            )
            .await
            .unwrap();
        assert_eq!(numbers(&combined), vec!["DEMO-MP-001", "DEMO-UP-001"]);
        let empty = cell
            .read_accession_page(
                &request,
                &AccessionFilter {
                    search: Some("Sharbati".into()),
                    origin_country: Some("PHL".into()),
                    ..Default::default()
                },
                1,
                50,
            )
            .await
            .unwrap();
        assert_eq!(empty.total, 0);
        assert!(empty.entries.is_empty());
    }

    #[tokio::test]
    async fn pagination_is_deterministic_with_total() {
        let (cell, request) = discovery_corpus().await;
        let first = cell
            .read_accession_page(&request, &AccessionFilter::default(), 1, 2)
            .await
            .unwrap();
        let second = cell
            .read_accession_page(&request, &AccessionFilter::default(), 2, 2)
            .await
            .unwrap();
        assert_eq!(first.total, 4);
        assert_eq!(second.total, 4);
        assert_eq!(numbers(&first), vec!["DEMO-CRRI-001", "DEMO-IRRI-001"]);
        assert_eq!(numbers(&second), vec!["DEMO-MP-001", "DEMO-UP-001"]);
    }

    #[tokio::test]
    async fn duplicate_names_stay_distinct_by_canonical_identity() {
        let (cell, request) = discovery_corpus().await;
        let page = cell
            .read_accession_page(
                &request,
                &AccessionFilter {
                    search: Some("Sharbati".into()),
                    ..Default::default()
                },
                1,
                50,
            )
            .await
            .unwrap();
        assert_eq!(page.entries.len(), 2);
        assert_ne!(page.entries[0].public_id, page.entries[1].public_id);
        assert_ne!(
            page.entries[0].accession_number,
            page.entries[1].accession_number
        );
    }

    #[tokio::test]
    async fn filter_values_are_tenant_scoped_distinct_lists() {
        let (cell, request) = discovery_corpus().await;
        let values = cell.read_filter_values(&request).await.unwrap();
        assert_eq!(values.genus, vec!["Oryza", "Triticum"]);
        assert_eq!(values.species, vec!["aestivum", "sativa"]);
        assert_eq!(values.origins, vec!["IND", "PHL"]);
        assert_eq!(values.institutes, vec!["CRRI", "CSAUAT", "IRRI", "JNKVV"]);
        let mut foreign = request.clone();
        foreign.tenant_id = TenantId::parse("tenant.99").unwrap();
        assert_eq!(
            cell.read_filter_values(&foreign).await.unwrap_err(),
            Denial::TenantScope
        );
    }
}
