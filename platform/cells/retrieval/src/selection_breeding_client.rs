//! Live breeding adapter behind the selection `VerdictReads` and `CrossReads`
//! contracts.
//!
//! Speaks the frozen breeding OpenAPI contract over HTTP — the same door any
//! client uses — and forwards the caller's verified identity (dev headers or
//! the verified bearer token). Exact-lookup 404s map to `Ok(None)` (lawful
//! absence: unknown verdict codes are zero-answers, unknown subjects continue
//! the probe cascade); every other denial or transport failure reads as the
//! kernel taxonomy with unknown failures as `Storage` so the composition path
//! fails closed. Codes come from the frozen charset (`A-Za-z0-9._-:`), which
//! is URL-path-safe.

use bij_kernel::Denial;

use crate::composition::PageProvenance;
use crate::selection::{CrossReads, CrossRecord, VerdictReads, VerdictRecord};
use crate::{ForwardedIdentity, sha256_hex};

#[derive(Debug, Clone)]
pub struct HttpSelectionBreedingClient {
    transport: crate::transport::SiblingTransport,
}

impl HttpSelectionBreedingClient {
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

    async fn get(
        &self,
        identity: &ForwardedIdentity,
        path: &str,
    ) -> Result<(reqwest::StatusCode, String, String), Denial> {
        let (client, url) = self.transport.get(path).await?;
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
        Ok((status, text, digest))
    }
}

fn map_denial(body: &str) -> Denial {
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
struct VerdictRow {
    public_id: String,
    code: String,
    name: String,
    subject_ref: String,
    decision: String,
    trial_ref: Option<String>,
    notes: Option<String>,
}

#[derive(serde::Deserialize)]
#[serde(rename_all = "camelCase")]
struct CrossRow {
    public_id: String,
    code: String,
    name: String,
    project_ref: String,
    female_parent: String,
    male_parent: String,
}

impl VerdictReads for HttpSelectionBreedingClient {
    async fn get_verdict_by_code(
        &self,
        identity: &ForwardedIdentity,
        code: &str,
    ) -> Result<Option<(VerdictRecord, PageProvenance)>, Denial> {
        let endpoint = format!("/api/v2/breeding/selections/by-code/{code}");
        let (status, body, digest) = self.get(identity, &endpoint).await?;
        if status == reqwest::StatusCode::NOT_FOUND {
            return Ok(None);
        }
        if !status.is_success() {
            return Err(map_denial(&body));
        }
        let row: VerdictRow = serde_json::from_str(&body).map_err(|_| Denial::Storage)?;
        Ok(Some((
            VerdictRecord {
                public_id: row.public_id,
                code: row.code,
                name: row.name,
                subject_ref: row.subject_ref,
                decision: row.decision,
                trial_ref: row.trial_ref,
                notes: row.notes,
            },
            PageProvenance {
                endpoint,
                body_digest: digest,
                total: 1,
            },
        )))
    }
}

impl CrossReads for HttpSelectionBreedingClient {
    async fn get_cross(
        &self,
        identity: &ForwardedIdentity,
        public_id: &str,
    ) -> Result<Option<(CrossRecord, PageProvenance)>, Denial> {
        let endpoint = format!("/api/v2/breeding/crosses/{public_id}");
        let (status, body, digest) = self.get(identity, &endpoint).await?;
        if status == reqwest::StatusCode::NOT_FOUND {
            return Ok(None);
        }
        if !status.is_success() {
            return Err(map_denial(&body));
        }
        let row: CrossRow = serde_json::from_str(&body).map_err(|_| Denial::Storage)?;
        Ok(Some((
            CrossRecord {
                public_id: row.public_id,
                code: row.code,
                name: row.name,
                project_ref: row.project_ref,
                female_parent: row.female_parent,
                male_parent: row.male_parent,
            },
            PageProvenance {
                endpoint,
                body_digest: digest,
                total: 1,
            },
        )))
    }
}
