//! Read-only live check of the seedlot gateway's OIDC boundary.
//!
//! The tool accepts a short-lived provider token only through stdin, makes
//! bounded GET requests through `bij-egress`, and never selects an identity
//! provider or changes product data. It verifies bearer acceptance, rejection
//! without a bearer, and that client-asserted identity headers cannot override
//! a verified token. It does not prove browser login, OTP/TOTP, or session
//! lifecycle behavior.

use std::io::{IsTerminal, Read};
use std::process::ExitCode;
use std::time::Duration;

use bij_egress::{DestinationPolicy, Egress, ProxyConfig, Timeouts};
use reqwest::StatusCode;
use serde_json::Value;
use tracing_subscriber::fmt::writer::MakeWriterExt;
use url::Url;

const DEFAULT_GATEWAY_URL: &str = "http://127.0.0.1:8080";
const DEFAULT_LOT_ID: &str = "lot.alpha";
const ADJUSTMENTS_PATH: &str = "/api/v2/seed-inventory/adjustments";
const MAX_TOKEN_BYTES: u64 = 16 * 1024;
const MAX_RESPONSE_BYTES: usize = 1024 * 1024;

type CheckResult<T> = Result<T, Box<dyn std::error::Error + Send + Sync>>;

#[derive(Debug)]
struct Options {
    base_url: Url,
    lot_id: String,
}

#[tokio::main]
async fn main() -> ExitCode {
    tracing_subscriber::fmt()
        .with_writer(std::io::stderr.with_max_level(tracing::Level::INFO))
        .without_time()
        .init();

    match parse_options(std::env::args().skip(1)) {
        Ok(None) => ExitCode::SUCCESS,
        Ok(Some(options)) => match run(options).await {
            Ok(()) => {
                tracing::info!(
                    "OIDC gateway smoke check passed: bearer accepted; unauthenticated and malformed credentials denied; spoofed identity headers ignored"
                );
                ExitCode::SUCCESS
            }
            Err(error) => {
                tracing::error!(error = %error, "OIDC gateway smoke check failed");
                ExitCode::FAILURE
            }
        },
        Err(error) => {
            tracing::error!(error = %error, "OIDC gateway smoke check configuration failed");
            ExitCode::FAILURE
        }
    }
}

fn parse_options(args: impl Iterator<Item = String>) -> CheckResult<Option<Options>> {
    let mut base_url = DEFAULT_GATEWAY_URL.to_owned();
    let mut lot_id = DEFAULT_LOT_ID.to_owned();
    let mut token_stdin = false;
    let mut args = args;
    while let Some(argument) = args.next() {
        match argument.as_str() {
            "--base-url" => {
                base_url = args.next().ok_or("--base-url requires a value")?;
            }
            "--lot-id" => {
                lot_id = args.next().ok_or("--lot-id requires a value")?;
            }
            "--token-stdin" => token_stdin = true,
            "-h" | "--help" => {
                tracing::info!(
                    "usage: bij-oidc-smoke [--base-url URL] [--lot-id ID] --token-stdin"
                );
                return Ok(None);
            }
            unknown => return Err(format!("unknown argument: {unknown}").into()),
        }
    }
    if !token_stdin {
        return Err("--token-stdin is required; tokens are never accepted as arguments".into());
    }

    let base_url = Url::parse(&base_url)?;
    validate_base_url(&base_url)?;
    if lot_id.is_empty() {
        return Err("lot id must not be empty".into());
    }
    Ok(Some(Options { base_url, lot_id }))
}

fn validate_base_url(url: &Url) -> CheckResult<()> {
    if !matches!(url.scheme(), "http" | "https")
        || !url.username().is_empty()
        || url.password().is_some()
        || !matches!(url.path(), "" | "/")
        || url.query().is_some()
        || url.fragment().is_some()
    {
        return Err(
            "base URL must be an http(s) origin without credentials, path, query, or fragment"
                .into(),
        );
    }
    if url.scheme() == "http" {
        let loopback = match url.host() {
            Some(url::Host::Ipv4(address)) => address.is_loopback(),
            Some(url::Host::Ipv6(address)) => address.is_loopback(),
            Some(url::Host::Domain(host)) => host.eq_ignore_ascii_case("localhost"),
            None => false,
        };
        if !loopback {
            return Err("plain HTTP is allowed only for a loopback gateway".into());
        }
    }
    Ok(())
}

fn endpoint(base_url: &Url, lot_id: &str) -> CheckResult<Url> {
    let mut url = base_url.join(ADJUSTMENTS_PATH)?;
    url.query_pairs_mut()
        .append_pair("seedLotDbId", lot_id)
        .append_pair("page", "1")
        .append_pair("pageSize", "1");
    Ok(url)
}

fn transport(base_url: &Url) -> CheckResult<Egress> {
    let policy = DestinationPolicy::for_declared_destinations([base_url.as_str()])?;
    let config = ProxyConfig::from_env()?;
    let timeouts = Timeouts {
        connect: config.timeouts.connect.min(Duration::from_secs(5)),
        request: config.timeouts.request.min(Duration::from_secs(10)),
    };
    let mut egress = Egress::with_system_resolver(policy).with_timeouts(timeouts);
    if let Some(proxy) = config.proxy {
        egress = egress.with_proxy(proxy);
    }
    Ok(egress)
}

async fn get(
    egress: &Egress,
    url: &Url,
    token: Option<&str>,
    spoof_identity: bool,
) -> CheckResult<(StatusCode, Vec<u8>)> {
    let client = egress.client_for(url).await?;
    let mut request = client.get(url);
    if let Some(token) = token {
        request = request.bearer_auth(token);
    }
    if spoof_identity {
        request = request
            .header("x-tenant-id", "tenant.99")
            .header("x-actor-id", "actor.smoke-spoof");
    }
    let response = request.send().await?;
    let status = response.status();
    let mut body = Vec::new();
    let mut response = response;
    while let Some(chunk) = response.chunk().await? {
        if body.len() + chunk.len() > MAX_RESPONSE_BYTES {
            return Err("gateway response exceeded the 1 MiB smoke-check limit".into());
        }
        body.extend_from_slice(&chunk);
    }
    Ok((status, body))
}

fn parse_list_response(body: &[u8]) -> CheckResult<Value> {
    let value: Value = serde_json::from_slice(body)?;
    if !value.get("data").is_some_and(Value::is_array)
        || !value.get("pagination").is_some_and(Value::is_object)
    {
        return Err("authorized response did not match the adjustment-list contract".into());
    }
    Ok(value)
}

async fn run(options: Options) -> CheckResult<()> {
    if std::io::stdin().is_terminal() {
        return Err("pipe a fresh access token to stdin; interactive input is not accepted".into());
    }
    let mut token = String::new();
    std::io::stdin()
        .take(MAX_TOKEN_BYTES + 1)
        .read_to_string(&mut token)?;
    let token = token.trim_end_matches(['\r', '\n']);
    if token.is_empty()
        || token.len() > MAX_TOKEN_BYTES as usize
        || token.chars().any(char::is_whitespace)
    {
        return Err("stdin must contain one non-empty access token under 16 KiB".into());
    }

    let egress = transport(&options.base_url)?;
    check_gateway(&options, token, &egress).await
}

async fn check_gateway(options: &Options, token: &str, egress: &Egress) -> CheckResult<()> {
    let request_url = endpoint(&options.base_url, &options.lot_id)?;
    let (status, _) = get(egress, &request_url, None, true).await?;
    if status != StatusCode::UNAUTHORIZED {
        return Err(format!(
            "identity headers without a bearer token returned HTTP {status}; expected 401"
        )
        .into());
    }

    let (status, _) = get(egress, &request_url, Some("this-is-not-a-jwt"), true).await?;
    if status != StatusCode::UNAUTHORIZED {
        return Err(format!("malformed bearer token returned HTTP {status}; expected 401").into());
    }

    let (status, body) = get(egress, &request_url, Some(token), false).await?;
    if status != StatusCode::OK {
        return Err(format!("bearer request returned HTTP {status}; expected 200").into());
    }
    let expected = parse_list_response(&body)?;

    let (status, body) = get(egress, &request_url, Some(token), true).await?;
    if status != StatusCode::OK {
        return Err(format!(
            "bearer request with spoofed identity headers returned HTTP {status}; expected 200"
        )
        .into());
    }
    if parse_list_response(&body)? != expected {
        return Err(
            "adding client-asserted tenant/actor headers changed the bearer-authenticated response"
                .into(),
        );
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use super::*;
    use bij_egress::SystemResolver;
    use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
    use tokio::net::TcpListener;

    #[test]
    fn http_url_must_be_loopback_and_origin_only() {
        assert!(validate_base_url(&Url::parse("http://localhost:8080").unwrap()).is_ok());
        assert!(validate_base_url(&Url::parse("http://gateway.example.test").unwrap()).is_err());
        assert!(validate_base_url(&Url::parse("http://127.0.0.1:8080/other").unwrap()).is_err());
        assert!(validate_base_url(&Url::parse("http://user:password@127.0.0.1").unwrap()).is_err());
    }

    #[test]
    fn endpoint_encodes_lot_identifier_as_query_data() {
        let base = Url::parse("http://127.0.0.1:8080").unwrap();
        let url = endpoint(&base, "lot.alpha / beta").unwrap();
        assert_eq!(
            url.query(),
            Some("seedLotDbId=lot.alpha+%2F+beta&page=1&pageSize=1")
        );
    }

    #[tokio::test]
    async fn live_boundary_probe_requires_bearer_and_ignores_spoofed_identity() {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let address = listener.local_addr().unwrap();
        let server = tokio::spawn(async move {
            for _ in 0..4 {
                let (stream, _) = listener.accept().await.unwrap();
                tokio::spawn(async move {
                    let mut reader = BufReader::new(stream);
                    let mut line = String::new();
                    let mut authorization = String::new();
                    loop {
                        line.clear();
                        reader.read_line(&mut line).await.unwrap();
                        if line == "\r\n" || line.is_empty() {
                            break;
                        }
                        if line.to_ascii_lowercase().starts_with("authorization:") {
                            authorization = line.to_ascii_lowercase();
                        }
                    }
                    let (status, body) = if authorization.contains("bearer this-is-not-a-jwt") {
                        ("401 Unauthorized", "")
                    } else if authorization.contains("bearer test-token") {
                        (
                            "200 OK",
                            r#"{"data":[],"pagination":{"page":1,"pageSize":1,"total":0}}"#,
                        )
                    } else {
                        ("401 Unauthorized", "")
                    };
                    let mut stream = reader.into_inner();
                    let response = format!(
                        "HTTP/1.1 {status}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                        body.len()
                    );
                    stream.write_all(response.as_bytes()).await.unwrap();
                });
            }
        });

        let base = Url::parse(&format!("http://{address}")).unwrap();
        let policy = DestinationPolicy::public_only().allow("127.0.0.1", address.port());
        let egress = Egress::new(policy, Arc::new(SystemResolver));
        let options = Options {
            base_url: base,
            lot_id: "lot.alpha".into(),
        };
        check_gateway(&options, "test-token", &egress)
            .await
            .unwrap();
        server.await.unwrap();
    }
}
