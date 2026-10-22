//! The platform's single outbound egress boundary.
//!
//! ## Purpose
//! Outbound network authority is a security property, so it has exactly one
//! reviewed implementation. A cell or gateway that wants to make an HTTP
//! request asks this boundary for transport; it does not construct a client
//! and it does not learn the rules.
//!
//! ## What this is not
//!
//! - **Not a mega-client.** This crate knows nothing about seedlot, ontology,
//!   phenotype, trial, breeding, germplasm, or OIDC. Those are destinations and
//!   endpoints, and they belong to the caller.
//! - **Not an authorization authority.** It decides where a socket may go. It
//!   never decides tenant, actor, capability, or permission. Those are
//!   kernel admission decisions.
//! - **Not a sandbox.** Subprocess, filesystem, and environment authority for
//!   the polyglot worker are Phase G.
//! - **Not a service.** It is a library. There is no deployment, no port, and
//!   no second network hop other than an optionally configured proxy.
//!
//! ## The invariant
//!
//! ```text
//! caller
//!   │  asks for transport to a URL
//!   ▼
//! bij-egress
//!   ├── destination policy   scheme, port, userinfo
//!   ├── DNS                  resolve once, through an injectable resolver
//!   ├── address validation   classify every address returned
//!   ├── address pinning      install the validated address as a resolution
//!   │                       override so the transport cannot re-resolve
//!   ├── redirect policy      never follow; return to the caller
//!   ├── proxy                all-or-nothing, no direct fallback
//!   └── timeouts             bounded connect and request
//! ```
//!
//! A caller cannot bypass this by constructing a `reqwest::Client` itself:
//! the architecture ratchet forbids that outside this crate.
//!
//! ## Ordering
//!
//! The URL is judged first, then the name is resolved, then every returned
//! address is judged, and only then is a transport built. A destination that
//! fails any step never reaches the network. See [`policy`] for the
//! classification rules and the reasoning about loopback and private space.

pub mod egress;
pub mod policy;
pub mod resolver;

pub use egress::{ConfigError, Egress, EgressClient, EgressError, ProxyConfig, Timeouts};
pub use policy::{AddressClass, DestinationPolicy, Refusal};
pub use resolver::{ResolveError, Resolver, SharedResolver, StubResolver, SystemResolver};
