use jsonwebtoken::jwk::{Jwk, JwkSet};
use jsonwebtoken::{Algorithm, DecodingKey, Validation, decode, decode_header};
use serde::Deserialize;
use tokio::sync::Mutex;

#[derive(Debug, Clone)]
/// OIDC configuration.
pub struct OidcConfig {
    /// Token issuer URL.
    pub issuer: String,
    /// Expected audience.
    pub audience: String,
    /// Tenant claim name.
    pub tenant_claim: String,
    /// Optional JWKS URI override.
    pub jwks_uri: Option<String>,
}

impl OidcConfig {
    /// Load OIDC config from environment variables.
    pub fn from_env() -> Option<Self> {
        let issuer = std::env::var("BIJMANTRA_OIDC_ISSUER")
            .ok()
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())?;
        let audience = std::env::var("BIJMANTRA_OIDC_AUDIENCE")
            .ok()
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())?;
        let tenant_claim = std::env::var("BIJMANTRA_OIDC_TENANT_CLAIM")
            .ok()
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| "urn:zitadel:iam:org:id".to_string());
        let jwks_uri = std::env::var("BIJMANTRA_OIDC_JWKS_URI")
            .ok()
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty());
        Some(Self {
            issuer,
            audience,
            tenant_claim,
            jwks_uri,
        })
    }
}

#[derive(Debug, Clone)]
/// Verified OIDC identity.
pub struct VerifiedIdentity {
    /// Token issuer.
    pub issuer: String,
    /// Subject (user ID).
    pub subject: String,
    /// Tenant claim value.
    pub tenant_claim_value: String,
    /// User email.
    pub email: Option<String>,
}

#[derive(Deserialize)]
struct DiscoveryDocument {
    jwks_uri: String,
}

#[derive(Deserialize)]
struct RawClaims {
    iss: String,
    sub: String,
    #[serde(default)]
    email: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
/// OIDC verification error.
pub enum OidcError {
    /// Network error.
    Network,
    /// Invalid token.
    InvalidToken,
    /// Missing required claim.
    MissingClaim,
    /// JWK not found.
    JwkNotFound,
    /// Unsupported algorithm.
    UnsupportedAlgorithm,
    /// Discovery failed.
    DiscoveryFailed,
}

impl std::fmt::Display for OidcError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            OidcError::Network => write!(f, "network error"),
            OidcError::InvalidToken => write!(f, "invalid token"),
            OidcError::MissingClaim => write!(f, "missing required claim"),
            OidcError::JwkNotFound => write!(f, "jwk not found"),
            OidcError::UnsupportedAlgorithm => write!(f, "unsupported algorithm"),
            OidcError::DiscoveryFailed => write!(f, "discovery failed"),
        }
    }
}

impl std::error::Error for OidcError {}

/// OIDC token verifier.
pub struct OidcVerifier {
    config: OidcConfig,
    http: reqwest::Client,
    cache: Mutex<Option<JwkSet>>,
}

impl OidcVerifier {
    /// Create a new OIDC verifier.
    pub fn new(config: OidcConfig) -> Self {
        let http = reqwest::Client::builder()
            .timeout(std::time::Duration::from_secs(10))
            .build()
            .unwrap_or_else(|_| reqwest::Client::new());
        Self {
            config,
            http,
            cache: Mutex::new(None),
        }
    }

    /// Get the verifier configuration.
    pub fn config(&self) -> &OidcConfig {
        &self.config
    }

    async fn jwks_uri(&self) -> Result<String, OidcError> {
        if let Some(uri) = &self.config.jwks_uri {
            return Ok(uri.clone());
        }
        let url = format!(
            "{}/.well-known/openid-configuration",
            self.config.issuer.trim_end_matches('/')
        );
        let resp = self
            .http
            .get(&url)
            .send()
            .await
            .map_err(|_| OidcError::InvalidToken)?;
        if !resp.status().is_success() {
            return Err(OidcError::InvalidToken);
        }
        let doc: DiscoveryDocument = resp.json().await.map_err(|_| OidcError::InvalidToken)?;
        Ok(doc.jwks_uri)
    }

    async fn fetch_jwks(&self) -> Result<JwkSet, OidcError> {
        let uri = self.jwks_uri().await?;
        let resp = self
            .http
            .get(&uri)
            .send()
            .await
            .map_err(|_| OidcError::InvalidToken)?;
        if !resp.status().is_success() {
            return Err(OidcError::InvalidToken);
        }
        resp.json::<JwkSet>()
            .await
            .map_err(|_| OidcError::InvalidToken)
    }

    async fn get_jwk(&self, kid: Option<&str>, _alg: Option<&str>) -> Result<Jwk, OidcError> {
        {
            let cache = self.cache.lock().await;
            if let Some(set) = cache.as_ref()
                && let Some(jwk) = find_jwk(set, kid)
            {
                return Ok(jwk);
            }
        }
        let fetched = self.fetch_jwks().await?;
        let jwk = find_jwk(&fetched, kid).ok_or(OidcError::JwkNotFound)?;
        let mut cache = self.cache.lock().await;
        *cache = Some(fetched);
        Ok(jwk)
    }

    /// Verify an OIDC token.
    pub async fn verify(&self, token: &str) -> Result<VerifiedIdentity, OidcError> {
        let header = decode_header(token).map_err(|_| OidcError::InvalidToken)?;
        // Explicit algorithm policy: only RS256.
        if header.alg != Algorithm::RS256 {
            return Err(OidcError::UnsupportedAlgorithm);
        }
        let kid = header.kid.as_deref();
        let jwk = self.get_jwk(kid, None).await?;

        // JWK compatibility checks.
        match &jwk.algorithm {
            jsonwebtoken::jwk::AlgorithmParameters::RSA(_) => {}
            _ => return Err(OidcError::UnsupportedAlgorithm),
        }
        // Declared algorithm, if present, must be RS256 (best-effort string check).
        if let Some(declared) = &jwk.common.key_algorithm
            && !format!("{:?}", declared).contains("RS256")
        {
            return Err(OidcError::InvalidToken);
        }
        // Key use, if present, must include sig.
        if let Some(use_) = &jwk.common.public_key_use
            && !format!("{:?}", use_).to_lowercase().contains("sig")
        {
            return Err(OidcError::InvalidToken);
        }

        let decoding_key = DecodingKey::from_jwk(&jwk).map_err(|_| OidcError::InvalidToken)?;
        let mut validation = Validation::new(Algorithm::RS256);
        validation.leeway = 0;
        validation.set_issuer(&[self.config.issuer.as_str()]);
        validation.set_audience(&[self.config.audience.as_str()]);
        let data = decode::<serde_json::Value>(token, &decoding_key, &validation)
            .map_err(|_| OidcError::InvalidToken)?;
        let claims: RawClaims =
            serde_json::from_value(data.claims.clone()).map_err(|_| OidcError::InvalidToken)?;
        if claims.sub.trim().is_empty() {
            return Err(OidcError::InvalidToken);
        }
        let tenant_value = data
            .claims
            .get(&self.config.tenant_claim)
            .and_then(|v| v.as_str())
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())
            .ok_or(OidcError::MissingClaim)?;
        Ok(VerifiedIdentity {
            issuer: claims.iss,
            subject: claims.sub,
            tenant_claim_value: tenant_value,
            email: claims.email,
        })
    }
}

fn find_jwk(set: &JwkSet, kid: Option<&str>) -> Option<Jwk> {
    for jwk in &set.keys {
        if let Some(k) = kid
            && jwk.common.key_id.as_deref() != Some(k)
        {
            continue;
        }
        return Some(jwk.clone());
    }
    if kid.is_none() {
        set.keys.first().cloned()
    } else {
        None
    }
}

#[cfg(test)]
#[path = "../tests/support/oidc_signing.rs"]
mod oidc_signing;

#[cfg(test)]
mod tests {
    #![allow(clippy::await_holding_lock)]
    use super::oidc_signing::{KID, OidcSigningFixture};
    use std::sync::{LazyLock, Mutex};
    static ENV_LOCK: Mutex<()> = Mutex::new(());
    use super::*;
    use jsonwebtoken::{EncodingKey, Header, encode};
    use std::time::{SystemTime, UNIX_EPOCH};

    static SIGNING: LazyLock<OidcSigningFixture> = LazyLock::new(OidcSigningFixture::generate);

    fn now() -> usize {
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_secs() as usize
    }

    fn make_token(
        iss: &str,
        aud: &str,
        sub: &str,
        tenant: Option<&str>,
        exp_offset: i64,
        kid: Option<&str>,
        alg: jsonwebtoken::Algorithm,
    ) -> String {
        let mut claims = serde_json::json!({
            "iss": iss,
            "aud": aud,
            "sub": sub,
            "exp": (now() as i64 + exp_offset) as usize,
            "iat": now(),
        });
        if let Some(t) = tenant {
            claims["urn:zitadel:iam:org:id"] = serde_json::json!(t);
        }
        let mut header = Header::new(alg);
        header.kid = kid.map(|s| s.to_string()).or(Some(KID.to_string()));
        if alg == jsonwebtoken::Algorithm::RS256 {
            encode(&header, &claims, &SIGNING.key).unwrap()
        } else {
            let key = EncodingKey::from_secret(b"test-secret").unwrap();
            encode(&header, &claims, &key).unwrap()
        }
    }

    async fn spawn_jwks_server(body: String) -> (String, tokio::task::JoinHandle<()>) {
        use tokio::io::{AsyncReadExt, AsyncWriteExt};
        use tokio::net::TcpListener;
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let url = format!("http://127.0.0.1:{}/keys", addr.port());
        let handle = tokio::spawn(async move {
            loop {
                if let Ok((mut sock, _)) = listener.accept().await {
                    let mut buf = [0u8; 1024];
                    let _ = sock.read(&mut buf).await;
                    let resp = format!(
                        "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                        body.len(),
                        body
                    );
                    let _ = sock.write_all(resp.as_bytes()).await;
                }
            }
        });
        (url, handle)
    }

    #[tokio::test]
    async fn unsupported_algorithm_rejected() {
        let _env_guard = ENV_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let (jwks_url, _h) = spawn_jwks_server(SIGNING.jwks_json.clone()).await;
        // SAFETY: env var access is serialized by ENV_LOCK in tests.
        unsafe {
            std::env::set_var("BIJMANTRA_OIDC_ISSUER", "http://issuer.test");
            std::env::set_var("BIJMANTRA_OIDC_AUDIENCE", "bijmantra-api");
            std::env::set_var("BIJMANTRA_OIDC_TENANT_CLAIM", "urn:zitadel:iam:org:id");
            std::env::set_var("BIJMANTRA_OIDC_JWKS_URI", &jwks_url);
        }
        let cfg = OidcConfig::from_env().unwrap();
        let v = OidcVerifier::new(cfg);
        let tok = make_token(
            "http://issuer.test",
            "bijmantra-api",
            "user-1",
            Some("tenant-a"),
            300,
            Some(KID),
            jsonwebtoken::Algorithm::HS256,
        );
        assert!(v.verify(&tok).await.is_err());
        // SAFETY: env var access is serialized by ENV_LOCK in tests.
        unsafe {
            std::env::remove_var("BIJMANTRA_OIDC_ISSUER");
            std::env::remove_var("BIJMANTRA_OIDC_AUDIENCE");
            std::env::remove_var("BIJMANTRA_OIDC_TENANT_CLAIM");
            std::env::remove_var("BIJMANTRA_OIDC_JWKS_URI");
        }
    }

    #[test]
    fn config_from_env_none_without_issuer() {
        let _env_guard = ENV_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        // SAFETY: env var access is serialized by ENV_LOCK in tests.
        unsafe {
            std::env::remove_var("BIJMANTRA_OIDC_ISSUER");
            std::env::remove_var("BIJMANTRA_OIDC_AUDIENCE");
        }
        assert!(OidcConfig::from_env().is_none());
    }

    #[tokio::test]
    async fn verify_fails_on_malformed_token() {
        let _env_guard = ENV_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        // SAFETY: env var access is serialized by ENV_LOCK in tests.
        unsafe {
            std::env::set_var("BIJMANTRA_OIDC_ISSUER", "http://localhost:9999");
            std::env::set_var("BIJMANTRA_OIDC_AUDIENCE", "bijmantra-api");
            std::env::set_var("BIJMANTRA_OIDC_JWKS_URI", "http://localhost:9999/keys");
        }
        let cfg = OidcConfig::from_env().unwrap();
        let v = OidcVerifier::new(cfg);
        assert!(v.verify("not.a.jwt").await.is_err());
        // SAFETY: env var access is serialized by ENV_LOCK in tests.
        unsafe {
            std::env::remove_var("BIJMANTRA_OIDC_ISSUER");
            std::env::remove_var("BIJMANTRA_OIDC_AUDIENCE");
            std::env::remove_var("BIJMANTRA_OIDC_JWKS_URI");
        }
    }

    #[tokio::test]
    async fn valid_token_accepted() {
        let _env_guard = ENV_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let (jwks_url, _h) = spawn_jwks_server(SIGNING.jwks_json.clone()).await;
        // SAFETY: env var access is serialized by ENV_LOCK in tests.
        unsafe {
            std::env::set_var("BIJMANTRA_OIDC_ISSUER", "http://issuer.test");
            std::env::set_var("BIJMANTRA_OIDC_AUDIENCE", "bijmantra-api");
            std::env::set_var("BIJMANTRA_OIDC_TENANT_CLAIM", "urn:zitadel:iam:org:id");
            std::env::set_var("BIJMANTRA_OIDC_JWKS_URI", &jwks_url);
        }
        let cfg = OidcConfig::from_env().unwrap();
        let v = OidcVerifier::new(cfg);
        let tok = make_token(
            "http://issuer.test",
            "bijmantra-api",
            "user-1",
            Some("tenant-a"),
            300,
            Some(KID),
            jsonwebtoken::Algorithm::RS256,
        );
        let id = v.verify(&tok).await.unwrap();
        assert_eq!(id.subject, "user-1");
        assert_eq!(id.tenant_claim_value, "tenant-a");
        // SAFETY: env var access is serialized by ENV_LOCK in tests.
        unsafe {
            std::env::remove_var("BIJMANTRA_OIDC_ISSUER");
            std::env::remove_var("BIJMANTRA_OIDC_AUDIENCE");
            std::env::remove_var("BIJMANTRA_OIDC_TENANT_CLAIM");
            std::env::remove_var("BIJMANTRA_OIDC_JWKS_URI");
        }
    }

    #[tokio::test]
    async fn invalid_signature_rejected() {
        let _env_guard = ENV_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let (jwks_url, _h) = spawn_jwks_server(SIGNING.jwks_json.clone()).await;
        // SAFETY: env var access is serialized by ENV_LOCK in tests.
        unsafe {
            std::env::set_var("BIJMANTRA_OIDC_ISSUER", "http://issuer.test");
            std::env::set_var("BIJMANTRA_OIDC_AUDIENCE", "bijmantra-api");
            std::env::set_var("BIJMANTRA_OIDC_TENANT_CLAIM", "urn:zitadel:iam:org:id");
            std::env::set_var("BIJMANTRA_OIDC_JWKS_URI", &jwks_url);
        }
        let cfg = OidcConfig::from_env().unwrap();
        let v = OidcVerifier::new(cfg);
        let tok = make_token(
            "http://issuer.test",
            "bijmantra-api",
            "user-1",
            Some("tenant-a"),
            300,
            Some(KID),
            jsonwebtoken::Algorithm::RS256,
        );
        let mut parts: Vec<&str> = tok.split('.').collect();
        parts[1] = "AAAA";
        let bad = parts.join(".");
        assert!(v.verify(&bad).await.is_err());
        // SAFETY: env var access is serialized by ENV_LOCK in tests.
        unsafe {
            std::env::remove_var("BIJMANTRA_OIDC_ISSUER");
            std::env::remove_var("BIJMANTRA_OIDC_AUDIENCE");
            std::env::remove_var("BIJMANTRA_OIDC_TENANT_CLAIM");
            std::env::remove_var("BIJMANTRA_OIDC_JWKS_URI");
        }
    }

    #[tokio::test]
    async fn wrong_issuer_rejected() {
        let _env_guard = ENV_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let (jwks_url, _h) = spawn_jwks_server(SIGNING.jwks_json.clone()).await;
        // SAFETY: env var access is serialized by ENV_LOCK in tests.
        unsafe {
            std::env::set_var("BIJMANTRA_OIDC_ISSUER", "http://issuer.test");
            std::env::set_var("BIJMANTRA_OIDC_AUDIENCE", "bijmantra-api");
            std::env::set_var("BIJMANTRA_OIDC_TENANT_CLAIM", "urn:zitadel:iam:org:id");
            std::env::set_var("BIJMANTRA_OIDC_JWKS_URI", &jwks_url);
        }
        let cfg = OidcConfig::from_env().unwrap();
        let v = OidcVerifier::new(cfg);
        let tok = make_token(
            "http://wrong.issuer",
            "bijmantra-api",
            "user-1",
            Some("tenant-a"),
            300,
            Some(KID),
            jsonwebtoken::Algorithm::RS256,
        );
        assert!(v.verify(&tok).await.is_err());
        // SAFETY: env var access is serialized by ENV_LOCK in tests.
        unsafe {
            std::env::remove_var("BIJMANTRA_OIDC_ISSUER");
            std::env::remove_var("BIJMANTRA_OIDC_AUDIENCE");
            std::env::remove_var("BIJMANTRA_OIDC_TENANT_CLAIM");
            std::env::remove_var("BIJMANTRA_OIDC_JWKS_URI");
        }
    }

    #[tokio::test]
    async fn wrong_audience_rejected() {
        let _env_guard = ENV_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let (jwks_url, _h) = spawn_jwks_server(SIGNING.jwks_json.clone()).await;
        // SAFETY: env var access is serialized by ENV_LOCK in tests.
        unsafe {
            std::env::set_var("BIJMANTRA_OIDC_ISSUER", "http://issuer.test");
            std::env::set_var("BIJMANTRA_OIDC_AUDIENCE", "bijmantra-api");
            std::env::set_var("BIJMANTRA_OIDC_TENANT_CLAIM", "urn:zitadel:iam:org:id");
            std::env::set_var("BIJMANTRA_OIDC_JWKS_URI", &jwks_url);
        }
        let cfg = OidcConfig::from_env().unwrap();
        let v = OidcVerifier::new(cfg);
        let tok = make_token(
            "http://issuer.test",
            "wrong-aud",
            "user-1",
            Some("tenant-a"),
            300,
            Some(KID),
            jsonwebtoken::Algorithm::RS256,
        );
        assert!(v.verify(&tok).await.is_err());
        // SAFETY: env var access is serialized by ENV_LOCK in tests.
        unsafe {
            std::env::remove_var("BIJMANTRA_OIDC_ISSUER");
            std::env::remove_var("BIJMANTRA_OIDC_AUDIENCE");
            std::env::remove_var("BIJMANTRA_OIDC_TENANT_CLAIM");
            std::env::remove_var("BIJMANTRA_OIDC_JWKS_URI");
        }
    }

    #[tokio::test]
    async fn expired_token_rejected() {
        let _env_guard = ENV_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let (jwks_url, _h) = spawn_jwks_server(SIGNING.jwks_json.clone()).await;
        // SAFETY: env var access is serialized by ENV_LOCK in tests.
        unsafe {
            std::env::set_var("BIJMANTRA_OIDC_ISSUER", "http://issuer.test");
            std::env::set_var("BIJMANTRA_OIDC_AUDIENCE", "bijmantra-api");
            std::env::set_var("BIJMANTRA_OIDC_TENANT_CLAIM", "urn:zitadel:iam:org:id");
            std::env::set_var("BIJMANTRA_OIDC_JWKS_URI", &jwks_url);
        }
        let cfg = OidcConfig::from_env().unwrap();
        let v = OidcVerifier::new(cfg);
        let tok = make_token(
            "http://issuer.test",
            "bijmantra-api",
            "user-1",
            Some("tenant-a"),
            -120,
            Some(KID),
            jsonwebtoken::Algorithm::RS256,
        );
        assert!(v.verify(&tok).await.is_err());
        // SAFETY: env var access is serialized by ENV_LOCK in tests.
        unsafe {
            std::env::remove_var("BIJMANTRA_OIDC_ISSUER");
            std::env::remove_var("BIJMANTRA_OIDC_AUDIENCE");
            std::env::remove_var("BIJMANTRA_OIDC_TENANT_CLAIM");
            std::env::remove_var("BIJMANTRA_OIDC_JWKS_URI");
        }
    }

    #[tokio::test]
    async fn missing_subject_rejected() {
        let _env_guard = ENV_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let (jwks_url, _h) = spawn_jwks_server(SIGNING.jwks_json.clone()).await;
        // SAFETY: env var access is serialized by ENV_LOCK in tests.
        unsafe {
            std::env::set_var("BIJMANTRA_OIDC_ISSUER", "http://issuer.test");
            std::env::set_var("BIJMANTRA_OIDC_AUDIENCE", "bijmantra-api");
            std::env::set_var("BIJMANTRA_OIDC_TENANT_CLAIM", "urn:zitadel:iam:org:id");
            std::env::set_var("BIJMANTRA_OIDC_JWKS_URI", &jwks_url);
        }
        let cfg = OidcConfig::from_env().unwrap();
        let v = OidcVerifier::new(cfg);
        let tok = make_token(
            "http://issuer.test",
            "bijmantra-api",
            "",
            Some("tenant-a"),
            300,
            Some(KID),
            jsonwebtoken::Algorithm::RS256,
        );
        assert!(v.verify(&tok).await.is_err());
        // SAFETY: env var access is serialized by ENV_LOCK in tests.
        unsafe {
            std::env::remove_var("BIJMANTRA_OIDC_ISSUER");
            std::env::remove_var("BIJMANTRA_OIDC_AUDIENCE");
            std::env::remove_var("BIJMANTRA_OIDC_TENANT_CLAIM");
            std::env::remove_var("BIJMANTRA_OIDC_JWKS_URI");
        }
    }

    #[tokio::test]
    async fn missing_tenant_claim_rejected() {
        let _env_guard = ENV_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let (jwks_url, _h) = spawn_jwks_server(SIGNING.jwks_json.clone()).await;
        // SAFETY: env var access is serialized by ENV_LOCK in tests.
        unsafe {
            std::env::set_var("BIJMANTRA_OIDC_ISSUER", "http://issuer.test");
            std::env::set_var("BIJMANTRA_OIDC_AUDIENCE", "bijmantra-api");
            std::env::set_var("BIJMANTRA_OIDC_TENANT_CLAIM", "urn:zitadel:iam:org:id");
            std::env::set_var("BIJMANTRA_OIDC_JWKS_URI", &jwks_url);
        }
        let cfg = OidcConfig::from_env().unwrap();
        let v = OidcVerifier::new(cfg);
        let tok = make_token(
            "http://issuer.test",
            "bijmantra-api",
            "user-1",
            None,
            300,
            Some(KID),
            jsonwebtoken::Algorithm::RS256,
        );
        assert!(v.verify(&tok).await.is_err());
        // SAFETY: env var access is serialized by ENV_LOCK in tests.
        unsafe {
            std::env::remove_var("BIJMANTRA_OIDC_ISSUER");
            std::env::remove_var("BIJMANTRA_OIDC_AUDIENCE");
            std::env::remove_var("BIJMANTRA_OIDC_TENANT_CLAIM");
            std::env::remove_var("BIJMANTRA_OIDC_JWKS_URI");
        }
    }

    #[tokio::test]
    async fn unknown_kid_rejected() {
        let _env_guard = ENV_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let (jwks_url, _h) = spawn_jwks_server(SIGNING.jwks_json.clone()).await;
        // SAFETY: env var access is serialized by ENV_LOCK in tests.
        unsafe {
            std::env::set_var("BIJMANTRA_OIDC_ISSUER", "http://issuer.test");
            std::env::set_var("BIJMANTRA_OIDC_AUDIENCE", "bijmantra-api");
            std::env::set_var("BIJMANTRA_OIDC_TENANT_CLAIM", "urn:zitadel:iam:org:id");
            std::env::set_var("BIJMANTRA_OIDC_JWKS_URI", &jwks_url);
        }
        let cfg = OidcConfig::from_env().unwrap();
        let v = OidcVerifier::new(cfg);
        let tok = make_token(
            "http://issuer.test",
            "bijmantra-api",
            "user-1",
            Some("tenant-a"),
            300,
            Some("unknown-kid"),
            jsonwebtoken::Algorithm::RS256,
        );
        assert!(v.verify(&tok).await.is_err());
        // SAFETY: env var access is serialized by ENV_LOCK in tests.
        unsafe {
            std::env::remove_var("BIJMANTRA_OIDC_ISSUER");
            std::env::remove_var("BIJMANTRA_OIDC_AUDIENCE");
            std::env::remove_var("BIJMANTRA_OIDC_TENANT_CLAIM");
            std::env::remove_var("BIJMANTRA_OIDC_JWKS_URI");
        }
    }
}
