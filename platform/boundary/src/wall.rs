//! Shared L6 wall utilities: the boundary envelope every cell gateway uses.
//!
//! One correlation/metrics middleware and one error envelope across all cell
//! boundaries keeps the observability surface uniform: every response carries
//! an `x-request-id`, denials carry `x-denial-code`, and no boundary logs
//! headers or bodies (token redaction by construction).

use std::sync::Arc;

use axum::Json;
use axum::http::HeaderValue;
use axum::middleware::Next;
use axum::response::{IntoResponse, Response};
use serde::Serialize;
use uuid::Uuid;

use crate::metrics::Metrics;

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ErrorBody {
    pub success: bool,
    pub error: ErrorDetail,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ErrorDetail {
    pub code: &'static str,
    pub message: String,
}

/// Build a denial response carrying the stable code in both the body and the
/// `x-denial-code` header, so middleware and operators can join a denial to
/// its counter without parsing bodies.
pub fn denial_response(
    status: axum::http::StatusCode,
    code: &'static str,
    message: String,
) -> Response {
    let mut response = (
        status,
        Json(ErrorBody {
            success: false,
            error: ErrorDetail { code, message },
        }),
    )
        .into_response();
    if let Ok(value) = HeaderValue::from_str(code) {
        response.headers_mut().insert("x-denial-code", value);
    }
    response
}

/// Uniform request correlation plus bounded observability. The `metrics`
/// argument carries the boundary's counters (bounded labels only).
pub async fn correlation_metrics(
    metrics: Arc<Metrics>,
    request: axum::extract::Request,
    next: Next,
) -> Response {
    let id = request
        .headers()
        .get("x-request-id")
        .and_then(|value| value.to_str().ok())
        .filter(|value| is_safe_correlation_id(value))
        .map(str::to_owned)
        .unwrap_or_else(|| Uuid::now_v7().to_string());
    let method = request.method().to_string();
    let route = request
        .extensions()
        .get::<axum::extract::MatchedPath>()
        .map(|matched| matched.as_str().to_owned())
        .unwrap_or_else(|| request.uri().path().to_owned());
    let mut response = next.run(request).await;
    if let Ok(value) = HeaderValue::from_str(&id) {
        response.headers_mut().insert("x-request-id", value);
    }
    let status = response.status().as_u16();
    let denial_code = response
        .headers()
        .get("x-denial-code")
        .and_then(|value| value.to_str().ok())
        .map(str::to_owned);
    metrics.record_request(&method, &route, status, denial_code.as_deref());
    response
}

fn is_safe_correlation_id(value: &str) -> bool {
    !value.is_empty()
        && value.len() <= 128
        && value
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_' | b'.'))
}
