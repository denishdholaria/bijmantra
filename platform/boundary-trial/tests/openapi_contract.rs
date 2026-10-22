//! Trial OpenAPI 3.1 contract freeze test.
//!
//! The checked-in document (`openapi/trial-v1.json`) is the public contract.
//! This test fails when the document and the boundary's registered route
//! surface drift apart, when a denial code appears that the document does
//! not enumerate, or when the documented shapes no longer match the request
//! bodies and views the handlers accept and return.

use std::collections::BTreeSet;

use bij_gateway_trial::TRIAL_PUBLIC_ROUTES;

const DOC_PATH: &str = "openapi/trial-v1.json";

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
    for (method, path) in TRIAL_PUBLIC_ROUTES {
        registered.insert((method.to_string(), (*path).to_owned()));
    }

    assert_eq!(
        documented, registered,
        "OpenAPI document and TRIAL_PUBLIC_ROUTES must describe the same surface"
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

    // Every denial the trial boundary can produce today (kernel set plus
    // the boundary-level codes), mirroring the earlier freezes.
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
fn documented_trial_contract_matches_the_handlers() {
    let doc = load_doc();
    let schemas = &doc["components"]["schemas"];

    // Required create fields per kind.
    let required_of = |name: &str| -> BTreeSet<String> {
        schemas[name]["required"]
            .as_array()
            .expect("required fields")
            .iter()
            .map(|value| value.as_str().expect("string field"))
            .map(str::to_owned)
            .collect()
    };
    assert_eq!(
        required_of("CreateProgram"),
        ["code", "name", "idempotencyKey"]
            .into_iter()
            .map(str::to_owned)
            .collect()
    );
    assert_eq!(
        required_of("CreateLocation"),
        ["code", "name", "idempotencyKey"]
            .into_iter()
            .map(str::to_owned)
            .collect()
    );
    assert_eq!(
        required_of("CreateSeason"),
        ["code", "name", "idempotencyKey"]
            .into_iter()
            .map(str::to_owned)
            .collect()
    );
    assert_eq!(
        required_of("CreateTrial"),
        ["code", "name", "programId", "idempotencyKey"]
            .into_iter()
            .map(str::to_owned)
            .collect()
    );
    assert_eq!(
        required_of("CreateStudy"),
        [
            "code",
            "name",
            "trialId",
            "locationId",
            "seasonId",
            "idempotencyKey"
        ]
        .into_iter()
        .map(str::to_owned)
        .collect()
    );

    // The view and list shapes are frozen too: a rename here is a contract
    // break, not a doc edit.
    for (view, fields) in [
        ("Program", vec!["publicId", "code", "name", "replayed"]),
        ("Location", vec!["publicId", "code", "name", "replayed"]),
        ("Season", vec!["publicId", "code", "name", "replayed"]),
        (
            "Trial",
            vec!["publicId", "code", "name", "programId", "replayed"],
        ),
        (
            "Study",
            vec![
                "publicId",
                "code",
                "name",
                "trialId",
                "locationId",
                "seasonId",
                "layoutRefs",
                "replayed",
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
    for list in [
        "ProgramList",
        "LocationList",
        "SeasonList",
        "TrialList",
        "StudyList",
    ] {
        for field in ["data", "pagination"] {
            assert!(
                schemas[list]["properties"].get(field).is_some(),
                "{list} must expose {field}"
            );
        }
    }
}

/// The presence checks above cannot see an *extra* field.
///
/// `schemas[view]["properties"].get(field).is_some()` passes for a view that
/// documents everything it should and three fields it should not. The view
/// shapes are frozen, so the exact property set is the assertion, and an extra
/// documented field is a contract promise the handlers do not keep.
///
/// This is deliberately weaker than the set equality in `contract_parity.rs`,
/// which compares the document against the Rust types directly. It stays here
/// because this file's job is to freeze the *document* independently: if the
/// Rust contract and the document are ever changed together, this test is what
/// still notices that the document moved.
#[test]
fn documented_view_property_sets_are_exact() {
    let doc = load_doc();
    let schemas = &doc["components"]["schemas"];

    // Each view is a separate `let` rather than one array of arrays, so a
    // schema with a different property count does not fail to compile with an
    // opaque type error about array sizes.
    let program = [
        "publicId",
        "code",
        "name",
        "objective",
        "leadPerson",
        "replayed",
    ];
    let location = [
        "publicId",
        "code",
        "name",
        "locationType",
        "countryCode",
        "replayed",
    ];
    let season = ["publicId", "code", "name", "year", "replayed"];
    let trial = [
        "publicId",
        "code",
        "name",
        "programId",
        "description",
        "replayed",
    ];
    let study = [
        "publicId",
        "code",
        "name",
        "trialId",
        "locationId",
        "seasonId",
        "studyType",
        "description",
        "layoutRefs",
        "replayed",
    ];
    let pagination = ["page", "pageSize", "total"];

    // `&[&str]` slices, not arrays: the arrays above have different lengths, and
    // an array of arrays would require them all to match.
    let cases: &[(&str, &[&str])] = &[
        ("Program", &program),
        ("Location", &location),
        ("Season", &season),
        ("Trial", &trial),
        ("Study", &study),
        ("Pagination", &pagination),
    ];

    for (view, expected) in cases {
        let documented: BTreeSet<String> = schemas[view]["properties"]
            .as_object()
            .unwrap_or_else(|| panic!("{view} documents properties"))
            .keys()
            .cloned()
            .collect();
        let expected: BTreeSet<String> = expected.iter().map(|field| (*field).to_owned()).collect();
        assert_eq!(
            documented, expected,
            "{view} property set changed. A field added to the document is a promise \
             the handlers do not keep; a field removed is a break for every client."
        );
    }
}
