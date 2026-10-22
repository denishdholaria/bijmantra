//! Germplasm OpenAPI 3.1 contract freeze test.
//!
//! The checked-in document (`openapi/germplasm-v1.json`) is the public
//! contract. This test fails when the document and the boundary's registered
//! route surface drift apart, when a denial code appears that the document
//! does not enumerate, or when the documented shapes no longer match the
//! request body and views the handlers accept and return.

use std::collections::BTreeSet;

use bij_gateway_germplasm::GERMPLASM_PUBLIC_ROUTES;

const DOC_PATH: &str = "openapi/germplasm-v1.json";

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
    for (method, path) in GERMPLASM_PUBLIC_ROUTES {
        registered.insert((method.to_string(), (*path).to_owned()));
    }

    assert_eq!(
        documented, registered,
        "OpenAPI document and GERMPLASM_PUBLIC_ROUTES must describe the same surface"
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

    // Every denial the germplasm boundary can produce today (kernel set plus
    // the boundary-level codes), mirroring the seedlot freeze.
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
fn documented_accession_contract_matches_the_handlers() {
    let doc = load_doc();
    let schema = &doc["components"]["schemas"]["CreateAccession"];
    let required: BTreeSet<String> = schema["required"]
        .as_array()
        .expect("required fields")
        .iter()
        .map(|value| value.as_str().expect("string field").to_owned())
        .collect();
    let expected: BTreeSet<String> = ["accessionNumber", "genus", "species", "idempotencyKey"]
        .into_iter()
        .map(str::to_owned)
        .collect();
    assert_eq!(required, expected);

    // The view and list shapes are frozen too: a rename here is a contract
    // break, not a doc edit.
    let accession = &doc["components"]["schemas"]["Accession"];
    for field in [
        "publicId",
        "accessionNumber",
        "genus",
        "species",
        "pedigreeRefs",
        "replayed",
    ] {
        assert!(
            accession["properties"].get(field).is_some(),
            "Accession must expose {field}"
        );
    }
    let list = &doc["components"]["schemas"]["AccessionList"];
    for field in ["data", "pagination"] {
        assert!(
            list["properties"].get(field).is_some(),
            "AccessionList must expose {field}"
        );
    }
}
