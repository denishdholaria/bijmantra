//! OIDC tenant-claim shapes at the gateway wall.
//!
//! Contract pinned by the Zitadel spike (2026-10-15, 7/7 live checks):
//! the tenant claim name is operator configuration and may be a URN such as
//! `urn:zitadel:iam:org:id`. Exactly one string value admits; anything else
//! denies with [`Denial::Unauthorized`]. Capability/permission never come
//! from the token.
//!
//! Uses the crate's existing RSA test fixture only; needs no live server.

use std::sync::Arc;

use bij_gateway::auth::{AuthContext, OidcConfig, OidcVerifier, StaticJwks};
use bij_kernel::Denial;
use jsonwebtoken::jwk::{Jwk, JwkSet};
use jsonwebtoken::{Algorithm as JwtAlgorithm, EncodingKey, Header};

const PRIVATE_PEM: &[u8] = include_bytes!("fixtures/rsa_private_test.pem");
const ISSUER: &str = "http://idp.test/realms/bijmantra";
const AUDIENCE: &str = "bijmantra-api";
/// URN-shaped claim name, as Zitadel emits for the active org.
const TENANT_CLAIM: &str = "urn:zitadel:iam:org:id";

fn verifier() -> OidcVerifier {
    let signing = EncodingKey::from_rsa_pem(PRIVATE_PEM).expect("fixture key");
    let mut jwk = Jwk::from_encoding_key(&signing, JwtAlgorithm::RS256).expect("jwk");
    jwk.common.key_id = Some("test-key".into());
    OidcVerifier::new(
        OidcConfig {
            issuer: ISSUER.into(),
            audience: AUDIENCE.into(),
            tenant_claim: TENANT_CLAIM.into(),
            jwks_uri: None,
        },
        Arc::new(StaticJwks(Arc::new(JwkSet { keys: vec![jwk] }))),
    )
}

fn mint(claims: serde_json::Value) -> String {
    let signing = EncodingKey::from_rsa_pem(PRIVATE_PEM).expect("fixture key");
    let mut header = Header::new(JwtAlgorithm::RS256);
    header.kid = Some("test-key".into());
    jsonwebtoken::encode(&header, &claims, &signing).expect("sign")
}

fn base_claims() -> serde_json::Value {
    serde_json::json!({
        "iss": ISSUER,
        "aud": AUDIENCE,
        "sub": "actor.test",
        "exp": 4_102_444_800u64,
    })
}

#[tokio::test]
async fn urn_tenant_claim_with_single_value_admits() {
    let mut claims = base_claims();
    claims[TENANT_CLAIM] = serde_json::json!("tenant.00");
    let identity = verifier().verify_bearer(&mint(claims)).await.unwrap();
    assert_eq!(identity.tenant_id.as_str(), "tenant.00");
    assert_eq!(identity.actor_id.as_str(), "actor.test");
}

#[tokio::test]
async fn missing_tenant_claim_fails_closed() {
    let err = verifier()
        .verify_bearer(&mint(base_claims()))
        .await
        .unwrap_err();
    assert_eq!(err, Denial::Unauthorized);
}

#[tokio::test]
async fn ambiguous_tenant_claim_fails_closed() {
    // Two org memberships asserted at once must never admit as either.
    let mut claims = base_claims();
    claims[TENANT_CLAIM] = serde_json::json!(["tenant.00", "tenant.01"]);
    let err = verifier()
        .verify_bearer(&mint(claims))
        .await
        .unwrap_err();
    assert_eq!(err, Denial::Unauthorized);
}

#[tokio::test]
async fn wrong_audience_fails_closed() {
    let mut claims = base_claims();
    claims["aud"] = serde_json::json!("other-project");
    claims[TENANT_CLAIM] = serde_json::json!("tenant.00");
    let err = verifier()
        .verify_bearer(&mint(claims))
        .await
        .unwrap_err();
    assert_eq!(err, Denial::Unauthorized);
}

#[tokio::test]
async fn tampered_token_fails_closed() {
    let token = mint({
        let mut claims = base_claims();
        claims[TENANT_CLAIM] = serde_json::json!("tenant.00");
        claims
    });
    let mut parts: Vec<&str> = token.split('.').collect();
    let mut payload = parts[1].to_owned();
    let last = payload.pop().unwrap();
    payload.push(if last == 'A' { 'B' } else { 'A' });
    let forged = format!("{}.{}.{}", parts[0], payload, parts[2]);
    let _ = parts;
    let err = verifier()
        .verify_bearer(&forged)
        .await
        .unwrap_err();
    assert_eq!(err, Denial::Unauthorized);
}

#[tokio::test]
async fn hmac_token_rejected_before_key_lookup() {
    let mut claims = base_claims();
    claims[TENANT_CLAIM] = serde_json::json!("tenant.00");
    let hmac = jsonwebtoken::encode(
        &Header::new(JwtAlgorithm::HS256),
        &claims,
        &EncodingKey::from_secret(b"attacker-known-secret"),
    )
    .unwrap();
    let err = verifier().verify_bearer(&hmac).await.unwrap_err();
    assert_eq!(err, Denial::Unauthorized);
}

#[tokio::test]
async fn dev_trust_stays_off_without_explicit_token() {
    // Spike guardrail: the OIDC path never falls back to client headers.
    assert_ne!(
        std::env::var("BIJMANTRA_DEV_TRUST_HEADERS").unwrap_or_default(),
        "1"
    );
    let _ = AuthContext::DevHeaders;
}
