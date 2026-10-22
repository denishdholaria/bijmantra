//! Trial/observation composition over frozen contracts (`reevu-answer-2`).
//!
//! ## Purpose
//! Answer one deterministic question shape — "What observations were recorded
//! for trial X?" — by composing independently owned records through their
//! declared REST contracts: trial studies, phenotype units and observations,
//! and ontology variables. Every composed fact carries an evidence item with
//! its source cell type, endpoint, schema, and response digest.
//!
//! ## Ownership
//! Retrieval owns the derived answer and its evidence pack (saved in its own
//! memory store, like seedlot answers). It owns no trial, phenotype, or
//! ontology record: upstream rows are never duplicated as authority, only
//! cited with provenance. The seedlot path (`lib.rs`) is untouched.
//!
//! ## Non-responsibilities
//! No cross-cell database access, no joins, no resolution of opaque refs
//! beyond verbatim matching, no trait/method/scale name resolution, no
//! location/season name resolution, no scoring or interpretation, no new
//! infrastructure. Anything outside the single supported grammar is denied,
//! never guessed.
//!
//! ## Invariants
//! - Other cells are reached only through declared contracts with the
//!   caller's verified identity forwarded unchanged (never synthetic).
//! - Cross-cell refs are matched verbatim (`studyRef`, `unitCode`,
//!   `variableRef`); existence semantics belong to the owning cells at write
//!   time, reads here are verbatim.
//! - Composition is bounded: one page per upstream list (50 rows), sequential
//!   reads, one trial code per question. Truncation is stated in the answer
//!   text, never hidden.
//! - Assembly is all-or-fail: an unreadable gated ref fails the whole answer
//!   (fail-closed) instead of producing a partial-authoritative answer. The
//!   only non-error shortfalls are explicit evidence-limited texts (unknown
//!   trial, no studies, no observations in bound), each digest-bound to what
//!   was actually read.
//! - Same question over unchanged upstream data yields the same answer text
//!   and the same evidence set (fresh UUIDv7 ids per answer, digests bind
//!   content, upstream byte order preserved).

use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

use bij_kernel::{Activation, Denial, RequestContext, admit_read};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::{AnswerMeta, CELL_TYPE_ID, ForwardedIdentity, MemoryStore, sha256_hex};

/// Versioned answer schema for composed trial/observation answers. Additive:
/// `reevu-answer-1` (seedlot) is unchanged.
pub const COMPOSITION_SCHEMA: &str = "reevu-answer-2";

/// Source cell identities, as local strings (never another cell's types: the
/// orphan rule forbids implementing foreign traits for foreign types, and no
/// cell crate may depend on another cell).
pub const TRIAL_CELL_TYPE: &str = "cell_type.trial_study";
pub const PHENOTYPE_CELL_TYPE: &str = "cell_type.phenotype_observation";
pub const ONTOLOGY_CELL_TYPE: &str = "cell_type.ontology_vocabulary";

/// Source contract schemas cited on evidence items.
pub const TRIAL_SOURCE_SCHEMA: &str = "trial-study-1";
pub const PHENOTYPE_SOURCE_SCHEMA: &str = "phenotype-observation-1";
pub const ONTOLOGY_SOURCE_SCHEMA: &str = "ontology-vocabulary-1";

/// Evidence kinds carried in `CompositionEvidenceItem.kind`.
pub const EVIDENCE_KIND_TRIAL: &str = "trial";
pub const EVIDENCE_KIND_STUDY: &str = "study";
pub const EVIDENCE_KIND_OBSERVATION: &str = "observation";
pub const EVIDENCE_KIND_VARIABLE: &str = "variable";

/// Composition fan-out bound: one page per upstream list, sequential reads.
pub const COMPOSITION_PAGE_SIZE: u64 = 50;

/// Upstream record shapes, verbatim from the frozen contracts. Only the
/// fields the composition reads are carried; everything else stays upstream.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TrialRecord {
    pub public_id: String,
    pub code: String,
    pub name: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StudyRecord {
    pub public_id: String,
    pub code: String,
    pub name: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UnitRecord {
    pub public_id: String,
    pub code: String,
    pub name: String,
    pub study_ref: Option<String>,
    /// Opaque germplasm ref, verbatim from the frozen unit shape. Unused by
    /// the trial-observation composition; read by the selection-evidence
    /// composition to match subject accessions on the same page.
    pub germplasm_ref: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ObservationRecord {
    pub public_id: String,
    pub code: String,
    pub value: String,
    pub observed_at: Option<String>,
    pub variable_ref: String,
}

/// Page-level provenance shared by every item read: the endpoint called
/// (path + query, no host — same convention as the seedlot evidence links),
/// the SHA-256 of the exact response body, and the registry total.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PageProvenance {
    pub endpoint: String,
    pub body_digest: String,
    pub total: u64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VariableRecord {
    pub public_id: String,
    pub code: String,
    pub name: String,
    pub status: String,
}

/// Declared read contracts, one per source cell. Adapters speak the frozen
/// OpenAPI contracts over HTTP; tests substitute fakes. Each adapter owns
/// exactly one cell's door.
pub trait TrialReads: Send + Sync {
    /// Exact trial lookup by curator code. `Ok(None)` is an absent trial
    /// (upstream 404) — a zero-answer, not an error.
    fn get_trial_by_code(
        &self,
        identity: &ForwardedIdentity,
        code: &str,
    ) -> impl std::future::Future<Output = Result<Option<(TrialRecord, PageProvenance)>, Denial>> + Send;

    /// Studies of one trial (exact `trialCode` filter, first page).
    fn list_studies(
        &self,
        identity: &ForwardedIdentity,
        trial_code: &str,
    ) -> impl std::future::Future<Output = Result<(Vec<StudyRecord>, PageProvenance), Denial>> + Send;
}

pub trait PhenotypeReads: Send + Sync {
    /// First unit page (no study filter exists on the contract; the cell
    /// matches `studyRef` verbatim client-side within this bound).
    fn list_units(
        &self,
        identity: &ForwardedIdentity,
    ) -> impl std::future::Future<Output = Result<(Vec<UnitRecord>, PageProvenance), Denial>> + Send;

    /// Observations of one unit (exact `unitCode` filter, first page).
    fn list_observations(
        &self,
        identity: &ForwardedIdentity,
        unit_code: &str,
    ) -> impl std::future::Future<Output = Result<(Vec<ObservationRecord>, PageProvenance), Denial>> + Send;
}

pub trait OntologyReads: Send + Sync {
    /// One variable by public id. Absence fails the whole answer
    /// (all-or-fail): a gated ref that cannot be read must not yield a
    /// partial-authoritative answer.
    fn get_variable(
        &self,
        identity: &ForwardedIdentity,
        public_id: &str,
    ) -> impl std::future::Future<Output = Result<(VariableRecord, PageProvenance), Denial>> + Send;
}

/// Aggregate composition door. The live struct fans out to the three
/// per-cell adapters; the cell below only sees this one boundary.
pub trait CompositionEvidence: Send + Sync {
    fn get_trial_by_code(
        &self,
        identity: &ForwardedIdentity,
        code: &str,
    ) -> impl std::future::Future<Output = Result<Option<(TrialRecord, PageProvenance)>, Denial>> + Send;
    fn list_studies(
        &self,
        identity: &ForwardedIdentity,
        trial_code: &str,
    ) -> impl std::future::Future<Output = Result<(Vec<StudyRecord>, PageProvenance), Denial>> + Send;
    fn list_units(
        &self,
        identity: &ForwardedIdentity,
    ) -> impl std::future::Future<Output = Result<(Vec<UnitRecord>, PageProvenance), Denial>> + Send;
    fn list_observations(
        &self,
        identity: &ForwardedIdentity,
        unit_code: &str,
    ) -> impl std::future::Future<Output = Result<(Vec<ObservationRecord>, PageProvenance), Denial>> + Send;
    fn get_variable(
        &self,
        identity: &ForwardedIdentity,
        public_id: &str,
    ) -> impl std::future::Future<Output = Result<(VariableRecord, PageProvenance), Denial>> + Send;
}

/// Live wiring of the three per-cell adapters behind the aggregate door.
pub struct CombinedEvidence<T, P, O> {
    pub trial: T,
    pub phenotype: P,
    pub ontology: O,
}

impl<T: TrialReads, P: PhenotypeReads, O: OntologyReads> CompositionEvidence
    for CombinedEvidence<T, P, O>
{
    async fn get_trial_by_code(
        &self,
        identity: &ForwardedIdentity,
        code: &str,
    ) -> Result<Option<(TrialRecord, PageProvenance)>, Denial> {
        self.trial.get_trial_by_code(identity, code).await
    }

    async fn list_studies(
        &self,
        identity: &ForwardedIdentity,
        trial_code: &str,
    ) -> Result<(Vec<StudyRecord>, PageProvenance), Denial> {
        self.trial.list_studies(identity, trial_code).await
    }

    async fn list_units(
        &self,
        identity: &ForwardedIdentity,
    ) -> Result<(Vec<UnitRecord>, PageProvenance), Denial> {
        self.phenotype.list_units(identity).await
    }

    async fn list_observations(
        &self,
        identity: &ForwardedIdentity,
        unit_code: &str,
    ) -> Result<(Vec<ObservationRecord>, PageProvenance), Denial> {
        self.phenotype.list_observations(identity, unit_code).await
    }

    async fn get_variable(
        &self,
        identity: &ForwardedIdentity,
        public_id: &str,
    ) -> Result<(VariableRecord, PageProvenance), Denial> {
        self.ontology.get_variable(identity, public_id).await
    }
}

/// One composed evidence item: a real upstream record plus where it came
/// from and how the response looked. Kind-specific facts ride optional
/// fields so the JSON shape stays one honest object per kind.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CompositionEvidenceItem {
    pub evidence_id: String,
    pub kind: String,
    pub public_id: String,
    pub code: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    pub source_cell_type: String,
    pub source_endpoint: String,
    pub source_schema: String,
    pub response_digest: String,
    /// Owning trial code, on study items (contract-established by the exact
    /// `trialCode` filter, not inferred).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub trial_code: Option<String>,
    /// Owning unit code, on observation items.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub unit_code: Option<String>,
    /// Recorded value, byte-identical, on observation items (never parsed).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub value: Option<String>,
    /// Recorded timestamp, byte-identical, on observation items.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub observed_at: Option<String>,
    /// Resolved variable context, on observation items (from the variable
    /// read cited by the sibling variable item).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub variable_code: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub variable_name: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub variable_status: Option<String>,
}

/// A derived composed answer. Retrieval-owned: its own id, text, digest,
/// and evidence pack. Upstream records stay owned upstream.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CompositionAnswer {
    pub answer_id: String,
    pub question: String,
    pub answer: String,
    pub trial_code: String,
    pub evidence: Vec<CompositionEvidenceItem>,
    pub meta: AnswerMeta,
}

impl MemoryStore {
    /// Save a retrieval-owned composed answer. Upstream operational rows are
    /// never stored here — only this derivation and its evidence pack.
    pub fn save_composition_answer(&mut self, answer: &CompositionAnswer) {
        self.composition_answers
            .insert(answer.answer_id.clone(), answer.clone());
    }

    pub fn load_composition_answer(&self, answer_id: &str) -> Option<CompositionAnswer> {
        self.composition_answers.get(answer_id).cloned()
    }
}

pub struct CompositionCell<E: CompositionEvidence> {
    activation: Activation,
    store: MemoryStore,
    evidence: Arc<E>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ParsedComposition {
    pub trial_code: String,
}

/// One composed observation with the provenance of the page it came from.
struct ComposedObservation {
    unit_public_id: String,
    unit_code: String,
    observation: ObservationRecord,
    provenance: PageProvenance,
}

impl<E: CompositionEvidence> CompositionCell<E> {
    pub fn new(activation: Activation, store: MemoryStore, evidence: Arc<E>) -> Self {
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

    pub fn store(&self) -> &MemoryStore {
        &self.store
    }

    /// Answer one trial-observation question. All-or-fail: any unreadable
    /// gated ref fails the whole answer instead of a partial one. Unknown
    /// trials and empty registries yield explicit evidence-limited texts,
    /// never fabricated facts.
    pub async fn answer(
        &mut self,
        request: &RequestContext,
        identity: &ForwardedIdentity,
        question: &str,
        now_secs: u64,
    ) -> Result<CompositionAnswer, Denial> {
        admit_read(&self.activation, request)?;
        let parsed = parse_composition_question(question)?;
        let trial_code = parsed.trial_code.clone();
        let base_digest_parts = vec![
            question.to_owned(),
            request.tenant_id.to_string(),
            request.actor_id.to_string(),
            trial_code.clone(),
        ];

        // 1. Trial by exact code. Absence is a zero-answer, not an error.
        let (trial, trial_provenance) = match self
            .evidence
            .get_trial_by_code(identity, &trial_code)
            .await?
        {
            Some(found) => found,
            None => {
                return self.save_and_return(
                    question,
                    trial_code.clone(),
                    format!("no trial with code {trial_code} found in this tenant."),
                    Vec::new(),
                    [base_digest_parts, vec!["absent".to_owned()]].concat(),
                    now_secs,
                );
            }
        };

        let mut evidence = vec![composition_item(
            EVIDENCE_KIND_TRIAL,
            &trial.public_id,
            &trial.code,
            Some(trial.name.clone()),
            TRIAL_CELL_TYPE,
            &trial_provenance,
            TRIAL_SOURCE_SCHEMA,
        )];
        let mut digests = vec![trial_provenance.body_digest.clone()];

        // 2. Studies of this trial (exact filter, first page).
        let (studies, studies_provenance) =
            self.evidence.list_studies(identity, &trial_code).await?;
        digests.push(studies_provenance.body_digest.clone());
        let studies_truncated = studies_provenance.total > studies.len() as u64;
        for study in &studies {
            let mut item = composition_item(
                EVIDENCE_KIND_STUDY,
                &study.public_id,
                &study.code,
                Some(study.name.clone()),
                TRIAL_CELL_TYPE,
                &studies_provenance,
                TRIAL_SOURCE_SCHEMA,
            );
            item.trial_code = Some(trial.code.clone());
            evidence.push(item);
        }
        if studies.is_empty() {
            return self.save_and_return(
                question,
                trial.code.clone(),
                format!("trial {} has no studies.", trial.code),
                evidence,
                [base_digest_parts, digests].concat(),
                now_secs,
            );
        }
        let study_ids: BTreeSet<&str> = studies
            .iter()
            .map(|study| study.public_id.as_str())
            .collect();

        // 3. Units, first page only; match studyRef verbatim client-side.
        let (units, units_provenance) = self.evidence.list_units(identity).await?;
        digests.push(units_provenance.body_digest.clone());
        let units_truncated = units_provenance.total > units.len() as u64;
        let matched: Vec<&UnitRecord> = units
            .iter()
            .filter(|unit| {
                unit.study_ref
                    .as_deref()
                    .is_some_and(|reference| study_ids.contains(reference))
            })
            .collect();

        // 4. Observations per matched unit, first page each.
        let mut observations: Vec<ComposedObservation> = Vec::new();
        let mut observations_truncated = false;
        for unit in matched {
            let (page, provenance) = self
                .evidence
                .list_observations(identity, &unit.code)
                .await?;
            observations_truncated = observations_truncated || provenance.total > page.len() as u64;
            digests.push(provenance.body_digest.clone());
            for observation in page {
                observations.push(ComposedObservation {
                    unit_public_id: unit.public_id.clone(),
                    unit_code: unit.code.clone(),
                    observation,
                    provenance: provenance.clone(),
                });
            }
        }

        if observations.is_empty() {
            let mut text = format!(
                "trial {} has {} with no observations in the composed unit page.",
                trial.code,
                plural(studies.len(), "study", "studies"),
            );
            push_bound_notes(
                &mut text,
                studies_truncated,
                units_truncated,
                false,
                studies_provenance.total,
                units_provenance.total,
            );
            return self.save_and_return(
                question,
                trial.code.clone(),
                text,
                evidence,
                [base_digest_parts, digests].concat(),
                now_secs,
            );
        }

        // 5. Variable context per distinct variable ref, first-seen order.
        // A gated ref that cannot be read fails the whole answer.
        let mut variables: BTreeMap<&str, (VariableRecord, PageProvenance)> = BTreeMap::new();
        for composed in &observations {
            let reference = composed.observation.variable_ref.as_str();
            if !variables.contains_key(reference) {
                let (variable, provenance) =
                    self.evidence.get_variable(identity, reference).await?;
                digests.push(provenance.body_digest.clone());
                variables.insert(reference, (variable, provenance));
            }
        }
        for composed in &observations {
            let (variable, _) = &variables[composed.observation.variable_ref.as_str()];
            let mut item = composition_item(
                EVIDENCE_KIND_OBSERVATION,
                &composed.observation.public_id,
                &composed.observation.code,
                None,
                PHENOTYPE_CELL_TYPE,
                &composed.provenance,
                PHENOTYPE_SOURCE_SCHEMA,
            );
            item.unit_code = Some(composed.unit_code.clone());
            item.value = Some(composed.observation.value.clone());
            item.observed_at = composed.observation.observed_at.clone();
            item.variable_code = Some(variable.code.clone());
            item.variable_name = Some(variable.name.clone());
            item.variable_status = Some(variable.status.clone());
            evidence.push(item);
        }
        for (variable, provenance) in variables.values() {
            let mut item = composition_item(
                EVIDENCE_KIND_VARIABLE,
                &variable.public_id,
                &variable.code,
                Some(variable.name.clone()),
                ONTOLOGY_CELL_TYPE,
                provenance,
                ONTOLOGY_SOURCE_SCHEMA,
            );
            item.variable_status = Some(variable.status.clone());
            evidence.push(item);
        }

        let unit_count = observations
            .iter()
            .map(|composed| composed.unit_public_id.as_str())
            .collect::<BTreeSet<_>>()
            .len();
        let mut text = format!(
            "trial {} has {} with {} across {}.",
            trial.code,
            plural(studies.len(), "study", "studies"),
            plural(observations.len(), "observation", "observations"),
            plural(unit_count, "unit", "units"),
        );
        push_bound_notes(
            &mut text,
            studies_truncated,
            units_truncated,
            observations_truncated,
            studies_provenance.total,
            units_provenance.total,
        );
        self.save_and_return(
            question,
            trial.code.clone(),
            text,
            evidence,
            [base_digest_parts, digests].concat(),
            now_secs,
        )
    }

    fn save_and_return(
        &mut self,
        question: &str,
        trial_code: String,
        text: String,
        evidence: Vec<CompositionEvidenceItem>,
        digest_parts: Vec<String>,
        now_secs: u64,
    ) -> Result<CompositionAnswer, Denial> {
        let answer = CompositionAnswer {
            answer_id: Uuid::now_v7().to_string(),
            question: question.to_owned(),
            answer: text,
            trial_code,
            evidence,
            meta: AnswerMeta {
                cell_type: CELL_TYPE_ID.to_owned(),
                schema_version: COMPOSITION_SCHEMA.to_owned(),
                query_digest: sha256_hex(&digest_parts.join("|")),
                produced_at_secs: now_secs,
                producer_instance: self.activation.instance_id.to_string(),
            },
        };
        self.store.save_composition_answer(&answer);
        Ok(answer)
    }

    /// Tenant-scoped composed-answer retrieval through the kernel gate.
    pub async fn load_admitted(
        &self,
        request: &RequestContext,
        answer_id: &str,
    ) -> Result<Option<CompositionAnswer>, Denial> {
        admit_read(&self.activation, request)?;
        Ok(self.store.load_composition_answer(answer_id))
    }
}

fn composition_item(
    kind: &str,
    public_id: &str,
    code: &str,
    name: Option<String>,
    source_cell_type: &str,
    provenance: &PageProvenance,
    source_schema: &str,
) -> CompositionEvidenceItem {
    CompositionEvidenceItem {
        evidence_id: Uuid::now_v7().to_string(),
        kind: kind.to_owned(),
        public_id: public_id.to_owned(),
        code: code.to_owned(),
        name,
        source_cell_type: source_cell_type.to_owned(),
        source_endpoint: provenance.endpoint.clone(),
        source_schema: source_schema.to_owned(),
        response_digest: provenance.body_digest.clone(),
        trial_code: None,
        unit_code: None,
        value: None,
        observed_at: None,
        variable_code: None,
        variable_name: None,
        variable_status: None,
    }
}

/// The one supported composition grammar. Anything else is denied with
/// `InvalidInput` — the cell never guesses. Matching is case-insensitive on
/// the fixed prefix words, but the trial code keeps its original bytes:
/// curator codes are case-sensitive (`T24` is not `t24`).
pub fn parse_composition_question(text: &str) -> Result<ParsedComposition, Denial> {
    let trimmed = text.trim();
    let trimmed = trimmed.strip_suffix('?').unwrap_or(trimmed).trim_end();
    if trimmed.is_empty() {
        return Err(Denial::InvalidInput);
    }
    // Byte offsets into the original: all prefixes are lowercase ASCII, so
    // the lowercased copy shares every boundary with the original.
    let lowered = trimmed.to_lowercase();
    let mut rest = lowered.as_str();
    let Some(after_what) = rest.strip_prefix("what observations") else {
        return Err(Denial::InvalidInput);
    };
    rest = after_what.trim_start();
    rest = rest
        .strip_prefix("were recorded for trial ")
        .or_else(|| rest.strip_prefix("are recorded for trial "))
        .or_else(|| rest.strip_prefix("for trial "))
        .ok_or(Denial::InvalidInput)?;
    let code_len = rest.trim().len();
    if code_len == 0 {
        return Err(Denial::InvalidInput);
    }
    let original_code = trimmed[trimmed.len() - code_len..].trim();
    if !(1..=128).contains(&original_code.len())
        || !original_code
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_' | b'.' | b':'))
    {
        return Err(Denial::InvalidInput);
    }
    Ok(ParsedComposition {
        trial_code: original_code.to_owned(),
    })
}

fn plural(count: usize, singular: &str, plural: &str) -> String {
    if count == 1 {
        format!("1 {singular}")
    } else {
        format!("{count} {plural}")
    }
}

fn push_bound_notes(
    text: &mut String,
    studies_truncated: bool,
    units_truncated: bool,
    observations_truncated: bool,
    studies_total: u64,
    units_total: u64,
) {
    if studies_truncated {
        text.push_str(&format!(
            " Study registry exceeds the single-page composition bound (total {studies_total}); only the first page was considered."
        ));
    }
    if units_truncated {
        text.push_str(&format!(
            " Unit registry exceeds the single-page composition bound (total {units_total}); only the first {COMPOSITION_PAGE_SIZE} units were considered."
        ));
    }
    if observations_truncated {
        text.push_str(
            " Observation lists truncated to the first page per unit; counts cover the composed page only.",
        );
    }
}

#[cfg(test)]
mod tests {
    use std::collections::{BTreeMap, BTreeSet};

    use bij_kernel::{
        Activation, ActorId, CapabilityId, CellTypeId, InstanceId, RequestContext, ShardId,
        TenantId,
    };

    use super::*;
    use crate::{CAPABILITY_ID, CELL_TYPE_ID};

    struct FakeTrial {
        trial: Option<(TrialRecord, PageProvenance)>,
        studies: Vec<StudyRecord>,
        studies_provenance: PageProvenance,
    }

    struct FakePhenotype {
        units: Vec<UnitRecord>,
        units_provenance: PageProvenance,
        observations: BTreeMap<String, (Vec<ObservationRecord>, PageProvenance)>,
        fail_units: bool,
    }

    struct FakeOntology {
        variables: BTreeMap<String, (VariableRecord, PageProvenance)>,
    }

    fn provenance(endpoint: &str, digest: &str, total: u64) -> PageProvenance {
        PageProvenance {
            endpoint: endpoint.to_owned(),
            body_digest: digest.to_owned(),
            total,
        }
    }

    impl TrialReads for FakeTrial {
        async fn get_trial_by_code(
            &self,
            _identity: &ForwardedIdentity,
            _code: &str,
        ) -> Result<Option<(TrialRecord, PageProvenance)>, Denial> {
            Ok(self.trial.clone())
        }

        async fn list_studies(
            &self,
            _identity: &ForwardedIdentity,
            _trial_code: &str,
        ) -> Result<(Vec<StudyRecord>, PageProvenance), Denial> {
            Ok((self.studies.clone(), self.studies_provenance.clone()))
        }
    }

    impl PhenotypeReads for FakePhenotype {
        async fn list_units(
            &self,
            _identity: &ForwardedIdentity,
        ) -> Result<(Vec<UnitRecord>, PageProvenance), Denial> {
            if self.fail_units {
                return Err(Denial::Storage);
            }
            Ok((self.units.clone(), self.units_provenance.clone()))
        }

        async fn list_observations(
            &self,
            _identity: &ForwardedIdentity,
            unit_code: &str,
        ) -> Result<(Vec<ObservationRecord>, PageProvenance), Denial> {
            Ok(self
                .observations
                .get(unit_code)
                .cloned()
                .unwrap_or_else(|| {
                    (
                        Vec::new(),
                        provenance("/api/v2/phenotype/observations?unitCode=none", "empty", 0),
                    )
                }))
        }
    }

    impl OntologyReads for FakeOntology {
        async fn get_variable(
            &self,
            _identity: &ForwardedIdentity,
            public_id: &str,
        ) -> Result<(VariableRecord, PageProvenance), Denial> {
            self.variables
                .get(public_id)
                .cloned()
                .ok_or(Denial::Storage)
        }
    }

    type FixtureCell = CompositionCell<CombinedEvidence<FakeTrial, FakePhenotype, FakeOntology>>;

    fn trial_record() -> (TrialRecord, PageProvenance) {
        (
            TrialRecord {
                public_id: "trial-public-1".into(),
                code: "T24".into(),
                name: "Drought trial".into(),
            },
            provenance("/api/v2/trials/trials/by-code/T24", "digest-trial", 1),
        )
    }

    fn setup() -> (FixtureCell, RequestContext) {
        let tenant = TenantId::parse("tenant.00").unwrap();
        let shard = ShardId::parse("shard.00").unwrap();
        let capability = CapabilityId::parse(crate::CAPABILITY_ID).unwrap();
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
        let evidence = Arc::new(CombinedEvidence {
            trial: FakeTrial {
                trial: Some(trial_record()),
                studies: vec![
                    StudyRecord {
                        public_id: "study-1".into(),
                        code: "S-A".into(),
                        name: "Study A".into(),
                    },
                    StudyRecord {
                        public_id: "study-2".into(),
                        code: "S-B".into(),
                        name: "Study B".into(),
                    },
                ],
                studies_provenance: provenance(
                    "/api/v2/trials/studies?trialCode=T24&page=1&pageSize=50",
                    "digest-studies",
                    2,
                ),
            },
            phenotype: FakePhenotype {
                units: vec![
                    UnitRecord {
                        public_id: "unit-1".into(),
                        code: "PLOT-1".into(),
                        name: "Plot 1".into(),
                        study_ref: Some("study-1".into()),
                        germplasm_ref: None,
                    },
                    UnitRecord {
                        public_id: "unit-2".into(),
                        code: "PLOT-2".into(),
                        name: "Plot 2".into(),
                        study_ref: Some("study-2".into()),
                        germplasm_ref: None,
                    },
                    UnitRecord {
                        public_id: "unit-x".into(),
                        code: "PLOT-X".into(),
                        name: "Foreign plot".into(),
                        study_ref: Some("study-other".into()),
                        germplasm_ref: None,
                    },
                ],
                units_provenance: provenance(
                    "/api/v2/phenotype/units?page=1&pageSize=50",
                    "digest-units",
                    3,
                ),
                observations: BTreeMap::from([
                    (
                        "PLOT-1".to_owned(),
                        (
                            vec![
                                ObservationRecord {
                                    public_id: "obs-1".into(),
                                    code: "OBS-1".into(),
                                    value: "12.5".into(),
                                    observed_at: Some("2024-06-15T08:30:00Z".into()),
                                    variable_ref: "var-1".into(),
                                },
                                ObservationRecord {
                                    public_id: "obs-2".into(),
                                    code: "OBS-2".into(),
                                    value: "13.0".into(),
                                    observed_at: None,
                                    variable_ref: "var-1".into(),
                                },
                            ],
                            provenance(
                                "/api/v2/phenotype/observations?unitCode=PLOT-1&page=1&pageSize=50",
                                "digest-obs-1",
                                2,
                            ),
                        ),
                    ),
                    (
                        "PLOT-2".to_owned(),
                        (
                            vec![ObservationRecord {
                                public_id: "obs-3".into(),
                                code: "OBS-3".into(),
                                value: "tall".into(),
                                observed_at: Some("2024-06-16T08:30:00Z".into()),
                                variable_ref: "var-2".into(),
                            }],
                            provenance(
                                "/api/v2/phenotype/observations?unitCode=PLOT-2&page=1&pageSize=50",
                                "digest-obs-2",
                                1,
                            ),
                        ),
                    ),
                ]),
                fail_units: false,
            },
            ontology: FakeOntology {
                variables: BTreeMap::from([
                    (
                        "var-1".to_owned(),
                        (
                            VariableRecord {
                                public_id: "var-1".into(),
                                code: "V-HT".into(),
                                name: "Height var".into(),
                                status: "active".into(),
                            },
                            provenance("/api/v2/ontology/variables/var-1", "digest-var-1", 1),
                        ),
                    ),
                    (
                        "var-2".to_owned(),
                        (
                            VariableRecord {
                                public_id: "var-2".into(),
                                code: "V-YLD".into(),
                                name: "Yield var".into(),
                                status: "draft".into(),
                            },
                            provenance("/api/v2/ontology/variables/var-2", "digest-var-2", 1),
                        ),
                    ),
                ]),
            },
        });
        (
            CompositionCell::new(activation, MemoryStore::default(), evidence),
            request,
        )
    }

    fn identity() -> ForwardedIdentity {
        ForwardedIdentity::Dev {
            tenant_id: TenantId::parse("tenant.00").unwrap(),
            actor_id: "actor.1".into(),
        }
    }

    #[test]
    fn composition_grammar_keeps_code_bytes() {
        assert_eq!(
            parse_composition_question("What observations were recorded for trial T24?")
                .unwrap()
                .trial_code,
            "T24"
        );
        assert_eq!(
            parse_composition_question("what observations are recorded for trial RABI-2024")
                .unwrap()
                .trial_code,
            "RABI-2024"
        );
        assert_eq!(
            parse_composition_question("what observations for trial a:b_c.d-1?")
                .unwrap()
                .trial_code,
            "a:b_c.d-1"
        );
        // Seedlot grammar and anything else stay outside this shape.
        assert!(
            parse_composition_question("How many adjustments were recorded for lot L?").is_err()
        );
        assert!(parse_composition_question("What is the weather?").is_err());
        assert!(parse_composition_question("what observations were recorded for trial ").is_err());
        assert!(
            parse_composition_question("what observations were recorded for trial a/b").is_err()
        );
        assert!(parse_composition_question("").is_err());
    }

    #[tokio::test]
    async fn full_chain_composes_with_provenance() {
        let (mut cell, request) = setup();
        let answer = cell
            .answer(
                &request,
                &identity(),
                "What observations were recorded for trial T24?",
                100,
            )
            .await
            .unwrap();
        assert_eq!(
            answer.answer,
            "trial T24 has 2 studies with 3 observations across 2 units."
        );
        assert_eq!(answer.trial_code, "T24");
        // Order: trial, studies (page order), observations (unit then page
        // order), variables (first-seen order). The foreign unit contributes
        // nothing.
        let kinds: Vec<&str> = answer
            .evidence
            .iter()
            .map(|item| item.kind.as_str())
            .collect();
        assert_eq!(
            kinds,
            vec![
                "trial",
                "study",
                "study",
                "observation",
                "observation",
                "observation",
                "variable",
                "variable",
            ]
        );
        let codes: Vec<&str> = answer
            .evidence
            .iter()
            .map(|item| item.code.as_str())
            .collect();
        assert_eq!(
            codes,
            vec![
                "T24", "S-A", "S-B", "OBS-1", "OBS-2", "OBS-3", "V-HT", "V-YLD"
            ]
        );
        // Provenance: every item names its source cell, endpoint, schema,
        // and the digest of the body it came from.
        let obs = &answer.evidence[3];
        assert_eq!(obs.source_cell_type, PHENOTYPE_CELL_TYPE);
        assert_eq!(
            obs.source_endpoint,
            "/api/v2/phenotype/observations?unitCode=PLOT-1&page=1&pageSize=50"
        );
        assert_eq!(obs.source_schema, PHENOTYPE_SOURCE_SCHEMA);
        assert_eq!(obs.response_digest, "digest-obs-1");
        assert_eq!(obs.unit_code.as_deref(), Some("PLOT-1"));
        assert_eq!(obs.value.as_deref(), Some("12.5"));
        assert_eq!(obs.variable_code.as_deref(), Some("V-HT"));
        assert_eq!(obs.variable_name.as_deref(), Some("Height var"));
        let study = &answer.evidence[1];
        assert_eq!(study.source_cell_type, TRIAL_CELL_TYPE);
        assert_eq!(study.trial_code.as_deref(), Some("T24"));
        let variable = &answer.evidence[6];
        assert_eq!(variable.source_cell_type, ONTOLOGY_CELL_TYPE);
        assert_eq!(variable.source_schema, ONTOLOGY_SOURCE_SCHEMA);
        assert_eq!(variable.variable_status.as_deref(), Some("active"));
        // Envelope: versioned schema, digest-bound, retrievable.
        assert_eq!(answer.meta.schema_version, COMPOSITION_SCHEMA);
        assert_eq!(answer.meta.cell_type, CELL_TYPE_ID);
        assert_eq!(answer.meta.query_digest.len(), 64);
        assert_eq!(answer.meta.producer_instance, "instance.retrieval.0");
        let loaded = cell
            .load_admitted(&request, &answer.answer_id)
            .await
            .unwrap()
            .unwrap();
        assert_eq!(loaded, answer);
    }

    #[tokio::test]
    async fn same_inputs_yield_same_text_and_evidence_set() {
        let (mut cell, request) = setup();
        let first = cell
            .answer(
                &request,
                &identity(),
                "What observations were recorded for trial T24?",
                100,
            )
            .await
            .unwrap();
        let second = cell
            .answer(
                &request,
                &identity(),
                "What observations were recorded for trial T24?",
                200,
            )
            .await
            .unwrap();
        assert_ne!(first.answer_id, second.answer_id);
        assert_eq!(first.answer, second.answer);
        let public_ids = |answer: &CompositionAnswer| {
            answer
                .evidence
                .iter()
                .map(|item| {
                    (
                        item.kind.clone(),
                        item.public_id.clone(),
                        item.response_digest.clone(),
                    )
                })
                .collect::<Vec<_>>()
        };
        assert_eq!(public_ids(&first), public_ids(&second));
        assert_eq!(first.meta.query_digest, second.meta.query_digest);
    }

    #[tokio::test]
    async fn unknown_trial_is_zero_answer_with_provenance() {
        let (_, request) = setup();
        // Absence emulated with trial: None (the adapter's 404 mapping).
        let capability = CapabilityId::parse(CAPABILITY_ID).unwrap();
        let shard = bij_kernel::ShardId::parse("shard.00").unwrap();
        let activation = Activation {
            cell_type_id: CellTypeId::parse(CELL_TYPE_ID).unwrap(),
            instance_id: InstanceId::parse("instance.retrieval.0").unwrap(),
            shard_id: shard.clone(),
            owned_capabilities: BTreeSet::from([capability.clone()]),
            tenant_home: BTreeMap::from([(TenantId::parse("tenant.00").unwrap(), shard)]),
            writer: true,
            epoch: 1,
            lease_expires_at: u64::MAX / 2,
            autonomy_deadline: u64::MAX / 2,
            control_plane_reachable: true,
            authority_ambiguous: false,
        };
        let evidence = Arc::new(CombinedEvidence {
            trial: FakeTrial {
                trial: None,
                studies: Vec::new(),
                studies_provenance: provenance("studies", "digest-empty", 0),
            },
            phenotype: FakePhenotype {
                units: Vec::new(),
                units_provenance: provenance("units", "digest-empty", 0),
                observations: BTreeMap::new(),
                fail_units: false,
            },
            ontology: FakeOntology {
                variables: BTreeMap::new(),
            },
        });
        let mut cell = CompositionCell::new(activation, MemoryStore::default(), evidence);
        let answer = cell
            .answer(
                &request,
                &identity(),
                "What observations were recorded for trial NOPE?",
                100,
            )
            .await
            .unwrap();
        assert_eq!(
            answer.answer,
            "no trial with code NOPE found in this tenant."
        );
        assert!(answer.evidence.is_empty());
        assert_eq!(answer.meta.schema_version, COMPOSITION_SCHEMA);
        assert_eq!(answer.meta.query_digest.len(), 64);
    }

    #[tokio::test]
    async fn missing_variable_fails_the_whole_answer() {
        let (template, request) = setup();
        let _ = template;
        let capability = CapabilityId::parse(CAPABILITY_ID).unwrap();
        let shard = bij_kernel::ShardId::parse("shard.00").unwrap();
        let tenant = TenantId::parse("tenant.00").unwrap();
        let activation = Activation {
            cell_type_id: CellTypeId::parse(CELL_TYPE_ID).unwrap(),
            instance_id: InstanceId::parse("instance.retrieval.0").unwrap(),
            shard_id: shard.clone(),
            owned_capabilities: BTreeSet::from([capability.clone()]),
            tenant_home: BTreeMap::from([(tenant, shard)]),
            writer: true,
            epoch: 1,
            lease_expires_at: u64::MAX / 2,
            autonomy_deadline: u64::MAX / 2,
            control_plane_reachable: true,
            authority_ambiguous: false,
        };
        // Reuse the full fixture builders except a restricted ontology map.
        let (mut full, _) = setup();
        let _ = &mut full;
        let evidence = Arc::new(CombinedEvidence {
            trial: FakeTrial {
                trial: Some(trial_record()),
                studies: vec![StudyRecord {
                    public_id: "study-1".into(),
                    code: "S-A".into(),
                    name: "Study A".into(),
                }],
                studies_provenance: provenance("studies", "digest-studies", 1),
            },
            phenotype: FakePhenotype {
                units: vec![UnitRecord {
                    public_id: "unit-1".into(),
                    code: "PLOT-1".into(),
                    name: "Plot 1".into(),
                    study_ref: Some("study-1".into()),
                    germplasm_ref: None,
                }],
                units_provenance: provenance("units", "digest-units", 1),
                observations: BTreeMap::from([(
                    "PLOT-1".to_owned(),
                    (
                        vec![ObservationRecord {
                            public_id: "obs-1".into(),
                            code: "OBS-1".into(),
                            value: "12.5".into(),
                            observed_at: None,
                            variable_ref: "var-gone".into(),
                        }],
                        provenance("obs", "digest-obs", 1),
                    ),
                )]),
                fail_units: false,
            },
            ontology: FakeOntology {
                variables: BTreeMap::new(),
            },
        });
        let mut cell = CompositionCell::new(activation, MemoryStore::default(), evidence);
        let err = cell
            .answer(
                &request,
                &identity(),
                "What observations were recorded for trial T24?",
                100,
            )
            .await
            .unwrap_err();
        assert_eq!(err, Denial::Storage);
    }

    #[tokio::test]
    async fn cross_tenant_answer_denied() {
        let (mut cell, mut request) = setup();
        request.tenant_id = TenantId::parse("tenant.99").unwrap();
        let err = cell
            .answer(
                &request,
                &identity(),
                "What observations were recorded for trial T24?",
                1,
            )
            .await
            .unwrap_err();
        assert_eq!(err, Denial::TenantScope);
    }

    #[tokio::test]
    async fn truncated_unit_registry_is_stated_not_hidden() {
        let (template, request) = setup();
        let _ = template;
        let capability = CapabilityId::parse(CAPABILITY_ID).unwrap();
        let shard = bij_kernel::ShardId::parse("shard.00").unwrap();
        let tenant = TenantId::parse("tenant.00").unwrap();
        let activation = Activation {
            cell_type_id: CellTypeId::parse(CELL_TYPE_ID).unwrap(),
            instance_id: InstanceId::parse("instance.retrieval.0").unwrap(),
            shard_id: shard.clone(),
            owned_capabilities: BTreeSet::from([capability.clone()]),
            tenant_home: BTreeMap::from([(tenant, shard)]),
            writer: true,
            epoch: 1,
            lease_expires_at: u64::MAX / 2,
            autonomy_deadline: u64::MAX / 2,
            control_plane_reachable: true,
            authority_ambiguous: false,
        };
        let evidence = Arc::new(CombinedEvidence {
            trial: FakeTrial {
                trial: Some(trial_record()),
                studies: vec![StudyRecord {
                    public_id: "study-1".into(),
                    code: "S-A".into(),
                    name: "Study A".into(),
                }],
                studies_provenance: provenance("studies", "digest-studies", 1),
            },
            phenotype: FakePhenotype {
                // Page holds none of the study's units, but the registry
                // total says more exist beyond the bound.
                units: vec![UnitRecord {
                    public_id: "unit-x".into(),
                    code: "PLOT-X".into(),
                    name: "Foreign plot".into(),
                    study_ref: Some("study-other".into()),
                    germplasm_ref: None,
                }],
                units_provenance: provenance("units", "digest-units", 63),
                observations: BTreeMap::new(),
                fail_units: false,
            },
            ontology: FakeOntology {
                variables: BTreeMap::new(),
            },
        });
        let mut cell = CompositionCell::new(activation, MemoryStore::default(), evidence);
        let answer = cell
            .answer(
                &request,
                &identity(),
                "What observations were recorded for trial T24?",
                100,
            )
            .await
            .unwrap();
        assert!(
            answer
                .answer
                .contains("no observations in the composed unit page")
        );
        assert!(
            answer
                .answer
                .contains("Unit registry exceeds the single-page composition bound")
        );
        // The study actually read is still cited.
        assert_eq!(answer.evidence.len(), 2);
        assert_eq!(answer.evidence[1].kind, "study");
    }
}
