use std::sync::Arc;

use bij_cell_retrieval::{
    CombinedEvidence, CombinedSelectionEvidence, CompositionCell, HttpOntologyClient,
    HttpPhenotypeClient, HttpSeedlotClient, HttpSelectionBreedingClient,
    HttpSelectionGermplasmClient, HttpTrialClient, MemoryStore, RetrievalCell, SelectionCell,
};
use bij_gateway::AuthContext;
use bij_gateway_retrieval::{AppState, app, dev_activation, dev_instance_id};

const DEFAULT_SEEDLOT_GATEWAY_URL: &str = "http://127.0.0.1:8080";
const DEFAULT_TRIAL_GATEWAY_URL: &str = "http://127.0.0.1:8084";
const DEFAULT_PHENOTYPE_GATEWAY_URL: &str = "http://127.0.0.1:8085";
const DEFAULT_ONTOLOGY_GATEWAY_URL: &str = "http://127.0.0.1:8083";

/// One upstream base URL from the environment, with a logged default. URLs
/// are configuration, not infrastructure: each names one declared contract
/// door, and no discovery or orchestration is introduced.
fn upstream_url(var: &str, default: &str) -> String {
    std::env::var(var).unwrap_or_else(|_| {
        eprintln!("note: {var} unset, using {default}");
        default.to_owned()
    })
}

#[tokio::main]
async fn main() {
    bij_gateway::init_tracing("bij_gateway_retrieval");
    let (addr, listener) = bij_gateway::bind_listener("retrieval", 8081).await;
    let auth = AuthContext::from_env().await;
    let dev_headers = bij_gateway::env::flag("BIJMANTRA_DEV_TRUST_HEADERS");

    let seedlot_url = upstream_url("BIJMANTRA_SEEDLOT_GATEWAY_URL", DEFAULT_SEEDLOT_GATEWAY_URL);
    let evidence = Arc::new(HttpSeedlotClient::new(seedlot_url));
    let cell = RetrievalCell::new(dev_activation(), MemoryStore::default(), evidence);
    let composition_evidence = Arc::new(CombinedEvidence {
        trial: HttpTrialClient::new(upstream_url(
            "BIJMANTRA_TRIAL_GATEWAY_URL",
            DEFAULT_TRIAL_GATEWAY_URL,
        )),
        phenotype: HttpPhenotypeClient::new(upstream_url(
            "BIJMANTRA_PHENOTYPE_GATEWAY_URL",
            DEFAULT_PHENOTYPE_GATEWAY_URL,
        )),
        ontology: HttpOntologyClient::new(upstream_url(
            "BIJMANTRA_ONTOLOGY_GATEWAY_URL",
            DEFAULT_ONTOLOGY_GATEWAY_URL,
        )),
    });
    let composition = CompositionCell::new(
        dev_activation(),
        MemoryStore::default(),
        composition_evidence,
    );
    // Selection-evidence adapters reuse the same configured doors (plus the
    // breeding and germplasm doors the verdict chain needs). Clients are
    // cheap stateless handles; no connection sharing or pooling layer is
    // introduced.
    let trial_url = upstream_url("BIJMANTRA_TRIAL_GATEWAY_URL", DEFAULT_TRIAL_GATEWAY_URL);
    let phenotype_url = upstream_url(
        "BIJMANTRA_PHENOTYPE_GATEWAY_URL",
        DEFAULT_PHENOTYPE_GATEWAY_URL,
    );
    let ontology_url = upstream_url(
        "BIJMANTRA_ONTOLOGY_GATEWAY_URL",
        DEFAULT_ONTOLOGY_GATEWAY_URL,
    );
    let breeding_url = upstream_url("BIJMANTRA_BREEDING_GATEWAY_URL", "http://127.0.0.1:8087");
    let germplasm_url = upstream_url("BIJMANTRA_GERMPLASM_GATEWAY_URL", "http://127.0.0.1:8082");
    let selection_evidence = Arc::new(CombinedSelectionEvidence {
        verdicts: HttpSelectionBreedingClient::new(breeding_url.clone()),
        crosses: HttpSelectionBreedingClient::new(breeding_url),
        accessions: HttpSelectionGermplasmClient::new(germplasm_url),
        trials: HttpTrialClient::new(trial_url),
        phenotype: HttpPhenotypeClient::new(phenotype_url),
        ontology: HttpOntologyClient::new(ontology_url),
    });
    let selection =
        SelectionCell::new(dev_activation(), MemoryStore::default(), selection_evidence);
    let state = AppState::new(auth, cell, composition, selection);
    // The runtime owns the server. This gateway registers no background task,
    // so shutdown is the server draining and releasing the listener.
    let runtime = bij_gateway::GatewayRuntime::new();
    let router = app(state);

    eprintln!(
        "bij-gateway-retrieval listening on {addr} (retrieval cell, production_authority=false, auth={}, instance={})",
        if dev_headers { "dev-headers" } else { "oidc" },
        dev_instance_id()
    );
    runtime
        .serve("retrieval", listener, router)
        .await
        .expect("retrieval boundary server");
}
