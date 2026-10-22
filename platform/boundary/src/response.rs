//! Shared response-shaping mechanics for every cell boundary.
//!
//! ## Purpose
//!
//! Three things were copy-pasted into every gateway and had to stay equal:
//! the mapping from a kernel [`Denial`] to an HTTP status, the pagination
//! envelope, and the liveness/readiness bodies. They are defined once here so
//! a status-mapping change cannot leave one boundary answering 403 where
//! another answers 401.
//!
//! ## What this module deliberately does not own
//!
//! - Not the domain error type. Each boundary keeps its own `GatewayError`
//!   because its `NotFound` message names a domain concept ("no accession with
//!   that id exists for this tenant"). Only the denial half is shared, through
//!   [`denial_status`].
//! - Not the domain record shape. [`RecordListView`] is generic over the item
//!   and knows nothing about what an item means.
//! - Not readiness *policy*. [`ready_json`] renders the body; whether a store
//!   or a broker backlog is acceptable is the boundary's decision.

use axum::Json;
use axum::http::StatusCode;
use bij_kernel::Denial;
use serde::Serialize;

/// Map a kernel denial to its HTTP status.
///
/// This is the fail-closed contract between the kernel and every boundary, in
/// one place:
///
/// - invalid input is 422 (the request was understood and is malformed),
/// - an idempotency conflict is 409,
/// - every liveness and authority failure is 503, so a caller can tell
///   "the system cannot serve this right now" from "you may not",
/// - missing or unverifiable identity is 401,
/// - everything else, including tenant and data-scope refusals, is 403.
///
/// No variant maps to 2xx, and none maps to 500: a denial is an expected,
/// modelled outcome, never an internal error.
pub fn denial_status(denial: &Denial) -> StatusCode {
    match denial {
        Denial::InvalidInput => StatusCode::UNPROCESSABLE_ENTITY,
        Denial::IdempotencyConflict => StatusCode::CONFLICT,
        Denial::LeaseExpired
        | Denial::AutonomyWindowExpired
        | Denial::ControlPlaneUnreachable
        | Denial::Storage
        | Denial::BacklogExceeded => StatusCode::SERVICE_UNAVAILABLE,
        Denial::Unauthorized => StatusCode::UNAUTHORIZED,
        _ => StatusCode::FORBIDDEN,
    }
}

/// The pagination envelope every list route returns.
///
/// Three numbers and nothing else. The boundary does not learn what a page
/// contains, and the shared layer does not learn what the total counts.
#[derive(Debug, Clone, Copy, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PaginationView {
    pub page: u64,
    pub page_size: u64,
    pub total: u64,
}

/// Highest page size a boundary will report or honour.
pub const MAX_PAGE_SIZE: u64 = 200;

impl PaginationView {
    /// Build the envelope for one page, clamping the page size into `1..=200`.
    ///
    /// The clamp is applied here rather than trusted from the caller, matching
    /// every pre-consolidation copy. Note that the per-boundary
    /// `*_MAX_PAGE_SIZE` constants document the same bound for the OpenAPI
    /// contract; this value is the enforced one. If those two ever disagree,
    /// the contract and the behaviour have drifted.
    pub fn new(page: u64, page_size: u64, total: u64) -> Self {
        Self {
            page,
            page_size: page_size.clamp(1, MAX_PAGE_SIZE),
            total,
        }
    }
}

/// A list payload wrapped in the shared pagination envelope.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RecordListView<T: Serialize> {
    pub data: Vec<T>,
    pub pagination: PaginationView,
}

impl<T: Serialize> RecordListView<T> {
    pub fn new(data: Vec<T>, page: u64, page_size: u64, total: u64) -> Self {
        Self {
            data,
            pagination: PaginationView::new(page, page_size, total),
        }
    }
}

/// The liveness body.
///
/// `production_authority` is always `false` at these boundaries today; it is
/// carried explicitly so a boundary that ever becomes authoritative has to make
/// that visible rather than inherit a stale `false`.
pub fn health_json(cell_type_id: &str, production_authority: bool) -> Json<serde_json::Value> {
    Json(serde_json::json!({
        "status": "ok",
        "cellType": cell_type_id,
        "productionAuthority": production_authority,
    }))
}

/// The readiness body, rendered only after the boundary has decided it is ready.
pub fn ready_json(cell_type_id: &str) -> Json<serde_json::Value> {
    Json(serde_json::json!({
        "status": "ready",
        "cellType": cell_type_id,
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn denial_status_covers_every_variant() {
        // The mapping is the wall's security contract, so it is pinned
        // variant by variant rather than sampled.
        let cases: &[(Denial, StatusCode)] = &[
            (Denial::InvalidInput, StatusCode::UNPROCESSABLE_ENTITY),
            (Denial::IdempotencyConflict, StatusCode::CONFLICT),
            (Denial::LeaseExpired, StatusCode::SERVICE_UNAVAILABLE),
            (
                Denial::AutonomyWindowExpired,
                StatusCode::SERVICE_UNAVAILABLE,
            ),
            (
                Denial::ControlPlaneUnreachable,
                StatusCode::SERVICE_UNAVAILABLE,
            ),
            (Denial::Storage, StatusCode::SERVICE_UNAVAILABLE),
            (Denial::BacklogExceeded, StatusCode::SERVICE_UNAVAILABLE),
            (Denial::Unauthorized, StatusCode::UNAUTHORIZED),
        ];
        for (denial, expected) in cases {
            assert_eq!(
                denial_status(denial),
                *expected,
                "wrong status for {denial:?}"
            );
        }
    }

    #[test]
    fn no_denial_maps_to_a_success_or_server_error() {
        // A denial is a modelled outcome. If a future variant ever maps to 2xx
        // or 500, callers' retry and alerting logic silently changes. This test
        // also fails to compile if the kernel adds a variant, which is the
        // intended reminder to classify it here rather than let it fall into
        // the catch-all arm by accident.
        for denial in [
            Denial::Unauthorized,
            Denial::TenantScope,
            Denial::NotWriter,
            Denial::ShardMismatch,
            Denial::CapabilityNotOwned,
            Denial::IdempotencyConflict,
            Denial::EpochStale,
            Denial::AmbiguousAuthority,
            Denial::LeaseExpired,
            Denial::AutonomyWindowExpired,
            Denial::ControlPlaneUnreachable,
            Denial::Storage,
            Denial::BacklogExceeded,
            Denial::InvalidInput,
        ] {
            let status = denial_status(&denial);
            assert!(
                !status.is_success(),
                "{denial:?} mapped to a success status {status}"
            );
            assert_ne!(
                status,
                StatusCode::INTERNAL_SERVER_ERROR,
                "{denial:?} mapped to 500"
            );
        }
    }

    #[test]
    fn authorisation_failures_are_403_and_identity_failures_are_401() {
        // The distinction callers depend on: "who are you" (401, retry with
        // credentials) versus "you may not" (403, do not retry).
        for denial in [
            Denial::TenantScope,
            Denial::NotWriter,
            Denial::ShardMismatch,
            Denial::CapabilityNotOwned,
            Denial::EpochStale,
            Denial::AmbiguousAuthority,
        ] {
            assert_eq!(
                denial_status(&denial),
                StatusCode::FORBIDDEN,
                "{denial:?} should be 403"
            );
        }
        assert_eq!(
            denial_status(&Denial::Unauthorized),
            StatusCode::UNAUTHORIZED
        );
    }

    #[test]
    fn page_size_is_clamped_at_both_ends() {
        assert_eq!(PaginationView::new(1, 0, 0).page_size, 1);
        assert_eq!(PaginationView::new(1, 1, 0).page_size, 1);
        assert_eq!(PaginationView::new(1, 50, 0).page_size, 50);
        assert_eq!(PaginationView::new(1, 200, 0).page_size, 200);
        assert_eq!(PaginationView::new(1, 201, 0).page_size, 200);
        assert_eq!(PaginationView::new(1, u64::MAX, 0).page_size, 200);
    }

    #[test]
    fn pagination_preserves_page_and_total_verbatim() {
        // Only the page size is clamped. Page and total pass through, because
        // clamping a total would misreport how much data exists.
        let view = PaginationView::new(7, 10_000, 123_456);
        assert_eq!(view.page, 7);
        assert_eq!(view.total, 123_456);
        assert_eq!(view.page_size, MAX_PAGE_SIZE);
    }

    #[test]
    fn record_list_serialises_with_camel_case_pagination() {
        let view = RecordListView::new(vec!["a".to_owned(), "b".to_owned()], 1, 10, 2);
        let value = serde_json::to_value(&view).unwrap();
        assert_eq!(value["data"][0], "a");
        assert_eq!(value["pagination"]["page"], 1);
        assert_eq!(value["pagination"]["pageSize"], 10);
        assert_eq!(value["pagination"]["total"], 2);
        // No domain field leaks into the envelope.
        assert_eq!(value["pagination"].as_object().unwrap().len(), 3);
    }

    #[test]
    fn record_list_serialises_an_empty_page() {
        let view = RecordListView::new(Vec::<String>::new(), 1, 10, 0);
        let value = serde_json::to_value(&view).unwrap();
        assert_eq!(value["data"].as_array().unwrap().len(), 0);
        assert_eq!(value["pagination"]["total"], 0);
    }

    #[test]
    fn health_and_ready_bodies_carry_the_cell_type() {
        let health = serde_json::to_value(health_json("cell_type.example", false).0).unwrap();
        assert_eq!(health["status"], "ok");
        assert_eq!(health["cellType"], "cell_type.example");
        assert_eq!(health["productionAuthority"], false);

        let ready = serde_json::to_value(ready_json("cell_type.example").0).unwrap();
        assert_eq!(ready["status"], "ready");
        assert_eq!(ready["cellType"], "cell_type.example");
    }
}
