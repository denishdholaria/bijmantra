//! Selection-evidence composition over frozen contracts (`reevu-answer-3`).
//!
//! ## Purpose
//! Answer one deterministic question shape — "What evidence bears on
//! selection verdict X?" — by composing the verdict, its subject (cross or
//! accession), its trial context, and the phenotype observations plus
//! ontology variables in that scope. Every composed fact carries an evidence
//! item with its source cell type, endpoint, schema, and response digest.
//!
//! ## Ownership
//! Retrieval owns the derived answer and its evidence pack (saved in its own
//! memory store, like the other shapes). It owns no verdict, cross,
//! accession, trial, observation, or variable record: upstream rows are never
//! duplicated as authority, only cited with provenance. The seedlot path
//! (`lib.rs`) and the trial-observation path (`composition.rs`) are untouched.
//!
//! ## Non-responsibilities
//! No verdict mutation, no recommendations, no scores, no compute or model
//! references of any kind, no cross-cell database access, no joins, no
//! resolution of opaque refs beyond verbatim matching, no new
//! infrastructure. Anything outside the single supported grammar is denied,
//! never guessed.
//!
//! ## Invariants (Option B: honest three-state evidence)
//! - Other cells are reached only through declared contracts with the
//!   caller's verified identity forwarded unchanged (never synthetic).
//! - Cross-cell refs are matched verbatim; existence semantics belong to the
//!   owning cells at write time, reads here are verbatim.
//! - Evidence available: source resolved, content retrieved, digest recorded.
//! - Evidence unavailable: lookup attempted but the target did not resolve;
//!   the opaque citation is preserved and a limitation statement is included.
//!   Lawful ghosts (accepted by the owning contracts) must stay explainable,
//!   so absence is never converted into a false failure. This deliberately
//!   does not inherit the older variable fail-closed rule into this shape.
//! - Evidence not applicable: the reference is absent from the source record;
//!   the category is skipped and the omission explained where appropriate.
//! - Composition is bounded: one page per upstream list (50 rows), sequential
//!   reads, one verdict code per question. Truncation is stated, never hidden.
//! - Transport, authorization, timeout, and shape failures still fail the
//!   whole answer closed — only lawful absence degrades, never infrastructure
//!   failure.
//! - Same question over unchanged upstream data yields the same answer text
//!   and the same evidence set (fresh UUIDv7 ids per answer, digests bind
//!   content, upstream byte order preserved).

use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

use bij_kernel::{Activation, Denial, RequestContext, admit_read};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::composition::{
    ObservationRecord, PageProvenance, StudyRecord, TrialRecord, UnitRecord, VariableRecord,
};
use crate::{AnswerMeta, CELL_TYPE_ID, ForwardedIdentity, MemoryStore, sha256_hex};

/// Versioned answer schema for selection-evidence answers. Additive:
/// `reevu-answer-1` (seedlot) and `reevu-answer-2` (trial observations) are
/// unchanged.
pub const SELECTION_SCHEMA: &str = "reevu-answer-3";

/// Source cell identities, as local strings (never another cell's types).
pub const BREEDING_CELL_TYPE: &str = "cell_type.breeding_record";
pub const GERMPLASM_CELL_TYPE: &str = "cell_type.germplasm_passport";
pub const SELECTION_TRIAL_CELL_TYPE: &str = "cell_type.trial_study";
pub const SELECTION_PHENOTYPE_CELL_TYPE: &str = "cell_type.phenotype_observation";
pub const SELECTION_ONTOLOGY_CELL_TYPE: &str = "cell_type.ontology_vocabulary";

/// Source contract schemas cited on evidence items.
pub const BREEDING_SOURCE_SCHEMA: &str = "breeding-record-1";
pub const GERMPLASM_SOURCE_SCHEMA: &str = "germplasm-accession-1";
pub const SELECTION_TRIAL_SOURCE_SCHEMA: &str = "trial-study-1";
pub const SELECTION_PHENOTYPE_SOURCE_SCHEMA: &str = "phenotype-observation-1";
pub const SELECTION_ONTOLOGY_SOURCE_SCHEMA: &str = "ontology-vocabulary-1";

/// Evidence kinds carried in `SelectionEvidenceItem.kind` that are new to
/// this shape. Trial, study, observation, and variable kinds are reused
/// verbatim from `composition.rs`.
pub const EVIDENCE_KIND_VERDICT: &str = "verdict";
pub const EVIDENCE_KIND_CROSS: &str = "cross";
pub const EVIDENCE_KIND_ACCESSION: &str = "accession";

/// Composition fan-out bound: one page per upstream list, sequential reads.
pub const SELECTION_PAGE_SIZE: u64 = 50;

/// Upstream record shapes, verbatim from the frozen contracts. Only the
/// fields the composition reads are carried; everything else stays upstream.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VerdictRecord {
    pub public_id: String,
    pub code: String,
    pub name: String,
    pub subject_ref: String,
    pub decision: String,
    pub trial_ref: Option<String>,
    pub notes: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CrossRecord {
    pub public_id: String,
    pub code: String,
    pub name: String,
    pub project_ref: String,
    pub female_parent: String,
    pub male_parent: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AccessionRecord {
    pub public_id: String,
    pub code: String,
    pub name: Option<String>,
    pub genus: String,
    pub species: String,
}

/// Declared read contracts, one per source cell. Absence (`Ok(None)`) is a
/// lawful outcome for every probe — the composing cell turns it into an
/// opaque citation with a limitation statement, never an error. Adapters
/// speak the frozen OpenAPI contracts over HTTP; tests substitute fakes.
pub trait VerdictReads: Send + Sync {
    /// Exact verdict lookup by curator code. `Ok(None)` is an absent verdict
    /// (upstream 404) — a zero-answer, not an error.
    fn get_verdict_by_code(
        &self,
        identity: &ForwardedIdentity,
        code: &str,
    ) -> impl std::future::Future<Output = Result<Option<(VerdictRecord, PageProvenance)>, Denial>> + Send;
}

pub trait CrossReads: Send + Sync {
    /// Cross by public id. `Ok(None)` means "not a cross" — the probe
    /// cascade continues with accessions.
    fn get_cross(
        &self,
        identity: &ForwardedIdentity,
        public_id: &str,
    ) -> impl std::future::Future<Output = Result<Option<(CrossRecord, PageProvenance)>, Denial>> + Send;
}

pub trait AccessionReads: Send + Sync {
    /// Accession by public id. `Ok(None)` means "not an accession either" —
    /// the subject stays an opaque citation.
    fn get_accession(
        &self,
        identity: &ForwardedIdentity,
        public_id: &str,
    ) -> impl std::future::Future<Output = Result<Option<(AccessionRecord, PageProvenance)>, Denial>>
    + Send;
}

pub trait SelectionTrialReads: Send + Sync {
    /// Trial by public id. `Ok(None)` degrades the trial context to an
    /// opaque citation and skips the study sub-chain.
    fn get_trial(
        &self,
        identity: &ForwardedIdentity,
        public_id: &str,
    ) -> impl std::future::Future<Output = Result<Option<(TrialRecord, PageProvenance)>, Denial>> + Send;

    /// Studies of one trial (exact `trialCode` filter, first page).
    fn list_studies(
        &self,
        identity: &ForwardedIdentity,
        trial_code: &str,
    ) -> impl std::future::Future<Output = Result<(Vec<StudyRecord>, PageProvenance), Denial>> + Send;
}

pub trait SelectionPhenotypeReads: Send + Sync {
    /// First unit page (no study/germplasm filter exists on the contract;
    /// the cell matches refs verbatim client-side within this bound).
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

pub trait SelectionOntologyReads: Send + Sync {
    /// One variable by public id. `Ok(None)` degrades to an opaque citation
    /// with a limitation statement (Option B) — it never fails the answer,
    /// because variable refs are lawfully opaque in the citing contract.
    fn get_variable_opt(
        &self,
        identity: &ForwardedIdentity,
        public_id: &str,
    ) -> impl std::future::Future<Output = Result<Option<(VariableRecord, PageProvenance)>, Denial>> + Send;
}

/// Aggregate selection-evidence door. The live struct fans out to the
/// per-cell adapters; the cell below only sees this one boundary.
pub trait SelectionEvidence: Send + Sync {
    fn get_verdict_by_code(
        &self,
        identity: &ForwardedIdentity,
        code: &str,
    ) -> impl std::future::Future<Output = Result<Option<(VerdictRecord, PageProvenance)>, Denial>> + Send;
    fn get_cross(
        &self,
        identity: &ForwardedIdentity,
        public_id: &str,
    ) -> impl std::future::Future<Output = Result<Option<(CrossRecord, PageProvenance)>, Denial>> + Send;
    fn get_accession(
        &self,
        identity: &ForwardedIdentity,
        public_id: &str,
    ) -> impl std::future::Future<Output = Result<Option<(AccessionRecord, PageProvenance)>, Denial>>
    + Send;
    fn get_trial(
        &self,
        identity: &ForwardedIdentity,
        public_id: &str,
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
    fn get_variable_opt(
        &self,
        identity: &ForwardedIdentity,
        public_id: &str,
    ) -> impl std::future::Future<Output = Result<Option<(VariableRecord, PageProvenance)>, Denial>> + Send;
}

/// Live wiring of the per-cell adapters behind the aggregate door.
pub struct CombinedSelectionEvidence<V, C, A, T, P, O> {
    pub verdicts: V,
    pub crosses: C,
    pub accessions: A,
    pub trials: T,
    pub phenotype: P,
    pub ontology: O,
}

impl<
    V: VerdictReads,
    C: CrossReads,
    A: AccessionReads,
    T: SelectionTrialReads,
    P: SelectionPhenotypeReads,
    O: SelectionOntologyReads,
> SelectionEvidence for CombinedSelectionEvidence<V, C, A, T, P, O>
{
    async fn get_verdict_by_code(
        &self,
        identity: &ForwardedIdentity,
        code: &str,
    ) -> Result<Option<(VerdictRecord, PageProvenance)>, Denial> {
        self.verdicts.get_verdict_by_code(identity, code).await
    }

    async fn get_cross(
        &self,
        identity: &ForwardedIdentity,
        public_id: &str,
    ) -> Result<Option<(CrossRecord, PageProvenance)>, Denial> {
        self.crosses.get_cross(identity, public_id).await
    }

    async fn get_accession(
        &self,
        identity: &ForwardedIdentity,
        public_id: &str,
    ) -> Result<Option<(AccessionRecord, PageProvenance)>, Denial> {
        self.accessions.get_accession(identity, public_id).await
    }

    async fn get_trial(
        &self,
        identity: &ForwardedIdentity,
        public_id: &str,
    ) -> Result<Option<(TrialRecord, PageProvenance)>, Denial> {
        self.trials.get_trial(identity, public_id).await
    }

    async fn list_studies(
        &self,
        identity: &ForwardedIdentity,
        trial_code: &str,
    ) -> Result<(Vec<StudyRecord>, PageProvenance), Denial> {
        self.trials.list_studies(identity, trial_code).await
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

    async fn get_variable_opt(
        &self,
        identity: &ForwardedIdentity,
        public_id: &str,
    ) -> Result<Option<(VariableRecord, PageProvenance)>, Denial> {
        self.ontology.get_variable_opt(identity, public_id).await
    }
}

/// One selection-evidence item: a real upstream record (or an opaque citation
/// of an unresolvable one) plus where it came from and how the response
/// looked. Kind-specific facts ride optional fields so the JSON shape stays
/// one honest object per kind.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SelectionEvidenceItem {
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
    /// True when the reference was looked up but did not resolve: the item
    /// cites the opaque reference and the answer carries a limitation
    /// statement instead of the record's facts.
    pub unresolved: bool,
    /// Verdict decision (e.g. `advance`), on verdict items.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub decision: Option<String>,
    /// Verdict subject ref, on verdict items (verbatim, always present even
    /// when the subject itself did not resolve).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub subject_ref: Option<String>,
    /// Verdict trial ref, on verdict items (verbatim when present).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub trial_ref: Option<String>,
    /// Breeder notes, verbatim human rationale, on verdict items.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub notes: Option<String>,
    /// Owning project ref, on cross items.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub project_ref: Option<String>,
    /// Parent refs, on cross items (verbatim, even when unresolvable).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub female_parent: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub male_parent: Option<String>,
    /// Taxonomy, on accession items.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub genus: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub species: Option<String>,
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
    /// Variable ref, on observation items (verbatim even when unresolvable).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub variable_ref: Option<String>,
    /// Resolved variable context, on observation items (absent when the
    /// variable did not resolve — see `unresolved_variables` handling).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub variable_code: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub variable_name: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub variable_status: Option<String>,
}

/// A derived selection-evidence answer. Retrieval-owned: its own id, text,
/// digest, and evidence pack. Upstream records stay owned upstream.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SelectionAnswer {
    pub answer_id: String,
    pub question: String,
    pub answer: String,
    pub verdict_code: String,
    pub evidence: Vec<SelectionEvidenceItem>,
    pub meta: AnswerMeta,
}

impl MemoryStore {
    /// Save a retrieval-owned selection-evidence answer. Upstream operational
    /// rows are never stored here — only this derivation and its pack.
    pub fn save_selection_answer(&mut self, answer: &SelectionAnswer) {
        self.selection_answers
            .insert(answer.answer_id.clone(), answer.clone());
    }

    pub fn load_selection_answer(&self, answer_id: &str) -> Option<SelectionAnswer> {
        self.selection_answers.get(answer_id).cloned()
    }
}

pub struct SelectionCell<E: SelectionEvidence> {
    activation: Activation,
    store: MemoryStore,
    evidence: Arc<E>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ParsedSelection {
    pub verdict_code: String,
}

/// One composed observation with the provenance of the page it came from.
struct SelectedObservation {
    unit_public_id: String,
    unit_code: String,
    observation: ObservationRecord,
    provenance: PageProvenance,
}

impl<E: SelectionEvidence> SelectionCell<E> {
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

    /// Answer one selection-evidence question. Evidence available is cited
    /// with digests; evidence unavailable degrades to an opaque citation with
    /// a limitation statement; evidence not applicable (absent optional refs)
    /// is skipped with the omission stated. Only transport, authorization,
    /// timeout, and shape failures fail the answer closed.
    pub async fn answer(
        &mut self,
        request: &RequestContext,
        identity: &ForwardedIdentity,
        question: &str,
        now_secs: u64,
    ) -> Result<SelectionAnswer, Denial> {
        admit_read(&self.activation, request)?;
        let parsed = parse_selection_question(question)?;
        let verdict_code = parsed.verdict_code.clone();
        let base_digest_parts = vec![
            question.to_owned(),
            request.tenant_id.to_string(),
            request.actor_id.to_string(),
            verdict_code.clone(),
        ];

        // 1. Verdict by exact code. Absence is a zero-answer, not an error.
        let (verdict, verdict_provenance) = match self
            .evidence
            .get_verdict_by_code(identity, &verdict_code)
            .await?
        {
            Some(found) => found,
            None => {
                return self.save_and_return(
                    question,
                    verdict_code.clone(),
                    format!("no selection verdict with code {verdict_code} found in this tenant."),
                    Vec::new(),
                    [base_digest_parts, vec!["absent".to_owned()]].concat(),
                    now_secs,
                );
            }
        };

        let mut evidence = vec![SelectionEvidenceItem {
            evidence_id: Uuid::now_v7().to_string(),
            kind: EVIDENCE_KIND_VERDICT.to_owned(),
            public_id: verdict.public_id.clone(),
            code: verdict.code.clone(),
            name: Some(verdict.name.clone()),
            source_cell_type: BREEDING_CELL_TYPE.to_owned(),
            source_endpoint: verdict_provenance.endpoint.clone(),
            source_schema: BREEDING_SOURCE_SCHEMA.to_owned(),
            response_digest: verdict_provenance.body_digest.clone(),
            unresolved: false,
            decision: Some(verdict.decision.clone()),
            subject_ref: Some(verdict.subject_ref.clone()),
            trial_ref: verdict.trial_ref.clone(),
            notes: verdict.notes.clone(),
            project_ref: None,
            female_parent: None,
            male_parent: None,
            genus: None,
            species: None,
            trial_code: None,
            unit_code: None,
            value: None,
            observed_at: None,
            variable_ref: None,
            variable_code: None,
            variable_name: None,
            variable_status: None,
        }];
        let mut digests = vec![verdict_provenance.body_digest.clone()];
        let mut limitations: Vec<String> = Vec::new();

        // 2. Subject probe cascade: cross, else accession, else opaque.
        //    Each probe is a declared-contract read; 404 discriminates kind.
        let mut subject_accession: Option<AccessionRef> = None;
        if let Some((cross, provenance)) = self
            .evidence
            .get_cross(identity, &verdict.subject_ref)
            .await?
        {
            digests.push(provenance.body_digest.clone());
            evidence.push(selection_item(
                EVIDENCE_KIND_CROSS,
                &cross.public_id,
                &cross.code,
                Some(cross.name.clone()),
                BREEDING_CELL_TYPE,
                &provenance,
                BREEDING_SOURCE_SCHEMA,
                |item| {
                    item.project_ref = Some(cross.project_ref.clone());
                    item.female_parent = Some(cross.female_parent.clone());
                    item.male_parent = Some(cross.male_parent.clone());
                },
            ));
            // Parent passport enrichment: 404-tolerant by design, because
            // parents are lawfully opaque in the citing contract.
            for (role, parent) in [
                ("female", cross.female_parent.clone()),
                ("male", cross.male_parent.clone()),
            ] {
                match self.evidence.get_accession(identity, &parent).await? {
                    Some((accession, parent_provenance)) => {
                        digests.push(parent_provenance.body_digest.clone());
                        evidence.push(accession_item(&accession, &parent_provenance));
                    }
                    None => limitations.push(format!(
                        "{role} parent {parent} did not resolve to a known accession; cited opaque."
                    )),
                }
            }
        } else if let Some((accession, provenance)) = self
            .evidence
            .get_accession(identity, &verdict.subject_ref)
            .await?
        {
            digests.push(provenance.body_digest.clone());
            evidence.push(accession_item(&accession, &provenance));
            subject_accession = Some(AccessionRef {
                public_id: accession.public_id.clone(),
            });
        } else {
            limitations.push(format!(
                "subject {} did not resolve to a known cross or accession; cited opaque.",
                verdict.subject_ref
            ));
        }

        // 3. Trial context: absent ref means not applicable (stated, skipped);
        //    present-but-unresolvable degrades to opaque citation.
        let mut trial_for_studies: Option<(String, String)> = None;
        match verdict.trial_ref.clone() {
            None => limitations.push(
                "no trial context was recorded on this verdict; trial and observation sections skipped."
                    .to_owned(),
            ),
            Some(trial_ref) => match self.evidence.get_trial(identity, &trial_ref).await? {
                Some((trial, provenance)) => {
                    digests.push(provenance.body_digest.clone());
                    evidence.push(selection_item(
                        crate::composition::EVIDENCE_KIND_TRIAL,
                        &trial.public_id,
                        &trial.code,
                        Some(trial.name.clone()),
                        SELECTION_TRIAL_CELL_TYPE,
                        &provenance,
                        SELECTION_TRIAL_SOURCE_SCHEMA,
                        |_| {},
                    ));
                    trial_for_studies = Some((trial.public_id.clone(), trial.code.clone()));
                }
                None => limitations.push(format!(
                    "trial reference {trial_ref} did not resolve to a known trial; cited opaque, trial and observation sections skipped."
                )),
            },
        }

        // 4. Trial → studies → units → observations → variables, reusing the
        //    proven bounded sub-chain pattern (one page each, sequential).
        let mut observations: Vec<SelectedObservation> = Vec::new();
        let mut observations_truncated = false;
        let mut units_truncated = false;
        let mut units_total = 0u64;
        let mut studies_truncated = false;
        let mut studies_total = 0u64;
        if let Some((_, trial_code)) = trial_for_studies.clone() {
            let (studies, studies_provenance) =
                self.evidence.list_studies(identity, &trial_code).await?;
            digests.push(studies_provenance.body_digest.clone());
            studies_truncated = studies_provenance.total > studies.len() as u64;
            studies_total = studies_provenance.total;
            for study in &studies {
                let mut item = selection_item(
                    crate::composition::EVIDENCE_KIND_STUDY,
                    &study.public_id,
                    &study.code,
                    Some(study.name.clone()),
                    SELECTION_TRIAL_CELL_TYPE,
                    &studies_provenance,
                    SELECTION_TRIAL_SOURCE_SCHEMA,
                    |_| {},
                );
                item.trial_code = Some(trial_code.clone());
                evidence.push(item);
            }
            let study_ids: BTreeSet<&str> = studies
                .iter()
                .map(|study| study.public_id.as_str())
                .collect();
            let (units, units_provenance) = self.evidence.list_units(identity).await?;
            digests.push(units_provenance.body_digest.clone());
            units_truncated = units_provenance.total > units.len() as u64;
            units_total = units_provenance.total;
            // Match study scope, plus subject-accession scope when the subject
            // resolved as an accession — same page, no extra reads.
            let matched: Vec<&UnitRecord> = units
                .iter()
                .filter(|unit| {
                    unit.study_ref
                        .as_deref()
                        .is_some_and(|reference| study_ids.contains(reference))
                        || subject_accession.as_ref().is_some_and(|accession| {
                            unit.germplasm_ref.as_deref() == Some(accession.public_id.as_str())
                        })
                })
                .collect();
            for unit in matched {
                let (page, provenance) = self
                    .evidence
                    .list_observations(identity, &unit.code)
                    .await?;
                observations_truncated =
                    observations_truncated || provenance.total > page.len() as u64;
                digests.push(provenance.body_digest.clone());
                for observation in page {
                    observations.push(SelectedObservation {
                        unit_public_id: unit.public_id.clone(),
                        unit_code: unit.code.clone(),
                        observation,
                        provenance: provenance.clone(),
                    });
                }
            }
        }

        // 5. Variable context per distinct ref, first-seen order. Unresolvable
        //    variables degrade to opaque citation (Option B), with a
        //    limitation statement — never a failure, because variable refs
        //    are lawfully opaque in the citing contract.
        let mut variables: BTreeMap<&str, Option<(VariableRecord, PageProvenance)>> =
            BTreeMap::new();
        for composed in &observations {
            let reference = composed.observation.variable_ref.as_str();
            if !variables.contains_key(reference) {
                match self.evidence.get_variable_opt(identity, reference).await? {
                    Some(found) => {
                        digests.push(found.1.body_digest.clone());
                        variables.insert(reference, Some(found));
                    }
                    None => {
                        limitations.push(format!(
                            "variable {reference} did not resolve; observation values citing it are shown without variable context."
                        ));
                        variables.insert(reference, None);
                    }
                }
            }
        }
        for composed in &observations {
            let resolved = &variables[composed.observation.variable_ref.as_str()];
            let mut item = selection_item(
                crate::composition::EVIDENCE_KIND_OBSERVATION,
                &composed.observation.public_id,
                &composed.observation.code,
                None,
                SELECTION_PHENOTYPE_CELL_TYPE,
                &composed.provenance,
                SELECTION_PHENOTYPE_SOURCE_SCHEMA,
                |_| {},
            );
            item.unit_code = Some(composed.unit_code.clone());
            item.value = Some(composed.observation.value.clone());
            item.observed_at = composed.observation.observed_at.clone();
            item.variable_ref = Some(composed.observation.variable_ref.clone());
            if let Some((variable, _)) = resolved {
                item.variable_code = Some(variable.code.clone());
                item.variable_name = Some(variable.name.clone());
                item.variable_status = Some(variable.status.clone());
            }
            evidence.push(item);
        }
        for (variable, provenance) in variables.values().flatten() {
            let mut item = selection_item(
                crate::composition::EVIDENCE_KIND_VARIABLE,
                &variable.public_id,
                &variable.code,
                Some(variable.name.clone()),
                SELECTION_ONTOLOGY_CELL_TYPE,
                provenance,
                SELECTION_ONTOLOGY_SOURCE_SCHEMA,
                |_| {},
            );
            item.variable_status = Some(variable.status.clone());
            evidence.push(item);
        }

        let study_count = evidence
            .iter()
            .filter(|item| item.kind == crate::composition::EVIDENCE_KIND_STUDY)
            .count();
        let unit_count = observations
            .iter()
            .map(|composed| composed.unit_public_id.as_str())
            .collect::<BTreeSet<_>>()
            .len();
        let mut text = format!(
            "selection verdict {} ({}) on subject {}: {} with {} across {}.",
            verdict.code,
            verdict.decision,
            short_ref(&verdict.subject_ref),
            plural(study_count, "study", "studies"),
            plural(observations.len(), "observation", "observations"),
            plural(unit_count, "unit", "units"),
        );
        push_selection_bound_notes(
            &mut text,
            studies_truncated,
            units_truncated,
            observations_truncated,
            studies_total,
            units_total,
        );
        for limitation in &limitations {
            text.push(' ');
            text.push_str(limitation);
        }
        self.save_and_return(
            question,
            verdict.code.clone(),
            text,
            evidence,
            [base_digest_parts, digests].concat(),
            now_secs,
        )
    }

    fn save_and_return(
        &mut self,
        question: &str,
        verdict_code: String,
        text: String,
        evidence: Vec<SelectionEvidenceItem>,
        digest_parts: Vec<String>,
        now_secs: u64,
    ) -> Result<SelectionAnswer, Denial> {
        let answer = SelectionAnswer {
            answer_id: Uuid::now_v7().to_string(),
            question: question.to_owned(),
            answer: text,
            verdict_code,
            evidence,
            meta: AnswerMeta {
                cell_type: CELL_TYPE_ID.to_owned(),
                schema_version: SELECTION_SCHEMA.to_owned(),
                query_digest: sha256_hex(&digest_parts.join("|")),
                produced_at_secs: now_secs,
                producer_instance: self.activation.instance_id.to_string(),
            },
        };
        self.store.save_selection_answer(&answer);
        Ok(answer)
    }

    /// Tenant-scoped selection-evidence retrieval through the kernel gate.
    pub async fn load_admitted(
        &self,
        request: &RequestContext,
        answer_id: &str,
    ) -> Result<Option<SelectionAnswer>, Denial> {
        admit_read(&self.activation, request)?;
        Ok(self.store.load_selection_answer(answer_id))
    }
}

/// Subject resolved as an accession: its units match by germplasm ref.
struct AccessionRef {
    public_id: String,
}

#[allow(clippy::too_many_arguments)]
fn selection_item(
    kind: &str,
    public_id: &str,
    code: &str,
    name: Option<String>,
    source_cell_type: &str,
    provenance: &PageProvenance,
    source_schema: &str,
    fill: impl FnOnce(&mut SelectionEvidenceItem),
) -> SelectionEvidenceItem {
    let mut item = SelectionEvidenceItem {
        evidence_id: Uuid::now_v7().to_string(),
        kind: kind.to_owned(),
        public_id: public_id.to_owned(),
        code: code.to_owned(),
        name,
        source_cell_type: source_cell_type.to_owned(),
        source_endpoint: provenance.endpoint.clone(),
        source_schema: source_schema.to_owned(),
        response_digest: provenance.body_digest.clone(),
        unresolved: false,
        decision: None,
        subject_ref: None,
        trial_ref: None,
        notes: None,
        project_ref: None,
        female_parent: None,
        male_parent: None,
        genus: None,
        species: None,
        trial_code: None,
        unit_code: None,
        value: None,
        observed_at: None,
        variable_ref: None,
        variable_code: None,
        variable_name: None,
        variable_status: None,
    };
    fill(&mut item);
    item
}

fn accession_item(
    accession: &AccessionRecord,
    provenance: &PageProvenance,
) -> SelectionEvidenceItem {
    selection_item(
        EVIDENCE_KIND_ACCESSION,
        &accession.public_id,
        &accession.code,
        accession.name.clone(),
        GERMPLASM_CELL_TYPE,
        provenance,
        GERMPLASM_SOURCE_SCHEMA,
        |item| {
            item.genus = Some(accession.genus.clone());
            item.species = Some(accession.species.clone());
        },
    )
}

/// The one supported selection-evidence grammar. Anything else is denied with
/// `InvalidInput` — the cell never guesses. Matching is case-insensitive on
/// the fixed prefix words, but the verdict code keeps its original bytes:
/// curator codes are case-sensitive.
pub fn parse_selection_question(text: &str) -> Result<ParsedSelection, Denial> {
    let trimmed = text.trim();
    let trimmed = trimmed.strip_suffix('?').unwrap_or(trimmed).trim_end();
    if trimmed.is_empty() {
        return Err(Denial::InvalidInput);
    }
    // Byte offsets into the original: all prefixes are lowercase ASCII, so
    // the lowercased copy shares every boundary with the original.
    let lowered = trimmed.to_lowercase();
    for prefix in [
        "what evidence bears on selection verdict ",
        "show evidence for selection verdict ",
    ] {
        if let Some(rest) = lowered.strip_prefix(prefix) {
            let code_len = rest.trim().len();
            if code_len == 0 {
                return Err(Denial::InvalidInput);
            }
            let original_code = trimmed[trimmed.len() - code_len..].trim();
            if !(1..=128).contains(&original_code.len())
                || !original_code.bytes().all(|byte| {
                    byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_' | b'.' | b':')
                })
            {
                return Err(Denial::InvalidInput);
            }
            return Ok(ParsedSelection {
                verdict_code: original_code.to_owned(),
            });
        }
    }
    Err(Denial::InvalidInput)
}

fn plural(count: usize, singular: &str, plural: &str) -> String {
    if count == 1 {
        format!("1 {singular}")
    } else {
        format!("{count} {plural}")
    }
}

fn short_ref(reference: &str) -> String {
    if reference.len() > 13 {
        format!("{}…", &reference[..8])
    } else {
        reference.to_owned()
    }
}

fn push_selection_bound_notes(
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
            " Unit registry exceeds the single-page composition bound (total {units_total}); only the first {} units were considered.",
            crate::composition::COMPOSITION_PAGE_SIZE
        ));
    }
    if observations_truncated {
        text.push_str(
            " Observation lists truncated to the first page per unit; counts cover the composed page only."
        );
    }
}

/// Bridge the existing trial adapter into the selection door. `list_studies`
/// is shared verbatim with the trial-observation shape (fully-qualified to
/// dodge the identical `TrialReads` signature); `get_trial` reuses the
/// additive by-id probe. No new HTTP code, no behavior change to the old shape.
impl SelectionTrialReads for crate::HttpTrialClient {
    async fn get_trial(
        &self,
        identity: &ForwardedIdentity,
        public_id: &str,
    ) -> Result<Option<(TrialRecord, PageProvenance)>, Denial> {
        self.get_trial_by_id(identity, public_id).await
    }

    async fn list_studies(
        &self,
        identity: &ForwardedIdentity,
        trial_code: &str,
    ) -> Result<(Vec<StudyRecord>, PageProvenance), Denial> {
        <Self as crate::composition::TrialReads>::list_studies(self, identity, trial_code).await
    }
}

/// Bridge the existing phenotype adapter into the selection door. Both list
/// methods are shared verbatim with the trial-observation shape.
impl SelectionPhenotypeReads for crate::HttpPhenotypeClient {
    async fn list_units(
        &self,
        identity: &ForwardedIdentity,
    ) -> Result<(Vec<UnitRecord>, PageProvenance), Denial> {
        <Self as crate::composition::PhenotypeReads>::list_units(self, identity).await
    }

    async fn list_observations(
        &self,
        identity: &ForwardedIdentity,
        unit_code: &str,
    ) -> Result<(Vec<ObservationRecord>, PageProvenance), Denial> {
        <Self as crate::composition::PhenotypeReads>::list_observations(self, identity, unit_code)
            .await
    }
}

/// Bridge the existing ontology adapter into the selection door with Option B
/// semantics: only upstream 404 degrades to absence; every other failure
/// still fails closed. The strict `OntologyReads` path used by the
/// trial-observation shape is untouched.
impl SelectionOntologyReads for crate::HttpOntologyClient {
    async fn get_variable_opt(
        &self,
        identity: &ForwardedIdentity,
        public_id: &str,
    ) -> Result<Option<(VariableRecord, PageProvenance)>, Denial> {
        let (status, text, digest, endpoint) = self.fetch_variable(identity, public_id).await?;
        if status == reqwest::StatusCode::NOT_FOUND {
            return Ok(None);
        }
        if !status.is_success() {
            return Err(crate::ontology_client::map_denial(&text));
        }
        Self::into_record(&text, digest, endpoint).map(Some)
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

    struct FakeVerdicts {
        verdict: Option<(VerdictRecord, PageProvenance)>,
    }

    struct FakeCrosses {
        crosses: BTreeMap<String, (CrossRecord, PageProvenance)>,
    }

    struct FakeAccessions {
        accessions: BTreeMap<String, (AccessionRecord, PageProvenance)>,
    }

    struct FakeTrials {
        trial: Option<(TrialRecord, PageProvenance)>,
        studies: Vec<StudyRecord>,
        studies_provenance: PageProvenance,
    }

    struct FakePhenotype {
        units: Vec<UnitRecord>,
        units_provenance: PageProvenance,
        observations: BTreeMap<String, (Vec<ObservationRecord>, PageProvenance)>,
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

    impl VerdictReads for FakeVerdicts {
        async fn get_verdict_by_code(
            &self,
            _identity: &ForwardedIdentity,
            _code: &str,
        ) -> Result<Option<(VerdictRecord, PageProvenance)>, Denial> {
            Ok(self.verdict.clone())
        }
    }

    impl CrossReads for FakeCrosses {
        async fn get_cross(
            &self,
            _identity: &ForwardedIdentity,
            public_id: &str,
        ) -> Result<Option<(CrossRecord, PageProvenance)>, Denial> {
            Ok(self.crosses.get(public_id).cloned())
        }
    }

    impl AccessionReads for FakeAccessions {
        async fn get_accession(
            &self,
            _identity: &ForwardedIdentity,
            public_id: &str,
        ) -> Result<Option<(AccessionRecord, PageProvenance)>, Denial> {
            Ok(self.accessions.get(public_id).cloned())
        }
    }

    impl SelectionTrialReads for FakeTrials {
        async fn get_trial(
            &self,
            _identity: &ForwardedIdentity,
            _public_id: &str,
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

    impl SelectionPhenotypeReads for FakePhenotype {
        async fn list_units(
            &self,
            _identity: &ForwardedIdentity,
        ) -> Result<(Vec<UnitRecord>, PageProvenance), Denial> {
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
                        provenance("observations?unitCode=none", "empty", 0),
                    )
                }))
        }
    }

    impl SelectionOntologyReads for FakeOntology {
        async fn get_variable_opt(
            &self,
            _identity: &ForwardedIdentity,
            public_id: &str,
        ) -> Result<Option<(VariableRecord, PageProvenance)>, Denial> {
            Ok(self.variables.get(public_id).cloned())
        }
    }

    type FixtureCell = SelectionCell<
        CombinedSelectionEvidence<
            FakeVerdicts,
            FakeCrosses,
            FakeAccessions,
            FakeTrials,
            FakePhenotype,
            FakeOntology,
        >,
    >;

    fn verdict_fixture() -> (VerdictRecord, PageProvenance) {
        (
            VerdictRecord {
                public_id: "verdict-1".into(),
                code: "SEL-1".into(),
                name: "Rabi shortlist".into(),
                subject_ref: "cross-1".into(),
                decision: "advance".into(),
                trial_ref: Some("trial-1".into()),
                notes: Some("Vigorous stand.".into()),
            },
            provenance(
                "/api/v2/breeding/selections/by-code/SEL-1",
                "digest-verdict",
                1,
            ),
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
        let evidence = Arc::new(CombinedSelectionEvidence {
            verdicts: FakeVerdicts {
                verdict: Some(verdict_fixture()),
            },
            crosses: FakeCrosses {
                crosses: BTreeMap::from([(
                    "cross-1".to_owned(),
                    (
                        CrossRecord {
                            public_id: "cross-1".into(),
                            code: "C-1".into(),
                            name: "F x M".into(),
                            project_ref: "project-1".into(),
                            female_parent: "acc-f".into(),
                            male_parent: "acc-m".into(),
                        },
                        provenance("/api/v2/breeding/crosses/cross-1", "digest-cross", 1),
                    ),
                )]),
            },
            accessions: FakeAccessions {
                accessions: BTreeMap::from([
                    (
                        "acc-f".to_owned(),
                        (
                            AccessionRecord {
                                public_id: "acc-f".into(),
                                code: "ACC-F".into(),
                                name: Some("Mother".into()),
                                genus: "Oryza".into(),
                                species: "sativa".into(),
                            },
                            provenance("/api/v2/germplasm/accessions/acc-f", "digest-acc-f", 1),
                        ),
                    ),
                    (
                        "acc-m".to_owned(),
                        (
                            AccessionRecord {
                                public_id: "acc-m".into(),
                                code: "ACC-M".into(),
                                name: None,
                                genus: "Oryza".into(),
                                species: "sativa".into(),
                            },
                            provenance("/api/v2/germplasm/accessions/acc-m", "digest-acc-m", 1),
                        ),
                    ),
                ]),
            },
            trials: FakeTrials {
                trial: Some((
                    TrialRecord {
                        public_id: "trial-1".into(),
                        code: "T24".into(),
                        name: "Drought trial".into(),
                    },
                    provenance("/api/v2/trials/trials/trial-1", "digest-trial", 1),
                )),
                studies: vec![StudyRecord {
                    public_id: "study-1".into(),
                    code: "S-A".into(),
                    name: "Study A".into(),
                }],
                studies_provenance: provenance(
                    "/api/v2/trials/studies?trialCode=T24&page=1&pageSize=50",
                    "digest-studies",
                    1,
                ),
            },
            phenotype: FakePhenotype {
                units: vec![UnitRecord {
                    public_id: "unit-1".into(),
                    code: "PLOT-1".into(),
                    name: "Plot 1".into(),
                    study_ref: Some("study-1".into()),
                    germplasm_ref: None,
                }],
                units_provenance: provenance(
                    "/api/v2/phenotype/units?page=1&pageSize=50",
                    "digest-units",
                    1,
                ),
                observations: BTreeMap::from([(
                    "PLOT-1".to_owned(),
                    (
                        vec![ObservationRecord {
                            public_id: "obs-1".into(),
                            code: "OBS-1".into(),
                            value: "12.5".into(),
                            observed_at: Some("2024-06-15T08:30:00Z".into()),
                            variable_ref: "var-1".into(),
                        }],
                        provenance(
                            "/api/v2/phenotype/observations?unitCode=PLOT-1&page=1&pageSize=50",
                            "digest-obs",
                            1,
                        ),
                    ),
                )]),
            },
            ontology: FakeOntology {
                variables: BTreeMap::from([(
                    "var-1".to_owned(),
                    (
                        VariableRecord {
                            public_id: "var-1".into(),
                            code: "V-HT".into(),
                            name: "Height var".into(),
                            status: "active".into(),
                        },
                        provenance("/api/v2/ontology/variables/var-1", "digest-var", 1),
                    ),
                )]),
            },
        });
        (
            SelectionCell::new(activation, MemoryStore::default(), evidence),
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
    fn selection_grammar_keeps_code_bytes() {
        assert_eq!(
            parse_selection_question("What evidence bears on selection verdict SEL-1?")
                .unwrap()
                .verdict_code,
            "SEL-1"
        );
        assert_eq!(
            parse_selection_question("show evidence for selection verdict RABI-2024")
                .unwrap()
                .verdict_code,
            "RABI-2024"
        );
        // Other shapes stay outside this grammar.
        assert!(parse_selection_question("How many adjustments were recorded for lot L?").is_err());
        assert!(
            parse_selection_question("What observations were recorded for trial T24?").is_err()
        );
        assert!(parse_selection_question("What is the weather?").is_err());
        assert!(parse_selection_question("what evidence bears on selection verdict ").is_err());
        assert!(parse_selection_question("what evidence bears on selection verdict a/b").is_err());
        assert!(parse_selection_question("").is_err());
    }

    #[tokio::test]
    async fn full_pack_composes_with_provenance() {
        let (mut cell, request) = setup();
        let answer = cell
            .answer(
                &request,
                &identity(),
                "What evidence bears on selection verdict SEL-1?",
                100,
            )
            .await
            .unwrap();
        assert_eq!(
            answer.answer,
            "selection verdict SEL-1 (advance) on subject cross-1: 1 study with 1 observation across 1 unit."
        );
        assert_eq!(answer.verdict_code, "SEL-1");
        let kinds: Vec<&str> = answer
            .evidence
            .iter()
            .map(|item| item.kind.as_str())
            .collect();
        assert_eq!(
            kinds,
            vec![
                "verdict",
                "cross",
                "accession",
                "accession",
                "trial",
                "study",
                "observation",
                "variable",
            ]
        );
        // Verdict item carries the decision, subject, trial, and notes verbatim.
        let verdict = &answer.evidence[0];
        assert_eq!(verdict.decision.as_deref(), Some("advance"));
        assert_eq!(verdict.subject_ref.as_deref(), Some("cross-1"));
        assert_eq!(verdict.trial_ref.as_deref(), Some("trial-1"));
        assert_eq!(verdict.notes.as_deref(), Some("Vigorous stand."));
        assert_eq!(verdict.source_cell_type, BREEDING_CELL_TYPE);
        // Cross item carries opaque parents verbatim.
        let cross = &answer.evidence[1];
        assert_eq!(cross.female_parent.as_deref(), Some("acc-f"));
        assert_eq!(cross.male_parent.as_deref(), Some("acc-m"));
        assert_eq!(cross.project_ref.as_deref(), Some("project-1"));
        // Observation item carries value bytes and variable context.
        let observation = &answer.evidence[6];
        assert_eq!(observation.value.as_deref(), Some("12.5"));
        assert_eq!(observation.unit_code.as_deref(), Some("PLOT-1"));
        assert_eq!(observation.variable_ref.as_deref(), Some("var-1"));
        assert_eq!(observation.variable_code.as_deref(), Some("V-HT"));
        assert!(!observation.unresolved);
        // Envelope: versioned schema, digest-bound, retrievable.
        assert_eq!(answer.meta.schema_version, SELECTION_SCHEMA);
        assert_eq!(answer.meta.cell_type, CELL_TYPE_ID);
        assert_eq!(answer.meta.query_digest.len(), 64);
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
                "What evidence bears on selection verdict SEL-1?",
                100,
            )
            .await
            .unwrap();
        let second = cell
            .answer(
                &request,
                &identity(),
                "What evidence bears on selection verdict SEL-1?",
                200,
            )
            .await
            .unwrap();
        assert_ne!(first.answer_id, second.answer_id);
        assert_eq!(first.answer, second.answer);
        let linkage = |answer: &SelectionAnswer| {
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
        assert_eq!(linkage(&first), linkage(&second));
        assert_eq!(first.meta.query_digest, second.meta.query_digest);
    }

    fn empty_setup() -> (FixtureCell, RequestContext) {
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
        // Absence emulated with verdict: None (the adapter's 404 mapping).
        let evidence = Arc::new(CombinedSelectionEvidence {
            verdicts: FakeVerdicts { verdict: None },
            crosses: FakeCrosses {
                crosses: BTreeMap::new(),
            },
            accessions: FakeAccessions {
                accessions: BTreeMap::new(),
            },
            trials: FakeTrials {
                trial: None,
                studies: Vec::new(),
                studies_provenance: provenance("studies", "digest-empty", 0),
            },
            phenotype: FakePhenotype {
                units: Vec::new(),
                units_provenance: provenance("units", "digest-empty", 0),
                observations: BTreeMap::new(),
            },
            ontology: FakeOntology {
                variables: BTreeMap::new(),
            },
        });
        (
            SelectionCell::new(activation, MemoryStore::default(), evidence),
            request,
        )
    }

    #[tokio::test]
    async fn unknown_verdict_is_zero_answer_with_provenance() {
        let (mut cell, request) = empty_setup();
        let answer = cell
            .answer(
                &request,
                &identity(),
                "What evidence bears on selection verdict NOPE?",
                100,
            )
            .await
            .unwrap();
        assert_eq!(
            answer.answer,
            "no selection verdict with code NOPE found in this tenant."
        );
        assert!(answer.evidence.is_empty());
        assert_eq!(answer.meta.schema_version, SELECTION_SCHEMA);
        assert_eq!(answer.meta.query_digest.len(), 64);
    }

    #[tokio::test]
    async fn ghost_subject_and_missing_variable_degrade_with_statements() {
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
        // Ghost subject (neither cross nor accession), no trial context, and
        // a unit page whose observation cites an unresolvable variable.
        let evidence = Arc::new(CombinedSelectionEvidence {
            verdicts: FakeVerdicts {
                verdict: Some((
                    VerdictRecord {
                        public_id: "verdict-g".into(),
                        code: "SEL-G".into(),
                        name: "Ghost verdict".into(),
                        subject_ref: "ghost-1".into(),
                        decision: "hold".into(),
                        trial_ref: None,
                        notes: None,
                    },
                    provenance("verdict", "digest-verdict-g", 1),
                )),
            },
            crosses: FakeCrosses {
                crosses: BTreeMap::new(),
            },
            accessions: FakeAccessions {
                accessions: BTreeMap::new(),
            },
            trials: FakeTrials {
                trial: None,
                studies: Vec::new(),
                studies_provenance: provenance("studies", "digest-empty", 0),
            },
            phenotype: FakePhenotype {
                units: Vec::new(),
                units_provenance: provenance("units", "digest-empty", 0),
                observations: BTreeMap::new(),
                // fail_units does not exist on this fake; units list is empty.
            },
            ontology: FakeOntology {
                variables: BTreeMap::new(),
            },
        });
        let mut cell = SelectionCell::new(activation, MemoryStore::default(), evidence);
        let answer = cell
            .answer(
                &request,
                &identity(),
                "What evidence bears on selection verdict SEL-G?",
                100,
            )
            .await
            .unwrap();
        // Ghost subject cited opaque; absent trial skipped as not-applicable.
        assert!(
            answer
                .answer
                .contains("did not resolve to a known cross or accession")
        );
        assert!(answer.answer.contains("no trial context was recorded"));
        assert_eq!(answer.evidence.len(), 1);
        assert_eq!(answer.evidence[0].kind, "verdict");
        assert_eq!(answer.evidence[0].subject_ref.as_deref(), Some("ghost-1"));
    }

    #[tokio::test]
    async fn unresolvable_variable_degrades_not_fails() {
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
        // Full chain except the variable map is empty: the observation's
        // variable ref cannot resolve (Option B degrade path).
        let evidence = Arc::new(CombinedSelectionEvidence {
            verdicts: FakeVerdicts {
                verdict: Some(verdict_fixture()),
            },
            crosses: FakeCrosses {
                crosses: BTreeMap::from([(
                    "cross-1".to_owned(),
                    (
                        CrossRecord {
                            public_id: "cross-1".into(),
                            code: "C-1".into(),
                            name: "F x M".into(),
                            project_ref: "project-1".into(),
                            female_parent: "acc-f".into(),
                            male_parent: "acc-m".into(),
                        },
                        provenance("cross", "digest-cross", 1),
                    ),
                )]),
            },
            accessions: FakeAccessions {
                accessions: BTreeMap::new(),
            },
            trials: FakeTrials {
                trial: Some((
                    TrialRecord {
                        public_id: "trial-1".into(),
                        code: "T24".into(),
                        name: "Drought trial".into(),
                    },
                    provenance("trial", "digest-trial", 1),
                )),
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
            },
            ontology: FakeOntology {
                variables: BTreeMap::new(),
            },
        });
        let mut cell = SelectionCell::new(activation, MemoryStore::default(), evidence);
        let answer = cell
            .answer(
                &request,
                &identity(),
                "What evidence bears on selection verdict SEL-1?",
                100,
            )
            .await
            .unwrap();
        // The answer succeeds with the observation cited and the variable
        // limitation stated — Option B, not the older fail-closed rule.
        assert!(answer.answer.contains("did not resolve"));
        let observation = answer
            .evidence
            .iter()
            .find(|item| item.kind == "observation")
            .expect("observation cited");
        assert_eq!(observation.variable_ref.as_deref(), Some("var-gone"));
        assert!(observation.variable_code.is_none());
        assert!(!answer.evidence.iter().any(|item| item.kind == "variable"));
    }

    #[tokio::test]
    async fn cross_tenant_answer_denied() {
        let (mut cell, mut request) = setup();
        request.tenant_id = TenantId::parse("tenant.99").unwrap();
        let err = cell
            .answer(
                &request,
                &identity(),
                "What evidence bears on selection verdict SEL-1?",
                1,
            )
            .await
            .unwrap_err();
        assert_eq!(err, Denial::TenantScope);
    }
}
