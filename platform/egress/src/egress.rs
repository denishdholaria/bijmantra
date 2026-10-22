//! The egress boundary: the one place outbound HTTP authority is acquired.
//!
//! ## Purpose
//! Turn a URL and a caller into a request that is only ever sent to a
//! destination this process is permitted to reach, using a transport that
//! cannot be talked into going somewhere else.
//!
//! ## What this owns
//!
//! ```text
//! caller supplies: the URL, the method, the headers, the body
//! this owns:       is this destination permitted
//!                 what addresses does that name mean
//!                 which of those addresses may we use
//!                 what happens when the answer changes underneath us
//!                 what happens on a redirect
//!                 which proxy carries the request
//!                 how long any of it may take
//! ```
//!
//! The caller supplies *destination identity* — which sibling cell, which
//! endpoint path, which identity headers. This crate never learns what a
//! seedlot is. That keeps domain ownership where it belongs: the egress
//! boundary decides whether the network may be touched, and the cell decides
//! what it is asking for.
//!
//! ## Address pinning
//!
//! This is the part that is easy to get wrong. Validating the addresses a
//! hostname resolves to, and then letting the HTTP stack resolve the same
//! hostname again when it connects, provides no guarantee at all: between the
//! two resolutions an attacker-controlled name can answer differently. That
//! is DNS rebinding, and it turns a validated destination into an unvalidated
//! one.
//!
//! So this crate resolves once, validates that answer, and installs it into
//! the client as a resolution override. The transport then uses the address
//! that was validated, and cannot perform a second lookup. Concretely, the
//! guarantee is:
//!
//! > For a permitted request, the address the transport connected to is an
//! > address that [`DestinationPolicy::check_addresses`] approved, chosen from
//! > the single resolution performed for that request.
//!
//! TLS is unaffected. The URL keeps its hostname, so certificate verification
//! and SNI still check the name the operator configured. Only the address the
//! socket reaches is pinned. Certificate verification is never disabled; this
//! crate has no insecure TLS switch and cannot be asked for one.
//!
//! One consequence is worth stating plainly: the pinned address is chosen per
//! request, so a client here is built for a specific destination rather than
//! reused as a long-lived general client. That is the cost of not holding
//! ambient network authority.
//!
//! ## Redirects
//!
//! Redirects are the most direct way to turn a permitted destination into an
//! unpermitted one, so automatic following is off. A redirect is instead
//! reported to the caller, together with the location, so that the decision
//! to follow it is a fresh policy decision rather than a transport detail.
//! Following one would mean re-resolving and re-validating a destination the
//! caller never asked for.
//!
//! ## Proxy
//!
//! When a proxy is configured, every request is sent to the proxy. There is
//! no direct fallback: if the proxy is unreachable, refuses the CONNECT, or
//! the tunnel fails, the request fails. See [`EgressClient::with_proxy`].
//!
//! ## Timeouts
//!
//! Connect and request timeouts are separate, and both are elapsed durations
//! enforced by the transport. They are deliberately not routed through
//! `bij_kernel::clock`, which is an epoch-time seam for deterministic
//! admission decisions and is not a timer.

use std::net::SocketAddr;
use std::sync::Arc;
use std::time::Duration;

use url::Url;

use crate::policy::{AddressClass, DestinationPolicy, Refusal};
use crate::resolver::{ResolveError, Resolver, SharedResolver, SystemResolver};

/// Bounded network operations, split so neither can hide the other.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Timeouts {
    /// How long a connection may take to establish.
    pub connect: Duration,
    /// How long the whole request may take once started.
    pub request: Duration,
}

impl Default for Timeouts {
    /// The retrieval clients already used a 10s whole-request timeout, so
    /// preserving it keeps behaviour identical for the migration.
    fn default() -> Self {
        Self {
            connect: Duration::from_secs(5),
            request: Duration::from_secs(10),
        }
    }
}

/// Why a request never reached the network.
#[derive(Debug, thiserror::Error, PartialEq, Eq)]
pub enum EgressError {
    /// The destination failed policy.
    #[error("destination refused: {0:?}")]
    Refused(#[from] Refusal),
    /// The name could not be resolved.
    #[error("resolution failed: {0:?}")]
    Resolve(#[from] ResolveError),
    /// The transport could not be built.
    #[error("transport unavailable: {0}")]
    Transport(String),
    /// The request was not sent, and the reason is transport-level.
    #[error("request failed: {0}")]
    TransportFailure(String),
    /// The destination answered with a redirect, which is not followed.
    #[error("redirect to {location} not followed; egress policy does not follow redirects")]
    Redirect { status: u16, location: String },
}

impl EgressError {
    /// Whether this refusal happened before any connection was attempted.
    ///
    /// Used by tests to prove a denial is not a late transport error: a
    /// destination refused by policy must never produce a socket.
    pub fn is_policy_refusal(&self) -> bool {
        matches!(self, Self::Refused(_) | Self::Resolve(_))
    }
}

/// Acquired outbound transport for one destination.
pub struct EgressClient {
    client: reqwest::Client,
    /// The validated address, kept for logging and for tests that assert the
    /// pin actually happened.
    pinned: SocketAddr,
    host: String,
}

impl std::fmt::Debug for EgressClient {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("EgressClient")
            .field("host", &self.host)
            .field("pinned", &self.pinned)
            .finish_non_exhaustive()
    }
}

impl EgressClient {
    /// Acquire transport for `url`, after validating the destination.
    ///
    /// The URL's own authority must agree with `expected_host` when the caller
    /// supplies one, so a caller that means "the seedlot gateway" cannot be
    /// pointed somewhere else by a base URL that changed underneath it.
    pub async fn for_url(
        url: &Url,
        policy: &DestinationPolicy,
        resolver: &dyn Resolver,
        timeouts: Timeouts,
    ) -> Result<Self, EgressError> {
        let (host, port) = policy.check_url(url)?;
        Self::build(&host, port, policy, resolver, timeouts, None).await
    }

    /// As [`Self::for_url`], additionally requiring the URL host to equal
    /// `expected_host`.
    pub async fn for_host(
        url: &Url,
        expected_host: &str,
        policy: &DestinationPolicy,
        resolver: &dyn Resolver,
        timeouts: Timeouts,
    ) -> Result<Self, EgressError> {
        let (host, port) = policy.check_url(url)?;
        if host != expected_host.to_ascii_lowercase() {
            return Err(EgressError::Refused(Refusal::Malformed));
        }
        Self::build(&host, port, policy, resolver, timeouts, None).await
    }

    /// As [`Self::for_url`], carrying every request through `proxy_url`.
    ///
    /// The proxy is the only route. There is no configuration of this type
    /// that sends a request directly when the proxy is unavailable, which is
    /// what makes "the proxy is the egress control" true rather than
    /// aspirational.
    pub async fn with_proxy(
        url: &Url,
        policy: &DestinationPolicy,
        resolver: &dyn Resolver,
        timeouts: Timeouts,
        proxy_url: &Url,
    ) -> Result<Self, EgressError> {
        let (host, port) = policy.check_url(url)?;
        Self::build(&host, port, policy, resolver, timeouts, Some(proxy_url)).await
    }

    async fn build(
        host: &str,
        port: u16,
        policy: &DestinationPolicy,
        resolver: &dyn Resolver,
        timeouts: Timeouts,
        proxy: Option<&Url>,
    ) -> Result<Self, EgressError> {
        // Resolve once. The answer below is the only answer the request will
        // ever use.
        let addresses = resolver.resolve(host).await?;
        policy.check_addresses(host, port, &addresses)?;

        let pinned = SocketAddr::new(addresses[0], port);

        // The single approved outbound client construction in the platform.
        // `disallowed-methods` in platform/clippy.toml denies
        // `reqwest::Client::builder` and `reqwest::Client::new` everywhere
        // else, so this exemption is named at the site rather than carried in
        // a counted baseline. A second client anywhere else must either take
        // this exemption deliberately or fail to compile.
        #[expect(
            clippy::disallowed_methods,
            reason = "This module is the platform's egress boundary. Constructing the client here is what makes it the boundary: destination policy, DNS validation and address pinning are applied below and cannot be reached from a caller that built its own client."
        )]
        let mut builder = reqwest::Client::builder()
            .timeout(timeouts.request)
            .connect_timeout(timeouts.connect)
            // Redirects are returned to the caller, never followed. A
            // followed redirect is an unvalidated second destination.
            .redirect(reqwest::redirect::Policy::none())
            // Pin the validated address for this exact host. The transport
            // cannot resolve the name again, so it cannot reach an address
            // policy did not approve. TLS still verifies the hostname in the
            // URL, because the URL is unchanged.
            .resolve_to_addrs(host, &[pinned]);

        builder = match proxy {
            // No proxy: `no_proxy` is still called so that an ambient
            // `HTTP_PROXY` in the environment cannot silently introduce one.
            // Proxy use must be a decision of this process, not of its shell.
            None => builder.no_proxy(),
            Some(proxy_url) => {
                let proxy = reqwest::Proxy::all(proxy_url.as_str())
                    .map_err(|error| EgressError::Transport(error.to_string()))?;
                builder.proxy(proxy)
            }
        };

        let client = builder
            .build()
            .map_err(|error| EgressError::Transport(error.to_string()))?;

        Ok(Self {
            client,
            pinned,
            host: host.to_owned(),
        })
    }

    /// The address this client is pinned to.
    pub fn pinned_address(&self) -> SocketAddr {
        self.pinned
    }

    /// The class of the pinned address, for diagnostics.
    pub fn pinned_class(&self) -> AddressClass {
        AddressClass::of(self.pinned.ip())
    }

    /// The host this client was validated for.
    pub fn host(&self) -> &str {
        &self.host
    }

    /// Start a request. Redirects are not followed.
    pub fn get(&self, url: &Url) -> reqwest::RequestBuilder {
        self.client.get(url.clone())
    }

    /// Start a request with a method.
    pub fn request(&self, method: reqwest::Method, url: &Url) -> reqwest::RequestBuilder {
        self.client.request(method, url.clone())
    }
}

/// Proxy configuration read from the environment.
///
/// Follows the Phase I environment semantics in `bij_gateway::env`, so the
/// meaning of unset, blank, and invalid is the same for egress as for every
/// other platform variable:
///
/// | variable | unset | blank | invalid | effect |
/// | --- | --- | --- | --- | --- |
/// | `BIJMANTRA_EGRESS_PROXY_URL` | no proxy | no proxy | no proxy | direct transport |
/// | `BIJMANTRA_EGRESS_CONNECT_TIMEOUT_MS` | 5000 | 5000 | 5000 | connect bound |
/// | `BIJMANTRA_EGRESS_REQUEST_TIMEOUT_MS` | 10000 | 10000 | 10000 | request bound |
///
/// The defaults reproduce the retrieval clients' previous 10s whole-request
/// timeout, so migration changes no timing behaviour.
///
/// A malformed proxy URL does not fail startup and does not silently disable
/// the proxy: an operator who set it clearly intended it, and quietly going
/// direct would be the one outcome that removes the control they asked for.
/// It is rejected at configuration time, before any request.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ProxyConfig {
    /// Where every request goes when a proxy is in use.
    pub proxy: Option<Url>,
    /// Bounded transport timings.
    pub timeouts: Timeouts,
}

/// Why an egress configuration is not usable.
#[derive(Debug, thiserror::Error, PartialEq, Eq)]
pub enum ConfigError {
    /// The proxy variable was set to something that is not a usable URL.
    #[error("BIJMANTRA_EGRESS_PROXY_URL is not a usable URL: {value:?}")]
    BadProxyUrl { value: String },
    /// A timeout variable was set to a value outside the accepted range.
    #[error("{name} must be between {min} and {max} milliseconds, got {value:?}")]
    BadTimeout {
        name: &'static str,
        value: String,
        min: u64,
        max: u64,
    },
}

/// Bounds a configured timeout. A zero or absurd timeout would remove the
/// bound entirely, which is the opposite of what the variable is for.
const MIN_TIMEOUT_MS: u64 = 1;
const MAX_TIMEOUT_MS: u64 = 300_000;

impl ProxyConfig {
    /// Read the configuration from the process environment.
    ///
    /// Three reads and a delegate to [`Self::from_raw`]. The *rules* live only
    /// in `from_raw`, so this is not a second parser: it supplies the raw
    /// values and nothing else. It lives here rather than in `bij_gateway::env`
    /// because the gateway depends on this crate, and a cell must be able to
    /// configure its transport without depending on the gateway shell.
    pub fn from_env() -> Result<Self, ConfigError> {
        Self::from_raw(
            std::env::var("BIJMANTRA_EGRESS_PROXY_URL").ok().as_deref(),
            std::env::var("BIJMANTRA_EGRESS_CONNECT_TIMEOUT_MS")
                .ok()
                .as_deref(),
            std::env::var("BIJMANTRA_EGRESS_REQUEST_TIMEOUT_MS")
                .ok()
                .as_deref(),
        )
    }

    /// Build the configuration from already-read raw values.
    ///
    /// Pure, so the semantics are testable without mutating the process
    /// environment. The caller reads the variables using the Phase I helpers.
    pub fn from_raw(
        proxy_url: Option<&str>,
        connect_ms: Option<&str>,
        request_ms: Option<&str>,
    ) -> Result<Self, ConfigError> {
        let proxy = match proxy_url {
            // Blank means absent, exactly as elsewhere in the platform.
            Some(value) if !value.trim().is_empty() => {
                let parsed = Url::parse(value).map_err(|_| ConfigError::BadProxyUrl {
                    value: value.to_owned(),
                })?;
                // A proxy is judged as strictly as any destination: it must be
                // http or https and must name a host. `socks5://` parses as a
                // URL but this transport has no SOCKS support, so accepting it
                // would configure a proxy that cannot be used.
                DestinationPolicy::host_port_of(&parsed).map_err(|_| ConfigError::BadProxyUrl {
                    value: value.to_owned(),
                })?;
                Some(parsed)
            }
            _ => None,
        };
        let timeouts = Timeouts {
            connect: Duration::from_millis(timeout_in_range(
                "BIJMANTRA_EGRESS_CONNECT_TIMEOUT_MS",
                connect_ms,
                Timeouts::default().connect.as_millis() as u64,
            )?),
            request: Duration::from_millis(timeout_in_range(
                "BIJMANTRA_EGRESS_REQUEST_TIMEOUT_MS",
                request_ms,
                Timeouts::default().request.as_millis() as u64,
            )?),
        };
        Ok(Self { proxy, timeouts })
    }
}

fn timeout_in_range(
    name: &'static str,
    raw: Option<&str>,
    default_ms: u64,
) -> Result<u64, ConfigError> {
    match raw {
        Some(value) if !value.trim().is_empty() => match value.parse::<u64>() {
            Ok(parsed) if (MIN_TIMEOUT_MS..=MAX_TIMEOUT_MS).contains(&parsed) => Ok(parsed),
            _ => Err(ConfigError::BadTimeout {
                name,
                value: value.to_owned(),
                min: MIN_TIMEOUT_MS,
                max: MAX_TIMEOUT_MS,
            }),
        },
        // Blank or absent takes the documented default, matching rule 3 of the
        // Phase I semantics: a tuning value that is absent is not a tuning
        // value that is broken.
        _ => Ok(default_ms),
    }
}

/// The boundary, holding the policy and resolver its clients are built from.
///
/// A caller holds one of these and asks it for transport. It cannot obtain a
/// client that skipped the policy, because building a client is the only way
/// out and building one requires this object.
#[derive(Clone)]
pub struct Egress {
    policy: Arc<DestinationPolicy>,
    resolver: SharedResolver,
    timeouts: Timeouts,
    proxy: Option<Url>,
}

impl std::fmt::Debug for Egress {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Egress")
            .field("policy", &self.policy)
            .field("timeouts", &self.timeouts)
            .field("proxy", &self.proxy)
            .finish_non_exhaustive()
    }
}

impl Egress {
    /// A boundary with a policy, a resolver, and no proxy.
    pub fn new(policy: DestinationPolicy, resolver: SharedResolver) -> Self {
        Self {
            policy: Arc::new(policy),
            resolver,
            timeouts: Timeouts::default(),
            proxy: None,
        }
    }

    /// A boundary using the system resolver.
    pub fn with_system_resolver(policy: DestinationPolicy) -> Self {
        Self::new(policy, Arc::new(SystemResolver))
    }

    /// Use `timeouts` for subsequent clients.
    pub fn with_timeouts(mut self, timeouts: Timeouts) -> Self {
        self.timeouts = timeouts;
        self
    }

    /// Route every subsequent request through `proxy_url`.
    pub fn with_proxy(mut self, proxy_url: Url) -> Self {
        self.proxy = Some(proxy_url);
        self
    }

    /// The policy in force.
    pub fn policy(&self) -> &DestinationPolicy {
        &self.policy
    }

    /// Acquire transport for `url`, carrying the configured proxy if any.
    pub async fn client_for(&self, url: &Url) -> Result<EgressClient, EgressError> {
        match &self.proxy {
            Some(proxy) => {
                EgressClient::with_proxy(
                    url,
                    &self.policy,
                    self.resolver.as_ref(),
                    self.timeouts,
                    proxy,
                )
                .await
            }
            None => {
                EgressClient::for_url(url, &self.policy, self.resolver.as_ref(), self.timeouts)
                    .await
            }
        }
    }

    /// Acquire transport for `url`, requiring the host to be `expected_host`.
    pub async fn client_for_host(
        &self,
        url: &Url,
        expected_host: &str,
    ) -> Result<EgressClient, EgressError> {
        let (host, _port) = self.policy.check_url(url)?;
        if host != expected_host.to_ascii_lowercase() {
            return Err(EgressError::Refused(Refusal::Malformed));
        }
        match &self.proxy {
            Some(proxy) => {
                EgressClient::with_proxy(
                    url,
                    &self.policy,
                    self.resolver.as_ref(),
                    self.timeouts,
                    proxy,
                )
                .await
            }
            None => {
                EgressClient::for_host(
                    url,
                    expected_host,
                    &self.policy,
                    self.resolver.as_ref(),
                    self.timeouts,
                )
                .await
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::policy::DestinationPolicy;
    use crate::resolver::StubResolver;
    use std::net::IpAddr;
    use std::sync::Arc;

    fn addr(text: &str) -> IpAddr {
        text.parse().expect("address")
    }

    fn loopback_policy() -> DestinationPolicy {
        DestinationPolicy::public_only().allow("127.0.0.1", 8080)
    }

    fn loopback_stub() -> StubResolver {
        StubResolver::new().with("127.0.0.1", vec![addr("127.0.0.1")])
    }

    #[tokio::test]
    async fn an_approved_loopback_destination_yields_pinned_transport() {
        let url = Url::parse("http://127.0.0.1:8080/api/v2/thing").unwrap();
        let client = EgressClient::for_url(
            &url,
            &loopback_policy(),
            &loopback_stub(),
            Timeouts::default(),
        )
        .await
        .expect("approved destination");
        assert_eq!(client.pinned_address().ip(), addr("127.0.0.1"));
        assert_eq!(client.pinned_address().port(), 8080);
        assert_eq!(client.host(), "127.0.0.1");
    }

    #[tokio::test]
    async fn the_pinned_address_is_the_validated_one() {
        // Two addresses, the first public: the pin must be the address policy
        // approved, taken from the resolution performed for this request.
        let policy = DestinationPolicy::public_only();
        let stub = StubResolver::new().with(
            "multi.example",
            vec![addr("93.184.216.34"), addr("8.8.8.8")],
        );
        let url = Url::parse("http://multi.example/thing").unwrap();
        let client = EgressClient::for_url(&url, &policy, &stub, Timeouts::default())
            .await
            .expect("approved");
        assert_eq!(client.pinned_address().ip(), addr("93.184.216.34"));
    }

    #[tokio::test]
    async fn a_metadata_destination_is_refused_before_any_transport() {
        let policy = DestinationPolicy::public_only();
        let stub = StubResolver::new().with("evil.example", vec![addr("169.254.169.254")]);
        let url = Url::parse("http://evil.example/latest/meta-data/").unwrap();
        let error = EgressClient::for_url(&url, &policy, &stub, Timeouts::default())
            .await
            .expect_err("must be refused");
        assert!(error.is_policy_refusal());
        assert!(matches!(
            error,
            EgressError::Refused(Refusal::AddressNotPublic {
                class: AddressClass::LinkLocal,
                ..
            })
        ));
    }

    #[tokio::test]
    async fn loopback_without_an_allowlist_entry_is_refused() {
        // Default port, so the refusal is about the *address* and not about
        // the port, which is a separate and earlier decision.
        let policy = DestinationPolicy::public_only();
        let stub = StubResolver::new().with("127.0.0.1", vec![addr("127.0.0.1")]);
        let url = Url::parse("http://127.0.0.1/").unwrap();
        let error = EgressClient::for_url(&url, &policy, &stub, Timeouts::default())
            .await
            .expect_err("must be refused");
        assert!(matches!(
            error,
            EgressError::Refused(Refusal::AddressNotPublic {
                class: AddressClass::Loopback,
                ..
            })
        ));
    }

    /// A non-default port on a host with no approval is refused before DNS, so
    /// a URL cannot steer a connection to an arbitrary service on a public
    /// host.
    #[tokio::test]
    async fn a_non_default_port_on_an_unapproved_host_is_refused_before_dns() {
        struct ExplodingResolver;
        #[async_trait::async_trait]
        impl Resolver for ExplodingResolver {
            async fn resolve(&self, _host: &str) -> Result<Vec<IpAddr>, ResolveError> {
                panic!("DNS must not be consulted for a refused port");
            }
        }
        let policy = DestinationPolicy::public_only();
        let url = Url::parse("http://93.184.216.34:9999/").unwrap();
        let error = EgressClient::for_url(&url, &policy, &ExplodingResolver, Timeouts::default())
            .await
            .expect_err("must be refused");
        assert_eq!(
            error,
            EgressError::Refused(Refusal::PortNotApproved { port: 9999 })
        );
    }

    #[tokio::test]
    async fn a_mixed_answer_is_refused_entirely() {
        let policy = DestinationPolicy::public_only();
        let stub = StubResolver::new().with(
            "mixed.example",
            vec![addr("93.184.216.34"), addr("127.0.0.1")],
        );
        let url = Url::parse("http://mixed.example/").unwrap();
        assert!(
            EgressClient::for_url(&url, &policy, &stub, Timeouts::default())
                .await
                .is_err()
        );
    }

    /// The rebinding shape: one resolution, and the transport pinned to it.
    #[tokio::test]
    async fn resolution_happens_once_per_request() {
        use std::sync::atomic::{AtomicUsize, Ordering};

        /// Counts resolutions and returns a different answer each time, which
        /// is exactly the rebinding condition.
        struct ShiftingResolver {
            calls: AtomicUsize,
        }
        #[async_trait::async_trait]
        impl Resolver for ShiftingResolver {
            async fn resolve(&self, _host: &str) -> Result<Vec<IpAddr>, ResolveError> {
                let n = self.calls.fetch_add(1, Ordering::SeqCst);
                Ok(if n == 0 {
                    vec![addr("93.184.216.34")]
                } else {
                    vec![addr("127.0.0.1")]
                })
            }
        }

        let resolver = ShiftingResolver {
            calls: AtomicUsize::new(0),
        };
        let policy = DestinationPolicy::public_only();
        let url = Url::parse("http://shifting.example/").unwrap();

        let first = EgressClient::for_url(&url, &policy, &resolver, Timeouts::default())
            .await
            .expect("first resolution is public and approved");
        assert_eq!(first.pinned_address().ip(), addr("93.184.216.34"));
        // The count is still one: policy evaluation and pinning share a single
        // resolution, and the transport was handed the answer rather than the
        // name.
        assert_eq!(resolver.calls.load(Ordering::SeqCst), 1);

        // A second request performs its own resolution, and this time the
        // answer is loopback, so it is refused rather than silently accepted.
        let second = EgressClient::for_url(&url, &policy, &resolver, Timeouts::default()).await;
        assert!(second.is_err(), "a changed answer must be re-judged");
        assert_eq!(resolver.calls.load(Ordering::SeqCst), 2);
    }

    #[tokio::test]
    async fn an_empty_answer_is_refused() {
        let policy = DestinationPolicy::public_only();
        let stub = StubResolver::new().with_no_address("empty.example");
        let url = Url::parse("http://empty.example/").unwrap();
        assert!(
            EgressClient::for_url(&url, &policy, &stub, Timeouts::default())
                .await
                .is_err()
        );
    }

    #[tokio::test]
    async fn a_dns_failure_is_refused() {
        let policy = DestinationPolicy::public_only();
        let stub = StubResolver::new();
        let url = Url::parse("http://unknown.example/").unwrap();
        let error = EgressClient::for_url(&url, &policy, &stub, Timeouts::default())
            .await
            .expect_err("must be refused");
        assert!(error.is_policy_refusal());
    }

    #[tokio::test]
    async fn an_unsupported_scheme_is_refused_before_resolution() {
        let policy = DestinationPolicy::public_only();
        let stub = StubResolver::new();
        let url = Url::parse("file:///etc/passwd").unwrap();
        assert!(matches!(
            EgressClient::for_url(&url, &policy, &stub, Timeouts::default()).await,
            Err(EgressError::Refused(Refusal::UnsupportedScheme(_)))
        ));
    }

    /// The host a caller named must be the host the URL carries.
    #[tokio::test]
    async fn a_mismatched_expected_host_is_refused() {
        let policy = DestinationPolicy::public_only();
        let stub = StubResolver::new().with("elsewhere.example", vec![addr("93.184.216.34")]);
        let url = Url::parse("http://elsewhere.example/").unwrap();
        assert!(
            EgressClient::for_host(&url, "seedlot.example", &policy, &stub, Timeouts::default())
                .await
                .is_err()
        );
    }

    #[tokio::test]
    async fn the_boundary_uses_its_configured_resolver() {
        let egress = Egress::new(loopback_policy(), Arc::new(loopback_stub()));
        let url = Url::parse("http://127.0.0.1:8080/x").unwrap();
        let client = egress.client_for(&url).await.expect("approved");
        assert_eq!(client.pinned_address().ip(), addr("127.0.0.1"));
    }

    // ---- configuration semantics ----

    #[test]
    fn an_unset_proxy_means_direct_transport() {
        let config = ProxyConfig::from_raw(None, None, None).expect("defaults are valid");
        assert_eq!(config.proxy, None);
        assert_eq!(config.timeouts, Timeouts::default());
    }

    #[test]
    fn a_blank_proxy_means_absent_not_disabled() {
        for blank in ["", "   ", "\t"] {
            let config = ProxyConfig::from_raw(Some(blank), None, None).expect("blank is absent");
            assert_eq!(config.proxy, None, "{blank:?} must be treated as unset");
        }
    }

    /// A proxy that was asked for and cannot be parsed is a configuration
    /// error. Falling back to a direct connection would silently remove the
    /// control the operator asked for.
    #[test]
    fn an_unparseable_proxy_is_rejected_rather_than_ignored() {
        for bad in ["not a url", "://missing-scheme", "socks5://"] {
            let error = ProxyConfig::from_raw(Some(bad), None, None)
                .expect_err("a requested proxy must be usable");
            assert!(matches!(error, ConfigError::BadProxyUrl { .. }), "{bad:?}");
        }
    }

    #[test]
    fn a_valid_proxy_is_accepted() {
        let config =
            ProxyConfig::from_raw(Some("http://proxy.internal:3128"), None, None).expect("valid");
        assert_eq!(
            config.proxy.map(|url| url.as_str().to_owned()),
            Some("http://proxy.internal:3128/".to_owned())
        );
    }

    #[test]
    fn timeouts_take_the_documented_default_when_absent_or_blank() {
        let config = ProxyConfig::from_raw(None, Some(""), Some("  ")).expect("defaults");
        assert_eq!(config.timeouts, Timeouts::default());
    }

    #[test]
    fn valid_timeouts_are_honoured() {
        let config = ProxyConfig::from_raw(None, Some("1500"), Some("2500")).expect("valid");
        assert_eq!(config.timeouts.connect, Duration::from_millis(1500));
        assert_eq!(config.timeouts.request, Duration::from_millis(2500));
    }

    /// A zero or absurd timeout would remove the bound the variable exists to
    /// provide, so it is refused rather than clamped.
    #[test]
    fn an_out_of_range_timeout_is_rejected() {
        for bad in ["0", "300001", "abc", "-1", "1.5"] {
            assert!(
                ProxyConfig::from_raw(None, Some(bad), None).is_err(),
                "{bad:?} must be rejected"
            );
        }
        assert!(ProxyConfig::from_raw(None, None, Some("999999999999")).is_err());
    }

    #[tokio::test]
    async fn a_configured_proxy_is_recorded_and_never_a_direct_fallback() {
        let proxy = Url::parse("http://proxy.example:3128").unwrap();
        let egress = Egress::new(loopback_policy(), Arc::new(loopback_stub())).with_proxy(proxy);
        // The boundary still validates the destination first: a proxy does not
        // exempt the destination from policy.
        let url = Url::parse("http://127.0.0.1:8080/x").unwrap();
        assert!(egress.client_for(&url).await.is_ok());
        let blocked = Url::parse("http://169.254.169.254/latest/").unwrap();
        let refusing = Egress::new(
            DestinationPolicy::public_only(),
            Arc::new(StubResolver::new().with("169.254.169.254", vec![addr("169.254.169.254")])),
        )
        .with_proxy(Url::parse("http://proxy.example:3128").unwrap());
        assert!(refusing.client_for(&blocked).await.is_err());
    }
}
