//! Destination policy: what network destinations this platform may reach.
//!
//! ## Purpose
//! Decide, from a URL and a set of resolved addresses, whether a request is
//! permitted — before a connection is made. This is the part of the egress
//! boundary that is pure, and therefore the part that can be exhaustively
//! tested.
//!
//! ## The threat
//! A URL that reaches a cell can carry a destination the operator never
//! intended. The classic case is a URL that resolves to a cloud metadata
//! endpoint (`169.254.169.254`) or a loopback port that is not a sibling
//! gateway. Validating the *hostname* is not enough, because the hostname is
//! the part an attacker controls.
//!
//! ## The order of judgement
//!
//! ```text
//! URL
//!   ↓ scheme          policy: only http/https
//!   ↓ port            policy: default-port or explicitly approved
//!   ↓ host spelling   policy: not a userinfo trick, not a bare IP in a
//!                     position that suggests a proxy
//!   ↓ DNS             see `resolver`
//!   ↓ every address   policy: each resolved address is classified
//!   ↓ pinning         see `egress`
//! ```
//!
//! Every resolved address is classified, not just the first. A hostname that
//! returns one safe address and one link-local address is refused, because
//! which one the transport picks is not ours to decide.
//!
//! ## Loopback and private ranges
//!
//! Blocking all private ranges would contradict the documented deployment
//! topology: sibling gateways communicate over `127.0.0.1`, and every
//! gateway in the development stack is on loopback. So the policy does not
//! deny private space outright. It separates:
//!
//! - **approved internal destinations**, which the deployment declares
//!   explicitly, and
//! - **arbitrary private reachability**, which is never granted.
//!
//! Concretely: `allowed_hosts` is an explicit allowlist. A host on it may
//! resolve into private or loopback space. A host *not* on it may not resolve
//! into private, loopback, link-local, or other reserved space at all. The
//! allowlist is what makes loopback reachable, and being absent from it is
//! what makes loopback unreachable — no implicit exemption.
//!
//! The reserved ranges refused for non-allowlisted hosts are enumerated in
//! [`AddressClass`] rather than being derived from a crate heuristic, so the
//! policy is reviewable line by line and a new range cannot be added by
//! upgrading a dependency.

use std::net::{IpAddr, Ipv4Addr, Ipv6Addr};

/// How a resolved address is classified for policy purposes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AddressClass {
    /// Globally routable unicast. Reachable from an allowlisted host.
    Public,
    /// `127.0.0.0/8` or `::1`. Reachable only for an approved internal host.
    Loopback,
    /// RFC 1918 space and IPv6 unique-local. Same rule as loopback.
    Private,
    /// `169.254.0.0/16` and IPv6 link-local (`fe80::/10`). Never reachable:
    /// this is where cloud metadata and other control planes live.
    LinkLocal,
    /// `0.0.0.0/8` and `::`. Never reachable: it denotes "this host", not a
    /// destination, and connecting to it has implementation-defined results.
    Unspecified,
    /// Multicast, including IPv4 `224.0.0.0/4` and IPv6 `ff00::/8`. Never
    /// reachable as a request destination.
    Multicast,
    /// `255.255.255.255` and IPv4 broadcast space. Never reachable.
    Broadcast,
    /// Shared address space or a reserved block, e.g. IPv4 `100.64.0.0/10`,
    /// documentation ranges, or the IPv6 loopback-adjacent reserved blocks.
    Reserved,
}

impl AddressClass {
    /// Classify an address against the reserved ranges this platform refuses.
    ///
    /// The ranges are listed explicitly rather than delegated to a crate so
    /// that the policy can be reviewed and tested without trusting an
    /// upstream heuristic. Each range is cited.
    pub fn of(address: IpAddr) -> Self {
        match address {
            IpAddr::V4(v4) => Self::of_v4(v4),
            IpAddr::V6(v6) => Self::of_v6(v6),
        }
    }

    fn of_v4(v4: Ipv4Addr) -> Self {
        let o = v4.octets();
        match o {
            // 0.0.0.0/8 — "this host" / unspecified. RFC 1122.
            [0, ..] => Self::Unspecified,
            // 10.0.0.0/8, 172.16.0.0/12, 192.168.0.0/16 — RFC 1918.
            [10, ..] | [192, 168, ..] => Self::Private,
            [172, 16..=31, ..] => Self::Private,
            // 127.0.0.0/8 — loopback. RFC 1122.
            [127, ..] => Self::Loopback,
            // 169.254.0.0/16 — link-local, including the cloud metadata
            // endpoint 169.254.169.254. RFC 3927.
            [169, 254, ..] => Self::LinkLocal,
            // 224.0.0.0/4 — multicast. RFC 5771.
            [224..=239, ..] => Self::Multicast,
            // 255.255.255.255 — limited broadcast. Also 240.0.0.0/4 reserved.
            [255, 255, 255, 255] => Self::Broadcast,
            [240..=255, ..] => Self::Broadcast,
            // 100.64.0.0/10 — shared address space. RFC 6598.
            [100, 64..=127, ..] => Self::Reserved,
            // 192.0.0.0/24, 192.0.2.0/24, 198.51.100.0/24, 203.0.113.0/24 —
            // IETF protocol assignments and documentation. RFC 5737.
            [192, 0, 0, ..] | [192, 0, 2, ..] => Self::Reserved,
            [198, 51, 100, ..] | [203, 0, 113, ..] => Self::Reserved,
            // 198.18.0.0/15 — benchmarking. RFC 2544.
            [198, 18..=19, ..] => Self::Reserved,
            _ => Self::Public,
        }
    }

    fn of_v6(v6: Ipv6Addr) -> Self {
        let segments = v6.segments();
        if v6.is_loopback() {
            return Self::Loopback;
        }
        if v6.is_unspecified() {
            return Self::Unspecified;
        }
        // fe80::/10 — link-local. Includes the zone id, which a request
        // destination has no meaningful way to carry.
        if (segments[0] & 0xffc0) == 0xfe80 {
            return Self::LinkLocal;
        }
        // fc00::/7 — unique-local.
        if (segments[0] & 0xfe00) == 0xfc00 {
            return Self::Private;
        }
        // ff00::/8 — multicast.
        if (segments[0] & 0xff00) == 0xff00 {
            return Self::Multicast;
        }
        // 2001:db8::/32 — documentation. RFC 3849.
        if segments[0] == 0x2001 && segments[1] == 0x0db8 {
            return Self::Reserved;
        }
        // 100::/64 discard-only. RFC 6666.
        if segments[0] == 0x0100 && segments[1] == 0 && segments[2] == 0 && segments[3] == 0 {
            return Self::Reserved;
        }
        Self::Public
    }

    /// Whether an address in this class may be reached at all, for a host that
    /// the deployment has not explicitly approved.
    ///
    /// `Public` is the only permissive class. Everything else is refused
    /// without an allowlist entry, including loopback and private space.
    pub fn is_reachable_unless_allowlisted(self) -> bool {
        matches!(self, Self::Public)
    }
}

/// Why a destination was refused.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum Refusal {
    /// The URL did not parse, or carried no usable host.
    #[error("malformed url")]
    Malformed,
    /// The scheme is not `http` or `https`.
    #[error("unsupported scheme {0:?}")]
    UnsupportedScheme(String),
    /// The URL carried embedded credentials, which enable authority confusion
    /// between the URL's userinfo and the policy's notion of host.
    #[error("url carries embedded credentials")]
    EmbeddedCredentials,
    /// The port is not the scheme default and is not explicitly approved.
    #[error("port {port} is not approved")]
    PortNotApproved { port: u16 },
    /// A resolved address is in a class that requires an allowlist entry.
    #[error("address {address} is {class:?}")]
    AddressNotPublic {
        address: String,
        class: AddressClass,
    },
    /// DNS returned nothing.
    #[error("host has no address")]
    NoAddresses,
}

/// Which destinations this process may reach.
#[derive(Debug, Clone)]
pub struct DestinationPolicy {
    /// Approved `host:port` destinations, the only way a non-default port or
    /// an internal address becomes reachable.
    ///
    /// Scoping the approval to the port is deliberate. A host-wide allowance
    /// would also approve every other port on that host, which on loopback
    /// means the PostgreSQL and NATS admin ports as well as the gateway port
    /// the operator meant. The two decisions stay separate.
    allowed_destinations: Vec<(String, u16)>,
}

impl DestinationPolicy {
    /// A policy that permits only public destinations on default ports.
    pub fn public_only() -> Self {
        Self {
            allowed_destinations: Vec::new(),
        }
    }

    /// Declare a `host:port` destination approved for reach.
    ///
    /// On an approved destination a private or loopback address is permitted,
    /// because the deployment has named it. Link-local, unspecified,
    /// multicast, broadcast, and reserved space stay refused regardless: naming
    /// a gateway is not naming the metadata endpoint.
    ///
    /// Both parts are required, so an approval can never be widened by editing
    /// only one of them.
    pub fn allow(mut self, host: impl Into<String>, port: u16) -> Self {
        self.allowed_destinations
            .push((host.into().to_ascii_lowercase(), port));
        self
    }

    /// Approve exactly the destinations a deployment declares.
    ///
    /// The allowlist is derived from the URLs the operator configured rather
    /// than from a hand-maintained list, so a cell cannot reach anything the
    /// deployment did not name. Each declared destination contributes one
    /// `host:port` approval; nothing broader is inferred.
    pub fn for_declared_destinations<'a>(
        declared: impl IntoIterator<Item = &'a str>,
    ) -> Result<Self, Refusal> {
        let mut policy = Self::public_only();
        for raw in declared {
            let url = url::Url::parse(raw).map_err(|_| Refusal::Malformed)?;
            let (host, port) = Self::host_port_of(&url)?;
            // Public destinations on default ports need no approval at all, so
            // only non-default ports are recorded.
            if port != default_port_for(url.scheme()) {
                policy = policy.allow(host, port);
            }
        }
        Ok(policy)
    }

    /// The `(host, port)` a URL names, without applying any policy.
    pub fn host_port_of(url: &url::Url) -> Result<(String, u16), Refusal> {
        let scheme = url.scheme();
        if scheme != "http" && scheme != "https" {
            return Err(Refusal::UnsupportedScheme(scheme.to_owned()));
        }
        if !url.username().is_empty() || url.password().is_some() {
            return Err(Refusal::EmbeddedCredentials);
        }
        let host = match url.host_str() {
            Some(host) => host.trim_start_matches('[').trim_end_matches(']'),
            None => return Err(Refusal::Malformed),
        };
        if host.is_empty() {
            return Err(Refusal::Malformed);
        }
        let port = url.port().unwrap_or(default_port_for(scheme));
        Ok((host.to_ascii_lowercase(), port))
    }

    /// Whether exactly this `host:port` is approved.
    pub fn destination_is_allowed(&self, host: &str, port: u16) -> bool {
        let host = host.to_ascii_lowercase();
        self.allowed_destinations
            .iter()
            .any(|(allowed_host, allowed_port)| *allowed_host == host && *allowed_port == port)
    }

    /// Judge the URL itself, before any address is known.
    ///
    /// Returns the `(host, port)` to resolve and dial, or the reason to
    /// refuse.
    pub fn check_url(&self, url: &url::Url) -> Result<(String, u16), Refusal> {
        let scheme = url.scheme();
        if scheme != "http" && scheme != "https" {
            return Err(Refusal::UnsupportedScheme(scheme.to_owned()));
        }
        if !url.username().is_empty() || url.password().is_some() {
            return Err(Refusal::EmbeddedCredentials);
        }
        // A host that parses as an IP literal is judged on the address itself.
        let host = match url.host_str() {
            Some(host) => host.trim_start_matches('[').trim_end_matches(']'),
            None => return Err(Refusal::Malformed),
        };
        if host.is_empty() {
            return Err(Refusal::Malformed);
        }
        let host = host.to_ascii_lowercase();
        let port = url.port().unwrap_or(default_port_for(scheme));
        // A non-default port is only ever used on an approved destination.
        // On a public host the scheme default is the only option, so a URL
        // cannot steer a connection to an arbitrary service.
        if port != default_port_for(scheme) && !self.destination_is_allowed(&host, port) {
            return Err(Refusal::PortNotApproved { port });
        }
        Ok((host, port))
    }

    /// Judge every resolved address for a host.
    ///
    /// A host that is explicitly approved may resolve into private or
    /// loopback space. A host that is not may only resolve to public
    /// addresses. An allowlisted host is still refused for link-local,
    /// unspecified, multicast, broadcast, and reserved space: approving a
    /// sibling gateway on loopback is not approving the metadata endpoint.
    pub fn check_addresses(
        &self,
        host: &str,
        port: u16,
        addresses: &[std::net::IpAddr],
    ) -> Result<(), Refusal> {
        if addresses.is_empty() {
            return Err(Refusal::NoAddresses);
        }
        let allowlisted = self.destination_is_allowed(host, port);
        for address in addresses {
            let class = AddressClass::of(*address);
            let permitted = if allowlisted {
                !matches!(
                    class,
                    AddressClass::LinkLocal
                        | AddressClass::Unspecified
                        | AddressClass::Multicast
                        | AddressClass::Broadcast
                        | AddressClass::Reserved
                )
            } else {
                class.is_reachable_unless_allowlisted()
            };
            if !permitted {
                return Err(Refusal::AddressNotPublic {
                    address: address.to_string(),
                    class,
                });
            }
        }
        Ok(())
    }
}

fn default_port_for(scheme: &str) -> u16 {
    if scheme == "https" { 443 } else { 80 }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::net::IpAddr;

    fn addr(text: &str) -> IpAddr {
        text.parse().expect("test address")
    }

    #[test]
    fn classifies_the_reserved_v4_ranges() {
        let cases: &[(&str, AddressClass)] = &[
            ("8.8.8.8", AddressClass::Public),
            ("0.0.0.0", AddressClass::Unspecified),
            ("0.1.2.3", AddressClass::Unspecified),
            ("10.0.0.5", AddressClass::Private),
            ("172.16.0.1", AddressClass::Private),
            ("172.31.255.254", AddressClass::Private),
            ("172.32.0.1", AddressClass::Public),
            ("192.168.1.1", AddressClass::Private),
            ("127.0.0.1", AddressClass::Loopback),
            ("127.1.2.3", AddressClass::Loopback),
            ("169.254.169.254", AddressClass::LinkLocal),
            ("224.0.0.1", AddressClass::Multicast),
            ("239.255.255.250", AddressClass::Multicast),
            ("255.255.255.255", AddressClass::Broadcast),
            ("240.0.0.1", AddressClass::Broadcast),
            ("100.64.0.1", AddressClass::Reserved),
            ("192.0.2.5", AddressClass::Reserved),
            ("198.18.0.1", AddressClass::Reserved),
            ("203.0.113.9", AddressClass::Reserved),
        ];
        for (text, expected) in cases {
            assert_eq!(
                AddressClass::of(addr(text)),
                *expected,
                "{text} classified wrongly"
            );
        }
    }

    #[test]
    fn classifies_the_reserved_v6_ranges() {
        let cases: &[(&str, AddressClass)] = &[
            ("::1", AddressClass::Loopback),
            ("::", AddressClass::Unspecified),
            ("fe80::1", AddressClass::LinkLocal),
            ("febf::1", AddressClass::LinkLocal),
            ("fc00::1", AddressClass::Private),
            ("fd12:3456::1", AddressClass::Private),
            ("ff02::1", AddressClass::Multicast),
            ("2001:db8::1", AddressClass::Reserved),
            ("2606:4700:4700::1111", AddressClass::Public),
        ];
        for (text, expected) in cases {
            assert_eq!(
                AddressClass::of(addr(text)),
                *expected,
                "{text} classified wrongly"
            );
        }
    }

    /// The metadata endpoint is the single highest-value SSRF target.
    #[test]
    fn the_cloud_metadata_endpoint_is_never_reachable() {
        let policy = DestinationPolicy::public_only();
        let result = policy.check_addresses("evil.example", 80, &[addr("169.254.169.254")]);
        assert!(matches!(
            result,
            Err(Refusal::AddressNotPublic {
                class: AddressClass::LinkLocal,
                ..
            })
        ));
    }

    #[test]
    fn refuses_non_http_schemes() {
        let policy = DestinationPolicy::public_only();
        for scheme in [
            "file:///etc/passwd",
            "gopher://example.com/",
            "ftp://example.com/x",
            "data:text/plain,hi",
        ] {
            let url = url::Url::parse(scheme).expect("parses");
            assert!(matches!(
                policy.check_url(&url),
                Err(Refusal::UnsupportedScheme(_))
            ));
        }
    }

    #[test]
    fn accepts_http_and_https_on_default_ports() {
        let policy = DestinationPolicy::public_only();
        assert!(
            policy
                .check_url(&url::Url::parse("http://example.com/").unwrap())
                .is_ok()
        );
        assert!(
            policy
                .check_url(&url::Url::parse("https://example.com/").unwrap())
                .is_ok()
        );
    }

    #[test]
    fn refuses_embedded_credentials() {
        let policy = DestinationPolicy::public_only();
        let url = url::Url::parse("http://user:pass@example.com/").unwrap();
        assert_eq!(policy.check_url(&url), Err(Refusal::EmbeddedCredentials));
    }

    #[test]
    fn refuses_a_non_default_port_unless_approved() {
        let policy = DestinationPolicy::public_only();
        let url = url::Url::parse("http://example.com:9999/").unwrap();
        assert_eq!(
            policy.check_url(&url),
            Err(Refusal::PortNotApproved { port: 9999 })
        );
        let permitting = policy.allow("example.com", 9999);
        assert!(permitting.check_url(&url).is_ok());
    }

    #[test]
    fn a_non_allowlisted_host_may_not_reach_loopback() {
        let policy = DestinationPolicy::public_only();
        assert!(
            policy
                .check_addresses("attacker.example", 80, &[addr("127.0.0.1")])
                .is_err()
        );
    }

    #[test]
    fn an_allowlisted_host_may_reach_loopback() {
        // This is what keeps the documented sibling-gateway topology working.
        let policy = DestinationPolicy::public_only().allow("127.0.0.1", 8080);
        assert!(
            policy
                .check_addresses("127.0.0.1", 8080, &[addr("127.0.0.1")])
                .is_ok()
        );
    }

    /// An approved destination is a host+port decision, never a blanket
    /// exemption from the address classification.
    #[test]
    fn approving_a_destination_still_refuses_link_local() {
        let policy = DestinationPolicy::public_only().allow("internal.example", 80);
        let result = policy.check_addresses("internal.example", 80, &[addr("169.254.169.254")]);
        assert!(matches!(
            result,
            Err(Refusal::AddressNotPublic {
                class: AddressClass::LinkLocal,
                ..
            })
        ));
    }

    /// Every returned address must pass, not merely the first.
    #[test]
    fn one_unsafe_address_among_several_refuses_the_host() {
        let policy = DestinationPolicy::public_only();
        let result = policy.check_addresses(
            "mixed.example",
            80,
            &[addr("93.184.216.34"), addr("127.0.0.1")],
        );
        assert!(
            result.is_err(),
            "a safe first answer must not mask a bad second"
        );
    }

    #[test]
    fn several_public_addresses_are_accepted() {
        let policy = DestinationPolicy::public_only();
        assert!(
            policy
                .check_addresses(
                    "multi.example",
                    80,
                    &[addr("93.184.216.34"), addr("8.8.8.8")]
                )
                .is_ok()
        );
    }

    #[test]
    fn an_empty_answer_is_refused() {
        let policy = DestinationPolicy::public_only();
        assert_eq!(
            policy.check_addresses("empty.example", 80, &[]),
            Err(Refusal::NoAddresses)
        );
    }

    #[test]
    fn host_matching_is_case_insensitive() {
        let policy = DestinationPolicy::public_only().allow("Internal.Example", 8080);
        assert!(policy.destination_is_allowed("internal.example", 8080));
        assert!(policy.destination_is_allowed("INTERNAL.EXAMPLE", 8080));
        assert!(!policy.destination_is_allowed("internal.example", 8081));
    }

    /// The allowlist is derived from what the deployment declared, and
    /// declares nothing more.
    #[test]
    fn declared_destinations_approve_exactly_themselves() {
        let policy = DestinationPolicy::for_declared_destinations([
            "http://127.0.0.1:8080",
            "https://seedlot.example",
        ])
        .expect("valid destinations");
        assert!(policy.destination_is_allowed("127.0.0.1", 8080));
        // A public default-port destination needs no entry, and the policy
        // still permits it.
        assert!(!policy.destination_is_allowed("seedlot.example", 443));
        assert!(
            policy
                .check_url(&url::Url::parse("https://seedlot.example/x").unwrap())
                .is_ok()
        );
        // Nothing beyond the declared set is approved.
        assert!(!policy.destination_is_allowed("127.0.0.1", 8081));
        assert!(!policy.destination_is_allowed("other.example", 443));
    }

    #[test]
    fn a_declared_destination_with_a_bad_scheme_is_rejected() {
        assert!(DestinationPolicy::for_declared_destinations(["file:///etc/passwd"]).is_err());
    }

    #[test]
    fn a_declared_destination_that_is_not_a_url_is_rejected() {
        assert!(DestinationPolicy::for_declared_destinations(["not a url"]).is_err());
    }

    /// The constructor borrows, so a caller can build the policy from a
    /// runtime configuration value without leaking or cloning a `'static`.
    #[test]
    fn declared_destinations_can_come_from_a_runtime_string() {
        let configured = format!("http://127.0.0.1:{}", 8080);
        let policy =
            DestinationPolicy::for_declared_destinations([configured.as_str()]).expect("valid");
        assert!(policy.destination_is_allowed("127.0.0.1", 8080));
    }

    /// An approval names one port. Naming the gateway must not also approve
    /// the admin ports that happen to share the host.
    #[test]
    fn an_approval_does_not_extend_to_other_ports() {
        let policy = DestinationPolicy::public_only().allow("127.0.0.1", 8080);
        assert!(policy.destination_is_allowed("127.0.0.1", 8080));
        assert!(!policy.destination_is_allowed("127.0.0.1", 5432));
        assert!(
            policy
                .check_addresses("127.0.0.1", 5432, &[addr("127.0.0.1")])
                .is_err(),
            "loopback on an unapproved port must be refused"
        );
    }

    #[test]
    fn an_ipv6_literal_url_yields_the_bare_host_and_port() {
        let permitting = DestinationPolicy::public_only().allow("::1", 8080);
        let url = url::Url::parse("http://[::1]:8080/").unwrap();
        // The brackets are stripped, so classification sees the address itself.
        assert_eq!(
            permitting.check_url(&url).unwrap(),
            ("::1".to_owned(), 8080)
        );
        assert!(
            permitting
                .check_addresses("::1", 8080, &[addr("::1")])
                .is_ok()
        );
        // And loopback remains refused without an allowance.
        let policy = DestinationPolicy::public_only();
        assert!(policy.check_addresses("::1", 8080, &[addr("::1")]).is_err());
    }
}
