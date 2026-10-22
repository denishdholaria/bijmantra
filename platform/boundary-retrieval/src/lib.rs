//! L6 HTTP wall for the retrieval cell.
//!
//! ## Purpose
//! Translate REST/JSON into retrieval-cell questions and answers. Identity is
//! verified at this wall (OIDC token, or development headers only under the
//! enabled development profile) and forwarded to the seedlot cell through the
//! same declared contract any client uses. Shared wall utilities
//! (correlation/metrics middleware, denial envelope) come from `bij-gateway`.
//!
//! ## Non-responsibilities
//! No domain write authority, no cross-cell database access, no LLM
//! inference (later slices). Unverifiable identity fails closed.

use std::collections::BTreeSet;
use std::sync::Arc;

use axum::extract::{Path, State};
use axum::http::{HeaderMap, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use axum::{Json, Router};
use bij_cell_retrieval::{
    Answer, CAPABILITY_ID, CELL_TYPE_ID, CompositionAnswer, CompositionCell, CompositionEvidence,
    ForwardedIdentity, MemoryStore, RetrievalCell, RetrievalStore, SeedlotEvidence,
    SelectionAnswer, SelectionCell, SelectionEvidence, parse_composition_question,
    parse_selection_question,
};
use bij_gateway::{
    AuthContext, Metrics, RateLimiter, RequestScope, WallState, bearer, health_json, ready_json,
    wall, with_wall,
};
use bij_kernel::{Activation, CapabilityId, Denial, InstanceId, RequestContext};
use serde::{Deserialize, Serialize};

/// Frozen public route surface of this boundary (OpenAPI drift-tested).
pub const RETRIEVAL_PUBLIC_ROUTES: &[(&str, &str)] = &[
    ("GET", "/health"),
    ("GET", "/ready"),
    ("GET", "/metrics"),
    ("POST", "/api/v2/reevu/answers"),
    ("GET", "/api/v2/reevu/answers/{answerId}"),
];

/// Documented request body limit at this boundary.
pub const RETRIEVAL_MAX_BODY_BYTES: usize = 16 * 1024;

pub struct AppState<
    S: RetrievalStore,
    E: SeedlotEvidence,
    C: CompositionEvidence,
    SE: SelectionEvidence,
> {
    pub cell: tokio::sync::Mutex<RetrievalCell<S, E>>,
    pub composition: tokio::sync::Mutex<CompositionCell<C>>,
    pub selection: tokio::sync::Mutex<SelectionCell<SE>>,
    pub auth: AuthContext,
    pub metrics: Arc<Metrics>,
    pub rate_limiter: Arc<RateLimiter>,
}

/// The permission REEVU answers under. The cell exports the capability; the
/// permission is this boundary's own admission vocabulary.
const REEVU_ASK_PERMISSION: &str = "knowledge.reevu.ask";

/// The read scope this boundary uses. The capability and permission strings are
/// declared once here; request assembly and identity resolution are the shell's.
const READ_SCOPE: RequestScope = RequestScope::new(CAPABILITY_ID, REEVU_ASK_PERMISSION, 1);

/// Short cell name, used to derive the development fixture instance id.
const RETRIEVAL_CELL: &str = "retrieval";

/// The development fixture instance, from the shared identity module.
pub fn dev_instance_id() -> InstanceId {
    bij_gateway::dev::dev_instance_id(RETRIEVAL_CELL)
}

/// Development activation from the shared module: the fixture placement
/// plus any tenants an operator declared in the environment.
pub fn dev_activation() -> Activation {
    bij_gateway::dev::configured_dev_activation(CELL_TYPE_ID, dev_instance_id(), CAPABILITY_ID)
}

/// Lets the shared wall middleware reach this boundary's metrics registry.
impl<
    S: RetrievalStore + Send + Sync + 'static,
    E: SeedlotEvidence + 'static,
    C: CompositionEvidence + 'static,
    SE: SelectionEvidence + 'static,
> WallState for AppState<S, E, C, SE>
{
    fn wall_metrics(&self) -> Arc<Metrics> {
        self.metrics.clone()
    }
}

impl<S: RetrievalStore, E: SeedlotEvidence, C: CompositionEvidence, SE: SelectionEvidence>
    AppState<S, E, C, SE>
{
    pub fn new(
        auth: AuthContext,
        cell: RetrievalCell<S, E>,
        composition: CompositionCell<C>,
        selection: SelectionCell<SE>,
    ) -> Arc<Self> {
        Arc::new(Self {
            cell: tokio::sync::Mutex::new(cell),
            composition: tokio::sync::Mutex::new(composition),
            selection: tokio::sync::Mutex::new(selection),
            auth,
            metrics: Arc::new(Metrics::default()),
            rate_limiter: Arc::new(RateLimiter::default()),
        })
    }
}

impl<
    E: SeedlotEvidence + 'static,
    C: CompositionEvidence + 'static,
    SE: SelectionEvidence + 'static,
> AppState<MemoryStore, E, C, SE>
{
    /// Dev-only: memory stores + the given evidence adapters for tests.
    pub fn dev_with_evidence(
        auth: AuthContext,
        evidence: Arc<E>,
        composition_evidence: Arc<C>,
        selection_evidence: Arc<SE>,
    ) -> Arc<Self> {
        Self::new(
            auth,
            RetrievalCell::new(dev_activation(), MemoryStore::default(), evidence),
            CompositionCell::new(
                dev_activation(),
                MemoryStore::default(),
                composition_evidence,
            ),
            SelectionCell::new(dev_activation(), MemoryStore::default(), selection_evidence),
        )
    }
}

/// One stored answer in any versioned shape. Untagged: the seedlot variant
/// serializes exactly as the frozen `Answer`, the composition variant as
/// `CompositionAnswer` (`reevu-answer-2`), the selection variant as
/// `SelectionAnswer` (`reevu-answer-3`); consumers discriminate on
/// `meta.schemaVersion`.
#[derive(Debug, Clone, Serialize)]
#[serde(untagged)]
pub enum AnswerView {
    Seedlot(Answer),
    Composition(CompositionAnswer),
    Selection(SelectionAnswer),
}

pub fn app<
    S: RetrievalStore + Send + Sync + 'static,
    E: SeedlotEvidence + 'static,
    C: CompositionEvidence + 'static,
    SE: SelectionEvidence + 'static,
>(
    state: Arc<AppState<S, E, C, SE>>,
) -> Router {
    let routes = Router::new()
        .route("/health", get(health))
        .route("/ready", get(ready))
        .route("/metrics", get(metrics))
        .route("/api/v2/reevu/answers", post(create_answer))
        .route("/api/v2/reevu/answers/{answer_id}", get(get_answer));
    with_wall(routes, state.clone(), RETRIEVAL_MAX_BODY_BYTES).with_state(state)
}

async fn health() -> Json<serde_json::Value> {
    health_json(CELL_TYPE_ID, false)
}

async fn ready() -> Json<serde_json::Value> {
    ready_json(CELL_TYPE_ID)
}

async fn metrics<
    S: RetrievalStore + Send + Sync + 'static,
    E: SeedlotEvidence + 'static,
    C: CompositionEvidence + 'static,
    SE: SelectionEvidence + 'static,
>(
    State(state): State<Arc<AppState<S, E, C, SE>>>,
) -> String {
    state.metrics.render()
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct CreateBody {
    question: String,
}

async fn create_answer<
    S: RetrievalStore + Send + Sync + 'static,
    E: SeedlotEvidence + 'static,
    C: CompositionEvidence + 'static,
    SE: SelectionEvidence + 'static,
>(
    State(state): State<Arc<AppState<S, E, C, SE>>>,
    headers: HeaderMap,
    Json(body): Json<CreateBody>,
) -> Result<Json<AnswerView>, GatewayError> {
    let (request, identity) = request_from_headers(&headers, &state.auth).await?;
    let key = format!("{}.{}", request.tenant_id, request.actor_id);
    if !state.rate_limiter.check(&key, bij_gateway::real_now_secs()) {
        return Err(GatewayError::RateLimited);
    }
    // Dispatch on grammar, seedlot first: the seedlot and composition paths
    // are behaviorally unchanged, and anything matching no grammar is
    // denied, never guessed.
    if bij_cell_retrieval::parse_question(&body.question).is_ok() {
        let mut cell = state.cell.lock().await;
        let answer = cell
            .answer(
                &request,
                &identity,
                &body.question,
                bij_gateway::real_now_secs(),
            )
            .await?;
        Ok(Json(AnswerView::Seedlot(answer)))
    } else if parse_composition_question(&body.question).is_ok() {
        let mut composition = state.composition.lock().await;
        let answer = composition
            .answer(
                &request,
                &identity,
                &body.question,
                bij_gateway::real_now_secs(),
            )
            .await?;
        Ok(Json(AnswerView::Composition(answer)))
    } else if parse_selection_question(&body.question).is_ok() {
        let mut selection = state.selection.lock().await;
        let answer = selection
            .answer(
                &request,
                &identity,
                &body.question,
                bij_gateway::real_now_secs(),
            )
            .await?;
        Ok(Json(AnswerView::Selection(answer)))
    } else {
        Err(GatewayError::Denial(Denial::InvalidInput))
    }
}

async fn get_answer<
    S: RetrievalStore + Send + Sync + 'static,
    E: SeedlotEvidence + 'static,
    C: CompositionEvidence + 'static,
    SE: SelectionEvidence + 'static,
>(
    State(state): State<Arc<AppState<S, E, C, SE>>>,
    headers: HeaderMap,
    Path(answer_id): Path<String>,
) -> Result<Json<AnswerView>, GatewayError> {
    let (request, _identity) = request_from_headers(&headers, &state.auth).await?;
    let cell = state.cell.lock().await;
    if let Some(answer) = cell.load_admitted(&request, &answer_id).await? {
        return Ok(Json(AnswerView::Seedlot(answer)));
    }
    drop(cell);
    let composition = state.composition.lock().await;
    if let Some(answer) = composition.load_admitted(&request, &answer_id).await? {
        return Ok(Json(AnswerView::Composition(answer)));
    }
    drop(composition);
    let selection = state.selection.lock().await;
    match selection.load_admitted(&request, &answer_id).await? {
        Some(answer) => Ok(Json(AnswerView::Selection(answer))),
        None => Err(GatewayError::NotFound),
    }
}

async fn request_from_headers(
    headers: &HeaderMap,
    auth: &AuthContext,
) -> Result<(RequestContext, ForwardedIdentity), Denial> {
    // Identity resolution is the shell's; the second element is this cell's
    // own concern, because REEVU re-emits the caller's credentials to the
    // sibling cells it composes from.
    let (tenant_id, actor_id) = bij_gateway::authenticated_actor(headers, auth).await?;
    let identity = match auth {
        AuthContext::DevHeaders => ForwardedIdentity::Dev {
            tenant_id: tenant_id.clone(),
            actor_id: actor_id.to_string(),
        },
        AuthContext::Oidc(_) => ForwardedIdentity::Bearer(bearer(headers)?.to_owned()),
    };
    Ok((
        RequestContext {
            tenant_id,
            actor_id,
            capability_id: CapabilityId::parse(READ_SCOPE.capability())?,
            permission: READ_SCOPE.permission().into(),
            data_scopes: BTreeSet::from(["organization".into()]),
            epoch: READ_SCOPE.epoch(),
            now_secs: bij_gateway::real_now_secs(),
        },
        identity,
    ))
}

enum GatewayError {
    Denial(Denial),
    NotFound,
    RateLimited,
}

impl From<Denial> for GatewayError {
    fn from(value: Denial) -> Self {
        Self::Denial(value)
    }
}

impl IntoResponse for GatewayError {
    fn into_response(self) -> Response {
        let (status, code, message) = match self {
            Self::Denial(denial) => {
                let status = match denial {
                    Denial::InvalidInput => StatusCode::UNPROCESSABLE_ENTITY,
                    Denial::LeaseExpired
                    | Denial::AutonomyWindowExpired
                    | Denial::ControlPlaneUnreachable
                    | Denial::Storage
                    | Denial::BacklogExceeded => StatusCode::SERVICE_UNAVAILABLE,
                    Denial::Unauthorized => StatusCode::UNAUTHORIZED,
                    _ => StatusCode::FORBIDDEN,
                };
                (status, denial.code(), denial.to_string())
            }
            Self::NotFound => (
                StatusCode::NOT_FOUND,
                "not_found",
                "no answer with that id exists".to_owned(),
            ),
            Self::RateLimited => (
                StatusCode::TOO_MANY_REQUESTS,
                "rate_limited",
                "answer rate budget exhausted; retry in the next window".to_owned(),
            ),
        };
        wall::denial_response(status, code, message)
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Mutex;

    use axum::body::Body;
    use axum::http::{Request, StatusCode};
    use http_body_util::BodyExt;
    use tower::ServiceExt;

    use super::*;
    use bij_cell_retrieval::{
        AccessionRecord, AdjustmentEvidence, CompositionEvidence, CrossRecord, ObservationRecord,
        PageProvenance, SeedlotEvidence, SeedlotResponse, SelectionEvidence, StudyRecord,
        TrialRecord, UnitRecord, VariableRecord, VerdictRecord,
    };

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

    /// Scripted multi-source evidence: trial T24 with one study, one unit
    /// bound to it, one observation on the unit, one variable behind it.
    /// Unknown codes read as absent, exactly like the live adapters.
    struct FakeComposition;

    fn page(endpoint: &str, digest: &str, total: u64) -> PageProvenance {
        PageProvenance {
            endpoint: endpoint.to_owned(),
            body_digest: digest.to_owned(),
            total,
        }
    }

    impl CompositionEvidence for FakeComposition {
        async fn get_trial_by_code(
            &self,
            _identity: &ForwardedIdentity,
            code: &str,
        ) -> Result<Option<(TrialRecord, PageProvenance)>, Denial> {
            if code != "T24" {
                return Ok(None);
            }
            Ok(Some((
                TrialRecord {
                    public_id: "trial-t24".into(),
                    code: "T24".into(),
                    name: "Drought trial".into(),
                },
                page("/api/v2/trials/trials/by-code/T24", "digest-trial", 1),
            )))
        }

        async fn list_studies(
            &self,
            _identity: &ForwardedIdentity,
            trial_code: &str,
        ) -> Result<(Vec<StudyRecord>, PageProvenance), Denial> {
            if trial_code != "T24" {
                return Ok((
                    Vec::new(),
                    page("studies?trialCode=other", "digest-studies-empty", 0),
                ));
            }
            Ok((
                vec![StudyRecord {
                    public_id: "study-1".into(),
                    code: "S-A".into(),
                    name: "Study A".into(),
                }],
                page(
                    "/api/v2/trials/studies?trialCode=T24&page=1&pageSize=50",
                    "digest-studies",
                    1,
                ),
            ))
        }

        async fn list_units(
            &self,
            _identity: &ForwardedIdentity,
        ) -> Result<(Vec<UnitRecord>, PageProvenance), Denial> {
            Ok((
                vec![UnitRecord {
                    public_id: "unit-1".into(),
                    code: "PLOT-1".into(),
                    name: "Plot 1".into(),
                    study_ref: Some("study-1".into()),
                    germplasm_ref: None,
                }],
                page(
                    "/api/v2/phenotype/units?page=1&pageSize=50",
                    "digest-units",
                    1,
                ),
            ))
        }

        async fn list_observations(
            &self,
            _identity: &ForwardedIdentity,
            unit_code: &str,
        ) -> Result<(Vec<ObservationRecord>, PageProvenance), Denial> {
            if unit_code != "PLOT-1" {
                return Ok((
                    Vec::new(),
                    page("observations?unitCode=other", "digest-obs-empty", 0),
                ));
            }
            Ok((
                vec![ObservationRecord {
                    public_id: "obs-1".into(),
                    code: "OBS-1".into(),
                    value: "12.5".into(),
                    observed_at: Some("2024-06-15T08:30:00Z".into()),
                    variable_ref: "var-1".into(),
                }],
                page(
                    "/api/v2/phenotype/observations?unitCode=PLOT-1&page=1&pageSize=50",
                    "digest-obs",
                    1,
                ),
            ))
        }

        async fn get_variable(
            &self,
            _identity: &ForwardedIdentity,
            public_id: &str,
        ) -> Result<(VariableRecord, PageProvenance), Denial> {
            if public_id != "var-1" {
                return Err(Denial::Storage);
            }
            Ok((
                VariableRecord {
                    public_id: "var-1".into(),
                    code: "V-HT".into(),
                    name: "Height var".into(),
                    status: "active".into(),
                },
                page("/api/v2/ontology/variables/var-1", "digest-var", 1),
            ))
        }
    }

    /// Scripted selection evidence: verdict SEL-1 (advance) on cross-1 with
    /// trial context, resolvable parents, one study/unit/observation/variable.
    /// Unknown codes and ids read as absent, exactly like the live adapters.
    struct FakeSelection;

    impl SelectionEvidence for FakeSelection {
        async fn get_verdict_by_code(
            &self,
            _identity: &ForwardedIdentity,
            code: &str,
        ) -> Result<Option<(VerdictRecord, PageProvenance)>, Denial> {
            if code != "SEL-1" {
                return Ok(None);
            }
            Ok(Some((
                VerdictRecord {
                    public_id: "verdict-1".into(),
                    code: "SEL-1".into(),
                    name: "Rabi shortlist".into(),
                    subject_ref: "cross-1".into(),
                    decision: "advance".into(),
                    trial_ref: Some("trial-1".into()),
                    notes: Some("Vigorous stand.".into()),
                },
                page(
                    "/api/v2/breeding/selections/by-code/SEL-1",
                    "digest-verdict",
                    1,
                ),
            )))
        }

        async fn get_cross(
            &self,
            _identity: &ForwardedIdentity,
            public_id: &str,
        ) -> Result<Option<(CrossRecord, PageProvenance)>, Denial> {
            if public_id != "cross-1" {
                return Ok(None);
            }
            Ok(Some((
                CrossRecord {
                    public_id: "cross-1".into(),
                    code: "C-1".into(),
                    name: "F x M".into(),
                    project_ref: "project-1".into(),
                    female_parent: "acc-f".into(),
                    male_parent: "acc-m".into(),
                },
                page("/api/v2/breeding/crosses/cross-1", "digest-cross", 1),
            )))
        }

        async fn get_accession(
            &self,
            _identity: &ForwardedIdentity,
            public_id: &str,
        ) -> Result<Option<(AccessionRecord, PageProvenance)>, Denial> {
            let code = match public_id {
                "acc-f" => "ACC-F",
                "acc-m" => "ACC-M",
                _ => return Ok(None),
            };
            Ok(Some((
                AccessionRecord {
                    public_id: public_id.to_owned(),
                    code: code.to_owned(),
                    name: None,
                    genus: "Oryza".into(),
                    species: "sativa".into(),
                },
                page(
                    &format!("/api/v2/germplasm/accessions/{public_id}"),
                    "digest-acc",
                    1,
                ),
            )))
        }

        async fn get_trial(
            &self,
            _identity: &ForwardedIdentity,
            public_id: &str,
        ) -> Result<Option<(TrialRecord, PageProvenance)>, Denial> {
            if public_id != "trial-1" {
                return Ok(None);
            }
            Ok(Some((
                TrialRecord {
                    public_id: "trial-1".into(),
                    code: "T24".into(),
                    name: "Drought trial".into(),
                },
                page("/api/v2/trials/trials/trial-1", "digest-trial", 1),
            )))
        }

        async fn list_studies(
            &self,
            _identity: &ForwardedIdentity,
            trial_code: &str,
        ) -> Result<(Vec<StudyRecord>, PageProvenance), Denial> {
            if trial_code != "T24" {
                return Ok((
                    Vec::new(),
                    page("studies?trialCode=other", "digest-studies-empty", 0),
                ));
            }
            Ok((
                vec![StudyRecord {
                    public_id: "study-1".into(),
                    code: "S-A".into(),
                    name: "Study A".into(),
                }],
                page(
                    "/api/v2/trials/studies?trialCode=T24&page=1&pageSize=50",
                    "digest-studies",
                    1,
                ),
            ))
        }

        async fn list_units(
            &self,
            _identity: &ForwardedIdentity,
        ) -> Result<(Vec<UnitRecord>, PageProvenance), Denial> {
            Ok((
                vec![UnitRecord {
                    public_id: "unit-1".into(),
                    code: "PLOT-1".into(),
                    name: "Plot 1".into(),
                    study_ref: Some("study-1".into()),
                    germplasm_ref: None,
                }],
                page(
                    "/api/v2/phenotype/units?page=1&pageSize=50",
                    "digest-units",
                    1,
                ),
            ))
        }

        async fn list_observations(
            &self,
            _identity: &ForwardedIdentity,
            unit_code: &str,
        ) -> Result<(Vec<ObservationRecord>, PageProvenance), Denial> {
            if unit_code != "PLOT-1" {
                return Ok((
                    Vec::new(),
                    page("observations?unitCode=other", "digest-obs-empty", 0),
                ));
            }
            Ok((
                vec![ObservationRecord {
                    public_id: "obs-1".into(),
                    code: "OBS-1".into(),
                    value: "12.5".into(),
                    observed_at: Some("2024-06-15T08:30:00Z".into()),
                    variable_ref: "var-1".into(),
                }],
                page(
                    "/api/v2/phenotype/observations?unitCode=PLOT-1&page=1&pageSize=50",
                    "digest-obs",
                    1,
                ),
            ))
        }

        async fn get_variable_opt(
            &self,
            _identity: &ForwardedIdentity,
            public_id: &str,
        ) -> Result<Option<(VariableRecord, PageProvenance)>, Denial> {
            if public_id != "var-1" {
                return Ok(None);
            }
            Ok(Some((
                VariableRecord {
                    public_id: "var-1".into(),
                    code: "V-HT".into(),
                    name: "Height var".into(),
                    status: "active".into(),
                },
                page("/api/v2/ontology/variables/var-1", "digest-var", 1),
            )))
        }
    }

    fn app_with_fake() -> Router {
        let fake = Arc::new(FakeSeedlot::default());
        fake.push(
            "lot.alpha",
            SeedlotResponse {
                body_digest: "digest-alpha".to_owned(),
                adjustments: vec![AdjustmentEvidence {
                    public_id: "018f5f31-a61b-7cc2-9f6e-6f7a8d000001".into(),
                    sequence: 1,
                    quantity_scaled: 2_500_000,
                    unit: "g".into(),
                    adjustment_type: "increase".into(),
                }],
            },
        );
        let state = AppState::dev_with_evidence(
            AuthContext::DevHeaders,
            fake,
            Arc::new(FakeComposition),
            Arc::new(FakeSelection),
        );
        app(state)
    }

    fn ask(uri: &str, question: &str) -> Request<Body> {
        Request::builder()
            .method("POST")
            .uri(uri)
            .header("content-type", "application/json")
            .header("x-tenant-id", "tenant.00")
            .header("x-actor-id", "actor.1")
            .body(Body::from(format!(r#"{{"question":{question:?}}}"#)))
            .unwrap()
    }

    #[tokio::test]
    async fn answer_returns_evidence_links_for_the_known_question() {
        let response = app_with_fake()
            .oneshot(ask(
                "/api/v2/reevu/answers",
                "How many adjustments were recorded for lot lot.alpha?",
            ))
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::OK);
        let bytes = response.into_body().collect().await.unwrap().to_bytes();
        let body: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
        assert_eq!(body["answer"], "lot lot.alpha has 1 recorded adjustment.");
        assert_eq!(body["evidence"].as_array().unwrap().len(), 1);
        assert_eq!(
            body["evidence"][0]["publicId"],
            "018f5f31-a61b-7cc2-9f6e-6f7a8d000001"
        );
        assert_eq!(
            body["evidence"][0]["sourceCellType"],
            "seedlot_transactional"
        );
        assert_eq!(body["evidence"][0]["responseDigest"], "digest-alpha");
        assert_eq!(body["meta"]["cellType"], "cell_type.retrieval");
        assert_eq!(body["meta"]["schemaVersion"], "reevu-answer-1");
    }

    #[tokio::test]
    async fn unknown_question_is_denied_not_guessed() {
        let response = app_with_fake()
            .oneshot(ask(
                "/api/v2/reevu/answers",
                "What is the weather forecast?",
            ))
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::UNPROCESSABLE_ENTITY);
        let bytes = response.into_body().collect().await.unwrap().to_bytes();
        let body: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
        assert_eq!(body["error"]["code"], "invalid_input");
    }

    #[tokio::test]
    async fn stored_answer_is_retrievable_by_id() {
        let router = app_with_fake();
        let created = router
            .clone()
            .oneshot(ask(
                "/api/v2/reevu/answers",
                "How many adjustments were recorded for lot lot.alpha?",
            ))
            .await
            .unwrap();
        let bytes = created.into_body().collect().await.unwrap().to_bytes();
        let created: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
        let answer_id = created["answerId"].as_str().unwrap();

        let detail = router
            .clone()
            .oneshot(
                Request::builder()
                    .method("GET")
                    .uri(format!("/api/v2/reevu/answers/{answer_id}"))
                    .header("x-tenant-id", "tenant.00")
                    .header("x-actor-id", "actor.1")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(detail.status(), StatusCode::OK);
        let bytes = detail.into_body().collect().await.unwrap().to_bytes();
        let body: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
        assert_eq!(body["meta"]["queryDigest"], created["meta"]["queryDigest"]);

        let missing = router
            .oneshot(
                Request::builder()
                    .method("GET")
                    .uri("/api/v2/reevu/answers/01999999-0000-7000-8000-000000000000")
                    .header("x-tenant-id", "tenant.00")
                    .header("x-actor-id", "actor.1")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(missing.status(), StatusCode::NOT_FOUND);
    }

    #[tokio::test]
    async fn composition_answer_over_trial_code() {
        let response = app_with_fake()
            .oneshot(ask(
                "/api/v2/reevu/answers",
                "What observations were recorded for trial T24?",
            ))
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::OK);
        let bytes = response.into_body().collect().await.unwrap().to_bytes();
        let body: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
        assert_eq!(
            body["answer"],
            "trial T24 has 1 study with 1 observation across 1 unit."
        );
        assert_eq!(body["trialCode"], "T24");
        assert_eq!(body["meta"]["schemaVersion"], "reevu-answer-2");
        assert_eq!(body["meta"]["cellType"], "cell_type.retrieval");
        let kinds: Vec<&str> = body["evidence"]
            .as_array()
            .unwrap()
            .iter()
            .map(|item| item["kind"].as_str().unwrap())
            .collect();
        assert_eq!(kinds, vec!["trial", "study", "observation", "variable"]);
        // Opaque refs round-trip verbatim; value byte-identical, never parsed.
        assert_eq!(body["evidence"][2]["value"], "12.5");
        assert_eq!(body["evidence"][2]["unitCode"], "PLOT-1");
        assert_eq!(body["evidence"][2]["variableCode"], "V-HT");
        assert_eq!(body["evidence"][2]["responseDigest"], "digest-obs");
        assert_eq!(
            body["evidence"][3]["sourceCellType"],
            "cell_type.ontology_vocabulary"
        );
        assert_eq!(body["evidence"][3]["sourceSchema"], "ontology-vocabulary-1");
        assert_eq!(
            body["evidence"][0]["sourceCellType"],
            "cell_type.trial_study"
        );
    }

    #[tokio::test]
    async fn unknown_trial_is_zero_answer_not_error() {
        let response = app_with_fake()
            .oneshot(ask(
                "/api/v2/reevu/answers",
                "What observations were recorded for trial NOPE?",
            ))
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::OK);
        let bytes = response.into_body().collect().await.unwrap().to_bytes();
        let body: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
        assert_eq!(
            body["answer"],
            "no trial with code NOPE found in this tenant."
        );
        assert_eq!(body["evidence"].as_array().unwrap().len(), 0);
        assert_eq!(body["meta"]["schemaVersion"], "reevu-answer-2");
    }

    #[tokio::test]
    async fn composition_answer_is_retrievable_by_id_across_scopes() {
        let router = app_with_fake();
        let created = router
            .clone()
            .oneshot(ask(
                "/api/v2/reevu/answers",
                "What observations were recorded for trial T24?",
            ))
            .await
            .unwrap();
        let bytes = created.into_body().collect().await.unwrap().to_bytes();
        let created: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
        let answer_id = created["answerId"].as_str().unwrap();

        let detail = router
            .clone()
            .oneshot(
                Request::builder()
                    .method("GET")
                    .uri(format!("/api/v2/reevu/answers/{answer_id}"))
                    .header("x-tenant-id", "tenant.00")
                    .header("x-actor-id", "actor.1")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(detail.status(), StatusCode::OK);
        let bytes = detail.into_body().collect().await.unwrap().to_bytes();
        let body: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
        assert_eq!(body["meta"]["queryDigest"], created["meta"]["queryDigest"]);

        // A foreign tenant cannot read another tenant's answer.
        let foreign = router
            .oneshot(
                Request::builder()
                    .method("GET")
                    .uri(format!("/api/v2/reevu/answers/{answer_id}"))
                    .header("x-tenant-id", "tenant.99")
                    .header("x-actor-id", "actor.9")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(foreign.status(), StatusCode::FORBIDDEN);
    }

    #[tokio::test]
    async fn write_rate_limit_returns_429_with_stable_code() {
        let router = app_with_fake();
        let mut last = StatusCode::OK;
        for index in 0..130 {
            let response = router
                .clone()
                .oneshot(ask(
                    "/api/v2/reevu/answers",
                    &format!("How many adjustments were recorded for lot lot-{index:03}?"),
                ))
                .await
                .unwrap();
            last = response.status();
        }
        assert_eq!(last, StatusCode::TOO_MANY_REQUESTS);
        // The shared write budget covers the composition grammar too: the
        // 131st answer in the window is denied before any grammar runs.
        let limited = router
            .oneshot(ask(
                "/api/v2/reevu/answers",
                "What observations were recorded for trial T24?",
            ))
            .await
            .unwrap();
        assert_eq!(limited.status(), StatusCode::TOO_MANY_REQUESTS);
        let bytes = limited.into_body().collect().await.unwrap().to_bytes();
        let body: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
        assert_eq!(body["error"]["code"], "rate_limited");
    }

    #[tokio::test]
    async fn selection_answer_over_verdict_code() {
        let response = app_with_fake()
            .oneshot(ask(
                "/api/v2/reevu/answers",
                "What evidence bears on selection verdict SEL-1?",
            ))
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::OK);
        let bytes = response.into_body().collect().await.unwrap().to_bytes();
        let body: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
        assert_eq!(
            body["answer"],
            "selection verdict SEL-1 (advance) on subject cross-1: 1 study with 1 observation across 1 unit."
        );
        assert_eq!(body["verdictCode"], "SEL-1");
        assert_eq!(body["meta"]["schemaVersion"], "reevu-answer-3");
        assert_eq!(body["meta"]["cellType"], "cell_type.retrieval");
        let kinds: Vec<&str> = body["evidence"]
            .as_array()
            .unwrap()
            .iter()
            .map(|item| item["kind"].as_str().unwrap())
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
        // Verdict item carries decision, subject, trial, and notes verbatim.
        assert_eq!(body["evidence"][0]["decision"], "advance");
        assert_eq!(body["evidence"][0]["subjectRef"], "cross-1");
        assert_eq!(body["evidence"][0]["trialRef"], "trial-1");
        assert_eq!(body["evidence"][0]["notes"], "Vigorous stand.");
        assert_eq!(
            body["evidence"][0]["sourceCellType"],
            "cell_type.breeding_record"
        );
        // Cross item carries opaque parents verbatim.
        assert_eq!(body["evidence"][1]["femaleParent"], "acc-f");
        assert_eq!(body["evidence"][1]["maleParent"], "acc-m");
        // Observation item carries value bytes and variable context.
        assert_eq!(body["evidence"][6]["value"], "12.5");
        assert_eq!(body["evidence"][6]["variableRef"], "var-1");
        assert_eq!(body["evidence"][6]["responseDigest"], "digest-obs");
        assert_eq!(
            body["evidence"][7]["sourceCellType"],
            "cell_type.ontology_vocabulary"
        );
    }

    #[tokio::test]
    async fn unknown_verdict_is_zero_answer_not_error() {
        let response = app_with_fake()
            .oneshot(ask(
                "/api/v2/reevu/answers",
                "What evidence bears on selection verdict NOPE?",
            ))
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::OK);
        let bytes = response.into_body().collect().await.unwrap().to_bytes();
        let body: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
        assert_eq!(
            body["answer"],
            "no selection verdict with code NOPE found in this tenant."
        );
        assert_eq!(body["evidence"].as_array().unwrap().len(), 0);
        assert_eq!(body["meta"]["schemaVersion"], "reevu-answer-3");
    }

    #[tokio::test]
    async fn selection_answer_is_retrievable_by_id_across_scopes() {
        let router = app_with_fake();
        let created = router
            .clone()
            .oneshot(ask(
                "/api/v2/reevu/answers",
                "What evidence bears on selection verdict SEL-1?",
            ))
            .await
            .unwrap();
        let bytes = created.into_body().collect().await.unwrap().to_bytes();
        let created: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
        let answer_id = created["answerId"].as_str().unwrap();

        let detail = router
            .clone()
            .oneshot(
                Request::builder()
                    .method("GET")
                    .uri(format!("/api/v2/reevu/answers/{answer_id}"))
                    .header("x-tenant-id", "tenant.00")
                    .header("x-actor-id", "actor.1")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(detail.status(), StatusCode::OK);
        let bytes = detail.into_body().collect().await.unwrap().to_bytes();
        let body: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
        assert_eq!(body["meta"]["queryDigest"], created["meta"]["queryDigest"]);

        let foreign = router
            .oneshot(
                Request::builder()
                    .method("GET")
                    .uri(format!("/api/v2/reevu/answers/{answer_id}"))
                    .header("x-tenant-id", "tenant.99")
                    .header("x-actor-id", "actor.9")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(foreign.status(), StatusCode::FORBIDDEN);
    }

    #[tokio::test]
    async fn selection_grammar_shares_the_write_budget() {
        let router = app_with_fake();
        let mut last = StatusCode::OK;
        for index in 0..130 {
            let response = router
                .clone()
                .oneshot(ask(
                    "/api/v2/reevu/answers",
                    &format!("What evidence bears on selection verdict V-{index:03}?"),
                ))
                .await
                .unwrap();
            last = response.status();
        }
        assert_eq!(last, StatusCode::TOO_MANY_REQUESTS);
    }

    #[tokio::test]
    async fn missing_identity_fails_closed() {
        let response = app_with_fake()
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/api/v2/reevu/answers")
                    .header("content-type", "application/json")
                    .body(Body::from(r#"{"question":"hi"}"#))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::UNAUTHORIZED);
    }

    #[tokio::test]
    async fn oversized_body_is_rejected_at_the_boundary() {
        let response = app_with_fake()
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/api/v2/reevu/answers")
                    .header("content-type", "application/json")
                    .header("x-tenant-id", "tenant.00")
                    .header("x-actor-id", "actor.1")
                    .body(Body::from(vec![b'x'; RETRIEVAL_MAX_BODY_BYTES + 1]))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::PAYLOAD_TOO_LARGE);
    }
}
