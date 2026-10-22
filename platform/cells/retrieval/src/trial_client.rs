//! Live trial adapter behind the `TrialReads` contract.
//!
//! Speaks the frozen trial OpenAPI contract over HTTP — the same door any
//! client uses — and forwards the caller's verified identity (dev headers or
//! the verified bearer token). Exact trial lookup maps upstream 404 to
//! `Ok(None)` (an absent trial is a zero-answer, not an error); every other
//! denial or transport failure reads as the kernel taxonomy with unknown
//! failures as `Storage` so the composition path fails closed. Codes come
//! from the frozen charset (`A-Za-z0-9._-:`), which is URL-path-safe, so no
//! additional encoding is applied beyond the query separator.

use bij_kernel::Denial;

use crate::composition::{PageProvenance, StudyRecord, TrialReads, TrialRecord};
use crate::{ForwardedIdentity, sha256_hex};

#[derive(Debug, Clone)]
pub struct HttpTrialClient {
    transport: crate::transport::SiblingTransport,
}

impl HttpTrialClient {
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

    /// Trial by public id for selection-evidence probing. `Ok(None)` on
    /// upstream 404 (lawful absence degrades to opaque citation); additive
    /// inherent method — the `TrialReads` trait surface is unchanged.
    pub async fn get_trial_by_id(
        &self,
        identity: &ForwardedIdentity,
        public_id: &str,
    ) -> Result<
        Option<(
            crate::composition::TrialRecord,
            crate::composition::PageProvenance,
        )>,
        Denial,
    > {
        let endpoint = format!("/api/v2/trials/trials/{public_id}");
        let (status, body, digest) = self.get(identity, &endpoint).await?;
        if status == reqwest::StatusCode::NOT_FOUND {
            return Ok(None);
        }
        if !status.is_success() {
            return Err(map_denial(&body));
        }
        let row: TrialRow = serde_json::from_str(&body).map_err(|_| Denial::Storage)?;
        Ok(Some((
            crate::composition::TrialRecord {
                public_id: row.public_id,
                code: row.code,
                name: row.name,
            },
            crate::composition::PageProvenance {
                endpoint,
                body_digest: digest,
                total: 1,
            },
        )))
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
struct TrialRow {
    public_id: String,
    code: String,
    name: String,
}

#[derive(serde::Deserialize)]
#[serde(rename_all = "camelCase")]
struct StudyRow {
    public_id: String,
    code: String,
    name: String,
}

#[derive(serde::Deserialize)]
#[serde(rename_all = "camelCase")]
struct StudyList {
    data: Vec<StudyRow>,
    pagination: Pagination,
}

#[derive(serde::Deserialize)]
struct Pagination {
    total: u64,
}

impl TrialReads for HttpTrialClient {
    async fn get_trial_by_code(
        &self,
        identity: &ForwardedIdentity,
        code: &str,
    ) -> Result<Option<(TrialRecord, PageProvenance)>, Denial> {
        let endpoint = format!("/api/v2/trials/trials/by-code/{code}");
        let (status, body, digest) = self.get(identity, &endpoint).await?;
        if status == reqwest::StatusCode::NOT_FOUND {
            return Ok(None);
        }
        if !status.is_success() {
            return Err(map_denial(&body));
        }
        let row: TrialRow = serde_json::from_str(&body).map_err(|_| Denial::Storage)?;
        Ok(Some((
            TrialRecord {
                public_id: row.public_id,
                code: row.code,
                name: row.name,
            },
            PageProvenance {
                endpoint,
                body_digest: digest,
                total: 1,
            },
        )))
    }

    async fn list_studies(
        &self,
        identity: &ForwardedIdentity,
        trial_code: &str,
    ) -> Result<(Vec<StudyRecord>, PageProvenance), Denial> {
        let endpoint = format!("/api/v2/trials/studies?trialCode={trial_code}&page=1&pageSize=50");
        let (status, body, digest) = self.get(identity, &endpoint).await?;
        if !status.is_success() {
            return Err(map_denial(&body));
        }
        let list: StudyList = serde_json::from_str(&body).map_err(|_| Denial::Storage)?;
        Ok((
            list.data
                .into_iter()
                .map(|row| StudyRecord {
                    public_id: row.public_id,
                    code: row.code,
                    name: row.name,
                })
                .collect(),
            PageProvenance {
                endpoint,
                body_digest: digest,
                total: list.pagination.total,
            },
        ))
    }
}
