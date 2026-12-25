//! Exercise the same authenticated router as the application, using synthetic data.
use aum_gateway::AuthenticatedUser;
use aum_reevu::{AppState, routes, tools::ToolRegistry};
use axum::{body::Body, http::Request};
use http_body_util::BodyExt;
use serde_json::{Value, json};
use std::sync::Arc;
use tower::ServiceExt;
use uuid::Uuid;

pub async fn chat(tools: ToolRegistry, tenant: Uuid, message: &str) -> Value {
    assert_eq!(
        std::env::var("REEVU_CODEX_LIVE").as_deref(),
        Ok("1"),
        "live inference is opt-in"
    );
    let app = routes(AppState::new(Arc::new(tools), None));
    let caller = AuthenticatedUser {
        issuer: "fixture".into(),
        subject: "reevu-test".into(),
        email: "test@invalid.local".into(),
        tenant_id: Some(tenant),
        tenant_claim: String::new(),
        is_admin: false,
        permissions: vec!["germplasm:accession:read".into()],
    };
    let request = Request::post("/chat/")
        .extension(caller)
        .header("content-type", "application/json")
        .body(Body::from(
            json!({"message":message,"allow_tools":true}).to_string(),
        ))
        .unwrap();
    let response = app.oneshot(request).await.unwrap();
    let status = response.status();
    let bytes = response.into_body().collect().await.unwrap().to_bytes();
    assert!(status.is_success(), "{status} {bytes:?}");
    let reply: Value = serde_json::from_slice(&bytes).unwrap();
    assert_eq!(reply["provider"], "codex");
    reply
}
