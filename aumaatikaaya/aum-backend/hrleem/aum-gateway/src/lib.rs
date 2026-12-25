//! aum-gateway capability crate.
//!
//! Owner: BijMantra contributors.
//!
//! Concurrency note: in-memory stores and the OIDC JWKS cache in this crate use
//! `Arc<Mutex<...>>` (shared store handles). This is a deliberate, documented exception to
//! BRE-001 §6.1 for in-memory development stores; production uses `Pg*Store` adapters with
//! single ownership. See the engineering standard §6.1 and §23 for the exception record.

#![warn(missing_docs)]
use axum::extract::FromRequestParts;
use axum::http::StatusCode;
use axum::http::request::Parts;
use axum::response::{IntoResponse, Response};
use serde::Deserialize;
use uuid::Uuid;

/// Authenticated caller extracted from a validated JWT.
/// Tenant/organization membership is NOT resolved here; that remains an
/// explicit operator decision (see production foundation decision packet).
#[derive(Clone, Debug)]
pub struct AuthenticatedUser {
    /// Subject (user ID).
    pub subject: String,
    /// User email.
    pub email: String,
    /// Token issuer.
    pub issuer: String,
    /// Tenant claim value.
    pub tenant_claim: String,
    /// Resolved tenant ID.
    pub tenant_id: Option<Uuid>,
    /// User permissions.
    pub permissions: Vec<String>,
    /// Whether the user is an admin.
    pub is_admin: bool,
}

impl<S> FromRequestParts<S> for AuthenticatedUser
where
    S: Send + Sync,
{
    type Rejection = StatusCode;

    async fn from_request_parts(parts: &mut Parts, _state: &S) -> Result<Self, Self::Rejection> {
        parts
            .extensions
            .get::<AuthenticatedUser>()
            .cloned()
            .ok_or(StatusCode::UNAUTHORIZED)
    }
}

/// An HTTP error response stored out of line in route results.
pub struct HttpError(Box<Response>);

impl HttpError {
    /// Retain the status, headers, and body produced by a route's error mapping.
    pub fn new(response: impl IntoResponse) -> Self {
        Self::from(response.into_response())
    }
}

impl From<Response> for HttpError {
    fn from(response: Response) -> Self {
        Self(Box::new(response))
    }
}

impl From<StatusCode> for HttpError {
    fn from(status: StatusCode) -> Self {
        Self::new(status)
    }
}

impl IntoResponse for HttpError {
    fn into_response(self) -> Response {
        *self.0
    }
}

mod membership_recheck;
pub use membership_recheck::MembershipRecheck;

/// OIDC verification module.
pub mod oidc;
/// REST API route handlers.
pub mod routes;
/// Re-export of OIDC types.
pub use oidc::{OidcConfig, OidcVerifier, VerifiedIdentity};
/// Re-export of route handlers.
pub use routes::*;

/// Health check endpoint.
pub async fn health() -> impl IntoResponse {
    (StatusCode::OK, "ok")
}

#[derive(Deserialize)]
pub(crate) struct SwitchSessionRequest {
    session_id: Uuid,
}
