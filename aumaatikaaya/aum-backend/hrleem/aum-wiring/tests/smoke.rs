#![allow(clippy::await_holding_lock)]
use axum::body::Body;
use axum::http::{Request, StatusCode};
use std::sync::Mutex;
use tower::ServiceExt;

static ENV_LOCK: Mutex<()> = Mutex::new(());

async fn auth_token(app: &axum::Router) -> String {
    let _ = app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/auth/register")
                .header("content-type", "application/json")
                .body(Body::from(
                    r#"{"email":"test@example.com","password":"secret","name":"test"}"#,
                ))
                .unwrap(),
        )
        .await;
    let res = app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/auth/login")
                .header("content-type", "application/x-www-form-urlencoded")
                .body(Body::from("email=test%40example.com&password=secret"))
                .unwrap(),
        )
        .await
        .unwrap();
    let bytes = axum::body::to_bytes(res.into_body(), 1024 * 1024)
        .await
        .unwrap();
    let v: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
    v["access_token"].as_str().unwrap().to_string()
}

async fn tenant_id_for(app: &axum::Router, token: &str) -> String {
    let res = app
        .clone()
        .oneshot(
            Request::builder()
                .uri("/api/auth/me")
                .header("authorization", format!("Bearer {}", token))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    let bytes = axum::body::to_bytes(res.into_body(), 1024 * 1024)
        .await
        .unwrap();
    let v: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
    v["tenant_id"].as_str().unwrap().to_string()
}

async fn admin_token(app: &axum::Router) -> String {
    unsafe {
        std::env::set_var("AUM_ADMIN_EMAILS", "admin@example.com");
        std::env::set_var("AUM_ADMIN_BOOTSTRAP_TOKEN", "bootstrap-secret");
    }
    let _ = app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/auth/register")
                .header("content-type", "application/json")
                .body(Body::from(
                    r#"{"email":"admin@example.com","password":"secret","name":"admin"}"#,
                ))
                .unwrap(),
        )
        .await;
    let res = app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/auth/login")
                .header("content-type", "application/x-www-form-urlencoded")
                .body(Body::from("email=admin%40example.com&password=secret"))
                .unwrap(),
        )
        .await
        .unwrap();
    let bytes = axum::body::to_bytes(res.into_body(), 1024 * 1024)
        .await
        .unwrap();
    let v: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
    let tok = v["access_token"].as_str().unwrap().to_string();
    let _ = app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/bootstrap-admin")
                .header("authorization", format!("Bearer {}", tok))
                .header("x-admin-bootstrap-token", "bootstrap-secret")
                .body(Body::empty())
                .unwrap(),
        )
        .await;
    tok
}

#[test]
fn config_missing_secret_fails_closed() {
    let _g = ENV_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    // SAFETY: env var access is serialized by ENV_LOCK in tests.
    unsafe {
        std::env::remove_var("JWT_SECRET");
    }
    // SAFETY: env var access is serialized by ENV_LOCK in tests.
    unsafe {
        std::env::remove_var("DATABASE_URL");
    }
    // SAFETY: env var access is serialized by ENV_LOCK in tests.
    unsafe {
        std::env::set_var("AUM_ENV", "development");
    }
    let err = aum_wiring::config::AppConfig::from_env().unwrap_err();
    assert!(err.to_string().contains("JWT_SECRET"));
    // SAFETY: env var access is serialized by ENV_LOCK in tests.
    unsafe {
        std::env::remove_var("AUM_ENV");
    }
}

#[test]
fn config_insecure_secret_fails_closed() {
    let _g = ENV_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    // SAFETY: env var access is serialized by ENV_LOCK in tests.
    unsafe {
        std::env::set_var("JWT_SECRET", "dev-secret-change-me");
    }
    // SAFETY: env var access is serialized by ENV_LOCK in tests.
    unsafe {
        std::env::remove_var("DATABASE_URL");
    }
    // SAFETY: env var access is serialized by ENV_LOCK in tests.
    unsafe {
        std::env::set_var("AUM_ENV", "development");
    }
    let err = aum_wiring::config::AppConfig::from_env().unwrap_err();
    assert!(err.to_string().contains("publicly known"));
    // SAFETY: env var access is serialized by ENV_LOCK in tests.
    unsafe {
        std::env::remove_var("JWT_SECRET");
    }
    // SAFETY: env var access is serialized by ENV_LOCK in tests.
    unsafe {
        std::env::remove_var("AUM_ENV");
    }
}

#[test]
fn config_production_requires_database() {
    let _g = ENV_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    // SAFETY: env var access is serialized by ENV_LOCK in tests.
    unsafe {
        std::env::set_var("AUM_AUTH_MODE", "oidc");
    }
    // SAFETY: env var access is serialized by ENV_LOCK in tests.
    unsafe {
        std::env::set_var("BIJMANTRA_OIDC_ISSUER", "http://localhost:18080");
    }
    // SAFETY: env var access is serialized by ENV_LOCK in tests.
    unsafe {
        std::env::set_var("BIJMANTRA_OIDC_AUDIENCE", "bijmantra-api");
    }
    // SAFETY: env var access is serialized by ENV_LOCK in tests.
    unsafe {
        std::env::remove_var("DATABASE_URL");
    }
    // SAFETY: env var access is serialized by ENV_LOCK in tests.
    unsafe {
        std::env::set_var("AUM_ENV", "production");
    }
    let err = aum_wiring::config::AppConfig::from_env().unwrap_err();
    assert!(err.to_string().contains("DATABASE_URL"));
    // SAFETY: env var access is serialized by ENV_LOCK in tests.
    unsafe {
        std::env::remove_var("AUM_AUTH_MODE");
    }
    // SAFETY: env var access is serialized by ENV_LOCK in tests.
    unsafe {
        std::env::remove_var("BIJMANTRA_OIDC_ISSUER");
    }
    // SAFETY: env var access is serialized by ENV_LOCK in tests.
    unsafe {
        std::env::remove_var("BIJMANTRA_OIDC_AUDIENCE");
    }
    // SAFETY: env var access is serialized by ENV_LOCK in tests.
    unsafe {
        std::env::remove_var("AUM_ENV");
    }
}

#[test]
fn config_production_requires_auth_mode() {
    let _g = ENV_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    // SAFETY: env var access is serialized by ENV_LOCK in tests.
    unsafe {
        std::env::remove_var("AUM_AUTH_MODE");
    }
    // SAFETY: env var access is serialized by ENV_LOCK in tests.
    unsafe {
        std::env::set_var("AUM_ENV", "production");
    }
    // SAFETY: env var access is serialized by ENV_LOCK in tests.
    unsafe {
        std::env::set_var("BIJMANTRA_OIDC_ISSUER", "http://localhost:18080");
    }
    // SAFETY: env var access is serialized by ENV_LOCK in tests.
    unsafe {
        std::env::set_var("BIJMANTRA_OIDC_AUDIENCE", "bijmantra-api");
    }
    // SAFETY: env var access is serialized by ENV_LOCK in tests.
    unsafe {
        std::env::set_var("DATABASE_URL", "postgres://x");
    }
    let err = aum_wiring::config::AppConfig::from_env().unwrap_err();
    assert!(err.to_string().contains("AUM_AUTH_MODE"));
    // SAFETY: env var access is serialized by ENV_LOCK in tests.
    unsafe {
        std::env::remove_var("AUM_ENV");
    }
    // SAFETY: env var access is serialized by ENV_LOCK in tests.
    unsafe {
        std::env::remove_var("BIJMANTRA_OIDC_ISSUER");
    }
    // SAFETY: env var access is serialized by ENV_LOCK in tests.
    unsafe {
        std::env::remove_var("BIJMANTRA_OIDC_AUDIENCE");
    }
    // SAFETY: env var access is serialized by ENV_LOCK in tests.
    unsafe {
        std::env::remove_var("DATABASE_URL");
    }
}

#[test]
fn config_production_rejects_local_mode() {
    let _g = ENV_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    // SAFETY: env var access is serialized by ENV_LOCK in tests.
    unsafe {
        std::env::set_var("AUM_AUTH_MODE", "local");
    }
    // SAFETY: env var access is serialized by ENV_LOCK in tests.
    unsafe {
        std::env::set_var("AUM_ENV", "production");
    }
    // SAFETY: env var access is serialized by ENV_LOCK in tests.
    unsafe {
        std::env::set_var("DATABASE_URL", "postgres://x");
    }
    // SAFETY: env var access is serialized by ENV_LOCK in tests.
    unsafe {
        std::env::set_var("JWT_SECRET", "a-real-secret-value");
    }
    let err = aum_wiring::config::AppConfig::from_env().unwrap_err();
    assert!(
        err.to_string()
            .contains("local authentication is not allowed")
    );
    // SAFETY: env var access is serialized by ENV_LOCK in tests.
    unsafe {
        std::env::remove_var("AUM_AUTH_MODE");
    }
    // SAFETY: env var access is serialized by ENV_LOCK in tests.
    unsafe {
        std::env::remove_var("AUM_ENV");
    }
    // SAFETY: env var access is serialized by ENV_LOCK in tests.
    unsafe {
        std::env::remove_var("DATABASE_URL");
    }
    // SAFETY: env var access is serialized by ENV_LOCK in tests.
    unsafe {
        std::env::remove_var("JWT_SECRET");
    }
}

#[test]
fn config_oidc_requires_issuer_and_audience() {
    let _g = ENV_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    // SAFETY: env var access is serialized by ENV_LOCK in tests.
    unsafe {
        std::env::set_var("AUM_AUTH_MODE", "oidc");
    }
    // SAFETY: env var access is serialized by ENV_LOCK in tests.
    unsafe {
        std::env::set_var("AUM_ENV", "development");
    }
    // SAFETY: env var access is serialized by ENV_LOCK in tests.
    unsafe {
        std::env::remove_var("BIJMANTRA_OIDC_ISSUER");
    }
    // SAFETY: env var access is serialized by ENV_LOCK in tests.
    unsafe {
        std::env::remove_var("BIJMANTRA_OIDC_AUDIENCE");
    }
    let err = aum_wiring::config::AppConfig::from_env().unwrap_err();
    assert!(err.to_string().contains("BIJMANTRA_OIDC_ISSUER"));
    // SAFETY: env var access is serialized by ENV_LOCK in tests.
    unsafe {
        std::env::remove_var("AUM_AUTH_MODE");
    }
    // SAFETY: env var access is serialized by ENV_LOCK in tests.
    unsafe {
        std::env::remove_var("AUM_ENV");
    }
}

#[test]
fn config_development_allows_in_memory() {
    let _g = ENV_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    // SAFETY: env var access is serialized by ENV_LOCK in tests.
    unsafe {
        std::env::set_var("JWT_SECRET", "a-real-secret-value");
    }
    // SAFETY: env var access is serialized by ENV_LOCK in tests.
    unsafe {
        std::env::remove_var("DATABASE_URL");
    }
    // SAFETY: env var access is serialized by ENV_LOCK in tests.
    unsafe {
        std::env::set_var("AUM_ENV", "development");
    }
    let cfg = aum_wiring::config::AppConfig::from_env().unwrap();
    assert!(cfg.allows_in_memory());
    assert_eq!(
        cfg.environment,
        aum_wiring::config::Environment::Development
    );
    // SAFETY: env var access is serialized by ENV_LOCK in tests.
    unsafe {
        std::env::remove_var("JWT_SECRET");
    }
    // SAFETY: env var access is serialized by ENV_LOCK in tests.
    unsafe {
        std::env::remove_var("AUM_ENV");
    }
}

#[test]
fn config_layered_file_provides_values() {
    let _g = ENV_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    // SAFETY: env var access is serialized by ENV_LOCK in tests.
    unsafe {
        std::env::remove_var("AUM_ENV");
    }
    // SAFETY: env var access is serialized by ENV_LOCK in tests.
    unsafe {
        std::env::remove_var("AUM_AUTH_MODE");
    }
    // SAFETY: env var access is serialized by ENV_LOCK in tests.
    unsafe {
        std::env::remove_var("JWT_SECRET");
    }
    // SAFETY: env var access is serialized by ENV_LOCK in tests.
    unsafe {
        std::env::remove_var("DATABASE_URL");
    }
    let path = std::env::temp_dir().join("aum-layered-config.json");
    std::fs::write(&path, r#"{"environment":"development","auth_mode":"local","jwt_secret":"file-secret-value","database_url":"postgres://file"}"#).unwrap();
    // SAFETY: env var access is serialized by ENV_LOCK in tests.
    unsafe {
        std::env::set_var("AUM_CONFIG_FILE", path.to_str().unwrap());
    }
    let cfg = aum_wiring::config::AppConfig::from_layered().unwrap();
    assert_eq!(
        cfg.environment,
        aum_wiring::config::Environment::Development
    );
    assert_eq!(cfg.auth_mode, aum_wiring::config::AuthMode::Local);
    assert_eq!(cfg.jwt_secret, "file-secret-value");
    assert_eq!(cfg.database_url.as_deref(), Some("postgres://file"));
    // SAFETY: env var access is serialized by ENV_LOCK in tests.
    unsafe {
        std::env::remove_var("AUM_CONFIG_FILE");
    }
    let _ = std::fs::remove_file(path);
}

#[test]
fn config_layered_env_overrides_file() {
    let _g = ENV_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    // SAFETY: env var access is serialized by ENV_LOCK in tests.
    unsafe {
        std::env::remove_var("AUM_ENV");
    }
    // SAFETY: env var access is serialized by ENV_LOCK in tests.
    unsafe {
        std::env::remove_var("AUM_AUTH_MODE");
    }
    // SAFETY: env var access is serialized by ENV_LOCK in tests.
    unsafe {
        std::env::set_var("JWT_SECRET", "env-secret-value");
    }
    // SAFETY: env var access is serialized by ENV_LOCK in tests.
    unsafe {
        std::env::remove_var("DATABASE_URL");
    }
    let path = std::env::temp_dir().join("aum-layered-override.json");
    std::fs::write(
        &path,
        r#"{"environment":"development","auth_mode":"local","jwt_secret":"file-secret-value"}"#,
    )
    .unwrap();
    // SAFETY: env var access is serialized by ENV_LOCK in tests.
    unsafe {
        std::env::set_var("AUM_CONFIG_FILE", path.to_str().unwrap());
    }
    let cfg = aum_wiring::config::AppConfig::from_layered().unwrap();
    assert_eq!(cfg.jwt_secret, "env-secret-value");
    // SAFETY: env var access is serialized by ENV_LOCK in tests.
    unsafe {
        std::env::remove_var("JWT_SECRET");
    }
    // SAFETY: env var access is serialized by ENV_LOCK in tests.
    unsafe {
        std::env::remove_var("AUM_CONFIG_FILE");
    }
    let _ = std::fs::remove_file(path);
}

#[test]
fn config_layered_invalid_file_fails() {
    let _g = ENV_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let path = std::env::temp_dir().join("aum-layered-invalid.json");
    std::fs::write(&path, "{not json").unwrap();
    // SAFETY: env var access is serialized by ENV_LOCK in tests.
    unsafe {
        std::env::set_var("AUM_CONFIG_FILE", path.to_str().unwrap());
    }
    let err = aum_wiring::config::AppConfig::from_layered().unwrap_err();
    assert!(err.to_string().contains("invalid layered config file"));
    // SAFETY: env var access is serialized by ENV_LOCK in tests.
    unsafe {
        std::env::remove_var("AUM_CONFIG_FILE");
    }
    let _ = std::fs::remove_file(path);
}

#[tokio::test]
async fn session_switching() {
    let app = aum_wiring::build_app();
    let token = auth_token(&app).await;
    // create two sessions
    let mut ids = Vec::new();
    for _ in 0..2 {
        let res = app
            .clone()
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/api/v2/sessions")
                    .header("authorization", format!("Bearer {}", token))
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(res.status(), StatusCode::OK);
        let bytes = axum::body::to_bytes(res.into_body(), 1024 * 1024)
            .await
            .unwrap();
        let v: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
        ids.push(v["id"].as_str().unwrap().to_string());
    }
    // list
    let res = app
        .clone()
        .oneshot(
            Request::builder()
                .method("GET")
                .uri("/api/v2/sessions")
                .header("authorization", format!("Bearer {}", token))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::OK);
    let bytes = axum::body::to_bytes(res.into_body(), 1024 * 1024)
        .await
        .unwrap();
    let v: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
    assert_eq!(v.as_array().unwrap().len(), 2);
    // switch
    let res = app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/v2/sessions/switch")
                .header("authorization", format!("Bearer {}", token))
                .header("content-type", "application/json")
                .body(Body::from(format!(r#"{{"session_id":"{}"}}"#, ids[1])))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::OK);
}

#[test]
fn config_requirements_validate() {
    let _g = ENV_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    // SAFETY: env var access is serialized by ENV_LOCK in tests.
    unsafe {
        std::env::remove_var("AUM_CONFIG_FILE");
    }
    // SAFETY: env var access is serialized by ENV_LOCK in tests.
    unsafe {
        std::env::set_var("JWT_SECRET", "a-real-secret-value");
    }
    // SAFETY: env var access is serialized by ENV_LOCK in tests.
    unsafe {
        std::env::set_var("AUM_ENV", "development");
    }
    let mut config = aum_wiring::config::AppConfig::from_layered().unwrap();
    config.provider_timeout_secs = 10;
    let requirements = aum_wiring::config::ConfigRequirements {
        min_provider_timeout_secs: Some(20),
        required_auth_mode: Some(aum_wiring::config::AuthMode::Local),
        require_database: false,
    };
    assert!(requirements.validate(&config).is_err());
    config.provider_timeout_secs = 30;
    assert!(requirements.validate(&config).is_ok());
    // SAFETY: env var access is serialized by ENV_LOCK in tests.
    unsafe {
        std::env::remove_var("JWT_SECRET");
    }
    // SAFETY: env var access is serialized by ENV_LOCK in tests.
    unsafe {
        std::env::remove_var("AUM_ENV");
    }
}

#[tokio::test]
async fn config_reload() {
    let _g = ENV_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    // SAFETY: env var access is serialized by ENV_LOCK in tests.
    unsafe {
        std::env::set_var("JWT_SECRET", "a-real-secret-value");
    }
    // SAFETY: env var access is serialized by ENV_LOCK in tests.
    unsafe {
        std::env::set_var("AUM_ENV", "development");
    }
    let app = aum_wiring::build_app();
    let token = auth_token(&app).await;
    let denied = app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/v2/reevu/config/reload")
                .header("authorization", format!("Bearer {token}"))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(denied.status(), StatusCode::FORBIDDEN);
    let token = admin_token(&app).await;
    let res = app
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/v2/reevu/config/reload")
                .header("authorization", format!("Bearer {}", token))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::OK);
    let bytes = axum::body::to_bytes(res.into_body(), 1024 * 1024)
        .await
        .unwrap();
    let v: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
    assert_eq!(v["status"], "ok");
    // SAFETY: env var access is serialized by ENV_LOCK in tests.
    unsafe {
        std::env::remove_var("JWT_SECRET");
    }
    // SAFETY: env var access is serialized by ENV_LOCK in tests.
    unsafe {
        std::env::remove_var("AUM_ENV");
    }
}

#[tokio::test]
async fn reevu_feedback() {
    let app = aum_wiring::build_app();
    let token = auth_token(&app).await;
    let res = app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/v2/reevu/feedback")
                .header("authorization", format!("Bearer {}", token))
                .header("content-type", "application/json")
                .body(Body::from(r#"{"message":"hi","rating":5}"#))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::OK);
    let res = app
        .oneshot(
            Request::builder()
                .method("GET")
                .uri("/api/v2/reevu/feedback")
                .header("authorization", format!("Bearer {}", token))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::OK);
}

#[tokio::test]
async fn monitoring_metrics_text() {
    let app = aum_wiring::build_app();
    let token = auth_token(&app).await;
    let res = app
        .oneshot(
            Request::builder()
                .method("GET")
                .uri("/api/v2/metrics/text")
                .header("authorization", format!("Bearer {}", token))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::OK);
}

#[tokio::test]
async fn compliance_report() {
    let app = aum_wiring::build_app();
    let token = auth_token(&app).await;
    let res = app
        .oneshot(
            Request::builder()
                .method("GET")
                .uri("/api/v2/compliance/report")
                .header("authorization", format!("Bearer {}", token))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::OK);
}

#[tokio::test]
async fn optimization_status() {
    let app = aum_wiring::build_app();
    let token = auth_token(&app).await;
    let res = app
        .oneshot(
            Request::builder()
                .method("GET")
                .uri("/api/v2/reevu/optimization/status")
                .header("authorization", format!("Bearer {}", token))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::OK);
}

#[tokio::test]
async fn field_events() {
    let app = aum_wiring::build_app();
    let token = auth_token(&app).await;
    // create field
    let res = app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/v2/fields")
                .header("authorization", format!("Bearer {}", token))
                .header("content-type", "application/json")
                .body(Body::from(r#"{"name":"F1"}"#))
                .unwrap(),
        )
        .await
        .unwrap();
    let bytes = axum::body::to_bytes(res.into_body(), 1024 * 1024)
        .await
        .unwrap();
    let v: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
    let id = v["id"].as_str().unwrap();
    // record event
    let res = app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri(format!("/api/v2/fields/{}/events", id))
                .header("authorization", format!("Bearer {}", token))
                .header("content-type", "application/json")
                .body(Body::from(
                    r#"{"event_type":"reading","payload":{"temp":22}}"#,
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::OK);
    // list events
    let res = app
        .oneshot(
            Request::builder()
                .method("GET")
                .uri(format!("/api/v2/fields/{}/events", id))
                .header("authorization", format!("Bearer {}", token))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::OK);
    let body = axum::body::to_bytes(res.into_body(), 1024 * 1024)
        .await
        .unwrap();
    let events: Vec<serde_json::Value> = serde_json::from_slice(&body).unwrap();
    assert_eq!(events.len(), 1);
}

#[tokio::test]
async fn data_sharing() {
    let app = aum_wiring::build_app();
    let token = auth_token(&app).await;
    // grant consent
    let res = app.clone().oneshot(
        Request::builder().method("POST").uri("/api/v2/data/consents")
            .header("authorization", format!("Bearer {}", token))
            .header("content-type","application/json")
            .body(Body::from(r#"{"tenant_id":"00000000-0000-0000-0000-000000000099","scope":"records","granted":true}"#)).unwrap()
    ).await.unwrap();
    assert_eq!(res.status(), StatusCode::OK);
    let body = axum::body::to_bytes(res.into_body(), 1024 * 1024)
        .await
        .unwrap();
    let consent: serde_json::Value = serde_json::from_slice(&body).unwrap();
    assert_ne!(consent["tenant_id"], "00000000-0000-0000-0000-000000000099");
    let res = app
        .clone()
        .oneshot(
            Request::builder()
                .method("GET")
                .uri("/api/v2/data/consents")
                .header("authorization", format!("Bearer {}", token))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::OK);
    let body = axum::body::to_bytes(res.into_body(), 1024 * 1024)
        .await
        .unwrap();
    let consents: Vec<serde_json::Value> = serde_json::from_slice(&body).unwrap();
    assert_eq!(consents.len(), 1);
    assert_eq!(consents[0]["id"], consent["id"]);
    // export
    let res = app
        .clone()
        .oneshot(
            Request::builder()
                .method("GET")
                .uri("/api/v2/data/export")
                .header("authorization", format!("Bearer {}", token))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::OK);
}

#[tokio::test]
async fn governance_metadata() {
    let app = aum_wiring::build_app();
    let token = auth_token(&app).await;
    let res = app
        .oneshot(
            Request::builder()
                .method("GET")
                .uri("/api/v2/governance/metadata")
                .header("authorization", format!("Bearer {}", token))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::OK);
}

#[tokio::test]
async fn health_ok() {
    let app = aum_wiring::build_app();
    let res = app
        .oneshot(
            Request::builder()
                .uri("/health")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::OK);
}

#[tokio::test]
async fn unknown_api_route_returns_not_found() {
    let app = aum_wiring::build_app();
    let token = auth_token(&app).await;

    for method in ["GET", "POST"] {
        let response = app
            .clone()
            .oneshot(
                Request::builder()
                    .method(method)
                    .uri("/api/v2/unknown-route-regression")
                    .header("authorization", format!("Bearer {token}"))
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::NOT_FOUND, "{method}");
        let bytes = axum::body::to_bytes(response.into_body(), 1024)
            .await
            .unwrap();
        let body: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
        assert_eq!(body["code"], "route_not_found");
    }
}

#[tokio::test]
async fn health_region() {
    let app = aum_wiring::build_app();
    let res = app
        .oneshot(
            Request::builder()
                .uri("/health/region")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::OK);
}

#[tokio::test]
async fn create_program() {
    let app = aum_wiring::build_app();
    let token = auth_token(&app).await;
    let res = app
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/v2/core/programs")
                .header("authorization", format!("Bearer {}", token))
                .header("content-type", "application/json")
                .body(Body::from(r#"{"name":"P1","crop":"rice"}"#))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::OK);
}

#[tokio::test]
async fn reevu_chat_rejects_empty_message_without_calling_a_provider() {
    let app = aum_wiring::build_app();
    let token = auth_token(&app).await;
    let res = app
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/v2/chat/")
                .header("authorization", format!("Bearer {}", token))
                .header("content-type", "application/json")
                .body(Body::from(r#"{"message":""}"#))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::BAD_REQUEST);
}

#[tokio::test]
async fn reevu_tool_specs() {
    let app = aum_wiring::build_app();
    let token = auth_token(&app).await;
    let res = app
        .oneshot(
            Request::builder()
                .method("GET")
                .uri("/api/v2/reevu/tools/specs")
                .header("authorization", format!("Bearer {}", token))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::OK);
    let bytes = axum::body::to_bytes(res.into_body(), 1024 * 1024)
        .await
        .unwrap();
    let v: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
    assert!(v.is_array());
    assert!(!v.as_array().unwrap().is_empty());
}

#[tokio::test]
async fn reevu_diagnostics() {
    let app = aum_wiring::build_app();
    let token = auth_token(&app).await;
    let res = app
        .oneshot(
            Request::builder()
                .method("GET")
                .uri("/api/v2/reevu/diagnostics")
                .header("authorization", format!("Bearer {}", token))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::OK);
    let bytes = axum::body::to_bytes(res.into_body(), 1024 * 1024)
        .await
        .unwrap();
    let v: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
    let ready = aum_reevu::ProviderRegistry::new()
        .health_check()
        .await
        .is_ok();
    assert_eq!(v["provider"]["status"], if ready { "ok" } else { "error" });
    assert!(v["tools"]["count"].as_u64().unwrap() > 0);
}

#[tokio::test]
async fn reevu_provider_health() {
    let app = aum_wiring::build_app();
    let token = auth_token(&app).await;
    let res = app
        .oneshot(
            Request::builder()
                .method("GET")
                .uri("/api/v2/reevu/providers/health")
                .header("authorization", format!("Bearer {}", token))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::OK);
}

#[tokio::test]
async fn reevu_read_state() {
    let app = aum_wiring::build_app();
    let token = auth_token(&app).await;
    // create conversation
    let res = app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/v2/reevu/conversations")
                .header("authorization", format!("Bearer {}", token))
                .header("content-type", "application/json")
                .body(Body::from(r#"{"title":"t"}"#))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::OK);
    let bytes = axum::body::to_bytes(res.into_body(), 1024 * 1024)
        .await
        .unwrap();
    let v: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
    let id = v["id"].as_str().unwrap();
    // append message
    let res = app.clone().oneshot(
        Request::builder().method("POST").uri("/api/v2/reevu/conversations/".to_string() + id + "/messages")
            .header("authorization", format!("Bearer {}", token))
            .header("content-type","application/json")
            .body(Body::from(r#"{"conversation_id":"00000000-0000-0000-0000-000000000000","role":"user","content":"hi"}"#.replace("00000000-0000-0000-0000-000000000000", id))).unwrap()
    ).await.unwrap();
    assert_eq!(res.status(), StatusCode::OK);
    // read state
    let res = app
        .clone()
        .oneshot(
            Request::builder()
                .method("GET")
                .uri("/api/v2/reevu/conversations/".to_string() + id + "/read-state")
                .header("authorization", format!("Bearer {}", token))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::OK);
    let bytes = axum::body::to_bytes(res.into_body(), 1024 * 1024)
        .await
        .unwrap();
    let v: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
    assert_eq!(v["unread_count"], 1);
    // mark read
    let res = app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/v2/reevu/conversations/".to_string() + id + "/read")
                .header("authorization", format!("Bearer {}", token))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::OK);
    let bytes = axum::body::to_bytes(res.into_body(), 1024 * 1024)
        .await
        .unwrap();
    let v: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
    assert_eq!(v["unread_count"], 0);
}

#[tokio::test]
async fn create_seedlot() {
    let _g = ENV_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    // SAFETY: env var access is serialized by ENV_LOCK in tests.
    unsafe {
        std::env::set_var("AUM_ENV", "development");
    }
    let app = aum_wiring::build_app();
    let token = auth_token(&app).await;
    let res = app
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/v2/germplasm/seed-lots")
                .header("authorization", format!("Bearer {}", token))
                .header("content-type", "application/json")
                .body(Body::from(r#"{"lot_number":"L1","quantity":100}"#))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::OK);
    // SAFETY: env var access is serialized by ENV_LOCK in tests.
    unsafe {
        std::env::remove_var("AUM_ENV");
    }
}

#[tokio::test]
async fn production_disables_unscoped_germplasm_routes() {
    let _g = ENV_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    // SAFETY: env var access is serialized by ENV_LOCK in tests.
    unsafe {
        std::env::set_var("AUM_ENV", "production");
    }
    let app = aum_wiring::build_app();
    let token = auth_token(&app).await;
    let res = app
        .clone()
        .oneshot(
            Request::builder()
                .uri("/brapi/v2/seedlots")
                .header("authorization", format!("Bearer {}", token))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::NOT_FOUND);
    let res = app
        .oneshot(
            Request::builder()
                .uri("/api/v2/germplasm/accessions")
                .header("authorization", format!("Bearer {}", token))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert!(
        res.status() == StatusCode::OK
            || res.status() == StatusCode::FORBIDDEN
            || res.status() == StatusCode::UNAUTHORIZED
    );
    // SAFETY: env var access is serialized by ENV_LOCK in tests.
    unsafe {
        std::env::remove_var("AUM_ENV");
    }
}

#[tokio::test]
async fn missing_env_disables_unscoped_germplasm_routes() {
    let _g = ENV_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    // SAFETY: env var access is serialized by ENV_LOCK in tests.
    unsafe {
        std::env::remove_var("AUM_ENV");
    }
    let app = aum_wiring::build_app();
    let token = auth_token(&app).await;
    let res = app
        .clone()
        .oneshot(
            Request::builder()
                .uri("/brapi/v2/seedlots")
                .header("authorization", format!("Bearer {}", token))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::NOT_FOUND);
    let res = app
        .clone()
        .oneshot(
            Request::builder()
                .uri("/brapi/v2/seedlots")
                .header("authorization", format!("Bearer {}", token))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::NOT_FOUND);
    // SAFETY: env var access is serialized by ENV_LOCK in tests.
    unsafe {
        std::env::remove_var("AUM_ENV");
    }
}

#[tokio::test]
async fn invalid_env_disables_unscoped_germplasm_routes() {
    let _g = ENV_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    // SAFETY: env var access is serialized by ENV_LOCK in tests.
    unsafe {
        std::env::set_var("AUM_ENV", "prodution");
    }
    let app = aum_wiring::build_app();
    let token = auth_token(&app).await;
    let res = app
        .clone()
        .oneshot(
            Request::builder()
                .uri("/brapi/v2/seedlots")
                .header("authorization", format!("Bearer {}", token))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::NOT_FOUND);
    // SAFETY: env var access is serialized by ENV_LOCK in tests.
    unsafe {
        std::env::remove_var("AUM_ENV");
    }
}

#[tokio::test]
async fn brapi_germplasm_list() {
    let app = aum_wiring::build_app();
    let token = auth_token(&app).await;
    let res = app
        .oneshot(
            Request::builder()
                .uri("/brapi/v2/germplasm")
                .header("authorization", format!("Bearer {}", token))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::OK);
}

#[tokio::test]
async fn brapi_genotyping_samples() {
    let app = aum_wiring::build_app();
    let token = auth_token(&app).await;
    let res = app
        .oneshot(
            Request::builder()
                .uri("/brapi/v2/samples")
                .header("authorization", format!("Bearer {}", token))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::OK);
}

#[tokio::test]
async fn brapi_core_programs() {
    let app = aum_wiring::build_app();
    let token = auth_token(&app).await;
    let res = app
        .oneshot(
            Request::builder()
                .uri("/brapi/v2/programs")
                .header("authorization", format!("Bearer {}", token))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::OK);
}

#[tokio::test]
async fn brapi_pheno_traits() {
    let app = aum_wiring::build_app();
    let token = auth_token(&app).await;
    let res = app
        .oneshot(
            Request::builder()
                .uri("/brapi/v2/traits")
                .header("authorization", format!("Bearer {}", token))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::OK);
}
#[tokio::test]
async fn compute_sandbox_status() {
    let app = aum_wiring::build_app();
    let token = auth_token(&app).await;
    let res = app
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/v2/compute/sandbox-status")
                .header("authorization", format!("Bearer {}", token))
                .header("content-type", "application/json")
                .body(Body::from(r#"{}"#))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::OK);
    let bytes = axum::body::to_bytes(res.into_body(), 1024 * 1024)
        .await
        .unwrap();
    let v: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
    assert_eq!(v["status"], "ok");
    assert_eq!(v["stdout"], "sandbox-ready");
}

#[tokio::test]
async fn compute_mean() {
    let app = aum_wiring::build_app();
    let token = auth_token(&app).await;
    let res = app
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/v2/compute/mean")
                .header("authorization", format!("Bearer {}", token))
                .header("content-type", "application/json")
                .body(Body::from(r#"{"values":[1,2,3,4]}"#))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::OK);
}

#[tokio::test]
async fn rest_brapi_shared_store() {
    let app = aum_wiring::build_app();
    let token = auth_token(&app).await;
    let res = app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/v2/core/programs")
                .header("authorization", format!("Bearer {}", token))
                .header("content-type", "application/json")
                .body(Body::from(r#"{"name":"SharedP","crop":"rice"}"#))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::OK);

    let res = app
        .oneshot(
            Request::builder()
                .uri("/brapi/v2/programs")
                .header("authorization", format!("Bearer {}", token))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::OK);
    let bytes = axum::body::to_bytes(res.into_body(), 1024 * 1024)
        .await
        .unwrap();
    let text = String::from_utf8_lossy(&bytes);
    assert!(
        text.contains("SharedP"),
        "BrAPI list should observe REST-created program; body: {}",
        text
    );
}

#[tokio::test]
async fn trials_shared_store() {
    let app = aum_wiring::build_app();
    let token = auth_token(&app).await;
    let res = app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/v2/trials")
                .header("authorization", format!("Bearer {}", token))
                .header("content-type", "application/json")
                .body(Body::from(r#"{"name":"SharedTrial"}"#))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::OK);

    let res = app
        .oneshot(
            Request::builder()
                .uri("/brapi/v2/trials")
                .header("authorization", format!("Bearer {}", token))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::OK);
    let bytes = axum::body::to_bytes(res.into_body(), 1024 * 1024)
        .await
        .unwrap();
    assert!(String::from_utf8_lossy(&bytes).contains("SharedTrial"));
}

#[tokio::test]
async fn brapi_anonymous_health_ok() {
    let app = aum_wiring::build_app();
    let res = app
        .oneshot(
            Request::builder()
                .uri("/health")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::OK);
}

#[tokio::test]
async fn brapi_anonymous_serverinfo_ok() {
    let app = aum_wiring::build_app();
    let res = app
        .oneshot(
            Request::builder()
                .uri("/brapi/v2/serverinfo")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::OK);
    assert_eq!(res.headers()["content-type"], "application/json");
    let body = axum::body::to_bytes(res.into_body(), 1024 * 1024)
        .await
        .unwrap();
    let response: serde_json::Value = serde_json::from_slice(&body).unwrap();
    let calls = response["result"]["calls"]
        .as_array()
        .expect("BrAPI v2.1 ServerInfo requires result.calls");
    let mut services: Vec<_> = calls
        .iter()
        .map(|call| {
            assert_eq!(call["methods"], serde_json::json!(["GET"]));
            assert_eq!(call["versions"], serde_json::json!(["2.1"]));
            assert_eq!(
                call["contentTypes"],
                serde_json::json!(["application/json"])
            );
            call["service"].as_str().unwrap()
        })
        .collect();
    services.sort_unstable();
    assert_eq!(
        services,
        [
            "locations",
            "locations/{locationDbId}",
            "observationunits",
            "observationunits/{observationUnitDbId}",
            "plates",
            "plates/{plateDbId}",
            "programs",
            "programs/{programDbId}",
            "seasons",
            "seasons/{seasonDbId}",
            "serverinfo",
            "studies",
            "studies/{studyDbId}",
            "trials",
            "trials/{trialDbId}",
        ],
    );
    assert_eq!(response["metadata"]["status"], serde_json::json!([]));
    assert_eq!(response["metadata"]["datafiles"], serde_json::json!([]));
    assert_eq!(
        response["metadata"]["pagination"]["totalCount"],
        calls.len()
    );
}

#[tokio::test]
async fn brapi_serverinfo_filters_content_types() {
    let app = aum_wiring::build_app();
    for (query, expected) in [
        ("contentType=application%2Fjson", 15),
        ("dataType=application%2Fjson", 15),
        ("contentType=text%2Fcsv", 0),
        ("contentType=text%2Fcsv&dataType=application%2Fjson", 0),
    ] {
        let res = app
            .clone()
            .oneshot(
                Request::builder()
                    .uri(format!("/brapi/v2/serverinfo?{query}"))
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(res.status(), StatusCode::OK);
        let body = axum::body::to_bytes(res.into_body(), 1024 * 1024)
            .await
            .unwrap();
        let response: serde_json::Value = serde_json::from_slice(&body).unwrap();
        assert_eq!(
            response["result"]["calls"].as_array().unwrap().len(),
            expected
        );
        assert_eq!(response["metadata"]["pagination"]["totalCount"], expected);
    }
}

#[tokio::test]
async fn passport_csv_import_registers_accession_and_preserves_its_number() {
    let app = aum_wiring::build_app();
    let token = auth_token(&app).await;
    let response = app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/v2/seed-bank/accessions/passports/import")
                .header("authorization", format!("Bearer {token}"))
                .header("content-type", "text/csv")
                .body(Body::from(
                    "number,name,common_crop_name,germplasm_pui\n0007,Fixture,Rice,urn:uuid:2d8f41fb-a2ef-4e1a-bbd7-3231108d7e41\n",
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::CREATED);
    let body = axum::body::to_bytes(response.into_body(), 1024 * 1024)
        .await
        .unwrap();
    let receipt: serde_json::Value = serde_json::from_slice(&body).unwrap();
    assert_eq!(receipt["imported"], 1);
    assert!(receipt["batch_id"].is_string());
    let response = app
        .oneshot(
            Request::builder()
                .uri("/api/v2/seed-bank/accessions/catalog?search=0007")
                .header("authorization", format!("Bearer {token}"))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    let body = axum::body::to_bytes(response.into_body(), 1024 * 1024)
        .await
        .unwrap();
    let page: serde_json::Value = serde_json::from_slice(&body).unwrap();
    assert_eq!(page["data"][0]["number"], "0007");
}

#[tokio::test]
async fn brapi_anonymous_scientific_read_unauthorized() {
    let app = aum_wiring::build_app();
    for uri in [
        "/brapi/v2/germplasm",
        "/brapi/v2/programs",
        "/brapi/v2/studies",
    ] {
        let res = app
            .clone()
            .oneshot(Request::builder().uri(uri).body(Body::empty()).unwrap())
            .await
            .unwrap();
        assert_eq!(
            res.status(),
            StatusCode::UNAUTHORIZED,
            "anonymous read {} should be 401",
            uri
        );
    }
}

#[tokio::test]
async fn brapi_anonymous_scientific_write_unauthorized() {
    let app = aum_wiring::build_app();
    let res = app
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/brapi/v2/search/germplasm")
                .header("content-type", "application/json")
                .body(Body::from("{}"))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::UNAUTHORIZED);
}

#[tokio::test]
async fn brapi_authenticated_scientific_read_ok() {
    let app = aum_wiring::build_app();
    let token = auth_token(&app).await;
    let res = app
        .oneshot(
            Request::builder()
                .uri("/brapi/v2/germplasm")
                .header("authorization", format!("Bearer {}", token))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::OK);
}

#[tokio::test]
async fn study_participation_ou_requires_grant() {
    let _g = ENV_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let app = aum_wiring::build_app();
    let token = auth_token(&app).await;
    // create study
    let res = app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/v2/core/studies")
                .header("authorization", format!("Bearer {}", token))
                .header("content-type", "application/json")
                .body(Body::from(r#"{"name":"TestStudy"}"#))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::OK);
    let bytes = axum::body::to_bytes(res.into_body(), 1024 * 1024)
        .await
        .unwrap();
    let v: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
    let study_id = v["id"].as_str().unwrap().to_string();

    // without grant: create OU with study_id -> 403
    let body = format!(r#"{{"name":"OU1","study_id":"{}"}}"#, study_id);
    let res = app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/v2/phenotyping/observation-units")
                .header("authorization", format!("Bearer {}", token))
                .header("content-type", "application/json")
                .body(Body::from(body.clone()))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::FORBIDDEN);

    // grant access (admin)
    let atok = admin_token(&app).await;
    let target = tenant_id_for(&app, &token).await;
    let gbody = format!(
        r#"{{"tenant_id":"{}","study_id":"{}","access_role":"contributor"}}"#,
        target, study_id
    );
    let res = app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/v2/core/study-access")
                .header("authorization", format!("Bearer {}", atok))
                .header("content-type", "application/json")
                .body(Body::from(gbody))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::OK);

    // with grant: create OU -> 200
    let res = app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/v2/phenotyping/observation-units")
                .header("authorization", format!("Bearer {}", token))
                .header("content-type", "application/json")
                .body(Body::from(body))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::OK);
    let bytes = axum::body::to_bytes(res.into_body(), 1024 * 1024)
        .await
        .unwrap();
    let v: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
    let ou_id = v["id"].as_str().unwrap().to_string();

    // OU without study retains behavior
    let res = app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/v2/phenotyping/observation-units")
                .header("authorization", format!("Bearer {}", token))
                .header("content-type", "application/json")
                .body(Body::from(r#"{"name":"OU2"}"#))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::OK);

    // PEvent referencing missing OU -> 404
    let fake = "00000000-0000-0000-0000-000000000099";
    let ebody = format!(r#"{{"name":"E1","observation_unit_id":"{}"}}"#, fake);
    let res = app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/v2/phenotyping/events")
                .header("authorization", format!("Bearer {}", token))
                .header("content-type", "application/json")
                .body(Body::from(ebody))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::NOT_FOUND);

    // PEvent referencing granted OU -> 200
    let ebody = format!(r#"{{"name":"E2","observation_unit_id":"{}"}}"#, ou_id);
    let res = app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/v2/phenotyping/events")
                .header("authorization", format!("Bearer {}", token))
                .header("content-type", "application/json")
                .body(Body::from(ebody))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::OK);
}

#[tokio::test]
async fn study_participation_revoked_blocks_new_records() {
    let _g = ENV_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let app = aum_wiring::build_app();
    let token = auth_token(&app).await;
    let res = app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/v2/core/studies")
                .header("authorization", format!("Bearer {}", token))
                .header("content-type", "application/json")
                .body(Body::from(r#"{"name":"StudyR"}"#))
                .unwrap(),
        )
        .await
        .unwrap();
    let bytes = axum::body::to_bytes(res.into_body(), 1024 * 1024)
        .await
        .unwrap();
    let v: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
    let study_id = v["id"].as_str().unwrap().to_string();

    let atok = admin_token(&app).await;
    let target = tenant_id_for(&app, &token).await;
    let gbody = format!(
        r#"{{"tenant_id":"{}","study_id":"{}","access_role":"contributor"}}"#,
        target, study_id
    );
    let _ = app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/v2/core/study-access")
                .header("authorization", format!("Bearer {}", atok))
                .header("content-type", "application/json")
                .body(Body::from(gbody))
                .unwrap(),
        )
        .await
        .unwrap();

    // revoke
    let res = app
        .clone()
        .oneshot(
            Request::builder()
                .method("DELETE")
                .uri(format!("/api/v2/core/study-access/{}/{}", target, study_id))
                .header("authorization", format!("Bearer {}", atok))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::OK);

    // create OU -> 403
    let body = format!(r#"{{"name":"OUR","study_id":"{}"}}"#, study_id);
    let res = app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/v2/phenotyping/observation-units")
                .header("authorization", format!("Bearer {}", token))
                .header("content-type", "application/json")
                .body(Body::from(body))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::FORBIDDEN);
}

#[tokio::test]
async fn study_participation_missing_tenant_forbidden() {
    // build app and call without token
    let app = aum_wiring::build_app();
    let res = app
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/v2/phenotyping/observation-units")
                .header("content-type", "application/json")
                .body(Body::from(r#"{"name":"OU"}"#))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::UNAUTHORIZED);
}

#[tokio::test]
async fn study_grant_admin_required() {
    let _g = ENV_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let app = aum_wiring::build_app();
    let token = auth_token(&app).await; // ordinary user
    // create study
    let res = app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/v2/core/studies")
                .header("authorization", format!("Bearer {}", token))
                .header("content-type", "application/json")
                .body(Body::from(r#"{"name":"S2"}"#))
                .unwrap(),
        )
        .await
        .unwrap();
    let bytes = axum::body::to_bytes(res.into_body(), 1024 * 1024)
        .await
        .unwrap();
    let v: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
    let study_id = v["id"].as_str().unwrap().to_string();
    let target = tenant_id_for(&app, &token).await;

    // ordinary user cannot grant
    let gbody = format!(
        r#"{{"tenant_id":"{}","study_id":"{}","access_role":"contributor"}}"#,
        target, study_id
    );
    let res = app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/v2/core/study-access")
                .header("authorization", format!("Bearer {}", token))
                .header("content-type", "application/json")
                .body(Body::from(gbody.clone()))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::FORBIDDEN);

    // ordinary user cannot revoke
    let res = app
        .clone()
        .oneshot(
            Request::builder()
                .method("DELETE")
                .uri(format!("/api/v2/core/study-access/{}/{}", target, study_id))
                .header("authorization", format!("Bearer {}", token))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::FORBIDDEN);

    // ordinary user cannot list another tenant's grants? list own only (default tenant) - just check 200
    let res = app
        .clone()
        .oneshot(
            Request::builder()
                .uri("/api/v2/core/study-access")
                .header("authorization", format!("Bearer {}", token))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::OK);

    // admin can grant
    let atok = admin_token(&app).await;
    let res = app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/v2/core/study-access")
                .header("authorization", format!("Bearer {}", atok))
                .header("content-type", "application/json")
                .body(Body::from(gbody))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::OK);

    // admin can revoke
    let res = app
        .clone()
        .oneshot(
            Request::builder()
                .method("DELETE")
                .uri(format!("/api/v2/core/study-access/{}/{}", target, study_id))
                .header("authorization", format!("Bearer {}", atok))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::OK);
}

#[tokio::test]
async fn study_grant_nonexistent_study_404() {
    let _g = ENV_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let app = aum_wiring::build_app();
    let atok = admin_token(&app).await;
    let target = "00000000-0000-0000-0000-000000000001";
    let fake_study = "00000000-0000-0000-0000-000000000099";
    let gbody = format!(
        r#"{{"tenant_id":"{}","study_id":"{}","access_role":"contributor"}}"#,
        target, fake_study
    );
    let res = app
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/v2/core/study-access")
                .header("authorization", format!("Bearer {}", atok))
                .header("content-type", "application/json")
                .body(Body::from(gbody))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn study_grant_anonymous_unauthorized() {
    let app = aum_wiring::build_app();
    let target = "00000000-0000-0000-0000-000000000001";
    let gbody = format!(
        r#"{{"tenant_id":"{}","study_id":"00000000-0000-0000-0000-000000000099","access_role":"contributor"}}"#,
        target
    );
    let res = app
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/v2/core/study-access")
                .header("content-type", "application/json")
                .body(Body::from(gbody))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::UNAUTHORIZED);
}

#[tokio::test]
async fn study_grant_revoked_blocks_ou() {
    let _g = ENV_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let app = aum_wiring::build_app();
    let token = auth_token(&app).await;
    let atok = admin_token(&app).await;
    // create study
    let res = app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/v2/core/studies")
                .header("authorization", format!("Bearer {}", token))
                .header("content-type", "application/json")
                .body(Body::from(r#"{"name":"S3"}"#))
                .unwrap(),
        )
        .await
        .unwrap();
    let bytes = axum::body::to_bytes(res.into_body(), 1024 * 1024)
        .await
        .unwrap();
    let v: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
    let study_id = v["id"].as_str().unwrap().to_string();
    let target = tenant_id_for(&app, &token).await;
    // grant then revoke
    let gbody = format!(
        r#"{{"tenant_id":"{}","study_id":"{}","access_role":"contributor"}}"#,
        target, study_id
    );
    let _ = app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/v2/core/study-access")
                .header("authorization", format!("Bearer {}", atok))
                .header("content-type", "application/json")
                .body(Body::from(gbody))
                .unwrap(),
        )
        .await
        .unwrap();
    let _ = app
        .clone()
        .oneshot(
            Request::builder()
                .method("DELETE")
                .uri(format!("/api/v2/core/study-access/{}/{}", target, study_id))
                .header("authorization", format!("Bearer {}", atok))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    // OU creation should be 403
    let body = format!(r#"{{"name":"OUX","study_id":"{}"}}"#, study_id);
    let res = app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/v2/phenotyping/observation-units")
                .header("authorization", format!("Bearer {}", token))
                .header("content-type", "application/json")
                .body(Body::from(body))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::FORBIDDEN);
}

#[tokio::test]
async fn bootstrap_public_registration_not_admin() {
    let _g = ENV_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let app = aum_wiring::build_app();
    unsafe {
        std::env::set_var("AUM_ADMIN_EMAILS", "admin2@example.com");
        std::env::remove_var("AUM_ADMIN_BOOTSTRAP_TOKEN");
    }
    let _ = app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/auth/register")
                .header("content-type", "application/json")
                .body(Body::from(
                    r#"{"email":"admin2@example.com","password":"secret","name":"admin2"}"#,
                ))
                .unwrap(),
        )
        .await;
    let res = app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/auth/login")
                .header("content-type", "application/x-www-form-urlencoded")
                .body(Body::from("email=admin2%40example.com&password=secret"))
                .unwrap(),
        )
        .await
        .unwrap();
    let bytes = axum::body::to_bytes(res.into_body(), 1024 * 1024)
        .await
        .unwrap();
    let v: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
    let tok = v["access_token"].as_str().unwrap().to_string();
    // is_admin should be false (check /me)
    let res = app
        .clone()
        .oneshot(
            Request::builder()
                .uri("/api/auth/me")
                .header("authorization", format!("Bearer {}", tok))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    let bytes = axum::body::to_bytes(res.into_body(), 1024 * 1024)
        .await
        .unwrap();
    let v: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
    assert_eq!(v["is_superuser"].as_bool(), Some(false));
}

#[tokio::test]
async fn bootstrap_requires_token() {
    let _g = ENV_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let app = aum_wiring::build_app();
    unsafe {
        std::env::set_var("AUM_ADMIN_EMAILS", "boot@example.com");
        std::env::set_var("AUM_ADMIN_BOOTSTRAP_TOKEN", "tok123");
    }
    let _ = app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/auth/register")
                .header("content-type", "application/json")
                .body(Body::from(
                    r#"{"email":"boot@example.com","password":"secret","name":"boot"}"#,
                ))
                .unwrap(),
        )
        .await;
    let res = app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/auth/login")
                .header("content-type", "application/x-www-form-urlencoded")
                .body(Body::from("email=boot%40example.com&password=secret"))
                .unwrap(),
        )
        .await
        .unwrap();
    let bytes = axum::body::to_bytes(res.into_body(), 1024 * 1024)
        .await
        .unwrap();
    let v: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
    let tok = v["access_token"].as_str().unwrap().to_string();

    // missing token -> 403
    let res = app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/bootstrap-admin")
                .header("authorization", format!("Bearer {}", tok))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::FORBIDDEN);

    // wrong token -> 403
    let res = app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/bootstrap-admin")
                .header("authorization", format!("Bearer {}", tok))
                .header("x-admin-bootstrap-token", "wrong")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::FORBIDDEN);

    // valid token -> 200
    let res = app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/bootstrap-admin")
                .header("authorization", format!("Bearer {}", tok))
                .header("x-admin-bootstrap-token", "tok123")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::OK);

    // second bootstrap -> 409
    let res = app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/bootstrap-admin")
                .header("authorization", format!("Bearer {}", tok))
                .header("x-admin-bootstrap-token", "tok123")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::CONFLICT);
}

#[tokio::test]
async fn bootstrap_anonymous_unauthorized() {
    let _g = ENV_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let app = aum_wiring::build_app();
    unsafe {
        std::env::set_var("AUM_ADMIN_BOOTSTRAP_TOKEN", "tok");
    }
    let res = app
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/bootstrap-admin")
                .header("x-admin-bootstrap-token", "tok")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::UNAUTHORIZED);
}
