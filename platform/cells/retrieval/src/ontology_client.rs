//! Live ontology adapter behind the `OntologyReads` contract.
//!
//! Speaks the frozen ontology OpenAPI contract over HTTP — the same door any
//! client uses — and forwards the caller's verified identity (dev headers or
//! the verified bearer token). Only variable code, name, and status are
//! read (D6): trait/method/scale identities stay opaque UUIDs cited by the
//! variable record itself, never resolved here. A missing variable fails
//! closed as `Storage` (all-or-fail assembly); other denials map into the
//! kernel taxonomy.

use bij_kernel::Denial;

use crate::composition::{OntologyReads, PageProvenance, VariableRecord};
use crate::{ForwardedIdentity, sha256_hex};

#[derive(Debug, Clone)]
pub struct HttpOntologyClient {
    transport: crate::transport::SiblingTransport,
}

impl HttpOntologyClient {
    /// `base_url` is the destination the deployment declared for this cell.
    /// A value that cannot be used as a destination is a configuration error
    /// and stops the process, rather than producing a cell that fails every
    /// read at runtime.
    pub fn new(base_url: impl Into<String>) -> Self {
        let base_url = base_url.into();
        Self {
            transport: crate::transport::SiblingTransport::new(&base_url)
                .expect("declared sibling-gateway destination is usable"),
        }
    }
}

pub(crate) fn map_denial(body: &str) -> Denial {
    let code = serde_json::from_str::<serde_json::Value>(body)
        .ok()
        .and_then(|value| {
            value
                .get("error")
                .and_then(|error| error.get("code"))
                .and_then(|code| code.as_str())
                .map(str::to_owned)
        });
    match code.as_deref() {
        Some("unauthorized") => Denial::Unauthorized,
        Some("tenant_scope") => Denial::TenantScope,
        Some("invalid_input") => Denial::InvalidInput,
        _ => Denial::Storage,
    }
}

#[derive(serde::Deserialize)]
#[serde(rename_all = "camelCase")]
struct VariableRow {
    public_id: String,
    code: String,
    name: String,
    status: String,
}

impl HttpOntologyClient {
    pub(crate) async fn fetch_variable(
        &self,
        identity: &ForwardedIdentity,
        public_id: &str,
    ) -> Result<(reqwest::StatusCode, String, String, String), Denial> {
        let endpoint = format!("/api/v2/ontology/variables/{public_id}");
        let (client, url) = self.transport.get(&endpoint).await?;
        let mut request = client.get(&url).header("accept", "application/json");
        request = match identity {
            ForwardedIdentity::Dev {
                tenant_id,
                actor_id,
            } => request
                .header("x-tenant-id", tenant_id.as_str())
                .header("x-actor-id", actor_id.as_str()),
            ForwardedIdentity::Bearer(token) => request.bearer_auth(token),
        };
        let response = request.send().await.map_err(|_| Denial::Storage)?;
        let status = response.status();
        let body = response.bytes().await.map_err(|_| Denial::Storage)?;
        let text = String::from_utf8_lossy(&body).into_owned();
        let digest = sha256_hex(&text);
        Ok((status, text, digest, endpoint))
    }

    pub(crate) fn into_record(
        text: &str,
        digest: String,
        endpoint: String,
    ) -> Result<(VariableRecord, PageProvenance), Denial> {
        let row: VariableRow = serde_json::from_str(text).map_err(|_| Denial::Storage)?;
        Ok((
            VariableRecord {
                public_id: row.public_id,
                code: row.code,
                name: row.name,
                status: row.status,
            },
            PageProvenance {
                endpoint,
                body_digest: digest,
                total: 1,
            },
        ))
    }

    /// Lenient variable read for selection-evidence probing (Option B): only
    /// upstream 404 maps to `Ok(None)` so the composition cites the ref
    /// opaque with a limitation statement. Every other failure — transport,
    /// timeout, denial, unparsable body — still fails closed, exactly like
    /// the strict path. Additive inherent method; the `OntologyReads` trait
    /// surface used by the trial-observation shape is unchanged.
    pub async fn get_variable_opt(
        &self,
        identity: &ForwardedIdentity,
        public_id: &str,
    ) -> Result<
        Option<(
            crate::composition::VariableRecord,
            crate::composition::PageProvenance,
        )>,
        Denial,
    > {
        let (status, text, digest, endpoint) = self.fetch_variable(identity, public_id).await?;
        if status == reqwest::StatusCode::NOT_FOUND {
            return Ok(None);
        }
        if !status.is_success() {
            return Err(map_denial(&text));
        }
        Self::into_record(&text, digest, endpoint).map(Some)
    }
}

impl OntologyReads for HttpOntologyClient {
    async fn get_variable(
        &self,
        identity: &ForwardedIdentity,
        public_id: &str,
    ) -> Result<(VariableRecord, PageProvenance), Denial> {
        let (status, text, digest, endpoint) = self.fetch_variable(identity, public_id).await?;
        if !status.is_success() {
            // Absence included: a gated ref that cannot be read fails the
            // whole composed answer rather than a partial one.
            return Err(map_denial(&text));
        }
        Self::into_record(&text, digest, endpoint)
    }
}
