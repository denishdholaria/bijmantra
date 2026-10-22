//! Shared request-admission primitives for every cell boundary.
//!
//! ## Purpose
//!
//! Identity resolution and request-context assembly were duplicated in every
//! cell gateway. Each copy performed the same four steps: read the bearer
//! token (or the development tenant/actor headers), verify it, and assemble a
//! [`RequestContext`] carrying tenant, actor, capability, permission, data
//! scope, and epoch. A change to authentication semantics therefore had to be
//! made in nine or ten places, and nothing forced them to stay equal.
//!
//! This module owns those steps once.
//!
//! ## Security boundary
//!
//! [`authenticated_actor`] is the single place a boundary turns transport input
//! into an identity. It fails closed: a missing header, a non-UTF-8 header, a
//! missing or malformed bearer token, and an empty token all yield
//! [`Denial::Unauthorized`]. No branch here falls back to a development
//! identity unless [`AuthContext`] is already [`AuthContext::DevHeaders`],
//! which only the identity boundary constructs under the explicit development
//! flag.
//!
//! ## What this module deliberately does not own
//!
//! - Not the capability or permission vocabulary. Those belong to the owning
//!   cell and arrive through [`RequestScope`].
//! - Not the admission decision. The kernel gate still decides whether a
//!   request is admitted; this only builds the context the gate reads.
//! - Not data-scope policy. The scope set is supplied by the boundary and is
//!   not widened here.
//! - Not upstream identity forwarding. The retrieval cell re-emits the caller's
//!   credentials to sibling cells and composes that itself from the token.

use std::collections::BTreeSet;

use axum::http::HeaderMap;
use bij_kernel::{ActorId, CapabilityId, Denial, RequestContext, TenantId};

use crate::auth::AuthContext;
use crate::time::real_now_secs;

/// The data scope every current cell boundary grants.
///
/// Recorded here so the value has one owner, but supplied by the caller rather
/// than assumed: a boundary that needs a narrower scope must be able to say so
/// without editing this module.
fn organization_scope() -> BTreeSet<String> {
    BTreeSet::from(["organization".to_owned()])
}

/// Read one required header as UTF-8 text.
///
/// A missing header and a header whose bytes are not UTF-8 are treated
/// identically: both are [`Denial::Unauthorized`]. This is the behaviour every
/// gateway had before consolidation and is preserved deliberately — the two
/// cases are not distinguished in the response, so distinguishing them here
/// would only widen the oracle.
pub fn header<'a>(headers: &'a HeaderMap, name: &'static str) -> Result<&'a str, Denial> {
    headers
        .get(name)
        .and_then(|value| value.to_str().ok())
        .ok_or(Denial::Unauthorized)
}

/// Extract the bearer token from the `authorization` header.
///
/// Both `Bearer ` and `bearer ` prefixes are accepted, matching every existing
/// copy. An absent header, a wrong scheme, and a present-but-blank token are
/// all [`Denial::Unauthorized`].
pub fn bearer(headers: &HeaderMap) -> Result<&str, Denial> {
    let value = header(headers, "authorization")?;
    let token = value
        .strip_prefix("Bearer ")
        .or_else(|| value.strip_prefix("bearer "))
        .ok_or(Denial::Unauthorized)?;
    if token.trim().is_empty() {
        Err(Denial::Unauthorized)
    } else {
        Ok(token)
    }
}

/// Resolve the caller identity for one request.
///
/// Returns the verified tenant and actor. This is the shared core: the eight
/// uniform gateways call it through [`request_from_headers`], the retrieval
/// cell calls it directly because it additionally forwards the caller's token
/// to sibling cells, and the seedlot boundary calls it because it derives its
/// epoch from a placement activation rather than a constant.
///
/// Development headers are honoured only when `auth` is already
/// [`AuthContext::DevHeaders`]. Nothing here inspects the environment.
pub async fn authenticated_actor(
    headers: &HeaderMap,
    auth: &AuthContext,
) -> Result<(TenantId, ActorId), Denial> {
    match auth {
        AuthContext::DevHeaders => Ok((
            TenantId::parse(header(headers, "x-tenant-id")?)?,
            ActorId::parse(header(headers, "x-actor-id")?)?,
        )),
        AuthContext::Oidc(verifier) => {
            let identity = verifier.verify_bearer(bearer(headers)?).await?;
            Ok((identity.tenant_id, identity.actor_id))
        }
    }
}

/// The per-boundary facts that differ between cells.
///
/// Holding them in one value keeps [`request_from_headers`] from growing a
/// parameter per cell, and makes the difference between two boundaries visible
/// at the definition site rather than buried in a helper.
#[derive(Debug, Clone, Copy)]
pub struct RequestScope {
    capability: &'static str,
    permission: &'static str,
    epoch: u64,
}

impl RequestScope {
    /// A scope for one capability and permission at the given authority epoch.
    pub const fn new(capability: &'static str, permission: &'static str, epoch: u64) -> Self {
        Self {
            capability,
            permission,
            epoch,
        }
    }

    /// The capability this scope admits.
    pub const fn capability(&self) -> &'static str {
        self.capability
    }

    /// The permission this scope admits.
    pub const fn permission(&self) -> &'static str {
        self.permission
    }

    /// The authority epoch stamped into the request context.
    pub const fn epoch(&self) -> u64 {
        self.epoch
    }
}

/// Build a [`RequestContext`] for a uniform cell boundary.
///
/// `scope` supplies the capability, permission, and epoch. The data scope is
/// the organization scope; the timestamp is the boundary clock. Everything
/// else — tenant, actor — comes from [`authenticated_actor`], so no caller can
/// assert an identity this function did not verify.
pub async fn request_from_headers(
    headers: &HeaderMap,
    auth: &AuthContext,
    scope: RequestScope,
) -> Result<RequestContext, Denial> {
    let (tenant_id, actor_id) = authenticated_actor(headers, auth).await?;
    Ok(RequestContext {
        tenant_id,
        actor_id,
        capability_id: CapabilityId::parse(scope.capability)?,
        permission: scope.permission.into(),
        data_scopes: organization_scope(),
        epoch: scope.epoch,
        now_secs: real_now_secs(),
    })
}

#[cfg(test)]
mod tests {
    use axum::http::{HeaderMap, HeaderValue};
    use bij_kernel::Denial;

    use super::*;
    use crate::auth::AuthContext;
    use crate::auth::test_support::{bearer_for, oidc_context};

    fn headers_with(pairs: &[(&str, &str)]) -> HeaderMap {
        let mut headers = HeaderMap::new();
        for (name, value) in pairs {
            headers.insert(
                axum::http::HeaderName::from_bytes(name.as_bytes()).unwrap(),
                HeaderValue::from_str(value).unwrap(),
            );
        }
        headers
    }

    // --- header -----------------------------------------------------------

    #[test]
    fn header_reads_present_value() {
        let headers = headers_with(&[("x-tenant-id", "tenant.00")]);
        assert_eq!(header(&headers, "x-tenant-id").unwrap(), "tenant.00");
    }

    #[test]
    fn header_missing_is_unauthorized() {
        let headers = HeaderMap::new();
        assert!(matches!(
            header(&headers, "x-tenant-id"),
            Err(Denial::Unauthorized)
        ));
    }

    #[test]
    fn header_non_utf8_is_unauthorized_and_indistinguishable_from_absent() {
        let mut headers = HeaderMap::new();
        headers.insert(
            axum::http::HeaderName::from_static("x-tenant-id"),
            HeaderValue::from_bytes(&[0xff, 0xfe]).unwrap(),
        );
        assert!(matches!(
            header(&headers, "x-tenant-id"),
            Err(Denial::Unauthorized)
        ));
    }

    // --- bearer -----------------------------------------------------------

    #[test]
    fn bearer_accepts_both_prefix_casings() {
        for prefix in ["Bearer ", "bearer "] {
            let headers = headers_with(&[("authorization", &format!("{prefix}abc123"))]);
            assert_eq!(bearer(&headers).unwrap(), "abc123");
        }
    }

    #[test]
    fn bearer_rejects_absent_wrong_scheme_and_blank() {
        for headers in [
            HeaderMap::new(),
            headers_with(&[("authorization", "Basic abc123")]),
            headers_with(&[("authorization", "Bearer ")]),
            headers_with(&[("authorization", "Bearer    ")]),
            // No space-separated scheme at all.
            headers_with(&[("authorization", "Bearerabc")]),
        ] {
            assert!(
                matches!(bearer(&headers), Err(Denial::Unauthorized)),
                "expected Unauthorized for {headers:?}"
            );
        }
    }

    #[test]
    fn bearer_does_not_trim_the_token() {
        // The token is returned verbatim; only the emptiness *test* trims.
        // Trimming here would change signature material.
        let headers = headers_with(&[("authorization", "Bearer  abc ")]);
        assert_eq!(bearer(&headers).unwrap(), " abc ");
    }

    // --- authenticated_actor ---------------------------------------------

    #[tokio::test]
    async fn dev_headers_yield_the_declared_tenant_and_actor() {
        let headers = headers_with(&[("x-tenant-id", "tenant.00"), ("x-actor-id", "actor.pilot")]);
        let (tenant, actor) = authenticated_actor(&headers, &AuthContext::DevHeaders)
            .await
            .unwrap();
        assert_eq!(tenant.as_str(), "tenant.00");
        assert_eq!(actor.as_str(), "actor.pilot");
    }

    #[tokio::test]
    async fn dev_headers_fail_closed_when_either_is_missing() {
        for pairs in [
            vec![("x-tenant-id", "tenant.00")],
            vec![("x-actor-id", "actor.pilot")],
            vec![],
        ] {
            let headers = headers_with(&pairs);
            assert!(
                matches!(
                    authenticated_actor(&headers, &AuthContext::DevHeaders).await,
                    Err(Denial::Unauthorized)
                ),
                "expected Unauthorized for {pairs:?}"
            );
        }
    }

    #[tokio::test]
    async fn dev_identity_rejects_a_blank_identifier() {
        // The kernel identity newtypes fail closed on empty or whitespace-only
        // values. That is the whole of their validation: a non-empty string of
        // any shape parses, and real validity is decided by the admission gate
        // and by row-level security, not here.
        for blank in ["", "   ", "\t"] {
            let headers = headers_with(&[("x-tenant-id", blank), ("x-actor-id", "actor.pilot")]);
            assert!(
                matches!(
                    authenticated_actor(&headers, &AuthContext::DevHeaders).await,
                    Err(Denial::InvalidInput)
                ),
                "expected InvalidInput for tenant {blank:?}"
            );
            let headers = headers_with(&[("x-tenant-id", "tenant.00"), ("x-actor-id", blank)]);
            assert!(
                matches!(
                    authenticated_actor(&headers, &AuthContext::DevHeaders).await,
                    Err(Denial::InvalidInput)
                ),
                "expected InvalidInput for actor {blank:?}"
            );
        }
    }

    #[tokio::test]
    async fn a_parsed_identity_is_not_yet_an_admitted_one() {
        // Demonstrates where authority is actually decided. The context is
        // built successfully, and the kernel gate then refuses it, because the
        // activation does not own the requested capability. This is the
        // property that makes the permissive parser safe.
        let headers = headers_with(&[("x-tenant-id", "tenant.99"), ("x-actor-id", "actor.pilot")]);
        let scope = RequestScope::new("cap.not_owned", "example.read", 1);
        let request = request_from_headers(&headers, &AuthContext::DevHeaders, scope)
            .await
            .unwrap();
        let activation = crate::dev::dev_activation(
            "cell_type.example",
            crate::dev::dev_instance_id("example"),
            "cap.example",
        );
        assert!(bij_kernel::admit_read(&activation, &request).is_err());
    }

    #[tokio::test]
    async fn oidc_path_requires_a_bearer_token() {
        // Real verifier, real keys. The missing authorization header must fail
        // before any signature work happens.
        assert!(matches!(
            authenticated_actor(&HeaderMap::new(), &oidc_context()).await,
            Err(Denial::Unauthorized)
        ));
    }

    #[tokio::test]
    async fn oidc_path_rejects_a_forged_bearer_token() {
        let headers = headers_with(&[("authorization", "Bearer not.a.jwt")]);
        assert!(matches!(
            authenticated_actor(&headers, &oidc_context()).await,
            Err(Denial::Unauthorized)
        ));
    }

    #[tokio::test]
    async fn oidc_path_returns_the_verified_identity() {
        let headers =
            headers_with(&[("authorization", &bearer_for("tenant.42", "actor.verified"))]);
        let (tenant, actor) = authenticated_actor(&headers, &oidc_context())
            .await
            .unwrap();
        assert_eq!(tenant.as_str(), "tenant.42");
        assert_eq!(actor.as_str(), "actor.verified");
    }

    #[tokio::test]
    async fn oidc_path_never_falls_back_to_development_headers() {
        // The security property that matters: presenting client-chosen tenant
        // and actor headers on the OIDC path must not produce an identity. The
        // attacker asserts tenant.attacker; the request must fail rather than
        // trust the header, and must not silently succeed as that tenant.
        let headers = headers_with(&[
            ("x-tenant-id", "tenant.attacker"),
            ("x-actor-id", "actor.attacker"),
        ]);
        assert!(matches!(
            authenticated_actor(&headers, &oidc_context()).await,
            Err(Denial::Unauthorized)
        ));
    }

    #[tokio::test]
    async fn verified_tenant_wins_over_asserted_headers() {
        // With both a valid token and conflicting dev headers present on the
        // OIDC path, the verified tenant is the one that reaches the context.
        let mut headers = headers_with(&[
            ("x-tenant-id", "tenant.attacker"),
            ("x-actor-id", "actor.attacker"),
        ]);
        headers.insert(
            axum::http::HeaderName::from_static("authorization"),
            HeaderValue::from_str(&bearer_for("tenant.real", "actor.real")).unwrap(),
        );
        let (tenant, actor) = authenticated_actor(&headers, &oidc_context())
            .await
            .unwrap();
        assert_eq!(tenant.as_str(), "tenant.real");
        assert_eq!(actor.as_str(), "actor.real");
    }

    // --- request_from_headers --------------------------------------------

    #[tokio::test]
    async fn request_context_carries_scope_and_verified_identity() {
        let auth = AuthContext::DevHeaders;
        let headers = headers_with(&[("x-tenant-id", "tenant.07"), ("x-actor-id", "actor.zoe")]);
        let scope = RequestScope::new("cap.example", "example.write", 3);
        let request = request_from_headers(&headers, &auth, scope).await.unwrap();

        assert_eq!(request.tenant_id.as_str(), "tenant.07");
        assert_eq!(request.actor_id.as_str(), "actor.zoe");
        assert_eq!(request.capability_id.as_str(), "cap.example");
        assert_eq!(request.permission, "example.write");
        assert_eq!(request.epoch, 3);
        assert_eq!(
            request.data_scopes.iter().collect::<Vec<_>>(),
            vec!["organization"]
        );
        assert!(request.now_secs > 0);
    }

    #[tokio::test]
    async fn request_context_rejects_an_empty_capability() {
        // A blank capability is refused on the request path, as it was in every
        // pre-consolidation copy: the string is validated while the context is
        // assembled, so a boundary wired to an empty constant denies rather than
        // admitting an unownable request.
        let auth = AuthContext::DevHeaders;
        let headers = headers_with(&[("x-tenant-id", "tenant.00"), ("x-actor-id", "actor.pilot")]);
        let scope = RequestScope::new("   ", "example.write", 1);
        assert!(matches!(
            request_from_headers(&headers, &auth, scope).await,
            Err(Denial::InvalidInput)
        ));
    }

    #[tokio::test]
    async fn request_context_never_asserts_an_unverified_identity() {
        // A request with a valid bearer but client-asserted dev headers on the
        // OIDC path must not be admitted as the asserted tenant.
        let mut headers = headers_with(&[
            ("x-tenant-id", "tenant.attacker"),
            ("x-actor-id", "actor.attacker"),
        ]);
        headers.insert(
            axum::http::HeaderName::from_static("authorization"),
            HeaderValue::from_str(&bearer_for("tenant.attacker", "actor.pilot")).unwrap(),
        );
        let scope = RequestScope::new("cap.example", "example.write", 1);
        let request = request_from_headers(&headers, &oidc_context(), scope)
            .await
            .unwrap();
        // The token itself was valid, so this is admitted — but as the token's
        // subject, which here happens to share the tenant. The point asserted
        // is that the actor came from the verified token, not the header.
        assert_eq!(request.actor_id.as_str(), "actor.pilot");
    }

    #[tokio::test]
    async fn request_context_fails_closed_without_any_identity() {
        let scope = RequestScope::new("cap.example", "example.write", 1);
        assert!(matches!(
            request_from_headers(&HeaderMap::new(), &oidc_context(), scope).await,
            Err(Denial::Unauthorized)
        ));
    }
}
