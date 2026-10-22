//! Retrieval OpenAPI 3.1 contract freeze test.
//!
//! The checked-in document (`openapi/retrieval-v1.json`) is the public
//! contract. This test fails when the document and the retrieval boundary's
//! registered route surface drift apart, or when the documented question /
//! answer shapes no longer match the cell's contract.

use std::collections::BTreeSet;

use bij_gateway_retrieval::RETRIEVAL_PUBLIC_ROUTES;

const DOC_PATH: &str = "openapi/retrieval-v1.json";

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
    for (method, path) in RETRIEVAL_PUBLIC_ROUTES {
        registered.insert((method.to_string(), (*path).to_owned()));
    }

    assert_eq!(
        documented, registered,
        "OpenAPI document and RETRIEVAL_PUBLIC_ROUTES must describe the same surface"
    );
}

#[test]
fn documented_answer_contract_matches_the_cell() {
    let doc = load_doc();
    let answer = &doc["components"]["schemas"]["Answer"];
    for field in ["answerId", "question", "answer", "evidence", "meta"] {
        assert!(
            answer["properties"].get(field).is_some(),
            "Answer must expose {field}"
        );
    }
    let link = &doc["components"]["schemas"]["EvidenceLink"];
    for field in [
        "evidenceId",
        "publicId",
        "sourceCellType",
        "sourceEndpoint",
        "sourceSchema",
        "sequence",
        "quantityScaled",
        "unit",
        "adjustmentType",
        "responseDigest",
    ] {
        assert!(
            link["properties"].get(field).is_some(),
            "EvidenceLink must expose {field}"
        );
    }
    let meta = &doc["components"]["schemas"]["AnswerMeta"];
    assert_eq!(
        meta["properties"]["cellType"]["const"],
        bij_cell_retrieval::CELL_TYPE_ID
    );
    assert_eq!(
        meta["properties"]["schemaVersion"]["const"],
        bij_cell_retrieval::ANSWER_SCHEMA
    );
    let create = &doc["components"]["schemas"]["CreateAnswer"];
    let required: BTreeSet<&str> = create["required"]
        .as_array()
        .expect("required fields")
        .iter()
        .map(|value| value.as_str().expect("string field"))
        .collect();
    assert_eq!(required, BTreeSet::from(["question"]));
}

#[test]
fn documented_composition_contract_matches_the_cell() {
    let doc = load_doc();
    // The additive versioned shape: every composed fact and its provenance.
    let item = &doc["components"]["schemas"]["CompositionEvidenceItem"];
    for field in [
        "evidenceId",
        "kind",
        "publicId",
        "code",
        "sourceCellType",
        "sourceEndpoint",
        "sourceSchema",
        "responseDigest",
    ] {
        assert!(
            item["properties"].get(field).is_some(),
            "CompositionEvidenceItem must expose {field}"
        );
    }
    let kinds: BTreeSet<String> = item["properties"]["kind"]["enum"]
        .as_array()
        .expect("kind enum")
        .iter()
        .map(|value| value.as_str().expect("string kind").to_owned())
        .collect();
    assert_eq!(
        kinds,
        BTreeSet::from([
            "trial".to_owned(),
            "study".to_owned(),
            "observation".to_owned(),
            "variable".to_owned(),
        ])
    );
    let cells: BTreeSet<String> = item["properties"]["sourceCellType"]["enum"]
        .as_array()
        .expect("cell enum")
        .iter()
        .map(|value| value.as_str().expect("string cell").to_owned())
        .collect();
    assert_eq!(
        cells,
        BTreeSet::from([
            "cell_type.trial_study".to_owned(),
            "cell_type.phenotype_observation".to_owned(),
            "cell_type.ontology_vocabulary".to_owned(),
        ])
    );
    let answer = &doc["components"]["schemas"]["CompositionAnswer"];
    for field in [
        "answerId",
        "question",
        "answer",
        "trialCode",
        "evidence",
        "meta",
    ] {
        assert!(
            answer["properties"].get(field).is_some(),
            "CompositionAnswer must expose {field}"
        );
    }
    let meta = &doc["components"]["schemas"]["CompositionAnswerMeta"];
    assert_eq!(
        meta["properties"]["cellType"]["const"],
        bij_cell_retrieval::CELL_TYPE_ID
    );
    assert_eq!(
        meta["properties"]["schemaVersion"]["const"],
        bij_cell_retrieval::COMPOSITION_SCHEMA
    );
    // Both answer endpoints serve either versioned shape; the seedlot shape
    // stays first so existing consumers keep working.
    for path in ["/api/v2/reevu/answers", "/api/v2/reevu/answers/{answerId}"] {
        let get = &doc["paths"][path]["post"];
        let get = if get.is_null() {
            &doc["paths"][path]["get"]
        } else {
            get
        };
        let one_of = get["responses"]["200"]["content"]["application/json"]["schema"]["oneOf"]
            .as_array()
            .unwrap_or_else(|| panic!("{path} 200 must be a oneOf of both answer shapes"));
        let refs: BTreeSet<&str> = one_of
            .iter()
            .map(|variant| variant["$ref"].as_str().expect("ref variant"))
            .collect();
        assert_eq!(
            refs,
            BTreeSet::from([
                "#/components/schemas/Answer",
                "#/components/schemas/CompositionAnswer",
                "#/components/schemas/SelectionAnswer",
            ]),
            "{path} 200 must serve all three versioned shapes"
        );
    }
}

#[test]
fn documented_selection_contract_matches_the_cell() {
    let doc = load_doc();
    // The additive versioned shape: verdict, subject, trial, observation,
    // and variable facts with honest three-state provenance.
    let item = &doc["components"]["schemas"]["SelectionEvidenceItem"];
    for field in [
        "evidenceId",
        "kind",
        "publicId",
        "code",
        "sourceCellType",
        "sourceEndpoint",
        "sourceSchema",
        "responseDigest",
        "unresolved",
    ] {
        assert!(
            item["properties"].get(field).is_some(),
            "SelectionEvidenceItem must expose {field}"
        );
    }
    let kinds: BTreeSet<String> = item["properties"]["kind"]["enum"]
        .as_array()
        .expect("kind enum")
        .iter()
        .map(|value| value.as_str().expect("string kind").to_owned())
        .collect();
    assert_eq!(
        kinds,
        BTreeSet::from([
            "verdict".to_owned(),
            "cross".to_owned(),
            "accession".to_owned(),
            "trial".to_owned(),
            "study".to_owned(),
            "observation".to_owned(),
            "variable".to_owned(),
        ])
    );
    let cells: BTreeSet<String> = item["properties"]["sourceCellType"]["enum"]
        .as_array()
        .expect("cell enum")
        .iter()
        .map(|value| value.as_str().expect("string cell").to_owned())
        .collect();
    assert_eq!(
        cells,
        BTreeSet::from([
            "cell_type.breeding_record".to_owned(),
            "cell_type.germplasm_passport".to_owned(),
            "cell_type.trial_study".to_owned(),
            "cell_type.phenotype_observation".to_owned(),
            "cell_type.ontology_vocabulary".to_owned(),
        ])
    );
    let answer = &doc["components"]["schemas"]["SelectionAnswer"];
    for field in [
        "answerId",
        "question",
        "answer",
        "verdictCode",
        "evidence",
        "meta",
    ] {
        assert!(
            answer["properties"].get(field).is_some(),
            "SelectionAnswer must expose {field}"
        );
    }
    let meta = &doc["components"]["schemas"]["SelectionAnswerMeta"];
    assert_eq!(
        meta["properties"]["cellType"]["const"],
        bij_cell_retrieval::CELL_TYPE_ID
    );
    assert_eq!(
        meta["properties"]["schemaVersion"]["const"],
        bij_cell_retrieval::SELECTION_SCHEMA
    );
}
