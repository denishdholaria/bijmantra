use axum::body::Body;
use axum::http::{Request, StatusCode};
use tower::ServiceExt;

async fn register_and_login(app: &axum::Router, email: &str) -> String {
    let _ = app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/auth/register")
                .header("content-type", "application/json")
                .body(Body::from(format!(
                    r#"{{"email":"{}","password":"secret","name":"test"}}"#,
                    email
                )))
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
                .body(Body::from(format!(
                    "email={}&password=secret",
                    urlencoding(email)
                )))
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

fn urlencoding(s: &str) -> String {
    s.replace('@', "%40")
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

#[tokio::test]
async fn login_valid_credentials_returns_token() {
    let app = aum_wiring::build_app();
    let _ = app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/auth/register")
                .header("content-type", "application/json")
                .body(Body::from(
                    r#"{"email":"loginok@example.com","password":"secret","name":"test"}"#,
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
                .body(Body::from("email=loginok%40example.com&password=secret"))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::OK);
    let bytes = axum::body::to_bytes(res.into_body(), 1024 * 1024)
        .await
        .unwrap();
    let v: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
    assert!(v["access_token"].as_str().is_some());
    assert_eq!(v["user"]["permissions"][0], "germplasm:accession:read");
}

#[tokio::test]
async fn login_invalid_credentials_rejected() {
    let app = aum_wiring::build_app();
    let _ = app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/auth/register")
                .header("content-type", "application/json")
                .body(Body::from(
                    r#"{"email":"bad@example.com","password":"secret","name":"test"}"#,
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
                .body(Body::from("email=bad%40example.com&password=wrong"))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::UNAUTHORIZED);
}

#[tokio::test]
async fn register_accepts_contract() {
    let app = aum_wiring::build_app();
    let res = app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/auth/register")
                .header("content-type", "application/json")
                .body(Body::from(
                    r#"{"email":"reg@example.com","password":"secret","name":"Reg User"}"#,
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::OK);
    let bytes = axum::body::to_bytes(res.into_body(), 1024 * 1024)
        .await
        .unwrap();
    let v: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
    assert_eq!(v["full_name"], "Reg User");
    assert!(v["id"].is_string());
}

#[tokio::test]
async fn me_returns_identity() {
    let app = aum_wiring::build_app();
    let token = register_and_login(&app, "me@example.com").await;
    let res = app
        .clone()
        .oneshot(
            Request::builder()
                .method("GET")
                .uri("/api/auth/me")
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
    assert_eq!(v["email"], "me@example.com");
    assert!(v["id"].is_string());
    assert!(v["permissions"].is_array());
}

#[tokio::test]
async fn refresh_returns_new_token() {
    let app = aum_wiring::build_app();
    let token = register_and_login(&app, "refresh@example.com").await;
    let res = app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/auth/refresh")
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
    assert!(v["access_token"].as_str().is_some());
}

#[tokio::test]
async fn protected_request_requires_auth() {
    let app = aum_wiring::build_app();
    let res = app
        .clone()
        .oneshot(
            Request::builder()
                .method("GET")
                .uri("/api/v2/germplasm/accessions")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::UNAUTHORIZED);
}

#[tokio::test]
async fn login_unknown_user_without_auto_register_rejected() {
    let app = aum_wiring::build_app();
    let res = app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/auth/login")
                .header("content-type", "application/x-www-form-urlencoded")
                .body(Body::from("email=missing%40example.com&password=secret"))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::UNAUTHORIZED);
}

#[tokio::test]
async fn me_requires_valid_token() {
    let app = aum_wiring::build_app();
    let res = app
        .clone()
        .oneshot(
            Request::builder()
                .method("GET")
                .uri("/api/auth/me")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::UNAUTHORIZED);
}

#[tokio::test]
async fn register_ignores_client_supplied_privileges() {
    let app = aum_wiring::build_app();
    let res = app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/auth/register")
                .header("content-type", "application/json")
                .body(Body::from(
                    r#"{"email":"priv@example.com","password":"secret","name":"p","permissions":["*","admin"],"is_superuser":true,"is_admin":true}"#,
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::OK);
    let bytes = axum::body::to_bytes(res.into_body(), 1024 * 1024)
        .await
        .unwrap();
    let v: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
    assert_eq!(v["is_superuser"], false);
    let token = {
        let res = app
            .clone()
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/api/auth/login")
                    .header("content-type", "application/x-www-form-urlencoded")
                    .body(Body::from("email=priv%40example.com&password=secret"))
                    .unwrap(),
            )
            .await
            .unwrap();
        let bytes = axum::body::to_bytes(res.into_body(), 1024 * 1024)
            .await
            .unwrap();
        let v: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
        assert!(
            !v["user"]["permissions"]
                .as_array()
                .unwrap()
                .iter()
                .any(|p| p == "*" || p == "admin")
        );
        v["access_token"].as_str().unwrap().to_string()
    };
    // Non-admin cannot perform admin-only study grant.
    let res = app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/v2/core/study-access")
                .header("authorization", format!("Bearer {}", token))
                .header("content-type", "application/json")
                .body(Body::from(
                    r#"{"tenant_id":"00000000-0000-0000-0000-000000000001","study_id":"00000000-0000-0000-0000-000000000099","access_role":"contributor"}"#,
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::FORBIDDEN);
}

#[tokio::test]
async fn non_admin_cannot_grant_study_access() {
    let app = aum_wiring::build_app();
    let token = register_and_login(&app, "nonadmin@example.com").await;
    let res = app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/v2/core/study-access")
                .header("authorization", format!("Bearer {}", token))
                .header("content-type", "application/json")
                .body(Body::from(
                    r#"{"tenant_id":"00000000-0000-0000-0000-000000000001","study_id":"00000000-0000-0000-0000-000000000099","access_role":"contributor"}"#,
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::FORBIDDEN);
}

#[tokio::test]
async fn persisted_admin_retains_study_grant_access() {
    let app = aum_wiring::build_app();
    let token = admin_token(&app).await;
    // create a study (public endpoint)
    let res = app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/v2/core/studies")
                .header("authorization", format!("Bearer {}", token))
                .header("content-type", "application/json")
                .body(Body::from(r#"{"name":"AdminStudy"}"#))
                .unwrap(),
        )
        .await
        .unwrap();
    let bytes = axum::body::to_bytes(res.into_body(), 1024 * 1024)
        .await
        .unwrap();
    let v: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
    let study_id = v["id"].as_str().unwrap();
    let body = format!(
        r#"{{"tenant_id":"00000000-0000-0000-0000-000000000001","study_id":"{}","access_role":"contributor"}}"#,
        study_id
    );
    let res = app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/v2/core/study-access")
                .header("authorization", format!("Bearer {}", token))
                .header("content-type", "application/json")
                .body(Body::from(body))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::OK);
}
