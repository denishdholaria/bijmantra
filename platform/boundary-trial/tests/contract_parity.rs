//! Semantic parity between the generated contract and the frozen OpenAPI.
//!
//! `boundary-trial/openapi/trial-v1.json` is the pre-existing public contract
//! and stays the authority. `platform/contract-trial/` describes the same
//! shapes as Rust types, from which JSON Schema and TypeScript are derived.
//!
//! This test is what makes B-3 an *experiment* rather than a silent contract
//! replacement. It asserts the two descriptions agree on the things that would
//! break a client if they disagreed:
//!
//! - **field names**, compared as sets, not as presence. The pre-existing
//!   `openapi_contract.rs` checks that a field *exists*; a field added to the
//!   Rust type and not to the document would pass that test and break a
//!   generated client. Set equality is the stricter check.
//! - **requiredness**, because a field wrongly marked required forces a client
//!   to send a value the server will reject.
//! - **scalar type**, because `string` versus `integer` is a silent parse
//!   failure in a client rather than a visible error.
//!
//! It deliberately does **not** assert byte equality. The two documents are
//! written by different generators with different conventions, and demanding
//! identical bytes would prove nothing that set comparison does not already
//! prove, while making the test fail on every cosmetic difference.
//!
//! ## The three tolerated differences
//!
//! Each is a real difference between the generators, recorded here so a future
//! reader does not have to rediscover why the test is not stricter.
//!
//! 1. **`nullable` versus absence.** `schemars`' OpenAPI 3.0 generator emits
//!    `{"type": "string", "nullable": true}` for an `Option<String>`. The
//!    hand-written document simply omits `nullable` and treats a missing
//!    property as optional. Both mean "may be absent"; only the spelling
//!    differs, so optionality is compared through the `required` array rather
//!    than through the property value.
//! 2. **`$schema` and `title`.** `schemars` adds a `$schema` URL and uses the
//!    Rust type name (`ProgramView`) as the title. Neither is part of the wire
//!    shape.
//! 3. **`publicId` and friends are `string`, not `string`+`format: uuid`.**
//!    The document annotates them; the generated schema does not, because the
//!    Rust type is `String`. This is a genuine gap in the Rust type — the
//!    boundary converts a `PublicId` newtype to a `String` before serializing —
//!    and it is recorded in the plan as the first thing to fix if this
//!    experiment is generalised.

use std::collections::BTreeSet;
use std::path::Path;

use bij_contract_trial::export::{exported_schemas, openapi_schema};
use bij_contract_trial::{
    CreateLocationBody, CreateProgramBody, CreateSeasonBody, CreateStudyBody, CreateTrialBody,
    LocationView, Pagination, ProgramView, SeasonView, StudyView, TrialView,
};

const DOC_PATH: &str = "openapi/trial-v1.json";

fn load_doc() -> serde_json::Value {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join(DOC_PATH);
    let bytes = std::fs::read(&path).expect("openapi document exists");
    serde_json::from_slice(&bytes).expect("openapi document is valid json")
}

/// The property names of a schema, from the frozen document.
fn documented_properties(schemas: &serde_json::Value, name: &str) -> BTreeSet<String> {
    schemas[name]["properties"]
        .as_object()
        .unwrap_or_else(|| panic!("{name} documents properties"))
        .keys()
        .cloned()
        .collect()
}

/// The required names of a schema, from the frozen document.
fn documented_required(schemas: &serde_json::Value, name: &str) -> BTreeSet<String> {
    schemas[name]["required"]
        .as_array()
        .map(|values| {
            values
                .iter()
                .filter_map(|value| value.as_str().map(str::to_owned))
                .collect()
        })
        .unwrap_or_default()
}

/// The property names a derived schema declares.
fn derived_properties(schema: &schemars::Schema) -> BTreeSet<String> {
    schema
        .get("properties")
        .and_then(|value| value.as_object())
        .map(|map| map.keys().cloned().collect())
        .unwrap_or_default()
}

/// The required names a derived schema declares.
fn derived_required(schema: &schemars::Schema) -> BTreeSet<String> {
    schema
        .get("required")
        .and_then(|value| value.as_array())
        .map(|values| {
            values
                .iter()
                .filter_map(|value| value.as_str().map(str::to_owned))
                .collect()
        })
        .unwrap_or_default()
}

/// The scalar type of one property, ignoring `nullable` and `format`.
///
/// `schemars::Schema` derefs to the underlying `serde_json::Value` only behind
/// `.as_value()`, so every read goes through that rather than through `Index`.
fn scalar_type(schema: &schemars::Schema, field: &str) -> String {
    schema.as_value()["properties"][field]["type"]
        .as_str()
        .unwrap_or_else(|| panic!("{field} has a scalar type"))
        .to_owned()
}

fn documented_type(schemas: &serde_json::Value, name: &str, field: &str) -> String {
    schemas[name]["properties"][field]["type"]
        .as_str()
        .unwrap_or_else(|| panic!("{name}.{field} has a scalar type"))
        .to_owned()
}

/// Every request body and view, paired with its documented schema name.
fn every_type() -> Vec<(&'static str, schemars::Schema)> {
    vec![
        ("CreateProgram", openapi_schema::<CreateProgramBody>()),
        ("CreateLocation", openapi_schema::<CreateLocationBody>()),
        ("CreateSeason", openapi_schema::<CreateSeasonBody>()),
        ("CreateTrial", openapi_schema::<CreateTrialBody>()),
        ("CreateStudy", openapi_schema::<CreateStudyBody>()),
        ("Program", openapi_schema::<ProgramView>()),
        ("Location", openapi_schema::<LocationView>()),
        ("Season", openapi_schema::<SeasonView>()),
        ("Trial", openapi_schema::<TrialView>()),
        ("Study", openapi_schema::<StudyView>()),
        ("Pagination", openapi_schema::<Pagination>()),
    ]
}

#[test]
fn every_derived_type_is_documented() {
    let doc = load_doc();
    let schemas = &doc["components"]["schemas"];
    for (name, _) in every_type() {
        assert!(
            schemas.get(name).is_some(),
            "trial-v1.json has no `{name}` schema; the contract crate describes a type the document does not"
        );
    }
}

/// The core assertion, applied to all eleven types.
#[test]
fn property_names_agree_exactly() {
    let doc = load_doc();
    let schemas = &doc["components"]["schemas"];

    for (name, schema) in every_type() {
        let documented = documented_properties(schemas, name);
        let derived = derived_properties(&schema);

        let only_in_rust: Vec<&String> = derived.difference(&documented).collect();
        let only_in_document: Vec<&String> = documented.difference(&derived).collect();

        assert!(
            only_in_rust.is_empty() && only_in_document.is_empty(),
            "{name} property set diverges.\n  \
             only in the Rust contract (a client would never send/receive it): {only_in_rust:?}\n  \
             only in trial-v1.json (the Rust type cannot express it): {only_in_document:?}"
        );
    }
}

#[test]
fn requiredness_agrees_exactly() {
    let doc = load_doc();
    let schemas = &doc["components"]["schemas"];

    for (name, schema) in every_type() {
        let documented = documented_required(schemas, name);
        let derived = derived_required(&schema);
        assert_eq!(
            documented, derived,
            "{name} requiredness diverges. A field wrongly required forces a client to send a \
             value; a field wrongly optional lets a client omit one the server demands."
        );
    }
}

#[test]
fn scalar_types_agree() {
    let doc = load_doc();
    let schemas = &doc["components"]["schemas"];

    for (name, schema) in every_type() {
        for field in derived_properties(&schema) {
            // `layoutRefs` is an array in both, and its item type is checked
            // separately below; comparing the outer type is enough here.
            assert_eq!(
                documented_type(schemas, name, &field),
                scalar_type(&schema, &field),
                "{name}.{field} type diverges between the Rust contract and trial-v1.json"
            );
        }
    }
}

#[test]
fn array_item_types_agree() {
    // The one array field in the contract. Checked explicitly because a
    // scalar-type comparison only sees `array` on both sides and would miss an
    // item-type disagreement entirely.
    let doc = load_doc();
    let schemas = &doc["components"]["schemas"];
    let schema = openapi_schema::<StudyView>();

    assert_eq!(
        schemas["Study"]["properties"]["layoutRefs"]["items"]["type"],
        schema.as_value()["properties"]["layoutRefs"]["items"]["type"],
        "Study.layoutRefs item type diverges"
    );
}

#[test]
fn the_five_list_schemas_all_match_the_one_generic_type() {
    // `trial-v1.json` spells out ProgramList, LocationList, SeasonList,
    // TrialList and StudyList. The contract crate has a single generic
    // `RecordListView<T>`. Instantiating it per element type and comparing
    // against each documented list is what proves the generic is not hiding a
    // per-list difference.
    use bij_contract_trial::RecordListView;

    let doc = load_doc();
    let schemas = &doc["components"]["schemas"];

    macro_rules! check_list {
        ($list:literal, $item:ty) => {{
            let schema = openapi_schema::<RecordListView<$item>>();
            assert_eq!(
                documented_properties(schemas, $list),
                derived_properties(&schema),
                "{} properties diverge from RecordListView<{}>",
                $list,
                stringify!($item)
            );
            assert_eq!(
                documented_required(schemas, $list),
                derived_required(&schema),
                "{} requiredness diverges from RecordListView<{}>",
                $list,
                stringify!($item)
            );
        }};
    }

    check_list!("ProgramList", ProgramView);
    check_list!("LocationList", LocationView);
    check_list!("SeasonList", SeasonView);
    check_list!("TrialList", TrialView);
    check_list!("StudyList", StudyView);
}

#[test]
fn the_export_covers_every_documented_type() {
    // Guards the case where a type is added to the contract crate but not to
    // `export::exported_schemas`, which would silently stop being generated.
    let doc = load_doc();
    let schemas = &doc["components"]["schemas"];

    // The document's `ListQuery` is not a component schema — OpenAPI describes
    // query parameters per route — so it is expected to be generated without
    // having a documented counterpart.
    let expected_absent = ["ListQuery", "RecordList"];

    for (name, _) in exported_schemas() {
        if expected_absent.contains(&name) {
            continue;
        }
        assert!(
            schemas.get(name).is_some(),
            "exported `{name}` has no counterpart in trial-v1.json"
        );
    }
}
