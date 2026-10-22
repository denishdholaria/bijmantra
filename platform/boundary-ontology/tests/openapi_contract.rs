//! Ontology OpenAPI 3.1 contract freeze test.
//!
//! The checked-in document (`openapi/ontology-v1.json`) is the public
//! contract. This test fails when the document and the boundary's registered
//! route surface drift apart, when a denial code appears that the document
//! does not enumerate, or when the documented shapes no longer match the
//! request bodies and views the handlers accept and return.

use std::collections::BTreeSet;

use bij_gateway_ontology::ONTOLOGY_PUBLIC_ROUTES;

const DOC_PATH: &str = "openapi/ontology-v1.json";

fn load_doc() -> serde_json::Value {
    let bytes = std::fs::read(DOC_PATH).expect("openapi document exists");
    serde_json::from_slice(&bytes).expect("openapi document is valid json")
}

#[test]
fn document_paths_match_registered_routes_exactly() {
    let doc = load_doc();
    assert!(
        doc["openapi"]
            .as_str()
            .unwrap_or_default()
            .starts_with("3.1"),
        "contract must be OpenAPI 3.1"
    );

    let mut documented = BTreeSet::new();
    for (path, item) in doc["paths"].as_object().expect("paths object") {
        for method in item.as_object().expect("path item object").keys() {
            if method == "parameters" {
                continue;
            }
            documented.insert((method.to_uppercase(), path.clone()));
        }
    }

    let mut registered = BTreeSet::new();
    for (method, path) in ONTOLOGY_PUBLIC_ROUTES {
        registered.insert((method.to_string(), (*path).to_owned()));
    }

    assert_eq!(
        documented, registered,
        "OpenAPI document and ONTOLOGY_PUBLIC_ROUTES must describe the same surface"
    );
}

#[test]
fn documented_denial_codes_cover_the_boundary_contract() {
    let doc = load_doc();
    let codes: BTreeSet<String> = doc["components"]["schemas"]["DenialCode"]["enum"]
        .as_array()
        .expect("denial code enum")
        .iter()
        .map(|value| value.as_str().expect("string code").to_owned())
        .collect();

    // Every denial the ontology boundary can produce today (kernel set plus
    // the boundary-level codes), mirroring the seedlot and germplasm freeze.
    let expected: BTreeSet<String> = [
        "unauthorized",
        "tenant_scope",
        "not_writer",
        "shard_mismatch",
        "capability_not_owned_by_cell",
        "idempotency_conflict",
        "epoch_stale",
        "ambiguous_authority",
        "lease_expired",
        "autonomy_window_expired",
        "control_plane_unreachable",
        "storage_unavailable",
        "event_backlog_exceeded",
        "invalid_input",
        "not_found",
        "rate_limited",
        "not_ready",
    ]
    .into_iter()
    .map(str::to_owned)
    .collect();

    assert_eq!(codes, expected, "denial code enumeration is frozen");
}

#[test]
fn documented_ontology_contract_matches_the_handlers() {
    let doc = load_doc();
    let schemas = &doc["components"]["schemas"];

    // Required create fields per kind.
    let required_of = |name: &str| -> BTreeSet<String> {
        schemas[name]["required"]
            .as_array()
            .expect("required fields")
            .iter()
            .map(|value| value.as_str().expect("string field").to_owned())
            .collect()
    };
    assert_eq!(
        required_of("CreateTrait"),
        ["code", "name", "traitClass", "idempotencyKey"]
            .into_iter()
            .map(str::to_owned)
            .collect()
    );
    assert_eq!(
        required_of("CreateScale"),
        ["code", "name", "datatype", "idempotencyKey"]
            .into_iter()
            .map(str::to_owned)
            .collect()
    );
    assert_eq!(
        required_of("CreateMethod"),
        ["code", "name", "methodClass", "idempotencyKey"]
            .into_iter()
            .map(str::to_owned)
            .collect()
    );
    assert_eq!(
        required_of("CreateVariable"),
        [
            "code",
            "name",
            "traitId",
            "methodId",
            "scaleId",
            "idempotencyKey"
        ]
        .into_iter()
        .map(str::to_owned)
        .collect()
    );

    // The view and list shapes are frozen too: a rename here is a contract
    // break, not a doc edit.
    for (view, fields) in [
        (
            "Trait",
            vec![
                "publicId",
                "code",
                "name",
                "traitClass",
                "ontologyRefs",
                "replayed",
            ],
        ),
        (
            "Scale",
            vec![
                "publicId",
                "code",
                "name",
                "datatype",
                "validValues",
                "replayed",
            ],
        ),
        (
            "Method",
            vec!["publicId", "code", "name", "methodClass", "replayed"],
        ),
        (
            "Variable",
            vec![
                "publicId", "code", "name", "traitId", "methodId", "scaleId", "status", "replayed",
            ],
        ),
    ] {
        for field in fields {
            assert!(
                schemas[view]["properties"].get(field).is_some(),
                "{view} must expose {field}"
            );
        }
    }
    for list in ["TraitList", "ScaleList", "MethodList", "VariableList"] {
        for field in ["data", "pagination"] {
            assert!(
                schemas[list]["properties"].get(field).is_some(),
                "{list} must expose {field}"
            );
        }
    }

    // Vocabulary enumerations are part of the contract.
    let datatypes: BTreeSet<&str> = schemas["CreateScale"]["properties"]["datatype"]["enum"]
        .as_array()
        .expect("datatype enum")
        .iter()
        .map(|value| value.as_str().expect("string value"))
        .collect();
    assert_eq!(
        datatypes,
        [
            "numeric", "nominal", "ordinal", "text", "date", "duration", "code"
        ]
        .into_iter()
        .collect()
    );
}
