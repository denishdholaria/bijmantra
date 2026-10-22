//! DNS resolution behind an injectable seam.
//!
//! ## Purpose
//! Keep the egress policy's input — "which addresses does this host mean?" —
//! behind a trait, so that resolution can be tested without the public
//! Internet and so that the pinning logic in `egress` is exercised against
//! answers the test chooses.
//!
//! ## Why this is a seam and not a helper
//! Address validation is only meaningful against the addresses a name
//! actually returns. A test that uses real DNS would be testing the
//! resolver's mood on the day. Every DNS-dependent test in this crate uses a
//! stub resolver, and the production resolver is the only place a system
//! call happens.

use std::net::IpAddr;
use std::sync::Arc;

use async_trait::async_trait;

/// Resolves a hostname to candidate addresses.
#[async_trait]
pub trait Resolver: Send + Sync {
    /// Resolve `host` to the addresses a connection could use.
    ///
    /// Returning an empty vector means "no such address"; it is not a
    /// transport failure and is not retried here.
    async fn resolve(&self, host: &str) -> Result<Vec<IpAddr>, ResolveError>;
}

/// Why resolution failed.
#[derive(Debug, thiserror::Error, PartialEq, Eq)]
pub enum ResolveError {
    /// The name has no usable address.
    #[error("no address for host")]
    NoAddress,
    /// The system resolver failed.
    #[error("resolver failure")]
    Failed,
}

/// A resolver backed by the system resolver.
#[derive(Debug, Clone, Default)]
pub struct SystemResolver;

#[async_trait]
impl Resolver for SystemResolver {
    async fn resolve(&self, host: &str) -> Result<Vec<IpAddr>, ResolveError> {
        // A literal address needs no lookup, and going through the resolver
        // would be a needless failure mode.
        if let Ok(literal) = host.parse::<IpAddr>() {
            return Ok(vec![literal]);
        }
        // The resolution is blocking by nature, so it runs on the blocking
        // pool rather than stalling a reactor worker.
        let host = host.to_owned();
        let resolved = tokio::task::spawn_blocking(move || {
            use std::net::ToSocketAddrs;
            // Port 0 is ignored by `to_socket_addrs` for a host string; only
            // the addresses matter here.
            (host.as_str(), 0u16)
                .to_socket_addrs()
                .map(|addrs| addrs.map(|addr| addr.ip()).collect::<Vec<IpAddr>>())
        })
        .await
        .map_err(|_| ResolveError::Failed)?;

        match resolved {
            Ok(addresses) if !addresses.is_empty() => Ok(addresses),
            Ok(_) => Err(ResolveError::NoAddress),
            Err(_) => Err(ResolveError::Failed),
        }
    }
}

/// A resolver whose answers the test chooses.
#[derive(Debug, Default)]
pub struct StubResolver {
    answers: std::collections::HashMap<String, Vec<IpAddr>>,
}

impl StubResolver {
    /// An empty stub: every host fails to resolve.
    pub fn new() -> Self {
        Self::default()
    }

    /// Answer `host` with exactly these addresses, in this order.
    pub fn with(mut self, host: &str, addresses: Vec<IpAddr>) -> Self {
        self.answers.insert(host.to_ascii_lowercase(), addresses);
        self
    }

    /// Answer `host` with no addresses.
    pub fn with_no_address(mut self, host: &str) -> Self {
        self.answers.insert(host.to_ascii_lowercase(), Vec::new());
        self
    }
}

#[async_trait]
impl Resolver for StubResolver {
    async fn resolve(&self, host: &str) -> Result<Vec<IpAddr>, ResolveError> {
        match self.answers.get(&host.to_ascii_lowercase()) {
            Some(addresses) if addresses.is_empty() => Err(ResolveError::NoAddress),
            Some(addresses) => Ok(addresses.clone()),
            None => Err(ResolveError::Failed),
        }
    }
}

/// The shared resolver handle callers hold.
pub type SharedResolver = Arc<dyn Resolver>;

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn a_literal_address_resolves_without_a_lookup() {
        let resolver = SystemResolver;
        let addresses = resolver.resolve("127.0.0.1").await.expect("literal");
        assert_eq!(addresses, vec!["127.0.0.1".parse::<IpAddr>().unwrap()]);
    }

    #[tokio::test]
    async fn a_v6_literal_resolves_without_a_lookup() {
        let resolver = SystemResolver;
        let addresses = resolver.resolve("::1").await.expect("literal");
        assert_eq!(addresses, vec!["::1".parse::<IpAddr>().unwrap()]);
    }

    #[tokio::test]
    async fn the_stub_answers_exactly_what_the_test_declared() {
        let stub = StubResolver::new().with("safe.example", vec!["93.184.216.34".parse().unwrap()]);
        let addresses = stub.resolve("safe.example").await.expect("answered");
        assert_eq!(addresses, vec!["93.184.216.34".parse::<IpAddr>().unwrap()]);
    }

    #[tokio::test]
    async fn the_stub_reports_an_empty_answer_distinctly() {
        let stub = StubResolver::new().with_no_address("empty.example");
        assert_eq!(
            stub.resolve("empty.example").await,
            Err(ResolveError::NoAddress)
        );
    }

    #[tokio::test]
    async fn the_stub_reports_an_unknown_host_as_a_failure() {
        let stub = StubResolver::new();
        assert_eq!(
            stub.resolve("unknown.example").await,
            Err(ResolveError::Failed)
        );
    }

    #[tokio::test]
    async fn the_stub_is_case_insensitive_on_the_host() {
        let stub = StubResolver::new().with("Mixed.Example", vec!["8.8.8.8".parse().unwrap()]);
        assert!(stub.resolve("mixed.EXAMPLE").await.is_ok());
    }
}
