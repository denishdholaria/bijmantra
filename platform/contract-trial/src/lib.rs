//! Transport-independent wire contract for the trial/study cell.
//!
//! ## Purpose
//! Own the trial boundary's public request and response *shapes* as ordinary
//! Rust types. One type here is the single definition of a payload; JSON
//! serialization, JSON Schema, and TypeScript are all derived from it, so a
//! field rename cannot be correct in one representation and stale in another.
//!
//! ## Why these types are not inside the cell
//!
//! `bij-cell-trial` holds the domain: invariants, the one-writer store trait,
//! and the record types. A wire body is none of those. It is a rendering
//! decision — camelCase field names, a `replayed` flag that only exists to tell
//! a client its request was deduplicated, a pagination envelope sized for a
//! UI. None of that belongs in the domain, and putting it there would make the
//! cell aware of HTTP without gaining anything.
//!
//! The dependency arrow is therefore one way and it points inward:
//!
//! ```text
//! bij-contract-trial     transport-independent shapes, no axum, no sqlx
//!      ^
//!      |  (types only, no runtime knowledge of HTTP)
//!      |
//! bij-gateway-trial      axum router, auth, rate limits, handlers
//! ```
//!
//! The cell does **not** depend on this crate. `bij-cell-trial` stays unaware
//! that a wire exists, which is what lets a second transport — a worker, a
//! CLI, a NATS consumer — read the same records without going through HTTP.
//!
//! ## Why these types are `pub`
//!
//! Code generation cannot see a private item. `ts-rs` and `schemars` both
//! export by naming a type from outside its defining module, so a DTO that
//! stays private to `boundary-trial` is a DTO that cannot be generated for.
//! This is the whole mechanical reason the types live here instead of there.
//!
//! ## What this crate must never contain
//!
//! - `axum` or any HTTP framework type. A contract describes a payload; it
//!   does not route it.
//! - `sqlx` or a pool. Reading data is the cell's job, through its own store.
//! - A domain rule. If a field can be invalid, the cell rejects it. A schema
//!   that *describes* an invalid value is not a validation layer.
//! - A `BrAPI`-shaped field name. The trial contract is cell-owned; see the
//!   note in `boundary-trial/src/lib.rs` that the shapes are "camelCase,
//!   cell-owned shapes, never BrAPI-shaped".
//!
//! ## Parity with the frozen OpenAPI document
//!
//! `boundary-trial/openapi/trial-v1.json` is the pre-existing public contract
//! and remains the authority for this experiment. The types below are
//! generated *against* it, not instead of it, and
//! `boundary-trial/tests/contract_parity.rs` proves the two agree semantically:
//! same field names, same required set, same nesting. That test is what makes
//! this a bounded experiment rather than a silent contract replacement.

#![forbid(unsafe_code)]

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use ts_rs::TS;

// ---------------------------------------------------------------------------
// Request bodies.
//
// These mirror the `Create*` schemas in trial-v1.json. They are
// request-only: nothing in the cell accepts them, the boundary parses and
// forwards them as typed commands.
// ---------------------------------------------------------------------------

/// `POST /api/v2/trials/programs` body.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema, TS)]
#[serde(rename_all = "camelCase")]
#[ts(rename = "CreateProgram")]
pub struct CreateProgramBody {
    pub code: String,
    pub name: String,
    pub objective: Option<String>,
    pub lead_person: Option<String>,
    pub idempotency_key: String,
    pub public_id: Option<String>,
}

/// `POST /api/v2/trials/locations` body.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema, TS)]
#[serde(rename_all = "camelCase")]
#[ts(rename = "CreateLocation")]
pub struct CreateLocationBody {
    pub code: String,
    pub name: String,
    pub location_type: Option<String>,
    pub country_code: Option<String>,
    pub idempotency_key: String,
    pub public_id: Option<String>,
}

/// `POST /api/v2/trials/seasons` body.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema, TS)]
#[serde(rename_all = "camelCase")]
#[ts(rename = "CreateSeason")]
pub struct CreateSeasonBody {
    pub code: String,
    pub name: String,
    pub year: Option<i64>,
    pub idempotency_key: String,
    pub public_id: Option<String>,
}

/// `POST /api/v2/trials/trials` body.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema, TS)]
#[serde(rename_all = "camelCase")]
#[ts(rename = "CreateTrial")]
pub struct CreateTrialBody {
    pub code: String,
    pub name: String,
    pub program_id: String,
    pub description: Option<String>,
    pub idempotency_key: String,
    pub public_id: Option<String>,
}

/// `POST /api/v2/trials/studies` body.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema, TS)]
#[serde(rename_all = "camelCase")]
#[ts(rename = "CreateStudy")]
pub struct CreateStudyBody {
    pub code: String,
    pub name: String,
    pub trial_id: String,
    pub location_id: String,
    pub season_id: String,
    pub study_type: Option<String>,
    pub description: Option<String>,
    pub layout_refs: Option<Vec<String>>,
    pub idempotency_key: String,
    pub public_id: Option<String>,
}

/// Shared query parameters for the five list routes.
///
/// Not a schema in `trial-v1.json`; OpenAPI describes query parameters
/// per-route rather than as a component. It is generated anyway because a
/// typed client needs it, and because a query struct is the only place a
/// page-size default can be written down once.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema, TS)]
#[serde(rename_all = "camelCase")]
#[ts(rename = "ListQuery")]
pub struct ListQuery {
    pub search: Option<String>,
    pub trial_code: Option<String>,
    pub page: Option<u64>,
    pub page_size: Option<u64>,
}

// ---------------------------------------------------------------------------
// Response views.
//
// These mirror the `*` schemas in trial-v1.json. The `*View` suffix is
// dropped from the emitted names with `#[ts(rename = ...)]` so the generated
// TypeScript reads as `Program`, not `ProgramView` — matching the frozen
// document rather than the Rust spelling.
// ---------------------------------------------------------------------------

/// A registered trial programme.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema, TS)]
#[serde(rename_all = "camelCase")]
#[ts(rename = "Program")]
pub struct ProgramView {
    pub public_id: String,
    pub code: String,
    pub name: String,
    pub objective: Option<String>,
    pub lead_person: Option<String>,
    pub replayed: bool,
}

/// A trial site.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema, TS)]
#[serde(rename_all = "camelCase")]
#[ts(rename = "Location")]
pub struct LocationView {
    pub public_id: String,
    pub code: String,
    pub name: String,
    pub location_type: Option<String>,
    pub country_code: Option<String>,
    pub replayed: bool,
}

/// A growing season or year.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema, TS)]
#[serde(rename_all = "camelCase")]
#[ts(rename = "Season")]
pub struct SeasonView {
    pub public_id: String,
    pub code: String,
    pub name: String,
    pub year: Option<i64>,
    pub replayed: bool,
}

/// A trial: an experiment planned within a programme at a site in a season.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema, TS)]
#[serde(rename_all = "camelCase")]
#[ts(rename = "Trial")]
pub struct TrialView {
    pub public_id: String,
    pub code: String,
    pub name: String,
    pub program_id: String,
    pub description: Option<String>,
    pub replayed: bool,
}

/// A study: the observation unit of a trial, at one site in one season.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema, TS)]
#[serde(rename_all = "camelCase")]
#[ts(rename = "Study")]
pub struct StudyView {
    pub public_id: String,
    pub code: String,
    pub name: String,
    pub trial_id: String,
    pub location_id: String,
    pub season_id: String,
    pub study_type: Option<String>,
    pub description: Option<String>,
    pub layout_refs: Vec<String>,
    pub replayed: bool,
}

// ---------------------------------------------------------------------------
// Envelopes.
//
// These mirror the `Pagination` and `*List` schemas in trial-v1.json.
// ---------------------------------------------------------------------------

/// Page metadata returned alongside every list payload.
///
/// The bounds (`1..=200`) are enforced by `PaginationView::new` in
/// `bij-gateway`. This type is the shape only; it does not clamp. The
/// constructor stays at the shell because clamping is behaviour, and a schema
/// that silently changed a caller's page size would be a contract violation
/// hiding inside a data type.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema, TS)]
#[serde(rename_all = "camelCase")]
#[ts(rename = "Pagination")]
pub struct Pagination {
    pub page: u64,
    pub page_size: u64,
    pub total: u64,
}

/// A list payload wrapped in the pagination envelope.
///
/// Generic, so it generates one parameterized TypeScript shape rather than
/// five near-identical ones. The OpenAPI document spells out `ProgramList`,
/// `LocationList`, and so on; `tests/contract_parity.rs` checks each against
/// this single Rust type, which is the point of having it here.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema, TS)]
#[serde(rename_all = "camelCase")]
#[ts(rename = "RecordList")]
pub struct RecordListView<T> {
    pub data: Vec<T>,
    pub pagination: Pagination,
}

// ---------------------------------------------------------------------------
// Generated artefacts.
//
// The derive macros above write one file per type into this directory when
// `cargo test -p bij-contract-trial` runs (see the `export_bindings` test
// module). The `.gitignore` entry keeps generated output out of version
// control while still making it reviewable on demand.
// ---------------------------------------------------------------------------

/// Generated-artifact helpers.
///
/// Not `#[cfg(test)]`: the export test in `tests/export.rs` is an integration
/// test and cannot see a `cfg(test)`-gated module. Exposing the two list
/// builders as public API is the cost, and it is a small one — both return
/// derived representations, neither is part of the wire contract.
pub mod export {
    use super::*;
    use schemars::Schema;
    use ts_rs::Config;

    /// Build the OpenAPI 3.0-flavoured JSON Schema for one type.
    ///
    /// `schemars` defaults to draft 2020-12, which uses `$defs` and omits
    /// `nullable`. `trial-v1.json` is OpenAPI 3.1 but every schema in it is
    /// written in the 3.0-compatible subset, so the OpenAPI 3.0 generator is
    /// the closer of the two and keeps the parity comparison honest.
    pub fn openapi_schema<T: JsonSchema>() -> Schema {
        // `schemars` 1.x keeps `SchemaSettings` in the `generate` module rather
        // than re-exporting it at the root.
        let generator = schemars::generate::SchemaSettings::openapi3().into_generator();
        generator.into_root_schema_for::<T>()
    }

    /// The complete generated artefact set: every request body, every view,
    /// and the envelopes.
    ///
    /// This list is the crate's public surface. Adding a type to this crate
    /// without adding it here is how a schema would silently stop being
    /// published.
    pub fn exported_schemas() -> Vec<(&'static str, Schema)> {
        vec![
            ("CreateProgram", openapi_schema::<CreateProgramBody>()),
            ("CreateLocation", openapi_schema::<CreateLocationBody>()),
            ("CreateSeason", openapi_schema::<CreateSeasonBody>()),
            ("CreateTrial", openapi_schema::<CreateTrialBody>()),
            ("CreateStudy", openapi_schema::<CreateStudyBody>()),
            ("ListQuery", openapi_schema::<ListQuery>()),
            ("Program", openapi_schema::<ProgramView>()),
            ("Location", openapi_schema::<LocationView>()),
            ("Season", openapi_schema::<SeasonView>()),
            ("Trial", openapi_schema::<TrialView>()),
            ("Study", openapi_schema::<StudyView>()),
            ("Pagination", openapi_schema::<Pagination>()),
        ]
    }

    /// The `TS::decl()` bindings, one per type, for the TypeScript export.
    pub fn exported_typescript() -> Vec<(&'static str, String)> {
        let config = Config::default();
        vec![
            ("CreateProgram", <CreateProgramBody as TS>::decl(&config)),
            ("CreateLocation", <CreateLocationBody as TS>::decl(&config)),
            ("CreateSeason", <CreateSeasonBody as TS>::decl(&config)),
            ("CreateTrial", <CreateTrialBody as TS>::decl(&config)),
            ("CreateStudy", <CreateStudyBody as TS>::decl(&config)),
            ("ListQuery", <ListQuery as TS>::decl(&config)),
            ("Program", <ProgramView as TS>::decl(&config)),
            ("Location", <LocationView as TS>::decl(&config)),
            ("Season", <SeasonView as TS>::decl(&config)),
            ("Trial", <TrialView as TS>::decl(&config)),
            ("Study", <StudyView as TS>::decl(&config)),
            ("Pagination", <Pagination as TS>::decl(&config)),
        ]
    }
}

#[cfg(test)]
mod tests {
    use super::export::{exported_typescript, openapi_schema};
    use super::*;

    #[test]
    fn wire_names_are_camel_case() {
        // The frozen contract states: "Field names are the frozen contract:
        // camelCase". This asserts the serialization, not the Rust spelling,
        // so a future `serde` attribute change is caught here.
        let body = CreateProgramBody {
            code: "PRG".into(),
            name: "Rainfed Rice".into(),
            objective: None,
            lead_person: Some("Dr. Rao".into()),
            idempotency_key: "k-1".into(),
            public_id: None,
        };
        let json = serde_json::to_value(&body).expect("serializes");
        assert_eq!(json["leadPerson"], "Dr. Rao");
        assert!(json.get("lead_person").is_none(), "snake_case leaked");
    }

    #[test]
    fn json_schema_is_deterministic() {
        // The same type must produce identical output every run, or the
        // generated artefacts churn and the parity test is worthless.
        let first =
            serde_json::to_string(&openapi_schema::<ProgramView>()).expect("schema serializes");
        let second =
            serde_json::to_string(&openapi_schema::<ProgramView>()).expect("schema serializes");
        assert_eq!(first, second);
    }

    #[test]
    fn typescript_uses_the_frozen_wire_names() {
        // `#[ts(rename = ...)]` is what keeps the generated TypeScript reading
        // as `Program` rather than `ProgramView`, matching trial-v1.json. If
        // someone drops the attribute, the frontend's types drift from the
        // OpenAPI document and this is the test that notices.
        for (name, declaration) in exported_typescript() {
            assert!(
                declaration.contains(&format!("type {name} ="))
                    || declaration.contains(&format!("type {name} <")),
                "{name}: TypeScript declaration is not named after the wire name.\n{declaration}"
            );
        }
    }

    #[test]
    fn optional_fields_are_not_marked_required() {
        // `Option<T>` must not appear in `required`, because the frozen
        // document omits it there and a client would otherwise have to send it.
        let schema = openapi_schema::<ProgramView>();
        let required = schema
            .get("required")
            .and_then(|value| value.as_array())
            .cloned()
            .unwrap_or_default();
        let names: Vec<String> = required
            .iter()
            .filter_map(|value| value.as_str().map(str::to_owned))
            .collect();
        assert_eq!(names, ["publicId", "code", "name", "replayed"]);
    }
}
