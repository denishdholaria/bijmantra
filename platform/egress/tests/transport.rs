//! Transport-level tests against real local listeners.
//!
//! The pure policy tests in `policy.rs` prove the rules; these prove the
//! transport honours them. Every listener here is a loopback socket started by
//! the test, so nothing depends on the public Internet and nothing can be
//! reached that the test did not start.
//!
//! What is proved:
//!
//! - a permitted destination is reached and the response comes back
//! - a redirect is returned, never followed, so it cannot become a policy
//!   escape to a different host or a private address
//! - a refused destination never opens a connection at all
//! - the request timeout is actually bounded
//! - identity headers survive the migration
//! - a proxy that refuses the request does not fall back to a direct one

use std::net::SocketAddr;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Duration;

use bij_egress::{
    DestinationPolicy, Egress, EgressClient, EgressError, Refusal, StubResolver, Timeouts,
};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};
use url::Url;

/// What a fake server observed, so a test can assert on the wire.
#[derive(Debug, Default)]
struct Observed {
    requests: AtomicUsize,
    /// The raw first request line plus headers, captured verbatim.
    last_request: std::sync::Mutex<String>,
}

impl Observed {
    fn record(&self, request: &str) {
        self.requests.fetch_add(1, Ordering::SeqCst);
        if let Ok(mut slot) = self.last_request.lock() {
            *slot = request.to_owned();
        }
    }
    fn count(&self) -> usize {
        self.requests.load(Ordering::SeqCst)
    }
    fn last(&self) -> String {
        self.last_request
            .lock()
            .map(|text| text.clone())
            .unwrap_or_default()
    }
}

/// Start a minimal HTTP/1.1 server that replies with a fixed response.
///
/// Returns its address and the shared observation record. The listener is
/// closed when the returned guard is dropped, so no test leaks a port.
async fn start_server(response: &'static str) -> (SocketAddr, Arc<Observed>) {
    let listener = TcpListener::bind("127.0.0.1:0")
        .await
        .expect("bind loopback fixture");
    let addr = listener.local_addr().expect("local addr");
    let observed = Arc::new(Observed::default());
    let recorder = Arc::clone(&observed);
    tokio::spawn(async move {
        while let Ok((mut socket, _)) = listener.accept().await {
            let recorder = Arc::clone(&recorder);
            tokio::spawn(async move {
                let mut buffer = vec![0u8; 4096];
                let read = match socket.read(&mut buffer).await {
                    Ok(read) => read,
                    Err(_) => return,
                };
                let request = String::from_utf8_lossy(&buffer[..read]).to_string();
                recorder.record(&request);
                let _ = socket.write_all(response.as_bytes()).await;
                let _ = socket.flush().await;
            });
        }
    });
    (addr, observed)
}

fn policy_for(addr: SocketAddr) -> DestinationPolicy {
    DestinationPolicy::public_only().allow("127.0.0.1", addr.port())
}

fn stub_for(addr: SocketAddr) -> StubResolver {
    StubResolver::new().with("127.0.0.1", vec![addr.ip()])
}

fn url_for(addr: SocketAddr, path: &str) -> Url {
    Url::parse(&format!("http://127.0.0.1:{}{path}", addr.port())).expect("valid url")
}

const OK_BODY: &str = "HTTP/1.1 200 OK\r\ncontent-length: 2\r\nconnection: close\r\n\r\nok";

#[tokio::test]
async fn a_permitted_destination_is_reached_and_returns_its_response() {
    let (addr, observed) = start_server(OK_BODY).await;
    let url = url_for(addr, "/api/v2/thing");

    let client = EgressClient::for_url(
        &url,
        &policy_for(addr),
        &stub_for(addr),
        Timeouts::default(),
    )
    .await
    .expect("permitted destination");
    let response = client.get(&url).send().await.expect("request completes");
    assert_eq!(response.status(), 200);
    assert_eq!(response.text().await.expect("body"), "ok");
    assert_eq!(observed.count(), 1);
}

#[tokio::test]
async fn the_connection_uses_the_pinned_address() {
    let (addr, _observed) = start_server(OK_BODY).await;
    let url = url_for(addr, "/pinned");
    let client = EgressClient::for_url(
        &url,
        &policy_for(addr),
        &stub_for(addr),
        Timeouts::default(),
    )
    .await
    .expect("permitted");
    // The pinned address is the one the fixture is listening on, so reaching it
    // at all is evidence the pin was honoured rather than re-resolved.
    assert_eq!(client.pinned_address(), addr);
    let response = client
        .get(&url)
        .send()
        .await
        .expect("reaches the pinned address");
    assert_eq!(response.status(), 200);
}

#[tokio::test]
async fn identity_headers_survive_the_migration() {
    let (addr, observed) = start_server(OK_BODY).await;
    let url = url_for(addr, "/api/v2/seed-inventory/adjustments");
    let client = EgressClient::for_url(
        &url,
        &policy_for(addr),
        &stub_for(addr),
        Timeouts::default(),
    )
    .await
    .expect("permitted");

    client
        .get(&url)
        .header("x-tenant-id", "tenant.00")
        .header("x-actor-id", "actor.1")
        .header("authorization", "Bearer test-token")
        .header("accept", "application/json")
        .send()
        .await
        .expect("request completes");

    let request = observed.last();
    assert!(request.contains("x-tenant-id: tenant.00"), "{request}");
    assert!(request.contains("x-actor-id: actor.1"), "{request}");
    assert!(
        request.contains("authorization: Bearer test-token"),
        "{request}"
    );
    assert!(request.contains("accept: application/json"), "{request}");
    // The path and query are exactly what the adapter asked for.
    assert!(
        request.starts_with("GET /api/v2/seed-inventory/adjustments"),
        "{request}"
    );
}

/// A redirect to another host is a new destination and must not be followed.
#[tokio::test]
async fn a_redirect_is_returned_and_not_followed() {
    let (addr, observed) = start_server(
        "HTTP/1.1 302 Found\r\nlocation: http://169.254.169.254/latest/meta-data/\r\ncontent-length: 0\r\nconnection: close\r\n\r\n",
    )
    .await;
    let url = url_for(addr, "/redirect");
    let client = EgressClient::for_url(
        &url,
        &policy_for(addr),
        &stub_for(addr),
        Timeouts::default(),
    )
    .await
    .expect("permitted");

    let response = client.get(&url).send().await.expect("request completes");
    // The redirect is surfaced, not chased.
    assert_eq!(response.status(), 302);
    assert_eq!(
        response
            .headers()
            .get("location")
            .and_then(|value| value.to_str().ok()),
        Some("http://169.254.169.254/latest/meta-data/")
    );
    // Exactly one request reached the network: the redirect target was never
    // contacted, which is the whole point.
    assert_eq!(observed.count(), 1);
}

#[tokio::test]
async fn a_refused_destination_never_opens_a_connection() {
    // The destination is refused by policy, so no client is ever built and
    // nothing is sent. The absence of a request is the assertion.
    let policy = DestinationPolicy::public_only();
    let stub =
        StubResolver::new().with("169.254.169.254", vec!["169.254.169.254".parse().unwrap()]);
    let url = Url::parse("http://169.254.169.254/latest/meta-data/").expect("valid");

    let error = EgressClient::for_url(&url, &policy, &stub, Timeouts::default())
        .await
        .expect_err("must be refused");
    assert!(error.is_policy_refusal());
    assert!(matches!(
        error,
        EgressError::Refused(Refusal::AddressNotPublic { .. })
    ));
}

#[tokio::test]
async fn an_unsupported_scheme_is_refused_before_any_transport() {
    let policy = DestinationPolicy::public_only();
    let stub = StubResolver::new();
    let url = Url::parse("file:///etc/passwd").expect("valid");
    assert!(matches!(
        EgressClient::for_url(&url, &policy, &stub, Timeouts::default()).await,
        Err(EgressError::Refused(Refusal::UnsupportedScheme(_)))
    ));
}

#[tokio::test]
async fn a_slow_destination_is_bounded_by_the_request_timeout() {
    // A server that accepts and then never answers.
    let listener = TcpListener::bind("127.0.0.1:0").await.expect("bind");
    let addr = listener.local_addr().expect("addr");
    tokio::spawn(async move {
        // Hold every accepted socket open and never answer, so the peer waits
        // until its own timeout fires.
        let mut held: Vec<TcpStream> = Vec::new();
        while let Ok((socket, _)) = listener.accept().await {
            held.push(socket);
        }
        drop(held);
    });

    let timeouts = Timeouts {
        connect: Duration::from_millis(500),
        request: Duration::from_millis(250),
    };
    let url = url_for(addr, "/slow");
    let client = EgressClient::for_url(&url, &policy_for(addr), &stub_for(addr), timeouts)
        .await
        .expect("destination is permitted");

    // The bound is expressed with a Tokio timer rather than by measuring the
    // clock afterwards. Two reasons: an elapsed-duration wait is Tokio's job,
    // not the epoch-time seam's, and a harness-level guard turns a regression
    // into a clean failure here instead of a hung test run.
    let outcome = tokio::time::timeout(Duration::from_secs(10), client.get(&url).send())
        .await
        .expect("the request timeout must bound the request rather than hang");

    // A bounded failure, not a success against a silent server.
    assert!(outcome.is_err(), "a silent server must not produce success");
}

/// A proxy that is not listening must not cause a direct connection.
///
/// This is the no-direct-fallback property. The destination is a real local
/// server, so if the boundary silently went direct the request would succeed;
/// requiring failure proves it did not.
#[tokio::test]
async fn an_unreachable_proxy_cannot_fall_back_to_a_direct_request() {
    let (addr, observed) = start_server(OK_BODY).await;
    // A port that nothing is listening on: bind and immediately drop to get a
    // port that was valid a moment ago.
    let dead = {
        let listener = TcpListener::bind("127.0.0.1:0").await.expect("bind");
        let dead_addr = listener.local_addr().expect("addr");
        drop(listener);
        dead_addr
    };
    let proxy = Url::parse(&format!("http://127.0.0.1:{}", dead.port())).expect("valid proxy");

    let egress = Egress::new(policy_for(addr), std::sync::Arc::new(stub_for(addr)))
        .with_timeouts(Timeouts {
            connect: Duration::from_millis(300),
            request: Duration::from_millis(600),
        })
        .with_proxy(proxy);

    let url = url_for(addr, "/must-not-arrive");
    let outcome = egress.client_for(&url).await;
    match outcome {
        // Either the client is refused, or it is built but the request through
        // the dead proxy fails. Both are acceptable; succeeding is not.
        Ok(client) => {
            let result = client.get(&url).send().await;
            assert!(
                result.is_err(),
                "a request must not succeed when the proxy is unreachable"
            );
        }
        Err(error) => {
            assert!(error.is_policy_refusal() || matches!(error, EgressError::Transport(_)))
        }
    }
    // The direct path was never used.
    assert_eq!(
        observed.count(),
        0,
        "the request reached the destination directly"
    );
}

/// A proxy that answers is the only route: the request goes to the proxy, and
/// the destination sees nothing.
#[tokio::test]
async fn a_request_through_a_live_proxy_does_not_touch_the_destination_directly() {
    let (addr, observed) = start_server(OK_BODY).await;
    // A proxy fixture that records that it was used and replies.
    let (proxy_addr, proxy_seen) = start_server(OK_BODY).await;
    let proxy = Url::parse(&format!("http://127.0.0.1:{}", proxy_addr.port())).expect("valid");

    let egress =
        Egress::new(policy_for(addr), std::sync::Arc::new(stub_for(addr))).with_proxy(proxy);
    let url = url_for(addr, "/through-proxy");

    // A plain http request through an http proxy is sent to the proxy in
    // absolute form, so the proxy is contacted first.
    let outcome = egress.client_for(&url).await;
    if let Ok(client) = outcome {
        let _ = client.get(&url).send().await;
    }
    assert!(
        proxy_seen.count() >= 1,
        "the proxy should have been contacted for a proxied request"
    );
    assert_eq!(
        observed.count(),
        0,
        "the destination must not be reached directly when a proxy is configured"
    );
}
