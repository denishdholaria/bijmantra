//! One way for the retrieval cell's sibling adapters to make an HTTP call.
//!
//! ## Purpose
//! Six adapters speak six declared read contracts. What they share is not the
//! endpoint — that is domain knowledge and stays in each adapter — but the
//! need for outbound transport. Before this module each adapter constructed
//! its own `reqwest::Client`, which meant six independent, unrestricted ways
//! to reach the network and six places for destination policy to be absent.
//!
//! [`SiblingTransport`] replaces that with a single acquisition path. It owns
//! no endpoint knowledge: the adapter supplies `GET /api/v2/...` and this
//! decides whether the resulting URL may be reached and how.
//!
//! ## Why transport is acquired per request
//!
//! A long-lived client is exactly the shape that makes address pinning
//! meaningless: pinning means the transport uses a validated address, and a
//! client reused across destinations cannot be pinned to one. So the pinned
//! client is built for the URL of the call being made and dropped afterwards.
//!
//! The cost is one name resolution per call. For a cell answering composed
//! questions over a handful of siblings, that is the right trade: the
//! alternative is a reusable client with no guarantee about which address it
//! reaches.

use std::sync::Arc;

use bij_egress::{DestinationPolicy, Egress, EgressClient};
use bij_kernel::Denial;
use url::Url;

/// Transport for one declared sibling-gateway destination.
#[derive(Clone)]
pub struct SiblingTransport {
    /// The declared base, kept so a path is joined onto exactly what the
    /// deployment configured.
    base: Url,
    /// The host the destination was declared with. Required on every call, so a
    /// base URL that changed underneath us cannot redirect the call elsewhere.
    expected_host: String,
    egress: Egress,
}

impl std::fmt::Debug for SiblingTransport {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("SiblingTransport")
            .field("base", &self.base.as_str())
            .field("expected_host", &self.expected_host)
            .finish_non_exhaustive()
    }
}

impl SiblingTransport {
    /// Build transport for `base_url`, approving that destination and no other.
    ///
    /// A base URL that cannot be parsed, or that names a forbidden scheme or
    /// carries credentials, is a configuration error reported here rather than
    /// deferred to the first request — a misconfigured deployment then fails at
    /// boot instead of on first read.
    pub fn new(base_url: &str) -> Result<Self, String> {
        let base = Url::parse(base_url).map_err(|error| format!("invalid base url: {error}"))?;
        // Rejects a bad scheme or embedded credentials before anything is built.
        let (host, _port) =
            DestinationPolicy::host_port_of(&base).map_err(|error| error.to_string())?;
        // The policy is derived from the declared destination, so the cell can
        // reach what the deployment named and nothing else.
        let policy = DestinationPolicy::for_declared_destinations([base_url])
            .map_err(|error| error.to_string())?;
        // Proxy and timeouts come from the process configuration, so a
        // deployment can route retrieval's outbound calls through a proxy
        // without a code change. A proxy that is configured but unreachable
        // makes the request fail; it never falls back to a direct connection.
        let config = bij_egress::ProxyConfig::from_env()
            .map_err(|error| format!("egress configuration is unusable: {error}"))?;
        let mut egress = Egress::new(policy, Arc::new(bij_egress::SystemResolver))
            .with_timeouts(config.timeouts);
        if let Some(proxy) = config.proxy {
            egress = egress.with_proxy(proxy);
        }
        Ok(Self {
            base,
            expected_host: host,
            egress,
        })
    }

    /// Acquire pinned transport for `url`, which must belong to this
    /// destination.
    ///
    /// A refusal here is a `Storage` denial, which is what the adapters
    /// already produced for any transport failure. The egress boundary's own
    /// error, including the specific reason, is not widened into the domain
    /// taxonomy: this is transport, and transport reads as storage.
    pub async fn acquire(&self, url: &Url) -> Result<EgressClient, Denial> {
        self.egress
            .client_for_host(url, &self.expected_host)
            .await
            .map_err(|_| Denial::Storage)
    }

    /// The absolute URL for `path_and_query` on this destination.
    pub fn url_for(&self, path_and_query: &str) -> Result<Url, Denial> {
        // A leading slash on the path would discard the base's own path, so it
        // is trimmed and the base is treated as a host root. That matches the
        // previous `format!("{base}{path}")` construction exactly.
        self.base
            .join(path_and_query.trim_start_matches('/'))
            .map_err(|_| Denial::Storage)
    }

    /// Start a `GET` to `path_and_query`, returning the pinned transport and
    /// the absolute URL.
    pub async fn get(&self, path_and_query: &str) -> Result<(EgressClient, Url), Denial> {
        let url = self.url_for(path_and_query)?;
        let transport = self.acquire(&url).await?;
        Ok((transport, url))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use bij_egress::StubResolver;

    fn stubbed(base_url: &str) -> SiblingTransport {
        let base = Url::parse(base_url).expect("valid");
        let (host, _port) = DestinationPolicy::host_port_of(&base).expect("permitted");
        let policy = DestinationPolicy::for_declared_destinations([base_url]).expect("permitted");
        let resolver = StubResolver::new().with(&host, vec![host.parse().expect("literal")]);
        SiblingTransport {
            base,
            expected_host: host,
            egress: Egress::new(policy, Arc::new(resolver)),
        }
    }

    #[test]
    fn a_declared_destination_records_its_host() {
        let transport = SiblingTransport::new("http://127.0.0.1:8080").expect("valid base url");
        assert_eq!(transport.expected_host, "127.0.0.1");
    }

    #[test]
    fn an_unparseable_base_url_is_a_configuration_error() {
        assert!(SiblingTransport::new("not a url").is_err());
    }

    #[test]
    fn a_base_url_with_a_forbidden_scheme_is_rejected() {
        assert!(SiblingTransport::new("file:///etc/passwd").is_err());
    }

    #[test]
    fn a_base_url_with_credentials_is_rejected() {
        assert!(SiblingTransport::new("http://user:pass@127.0.0.1:8080").is_err());
    }

    /// The endpoint contract must be byte-identical to the previous
    /// `format!("{base}{path}")` construction.
    #[test]
    fn a_path_is_joined_onto_the_declared_destination_unchanged() {
        let transport = SiblingTransport::new("http://127.0.0.1:8080").expect("valid");
        let url = transport
            .url_for("/api/v2/seed-inventory/adjustments?seedLotDbId=lot.alpha")
            .expect("joins");
        assert_eq!(
            url.as_str(),
            "http://127.0.0.1:8080/api/v2/seed-inventory/adjustments?seedLotDbId=lot.alpha"
        );
    }

    #[test]
    fn a_trailing_slash_on_the_base_does_not_double_up() {
        let transport = SiblingTransport::new("http://127.0.0.1:8080/").expect("valid");
        let url = transport.url_for("/api/v2/x").expect("joins");
        assert_eq!(url.as_str(), "http://127.0.0.1:8080/api/v2/x");
    }

    #[tokio::test]
    async fn the_acquired_transport_is_pinned_to_the_declared_address_and_port() {
        let transport = stubbed("http://127.0.0.1:8080");
        let url = transport.url_for("/api/v2/x").expect("joins");
        let client = transport.acquire(&url).await.expect("approved");
        assert_eq!(client.pinned_address().ip().to_string(), "127.0.0.1");
        assert_eq!(client.pinned_address().port(), 8080);
    }

    /// A different port on the same host was never declared, so it is refused
    /// before any socket.
    #[tokio::test]
    async fn an_undeclared_port_on_the_declared_host_is_refused() {
        let transport = stubbed("http://127.0.0.1:8080");
        let elsewhere = Url::parse("http://127.0.0.1:5432/admin").expect("parses");
        assert!(transport.acquire(&elsewhere).await.is_err());
    }

    #[tokio::test]
    async fn a_different_host_is_refused() {
        let transport = stubbed("http://127.0.0.1:8080");
        let metadata = Url::parse("http://169.254.169.254/latest/meta-data/").expect("parses");
        assert!(transport.acquire(&metadata).await.is_err());
    }

    #[tokio::test]
    async fn a_refusal_reads_as_storage_so_the_domain_taxonomy_is_unchanged() {
        let transport = stubbed("http://127.0.0.1:8080");
        let elsewhere = Url::parse("http://127.0.0.1:5432/admin").expect("parses");
        assert_eq!(
            transport.acquire(&elsewhere).await.err(),
            Some(Denial::Storage)
        );
    }

    /// The previous construction was `format!("{base}{path}")`, which did not
    /// encode anything. A path parameter carrying a character that must be
    /// escaped now produces a well-formed URL instead of a malformed one. That
    /// is a change in the right direction, and it is recorded here so it is not
    /// a surprise.
    #[test]
    fn a_path_parameter_needing_escaping_is_encoded() {
        let transport = SiblingTransport::new("http://127.0.0.1:8080").expect("valid");
        let url = transport
            .url_for("/api/v2/seed-inventory/adjustments?seedLotDbId=lot alpha")
            .expect("joins");
        // A raw space is not legal in a URL, so it is percent-encoded rather
        // than sent literally. The old `format!` produced a malformed URL here.
        assert_eq!(url.query(), Some("seedLotDbId=lot%20alpha"));
        assert!(!url.as_str().contains(' '), "{}", url.as_str());
    }

    /// An ordinary parameter is unchanged, which is the common case.
    #[test]
    fn an_ordinary_path_parameter_is_unchanged() {
        let transport = SiblingTransport::new("http://127.0.0.1:8080").expect("valid");
        let url = transport
            .url_for("/api/v2/seed-inventory/adjustments?seedLotDbId=lot.alpha")
            .expect("joins");
        assert_eq!(
            url.as_str(),
            "http://127.0.0.1:8080/api/v2/seed-inventory/adjustments?seedLotDbId=lot.alpha"
        );
    }

    /// Proves acquisition consults only the injected resolver, so these tests
    /// never touch real DNS.
    #[tokio::test]
    async fn acquisition_uses_the_injected_resolver() {
        let transport = stubbed("http://127.0.0.1:8080");
        let url = transport.url_for("/api/v2/x").expect("joins");
        assert!(transport.acquire(&url).await.is_ok());
    }
}
