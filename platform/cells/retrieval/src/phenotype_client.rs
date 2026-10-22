//! Live phenotype adapter behind the `PhenotypeReads` contract.
//!
//! Speaks the frozen phenotype OpenAPI contract over HTTP — the same door any
//! client uses — and forwards the caller's verified identity (dev headers or
//! the verified bearer token). Denial codes map back into the kernel
//! taxonomy; transport or shape failures read as `Storage` so the composition
//! path fails closed. Values and timestamps are carried byte-identical and
//! never parsed here. Unit codes come from the frozen charset
//! (`A-Za-z0-9._-:`), which is URL-query-safe unencoded.

use bij_kernel::Denial;

use crate::composition::{ObservationRecord, PageProvenance, PhenotypeReads, UnitRecord};
use crate::{ForwardedIdentity, sha256_hex};

#[derive(Debug, Clone)]
pub struct HttpPhenotypeClient {
    transport: crate::transport::SiblingTransport,
}

impl HttpPhenotypeClient {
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
struct UnitRow {
    public_id: String,
    code: String,
    name: String,
    study_ref: Option<String>,
    germplasm_ref: Option<String>,
}

#[derive(serde::Deserialize)]
#[serde(rename_all = "camelCase")]
struct ObservationRow {
    public_id: String,
    code: String,
    variable_ref: String,
    value: String,
    observed_at: Option<String>,
}

#[derive(serde::Deserialize)]
#[serde(rename_all = "camelCase")]
struct UnitList {
    data: Vec<UnitRow>,
    pagination: Pagination,
}

#[derive(serde::Deserialize)]
#[serde(rename_all = "camelCase")]
struct ObservationList {
    data: Vec<ObservationRow>,
    pagination: Pagination,
}

#[derive(serde::Deserialize)]
struct Pagination {
    total: u64,
}

impl PhenotypeReads for HttpPhenotypeClient {
    async fn list_units(
        &self,
        identity: &ForwardedIdentity,
    ) -> Result<(Vec<UnitRecord>, PageProvenance), Denial> {
        let endpoint = "/api/v2/phenotype/units?page=1&pageSize=50".to_owned();
        let (status, body, digest) = self.get(identity, &endpoint).await?;
        if !status.is_success() {
            return Err(map_denial(&body));
        }
        let list: UnitList = serde_json::from_str(&body).map_err(|_| Denial::Storage)?;
        Ok((
            list.data
                .into_iter()
                .map(|row| UnitRecord {
                    public_id: row.public_id,
                    code: row.code,
                    name: row.name,
                    study_ref: row.study_ref,
                    germplasm_ref: row.germplasm_ref,
                })
                .collect(),
            PageProvenance {
                endpoint,
                body_digest: digest,
                total: list.pagination.total,
            },
        ))
    }

    async fn list_observations(
        &self,
        identity: &ForwardedIdentity,
        unit_code: &str,
    ) -> Result<(Vec<ObservationRecord>, PageProvenance), Denial> {
        let endpoint =
            format!("/api/v2/phenotype/observations?unitCode={unit_code}&page=1&pageSize=50");
        let (status, body, digest) = self.get(identity, &endpoint).await?;
        if !status.is_success() {
            return Err(map_denial(&body));
        }
        let list: ObservationList = serde_json::from_str(&body).map_err(|_| Denial::Storage)?;
        Ok((
            list.data
                .into_iter()
                // The owning unit travels in the cell's composition wrapper
                // (exact `unitCode` filter), not in the record itself.
                .map(|row| ObservationRecord {
                    public_id: row.public_id,
                    code: row.code,
                    value: row.value,
                    observed_at: row.observed_at,
                    variable_ref: row.variable_ref,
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
