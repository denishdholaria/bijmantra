//! Live seedlot adapter behind the `SeedlotEvidence` contract.
//!
//! Speaks the frozen seedlot OpenAPI contract over HTTP — the same door any
//! client uses — and forwards the caller's verified identity (dev headers or
//! the verified bearer token). Denial codes from the seedlot boundary are
//! mapped back into the kernel taxonomy; transport failures read as
//! `storage_unavailable` so the answer path fails closed.

use bij_kernel::Denial;

use crate::{AdjustmentEvidence, ForwardedIdentity, SeedlotEvidence, SeedlotResponse, sha256_hex};

#[derive(Debug, Clone)]
pub struct HttpSeedlotClient {
    transport: crate::transport::SiblingTransport,
}

impl HttpSeedlotClient {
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

impl SeedlotEvidence for HttpSeedlotClient {
    async fn list_adjustments(
        &self,
        identity: &ForwardedIdentity,
        lot_id: &str,
    ) -> Result<SeedlotResponse, Denial> {
        let path = format!("/api/v2/seed-inventory/adjustments?seedLotDbId={lot_id}");
        let (client, url) = self.transport.get(&path).await?;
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
        let body_digest = sha256_hex(&String::from_utf8_lossy(&body));

        if !status.is_success() {
            let code = serde_json::from_slice::<serde_json::Value>(&body)
                .ok()
                .and_then(|value| {
                    value
                        .get("error")
                        .and_then(|error| error.get("code"))
                        .and_then(|code| code.as_str())
                        .map(str::to_owned)
                });
            return Err(match code.as_deref() {
                Some("unauthorized") => Denial::Unauthorized,
                Some("tenant_scope") => Denial::TenantScope,
                Some("invalid_input") => Denial::InvalidInput,
                _ => Denial::Storage,
            });
        }

        #[derive(serde::Deserialize)]
        #[serde(rename_all = "camelCase")]
        struct AdjustmentRow {
            public_id: String,
            sequence: u64,
            quantity_scaled: i64,
            unit: String,
            adjustment_type: String,
        }

        #[derive(serde::Deserialize)]
        #[serde(rename_all = "camelCase")]
        struct AdjustmentList {
            data: Vec<AdjustmentRow>,
        }

        let list: AdjustmentList = serde_json::from_slice(&body).map_err(|_| Denial::Storage)?;
        Ok(SeedlotResponse {
            body_digest,
            adjustments: list
                .data
                .into_iter()
                .map(|row| AdjustmentEvidence {
                    public_id: row.public_id,
                    sequence: row.sequence,
                    quantity_scaled: row.quantity_scaled,
                    unit: row.unit,
                    adjustment_type: row.adjustment_type,
                })
                .collect(),
        })
    }
}
