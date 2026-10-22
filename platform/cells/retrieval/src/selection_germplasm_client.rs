//! Live germplasm adapter behind the selection `AccessionReads` contract.
//!
//! Speaks the frozen germplasm OpenAPI contract over HTTP — the same door any
//! client uses — and forwards the caller's verified identity (dev headers or
//! the verified bearer token). Lookup 404 maps to `Ok(None)` (the probe
//! cascade continues to opaque citation); every other denial or transport
//! failure reads as the kernel taxonomy with unknown failures as `Storage`
//! so the composition path fails closed.

use bij_kernel::Denial;

use crate::composition::PageProvenance;
use crate::selection::{AccessionReads, AccessionRecord};
use crate::{ForwardedIdentity, sha256_hex};

#[derive(Debug, Clone)]
pub struct HttpSelectionGermplasmClient {
    transport: crate::transport::SiblingTransport,
}

impl HttpSelectionGermplasmClient {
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
struct AccessionRow {
    public_id: String,
    accession_number: String,
    accession_name: Option<String>,
    genus: String,
    species: String,
}

impl AccessionReads for HttpSelectionGermplasmClient {
    async fn get_accession(
        &self,
        identity: &ForwardedIdentity,
        public_id: &str,
    ) -> Result<Option<(AccessionRecord, PageProvenance)>, Denial> {
        let endpoint = format!("/api/v2/germplasm/accessions/{public_id}");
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
        if status == reqwest::StatusCode::NOT_FOUND {
            return Ok(None);
        }
        if !status.is_success() {
            return Err(map_denial(&text));
        }
        let row: AccessionRow = serde_json::from_str(&text).map_err(|_| Denial::Storage)?;
        Ok(Some((
            AccessionRecord {
                public_id: row.public_id,
                code: row.accession_number,
                name: row.accession_name,
                genus: row.genus,
                species: row.species,
            },
            PageProvenance {
                endpoint,
                body_digest: digest,
                total: 1,
            },
        )))
    }
}
