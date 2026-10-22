//! Provider-neutral OIDC/JWT verification at the L6 wall.
//!
//! ## Purpose
//! Build a trusted [`RequestContext`] from a verified Bearer JWT, or from
//! client-chosen `x-tenant-id` / `x-actor-id` headers only when an explicit
//! development profile is enabled. The token signature is checked against the
//! provider JWKS and `iss`, `aud`, `exp`, and the tenant claim are validated
//! against server-owned configuration before any cell command runs.
//!
//! ## Non-responsibilities
//! User, organization, and role persistence (the `identity_tenancy` cell is a
//! deferred decision), session management, and revocation lists. Capability,
//! permission, and data scope values come from the route and cell policy
//! constants, never from the token.
//!
//! ## Invariants
//! - A request is admitted only when the token signature validates against the
//!   provider JWKS and issuer, audience, expiry, and tenant membership all
//!   match server configuration; anything else denies with
//!   [`Denial::Unauthorized`].
//! - HMAC-signed tokens are rejected before any key lookup (alg-confusion
//!   guard); only asymmetric algorithms are accepted.
//! - Denial never echoes token contents or the token itself.
//! - A missing or ambiguous tenant membership fails closed.
//! - The remote JWKS fetch result is cached; a key absent after a refresh
//!   still denies.

use std::collections::BTreeMap;
use std::sync::Arc;

use bij_kernel::{ActorId, Denial, TenantId};
use jsonwebtoken::jwk::{AlgorithmParameters, Jwk, JwkSet};
use jsonwebtoken::{Algorithm, AlgorithmFamily, DecodingKey, Validation, decode, decode_header};
use serde::Deserialize;

/// Server-owned OIDC verification configuration (first adapter: the prototype
/// Keycloak realm, reachable at the configured issuer).
#[derive(Debug, Clone)]
pub struct OidcConfig {
    pub issuer: String,
    pub audience: String,
    /// Name of the claim that carries tenant membership on the access token.
    pub tenant_claim: String,
    /// When `Some`, the JWKS is fetched from this exact URL; when `None`, it is
    /// discovered from `{issuer}/.well-known/openid-configuration`.
    pub jwks_uri: Option<String>,
}

impl OidcConfig {
    /// Build the OIDC configuration from the environment.
    ///
    /// Every field follows the blank-means-absent rule in
    /// [`crate::env::optional_str`], so unset, empty, and whitespace-only all
    /// take the documented default. That rule already governed
    /// `BIJMANTRA_OIDC_JWKS_URI`; it now governs the rest of the struct, which
    /// removes a live inconsistency: `BIJMANTRA_OIDC_ISSUER=""` previously
    /// became the *empty string* as the expected issuer, while
    /// `BIJMANTRA_OIDC_JWKS_URI=""` correctly became "absent". Two fields of
    /// one security struct read the same condition in opposite ways.
    pub fn from_env() -> Self {
        Self {
            issuer: env_or("BIJMANTRA_OIDC_ISSUER", DEFAULT_OIDC_ISSUER),
            audience: env_or("BIJMANTRA_OIDC_AUDIENCE", DEFAULT_OIDC_AUDIENCE),
            tenant_claim: env_or("BIJMANTRA_OIDC_TENANT_CLAIM", DEFAULT_OIDC_TENANT_CLAIM),
            jwks_uri: std::env::var("BIJMANTRA_OIDC_JWKS_URI")
                .ok()
                .filter(|value| !value.trim().is_empty()),
        }
    }
}

/// Documented issuer used when `BIJMANTRA_OIDC_ISSUER` is absent or blank.
pub const DEFAULT_OIDC_ISSUER: &str = "http://localhost:8080/realms/bijmantra";
/// Documented audience used when `BIJMANTRA_OIDC_AUDIENCE` is absent or blank.
pub const DEFAULT_OIDC_AUDIENCE: &str = "bijmantra-api";
/// Documented claim name used when `BIJMANTRA_OIDC_TENANT_CLAIM` is absent or blank.
pub const DEFAULT_OIDC_TENANT_CLAIM: &str = "tenant_id";

/// Read an environment variable, treating blank as absent.
///
/// See [`crate::env::optional_str`]. A supplied value is used verbatim, so a
/// URL or claim name is never silently trimmed into a different target.
fn env_or(key: &str, default: &str) -> String {
    crate::env::string(key, default)
}

/// Whether the gateway trusts client-chosen identity headers.
///
/// Outside an explicit development profile the gateway must not accept a
/// tenant or actor asserted by the client; identity comes only from a verified
/// token. The dev profile is enabled only by setting
/// `BIJMANTRA_DEV_TRUST_HEADERS=1` explicitly; it is never the default.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TrustMode {
    Oidc,
    DevHeaders,
}

impl TrustMode {
    /// The development header-trust profile is enabled only by the single
    /// documented enable token.
    ///
    /// Delegates to [`crate::env::explicit_enable`], the same rule every
    /// gateway's `main` uses, so the authority decision and the boot-time
    /// decision cannot disagree. Nothing else enables it: not `true`, not
    /// `yes`, not a non-empty value, not `1` with surrounding whitespace.
    pub fn from_env() -> Self {
        Self::from_raw(std::env::var("BIJMANTRA_DEV_TRUST_HEADERS").ok().as_deref())
    }

    /// The decision as a pure function of the raw value.
    ///
    /// Split out so the authority rule can be tested over every boundary case
    /// without mutating the process environment, which a test can only do
    /// once and which other tests would race against.
    pub fn from_raw(raw: Option<&str>) -> Self {
        if crate::env::explicit_enable(raw) {
            Self::DevHeaders
        } else {
            Self::Oidc
        }
    }
}

/// The identity source an HTTP request is admitted against.
#[derive(Debug, Clone)]
pub enum AuthContext {
    /// Trust client-chosen `x-tenant-id` / `x-actor-id` headers. Only reachable
    /// through an explicit development profile; never the default.
    DevHeaders,
    /// Verify a Bearer JWT against the provider JWKS and server-owned config.
    Oidc(Arc<OidcVerifier>),
}

impl AuthContext {
    /// Build the identity source from the environment. In OIDC mode the JWKS
    /// endpoint is taken from `BIJMANTRA_OIDC_JWKS_URI` when set, otherwise
    /// discovered from the issuer's well-known document. Failing to resolve the
    /// provider at startup fails closed: the gateway refuses to serve without a
    /// usable key source.
    pub async fn from_env() -> Self {
        match TrustMode::from_env() {
            TrustMode::DevHeaders => Self::DevHeaders,
            TrustMode::Oidc => {
                let config = OidcConfig::from_env();
                let provider: Arc<dyn JwksProvider> = match config.jwks_uri.clone() {
                    Some(uri) => Arc::new(RemoteJwks::new(uri)),
                    None => match RemoteJwks::discover(&config.issuer).await {
                        Ok(remote) => Arc::new(remote),
                        Err(_) => {
                            // Refuse to serve unverifiable identity rather than
                            // degrade to header trust.
                            panic!(
                                "cannot resolve JWKS for issuer {}; set BIJMANTRA_OIDC_JWKS_URI or start the identity provider",
                                config.issuer
                            )
                        }
                    },
                };
                Self::Oidc(Arc::new(OidcVerifier::new(config, provider)))
            }
        }
    }
}

/// JWKS resolution. Injected so the verifier is testable without a network and
/// provider-neutral in production.
pub trait JwksProvider: Send + Sync {
    fn key(
        &self,
        kid: &str,
        alg: Algorithm,
    ) -> std::pin::Pin<
        Box<dyn std::future::Future<Output = Result<Option<DecodingKey>, Denial>> + Send + '_>,
    >;
}

/// A fixed key set supplied by the operator or the test harness.
pub struct StaticJwks(pub Arc<JwkSet>);

impl JwksProvider for StaticJwks {
    fn key(
        &self,
        kid: &str,
        alg: Algorithm,
    ) -> std::pin::Pin<
        Box<dyn std::future::Future<Output = Result<Option<DecodingKey>, Denial>> + Send + '_>,
    > {
        let set = Arc::clone(&self.0);
        let kid = kid.to_owned();
        Box::pin(async move { resolve_key(&set, &kid, alg) })
    }
}

/// Outbound transport for JWKS retrieval.
///
/// A concrete type rather than a trait, so the authentication tests keep
/// injecting a static key set and continue to test *authentication*, while
/// production fetches through the egress boundary. Transport is not a
/// concern of the verifier, and the verifier is not the place to own network
/// policy.
#[derive(Clone)]
pub struct JwksTransport {
    egress: Arc<bij_egress::Egress>,
}

impl JwksTransport {
    /// Transport whose policy approves exactly the issuer and JWKS endpoints
    /// the operator configured.
    pub fn new() -> Self {
        Self::for_destinations(&[])
    }

    /// Transport approving the given declared issuer / JWKS base URLs.
    pub fn for_destinations(declared: &[&str]) -> Self {
        let policy =
            bij_egress::DestinationPolicy::for_declared_destinations(declared.iter().copied())
                .unwrap_or_else(|error| panic!("OIDC destination is not a permitted URL: {error}"));
        // Proxy and timeouts come from the same configuration the retrieval
        // cell uses, so a deployment routes all outbound platform traffic
        // consistently rather than per consumer.
        let config = bij_egress::ProxyConfig::from_env()
            .unwrap_or_else(|error| panic!("egress configuration is unusable: {error}"));
        let mut egress =
            bij_egress::Egress::with_system_resolver(policy).with_timeouts(config.timeouts);
        if let Some(proxy) = config.proxy {
            egress = egress.with_proxy(proxy);
        }
        Self {
            egress: Arc::new(egress),
        }
    }

    /// Fetch `url` through the egress boundary.
    ///
    /// A policy refusal, a resolution failure, and a transport failure are all
    /// reported as `Unauthorized`, because from the caller's perspective the key
    /// source did not produce a usable key. That is a failure, never a fallback
    /// to a weaker identity mode.
    async fn fetch(&self, url: &str) -> Result<String, Denial> {
        let parsed = url::Url::parse(url).map_err(|_| Denial::Unauthorized)?;
        let client = self
            .egress
            .client_for(&parsed)
            .await
            .map_err(|_| Denial::Unauthorized)?;
        let response = client
            .get(&parsed)
            .send()
            .await
            .map_err(|_| Denial::Unauthorized)?;
        let response = response
            .error_for_status()
            .map_err(|_| Denial::Unauthorized)?;
        response.text().await.map_err(|_| Denial::Unauthorized)
    }
}

/// The discovery document URL for an issuer, built the same way as before.
fn discovery_url(issuer: &str) -> String {
    format!(
        "{}/.well-known/openid-configuration",
        issuer.trim_end_matches('/')
    )
}

impl Default for JwksTransport {
    fn default() -> Self {
        Self::new()
    }
}

/// Remote JWKS fetched from the provider and cached; refetched on a key miss so
/// rotation is picked up.
pub struct RemoteJwks {
    /// Discovered at runtime, so the transport for it is derived per fetch
    /// rather than held: a transport pinned to the issuer's addresses is not a
    /// transport approved for a different host the document named.
    jwks_uri: String,
    cache: tokio::sync::Mutex<Option<JwkSet>>,
}

impl RemoteJwks {
    /// Discover the JWKS endpoint from `{issuer}/.well-known/openid-configuration`.
    ///
    /// The discovery URL is operator configuration, so it is declared to the
    /// egress policy alongside the issuer. Discovery is not a special case: it
    /// reaches the network exactly as the JWKS fetch does, through the same
    /// validated and pinned path.
    pub async fn discover(issuer: &str) -> Result<Self, Denial> {
        let transport = JwksTransport::for_destinations(&[issuer]);
        let document: DiscoveryDocument =
            serde_json::from_str(&transport.fetch(&discovery_url(issuer)).await?)
                .map_err(|_| Denial::Unauthorized)?;
        Ok(Self::new(document.jwks_uri))
    }

    pub fn new(jwks_uri: String) -> Self {
        Self {
            jwks_uri,
            cache: tokio::sync::Mutex::new(None),
        }
    }

    async fn fetch(&self) -> Result<JwkSet, Denial> {
        // The JWKS host is discovered at runtime, so it is declared to the
        // policy here rather than being trusted by assumption.
        let transport = JwksTransport::for_destinations(&[&self.jwks_uri]);
        let body = transport.fetch(&self.jwks_uri).await?;
        serde_json::from_str(&body).map_err(|_| Denial::Unauthorized)
    }
}

impl JwksProvider for RemoteJwks {
    fn key(
        &self,
        kid: &str,
        alg: Algorithm,
    ) -> std::pin::Pin<
        Box<dyn std::future::Future<Output = Result<Option<DecodingKey>, Denial>> + Send + '_>,
    > {
        let kid = kid.to_owned();
        Box::pin(async move {
            if let Some(set) = self.cache.lock().await.as_ref()
                && let Some(key) = resolve_key(set, &kid, alg)?
            {
                return Ok(Some(key));
            }
            let fetched = self.fetch().await?;
            let mut cache = self.cache.lock().await;
            *cache = Some(fetched.clone());
            drop(cache);
            resolve_key(&fetched, &kid, alg)
        })
    }
}

fn resolve_key(set: &JwkSet, kid: &str, alg: Algorithm) -> Result<Option<DecodingKey>, Denial> {
    let Some(jwk) = set
        .keys
        .iter()
        .find(|jwk| jwk.common.key_id.as_deref() == Some(kid))
    else {
        return Ok(None);
    };
    decoding_key(jwk, alg).map(Some)
}

fn decoding_key(jwk: &Jwk, alg: Algorithm) -> Result<DecodingKey, Denial> {
    let fail = |_| Denial::Unauthorized;
    let key = match (alg.family(), &jwk.algorithm) {
        (AlgorithmFamily::Rsa, AlgorithmParameters::RSA(parameters)) => {
            DecodingKey::from_rsa_components(&parameters.n, &parameters.e).map_err(fail)?
        }
        (AlgorithmFamily::Ec, AlgorithmParameters::EllipticCurve(parameters)) => {
            DecodingKey::from_ec_components(&parameters.x, &parameters.y).map_err(fail)?
        }
        (AlgorithmFamily::Ed, AlgorithmParameters::OctetKeyPair(parameters)) => {
            DecodingKey::from_ed_components(&parameters.x).map_err(fail)?
        }
        _ => return Err(Denial::Unauthorized),
    };
    Ok(key)
}

/// Verified claims extracted from an access token.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VerifiedIdentity {
    pub actor_id: ActorId,
    pub tenant_id: TenantId,
}

/// Provider-neutral verifier bound to server-owned configuration.
pub struct OidcVerifier {
    pub config: OidcConfig,
    provider: Arc<dyn JwksProvider>,
}

impl std::fmt::Debug for OidcVerifier {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("OidcVerifier")
            .field("issuer", &self.config.issuer)
            .field("audience", &self.config.audience)
            .finish_non_exhaustive()
    }
}

impl OidcVerifier {
    pub fn new(config: OidcConfig, provider: Arc<dyn JwksProvider>) -> Self {
        Self { config, provider }
    }

    /// Verify a Bearer token and resolve the actor and tenant membership.
    ///
    /// Every failure mode returns [`Denial::Unauthorized`] without revealing
    /// the token payload.
    pub async fn verify_bearer(&self, token: &str) -> Result<VerifiedIdentity, Denial> {
        let header = decode_header(token).map_err(|_| Denial::Unauthorized)?;
        if header.alg.family() == AlgorithmFamily::Hmac {
            return Err(Denial::Unauthorized);
        }
        let key = self
            .provider
            .key(
                header.kid.as_deref().ok_or(Denial::Unauthorized)?,
                header.alg,
            )
            .await?;
        let Some(key) = key else {
            return Err(Denial::Unauthorized);
        };
        let mut validation = Validation::new(header.alg);
        validation.set_issuer(&[&self.config.issuer]);
        validation.set_audience(&[&self.config.audience]);
        validation.required_spec_claims = ["exp", "iss", "aud", "sub"]
            .into_iter()
            .map(String::from)
            .collect();
        let claims = decode::<RawClaims>(token, &key, &validation)
            .map_err(|_| Denial::Unauthorized)?
            .claims;
        let tenant = tenant_from_extra(&claims.extra, &self.config.tenant_claim)?;
        Ok(VerifiedIdentity {
            actor_id: ActorId::parse(claims.sub).map_err(|_| Denial::Unauthorized)?,
            tenant_id: TenantId::parse(tenant).map_err(|_| Denial::Unauthorized)?,
        })
    }
}

#[derive(Debug, Deserialize)]
struct RawClaims {
    #[serde(default)]
    sub: String,
    #[serde(flatten)]
    extra: BTreeMap<String, serde_json::Value>,
}

fn tenant_from_extra(
    extra: &BTreeMap<String, serde_json::Value>,
    claim: &str,
) -> Result<String, Denial> {
    let memberships: Vec<String> = match extra.get(claim) {
        Some(serde_json::Value::String(value)) => {
            if value.trim().is_empty() {
                vec![]
            } else {
                vec![value.clone()]
            }
        }
        Some(serde_json::Value::Array(values)) => values
            .iter()
            .filter_map(|value| {
                value
                    .as_str()
                    .filter(|s| !s.trim().is_empty())
                    .map(str::to_owned)
            })
            .collect(),
        _ => vec![],
    };
    match memberships.as_slice() {
        [single] => Ok(single.clone()),
        _ => Err(Denial::Unauthorized),
    }
}

#[derive(Debug, Deserialize)]
struct DiscoveryDocument {
    jwks_uri: String,
}

#[cfg(test)]
mod tests {

    use std::sync::Arc;

    use jsonwebtoken::jwk::{Jwk, JwkSet};
    use jsonwebtoken::{Algorithm as JwtAlgorithm, DecodingKey, EncodingKey, Header, Validation};

    use super::*;

    const PRIVATE_PEM: &[u8] = include_bytes!("../tests/fixtures/rsa_private_test.pem");
    const PUBLIC_PEM: &[u8] = include_bytes!("../tests/fixtures/rsa_public_test.pem");
    const FORGED_PEM: &[u8] = include_bytes!("../tests/fixtures/rsa_private_forged.pem");

    #[derive(Clone)]
    struct TestKeys {
        signing: EncodingKey,
        jwks: Arc<JwkSet>,
    }

    fn test_keys() -> TestKeys {
        let signing = EncodingKey::from_rsa_pem(PRIVATE_PEM).expect("fixture signing key");
        let mut jwk = Jwk::from_encoding_key(&signing, JwtAlgorithm::RS256).expect("jwk from key");
        jwk.common.key_id = Some("test-key".into());
        TestKeys {
            signing,
            jwks: Arc::new(JwkSet { keys: vec![jwk] }),
        }
    }

    fn verifier(keys: &TestKeys) -> OidcVerifier {
        OidcVerifier::new(
            OidcConfig {
                issuer: "http://idp.test/realms/bijmantra".into(),
                audience: "bijmantra-api".into(),
                tenant_claim: "tenant_id".into(),
                jwks_uri: None,
            },
            Arc::new(StaticJwks(Arc::clone(&keys.jwks))),
        )
    }

    fn token(keys: &TestKeys, claims: serde_json::Value) -> String {
        let mut header = Header::new(JwtAlgorithm::RS256);
        header.kid = Some("test-key".into());
        jsonwebtoken::encode(&header, &claims, &keys.signing).expect("sign token")
    }

    fn valid_claims() -> serde_json::Value {
        serde_json::json!({
            "iss": "http://idp.test/realms/bijmantra",
            "aud": "bijmantra-api",
            "sub": "actor.7",
            "exp": 4_102_444_800u64,
            "tenant_id": "tenant.00",
        })
    }

    /// The authority consumer itself, over every input that must not grant
    /// unverified identity. A truthy-looking value must not open the
    /// development profile, because that profile accepts a client-asserted
    /// tenant with no signature at all.
    #[test]
    fn only_the_documented_token_opens_the_dev_trust_profile() {
        for raw in [
            None,
            Some(""),
            Some(" "),
            Some("0"),
            Some("false"),
            Some("False"),
            Some("true"),
            Some("TRUE"),
            Some("yes"),
            Some("on"),
            Some("enable"),
            Some(" 1"),
            Some("1 "),
            Some("01"),
        ] {
            assert_eq!(
                TrustMode::from_raw(raw),
                TrustMode::Oidc,
                "{raw:?} must not enable dev header trust"
            );
        }
        assert_eq!(TrustMode::from_raw(Some("1")), TrustMode::DevHeaders);
    }

    #[test]
    fn rsa_public_fixture_matches_private_fixture() {
        let keys = test_keys();
        let public = DecodingKey::from_rsa_pem(PUBLIC_PEM).expect("fixture public key");
        let mut validation = Validation::new(JwtAlgorithm::RS256);
        validation.set_issuer(&["http://idp.test/realms/bijmantra"]);
        validation.set_audience(&["bijmantra-api"]);
        assert!(
            jsonwebtoken::decode::<serde_json::Value>(
                &token(&keys, valid_claims()),
                &public,
                &validation,
            )
            .is_ok()
        );
    }

    #[tokio::test]
    async fn valid_token_resolves_actor_and_tenant() {
        let keys = test_keys();
        let identity = verifier(&keys)
            .verify_bearer(&token(&keys, valid_claims()))
            .await
            .unwrap();
        assert_eq!(identity.actor_id.as_str(), "actor.7");
        assert_eq!(identity.tenant_id.as_str(), "tenant.00");
    }

    #[tokio::test]
    async fn forged_signature_fails_closed() {
        let keys = test_keys();
        let forged_signing = EncodingKey::from_rsa_pem(FORGED_PEM).expect("forged key");
        let forged = jsonwebtoken::encode(
            &Header::new(JwtAlgorithm::RS256),
            &valid_claims(),
            &forged_signing,
        )
        .expect("sign with forged key");
        assert_eq!(
            verifier(&keys).verify_bearer(&forged).await.unwrap_err(),
            Denial::Unauthorized
        );
    }

    #[tokio::test]
    async fn wrong_issuer_fails_closed() {
        let keys = test_keys();
        let claims = serde_json::json!({
            "iss": "http://evil.example/realms/bijmantra",
            "aud": "bijmantra-api",
            "sub": "actor.7",
            "exp": 4_102_444_800u64,
            "tenant_id": "tenant.00",
        });
        assert_eq!(
            verifier(&keys)
                .verify_bearer(&token(&keys, claims))
                .await
                .unwrap_err(),
            Denial::Unauthorized
        );
    }

    #[tokio::test]
    async fn wrong_audience_fails_closed() {
        let keys = test_keys();
        let claims = serde_json::json!({
            "iss": "http://idp.test/realms/bijmantra",
            "aud": "other-audience",
            "sub": "actor.7",
            "exp": 4_102_444_800u64,
            "tenant_id": "tenant.00",
        });
        assert_eq!(
            verifier(&keys)
                .verify_bearer(&token(&keys, claims))
                .await
                .unwrap_err(),
            Denial::Unauthorized
        );
    }

    #[tokio::test]
    async fn expired_token_fails_closed() {
        let keys = test_keys();
        let claims = serde_json::json!({
            "iss": "http://idp.test/realms/bijmantra",
            "aud": "bijmantra-api",
            "sub": "actor.7",
            "exp": 1,
            "tenant_id": "tenant.00",
        });
        assert_eq!(
            verifier(&keys)
                .verify_bearer(&token(&keys, claims))
                .await
                .unwrap_err(),
            Denial::Unauthorized
        );
    }

    #[tokio::test]
    async fn missing_tenant_claim_fails_closed() {
        let keys = test_keys();
        let claims = serde_json::json!({
            "iss": "http://idp.test/realms/bijmantra",
            "aud": "bijmantra-api",
            "sub": "actor.7",
            "exp": 4_102_444_800u64,
        });
        assert_eq!(
            verifier(&keys)
                .verify_bearer(&token(&keys, claims))
                .await
                .unwrap_err(),
            Denial::Unauthorized
        );
    }

    #[tokio::test]
    async fn ambiguous_tenant_membership_fails_closed() {
        let keys = test_keys();
        let claims = serde_json::json!({
            "iss": "http://idp.test/realms/bijmantra",
            "aud": "bijmantra-api",
            "sub": "actor.7",
            "exp": 4_102_444_800u64,
            "tenant_id": ["tenant.00", "tenant.01"],
        });
        assert_eq!(
            verifier(&keys)
                .verify_bearer(&token(&keys, claims))
                .await
                .unwrap_err(),
            Denial::Unauthorized
        );
    }

    #[tokio::test]
    async fn hmac_alg_confusion_is_rejected_before_key_lookup() {
        let keys = test_keys();
        let hmac_signed = jsonwebtoken::encode(
            &Header::new(JwtAlgorithm::HS256),
            &valid_claims(),
            &EncodingKey::from_secret(b"attacker-known-secret"),
        )
        .expect("hmac sign");
        assert_eq!(
            verifier(&keys)
                .verify_bearer(&hmac_signed)
                .await
                .unwrap_err(),
            Denial::Unauthorized
        );
    }

    #[tokio::test]
    async fn unknown_kid_fails_closed() {
        let keys = test_keys();
        let mut header = Header::new(JwtAlgorithm::RS256);
        header.kid = Some("unknown-key".into());
        let token =
            jsonwebtoken::encode(&header, &valid_claims(), &keys.signing).expect("sign token");
        assert_eq!(
            verifier(&keys).verify_bearer(&token).await.unwrap_err(),
            Denial::Unauthorized
        );
    }
}

/// Test-only support shared with sibling modules in this crate.
///
/// Sibling modules need a *working* verifier to prove that they delegate
/// identity resolution rather than reimplementing it. Rather than duplicate
/// the key material and the signing helper, they call in here. Nothing in this
/// module exists in a non-test build.
#[cfg(test)]
pub(crate) mod test_support {
    use std::sync::Arc;

    use jsonwebtoken::jwk::{Jwk, JwkSet};
    use jsonwebtoken::{Algorithm as JwtAlgorithm, EncodingKey, Header};

    use super::{AuthContext, OidcConfig, OidcVerifier, StaticJwks};

    const PRIVATE_PEM: &[u8] = include_bytes!("../tests/fixtures/rsa_private_test.pem");

    const ISSUER: &str = "http://idp.test/realms/bijmantra";
    const AUDIENCE: &str = "bijmantra-api";

    fn jwks() -> Arc<JwkSet> {
        let signing = EncodingKey::from_rsa_pem(PRIVATE_PEM).expect("fixture signing key");
        let mut jwk = Jwk::from_encoding_key(&signing, JwtAlgorithm::RS256).expect("jwk from key");
        jwk.common.key_id = Some("test-key".into());
        Arc::new(JwkSet { keys: vec![jwk] })
    }

    /// A real verifier over the test RSA key. Rejects nothing on its own; it
    /// genuinely verifies, so a caller that reaches it with a good token gets a
    /// real identity back.
    pub fn oidc_context() -> AuthContext {
        AuthContext::Oidc(Arc::new(OidcVerifier::new(
            OidcConfig {
                issuer: ISSUER.into(),
                audience: AUDIENCE.into(),
                tenant_claim: "tenant_id".into(),
                jwks_uri: None,
            },
            Arc::new(StaticJwks(jwks())),
        )))
    }

    /// Mint a token the verifier above accepts, carrying this tenant and actor.
    pub fn bearer_for(tenant: &str, actor: &str) -> String {
        let signing = EncodingKey::from_rsa_pem(PRIVATE_PEM).expect("fixture signing key");
        let mut header = Header::new(JwtAlgorithm::RS256);
        header.kid = Some("test-key".into());
        let claims = serde_json::json!({
            "iss": ISSUER,
            "aud": AUDIENCE,
            "sub": actor,
            "exp": 4_102_444_800u64,
            "tenant_id": tenant,
        });
        let token = jsonwebtoken::encode(&header, &claims, &signing).expect("sign token");
        format!("Bearer {token}")
    }
}
