//! Retrieval cell (`cell_type.retrieval`).
//!
//! ## Purpose
//! Evidence-grounded answers over cell records. The first slice answers one
//! question shape deterministically — "How many adjustments were recorded for
//! lot X?" — by reading the seedlot cell through the same frozen REST door any
//! client uses. Every answer carries evidence links to real cell records with
//! the source cell, endpoint, and a response digest.
//!
//! ## Ownership
//! Retrieval sessions, evidence packs, and chat traces (the store surface).
//!
//! ## Forbidden ownership
//! No domain write authority: the cell cannot write another cell's ledger,
//! and no answer may cite data it did not actually read through a declared
//! contract. The LLM/NLP pipeline, Python engines, and vector search are
//! later slices behind the same boundary.
//!
//! ## Invariants
//! - The cell reaches other cells' data only through declared contracts
//!   (the seedlot REST API), forwarding the caller's verified identity.
//! - Every evidence link names its source cell type, endpoint, schema, and a
//!   digest of the response it was derived from.
//! - Answers are tenant-scoped through the kernel admission gate; the
//!   question grammar is explicit — unparseable questions are denied, never
//!   guessed.
//! - Cell logic holds no HTTP transport specifics beyond the declared
//!   `SeedlotEvidence` contract, so the live adapter and test fakes are
//!   interchangeable.

use std::collections::BTreeMap;
use std::sync::Arc;

use bij_kernel::{Activation, Denial, RequestContext, TenantId, admit_read};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use uuid::Uuid;

pub const CELL_TYPE_ID: &str = "cell_type.retrieval";
pub const CAPABILITY_ID: &str = "knowledge.reevu.answer_question";
pub const ANSWER_SCHEMA: &str = "reevu-answer-1";

pub mod composition;
pub mod ontology_client;
pub mod phenotype_client;
pub mod seedlot_client;
pub mod selection;
pub mod selection_breeding_client;
pub mod selection_germplasm_client;
mod transport;
pub mod trial_client;
pub use composition::{
    COMPOSITION_PAGE_SIZE, COMPOSITION_SCHEMA, CombinedEvidence, CompositionAnswer,
    CompositionCell, CompositionEvidence, CompositionEvidenceItem, EVIDENCE_KIND_OBSERVATION,
    EVIDENCE_KIND_STUDY, EVIDENCE_KIND_TRIAL, EVIDENCE_KIND_VARIABLE, ONTOLOGY_CELL_TYPE,
    ONTOLOGY_SOURCE_SCHEMA, ObservationRecord, OntologyReads, PHENOTYPE_CELL_TYPE,
    PHENOTYPE_SOURCE_SCHEMA, PageProvenance, PhenotypeReads, StudyRecord, TRIAL_CELL_TYPE,
    TRIAL_SOURCE_SCHEMA, TrialReads, TrialRecord, UnitRecord, VariableRecord,
    parse_composition_question,
};
pub use ontology_client::HttpOntologyClient;
pub use phenotype_client::HttpPhenotypeClient;
pub use seedlot_client::HttpSeedlotClient;
pub use selection::{
    AccessionReads, AccessionRecord, CombinedSelectionEvidence, CrossReads, CrossRecord,
    SELECTION_PAGE_SIZE, SELECTION_SCHEMA, SelectionAnswer, SelectionCell, SelectionEvidence,
    SelectionEvidenceItem, SelectionOntologyReads, SelectionPhenotypeReads, SelectionTrialReads,
    VerdictReads, VerdictRecord, parse_selection_question,
};
pub use selection_breeding_client::HttpSelectionBreedingClient;
pub use selection_germplasm_client::HttpSelectionGermplasmClient;
pub use trial_client::HttpTrialClient;

/// The caller's identity as forwarded to another cell's declared contract.
/// Dev headers or the verified bearer token — never a synthetic identity.
#[derive(Debug, Clone)]
pub enum ForwardedIdentity {
    Dev {
        tenant_id: TenantId,
        actor_id: String,
    },
    Bearer(String),
}

/// One adjustment record read from the seedlot cell.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AdjustmentEvidence {
    pub public_id: String,
    pub sequence: u64,
    pub quantity_scaled: i64,
    pub unit: String,
    pub adjustment_type: String,
}

/// The seedlot response plus a digest of the exact body it was derived from.
#[derive(Debug, Clone)]
pub struct SeedlotResponse {
    pub body_digest: String,
    pub adjustments: Vec<AdjustmentEvidence>,
}

/// Declared read contract for the seedlot cell. The live adapter speaks the
/// frozen OpenAPI contract; tests substitute a fake.
pub trait SeedlotEvidence: Send + Sync {
    fn list_adjustments(
        &self,
        identity: &ForwardedIdentity,
        lot_id: &str,
    ) -> impl std::future::Future<Output = Result<SeedlotResponse, Denial>> + Send;
}

/// One evidence link inside an answer: a real cell record plus where it came
/// from and how the response looked.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EvidenceLink {
    pub evidence_id: String,
    pub public_id: String,
    pub source_cell_type: String,
    pub source_endpoint: String,
    pub source_schema: String,
    pub sequence: u64,
    pub quantity_scaled: i64,
    pub unit: String,
    pub adjustment_type: String,
    pub response_digest: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AnswerMeta {
    pub cell_type: String,
    pub schema_version: String,
    pub query_digest: String,
    pub produced_at_secs: u64,
    pub producer_instance: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Answer {
    pub answer_id: String,
    pub question: String,
    pub answer: String,
    pub evidence: Vec<EvidenceLink>,
    pub meta: AnswerMeta,
}

/// Cell-owned store surface for answers. The memory adapter is a contract
/// carrier; a durable adapter is a later slice.
pub trait RetrievalStore {
    fn save_answer(
        &mut self,
        answer: &Answer,
    ) -> impl std::future::Future<Output = Result<(), Denial>> + Send;
    fn load_answer(
        &self,
        answer_id: &str,
    ) -> impl std::future::Future<Output = Result<Option<Answer>, Denial>> + Send;
}

#[derive(Debug, Default)]
pub struct MemoryStore {
    answers: BTreeMap<String, Answer>,
    /// Retrieval-owned composed answers (`reevu-answer-2`). Upstream
    /// operational rows are never stored — only derivations and packs.
    pub(crate) composition_answers: BTreeMap<String, composition::CompositionAnswer>,
    /// Retrieval-owned selection-evidence answers (`reevu-answer-3`). Same
    /// rule: derivations and packs only, never upstream authority.
    pub(crate) selection_answers: BTreeMap<String, selection::SelectionAnswer>,
}

impl RetrievalStore for MemoryStore {
    async fn save_answer(&mut self, answer: &Answer) -> Result<(), Denial> {
        self.answers
            .insert(answer.answer_id.clone(), answer.clone());
        Ok(())
    }

    async fn load_answer(&self, answer_id: &str) -> Result<Option<Answer>, Denial> {
        Ok(self.answers.get(answer_id).cloned())
    }
}

pub struct RetrievalCell<S: RetrievalStore, E: SeedlotEvidence> {
    activation: Activation,
    store: S,
    evidence: Arc<E>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ParsedQuestion {
    AdjustmentsForLot { lot_id: String },
}

impl<S: RetrievalStore, E: SeedlotEvidence> RetrievalCell<S, E> {
    pub fn new(activation: Activation, store: S, evidence: Arc<E>) -> Self {
        Self {
            activation,
            store,
            evidence,
        }
    }

    pub fn activation(&self) -> &Activation {
        &self.activation
    }

    pub fn activate(&mut self, activation: Activation) {
        self.activation = activation;
    }

    pub fn store(&self) -> &S {
        &self.store
    }

    /// Answer one question with evidence links. Fails closed for any
    /// question outside the supported grammar.
    pub async fn answer(
        &mut self,
        request: &RequestContext,
        identity: &ForwardedIdentity,
        question: &str,
        now_secs: u64,
    ) -> Result<Answer, Denial> {
        admit_read(&self.activation, request)?;
        let parsed = parse_question(question)?;

        let (lot_id, endpoint) = match &parsed {
            ParsedQuestion::AdjustmentsForLot { lot_id } => (
                lot_id.clone(),
                format!("/api/v2/seed-inventory/adjustments?seedLotDbId={lot_id}"),
            ),
        };

        let response = self.evidence.list_adjustments(identity, &lot_id).await?;

        let evidence: Vec<EvidenceLink> = response
            .adjustments
            .iter()
            .map(|row| EvidenceLink {
                evidence_id: Uuid::now_v7().to_string(),
                public_id: row.public_id.clone(),
                source_cell_type: "seedlot_transactional".to_owned(),
                source_endpoint: endpoint.clone(),
                source_schema: "seedlot-v1".to_owned(),
                sequence: row.sequence,
                quantity_scaled: row.quantity_scaled,
                unit: row.unit.clone(),
                adjustment_type: row.adjustment_type.clone(),
                response_digest: response.body_digest.clone(),
            })
            .collect();

        let count = evidence.len();
        let text = if count == 0 {
            format!("lot {lot_id} has no recorded adjustments.")
        } else if count == 1 {
            format!("lot {lot_id} has 1 recorded adjustment.")
        } else {
            format!("lot {lot_id} has {count} recorded adjustments.")
        };

        let query_digest = sha256_hex(&format!(
            "{}|{}|{}|{}|{}",
            question, request.tenant_id, request.actor_id, lot_id, response.body_digest
        ));

        let answer = Answer {
            answer_id: Uuid::now_v7().to_string(),
            question: question.to_owned(),
            answer: text,
            evidence,
            meta: AnswerMeta {
                cell_type: CELL_TYPE_ID.to_owned(),
                schema_version: ANSWER_SCHEMA.to_owned(),
                query_digest,
                produced_at_secs: now_secs,
                producer_instance: self.activation.instance_id.to_string(),
            },
        };

        self.store.save_answer(&answer).await?;
        Ok(answer)
    }

    pub async fn load(&self, answer_id: &str) -> Result<Option<Answer>, Denial> {
        self.store.load_answer(answer_id).await
    }

    /// Tenant-scoped answer retrieval through the kernel admission gate.
    pub async fn load_admitted(
        &self,
        request: &RequestContext,
        answer_id: &str,
    ) -> Result<Option<Answer>, Denial> {
        admit_read(&self.activation, request)?;
        self.store.load_answer(answer_id).await
    }
}

/// The one supported question grammar. Anything else is denied with a
/// description of the supported shape — the cell never guesses.
pub fn parse_question(text: &str) -> Result<ParsedQuestion, Denial> {
    let normalized = text.trim().to_lowercase();
    let normalized = normalized.trim_end_matches('?').trim_end();
    let Some(rest) = normalized.strip_prefix("how many adjustments") else {
        return Err(Denial::InvalidInput);
    };
    let rest = rest.trim_start();
    let Some(lot) = rest
        .strip_prefix("were recorded for lot ")
        .or_else(|| rest.strip_prefix("are recorded for lot "))
        .or_else(|| rest.strip_prefix("for lot "))
    else {
        return Err(Denial::InvalidInput);
    };
    let lot = lot.trim();
    if lot.is_empty() {
        return Err(Denial::InvalidInput);
    }
    Ok(ParsedQuestion::AdjustmentsForLot {
        lot_id: lot.to_owned(),
    })
}

pub(crate) fn sha256_hex(value: &str) -> String {
    let digest: String = Sha256::digest(value.as_bytes())
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect();
    digest
}

#[cfg(test)]
mod tests {
    use std::collections::{BTreeMap, BTreeSet};
    use std::sync::Mutex;

    use bij_kernel::{ActorId, CapabilityId, CellTypeId, InstanceId, ShardId};

    use super::*;

    #[derive(Default)]
    struct FakeSeedlot {
        responses: Mutex<Vec<(String, SeedlotResponse)>>,
    }

    impl FakeSeedlot {
        fn push(&self, lot: &str, response: SeedlotResponse) {
            self.responses
                .lock()
                .unwrap()
                .push((lot.to_owned(), response));
        }
    }

    impl SeedlotEvidence for FakeSeedlot {
        async fn list_adjustments(
            &self,
            _identity: &ForwardedIdentity,
            lot_id: &str,
        ) -> Result<SeedlotResponse, Denial> {
            self.responses
                .lock()
                .unwrap()
                .iter()
                .find(|(lot, _)| lot == lot_id)
                .map(|(_, response)| response.clone())
                .ok_or(Denial::Storage)
        }
    }

    fn setup() -> (RetrievalCell<MemoryStore, FakeSeedlot>, RequestContext) {
        let tenant = TenantId::parse("tenant.00").unwrap();
        let shard = ShardId::parse("shard.00").unwrap();
        let capability = CapabilityId::parse(CAPABILITY_ID).unwrap();
        let activation = Activation {
            cell_type_id: CellTypeId::parse(CELL_TYPE_ID).unwrap(),
            instance_id: InstanceId::parse("instance.retrieval.0").unwrap(),
            shard_id: shard.clone(),
            owned_capabilities: BTreeSet::from([capability.clone()]),
            tenant_home: BTreeMap::from([(tenant.clone(), shard)]),
            writer: true,
            epoch: 1,
            lease_expires_at: u64::MAX / 2,
            autonomy_deadline: u64::MAX / 2,
            control_plane_reachable: true,
            authority_ambiguous: false,
        };
        let request = RequestContext {
            tenant_id: tenant,
            actor_id: ActorId::parse("actor.1").unwrap(),
            capability_id: capability,
            permission: "knowledge.reevu.ask".into(),
            data_scopes: BTreeSet::from(["organization".into()]),
            epoch: 1,
            now_secs: 10,
        };
        (
            RetrievalCell::new(
                activation,
                MemoryStore::default(),
                Arc::new(FakeSeedlot::default()),
            ),
            request,
        )
    }

    fn identity() -> ForwardedIdentity {
        ForwardedIdentity::Dev {
            tenant_id: TenantId::parse("tenant.00").unwrap(),
            actor_id: "actor.1".to_owned(),
        }
    }

    #[test]
    fn question_grammar_is_explicit() {
        assert!(parse_question("How many adjustments were recorded for lot lot.alpha?").is_ok());
        assert!(parse_question("how many adjustments are recorded for lot lot.alpha").is_ok());
        assert!(parse_question("how many adjustments for lot lot.alpha").is_ok());
        assert!(parse_question("What is the weather?").is_err());
        assert!(parse_question("how many adjustments were recorded for lot ").is_err());
    }

    #[tokio::test]
    async fn answer_carries_evidence_links_with_source_and_digest() {
        let (mut cell, request) = setup();
        cell.evidence.push(
            "lot.alpha",
            SeedlotResponse {
                body_digest: "abc123".to_owned(),
                adjustments: vec![
                    AdjustmentEvidence {
                        public_id: "018f5f31-a61b-7cc2-9f6e-6f7a8d000001".into(),
                        sequence: 1,
                        quantity_scaled: 2_500_000,
                        unit: "g".into(),
                        adjustment_type: "increase".into(),
                    },
                    AdjustmentEvidence {
                        public_id: "018f5f31-a61b-7cc2-9f6e-6f7a8d000002".into(),
                        sequence: 2,
                        quantity_scaled: 1_000_000,
                        unit: "kg".into(),
                        adjustment_type: "correction".into(),
                    },
                ],
            },
        );

        let answer = cell
            .answer(
                &request,
                &identity(),
                "How many adjustments were recorded for lot lot.alpha?",
                100,
            )
            .await
            .unwrap();

        assert_eq!(answer.answer, "lot lot.alpha has 2 recorded adjustments.");
        assert_eq!(answer.evidence.len(), 2);
        let link = &answer.evidence[0];
        assert_eq!(link.source_cell_type, "seedlot_transactional");
        assert_eq!(
            link.source_endpoint,
            "/api/v2/seed-inventory/adjustments?seedLotDbId=lot.alpha"
        );
        assert_eq!(link.response_digest, "abc123");
        assert_eq!(link.public_id, "018f5f31-a61b-7cc2-9f6e-6f7a8d000001");
        assert_eq!(answer.meta.cell_type, CELL_TYPE_ID);
        assert_eq!(answer.meta.schema_version, ANSWER_SCHEMA);
        assert_eq!(answer.meta.producer_instance, "instance.retrieval.0");
        assert!(!answer.meta.query_digest.is_empty());

        let loaded = cell.load(&answer.answer_id).await.unwrap().unwrap();
        assert_eq!(loaded, answer);
    }

    #[tokio::test]
    async fn empty_evidence_yields_zero_answer_with_provenance() {
        let (mut cell, request) = setup();
        cell.evidence.push(
            "lot.beta",
            SeedlotResponse {
                body_digest: "empty".into(),
                adjustments: vec![],
            },
        );
        let answer = cell
            .answer(
                &request,
                &identity(),
                "How many adjustments were recorded for lot lot.beta?",
                100,
            )
            .await
            .unwrap();
        assert_eq!(answer.answer, "lot lot.beta has no recorded adjustments.");
        assert!(answer.evidence.is_empty());
        assert_eq!(answer.meta.query_digest.len(), 64);
    }

    #[tokio::test]
    async fn unparseable_question_is_denied_not_guessed() {
        let (mut cell, request) = setup();
        let err = cell
            .answer(&request, &identity(), "Summarize the field trial", 1)
            .await
            .unwrap_err();
        assert_eq!(err, Denial::InvalidInput);
    }

    #[tokio::test]
    async fn cross_tenant_read_denied() {
        let (mut cell, mut request) = setup();
        request.tenant_id = TenantId::parse("tenant.99").unwrap();
        let err = cell
            .answer(
                &request,
                &identity(),
                "How many adjustments were recorded for lot lot.alpha?",
                1,
            )
            .await
            .unwrap_err();
        assert_eq!(err, Denial::TenantScope);
    }
}
