use axum::body::Body;
use axum::http::{Request, StatusCode};
use tower::ServiceExt;

#[tokio::test]
#[ignore = "requires DATABASE_URL"]
async fn pg_login_no_permissions_fails_closed() {
    if std::env::var("DATABASE_URL").is_err() {
        return;
    }
    let app = aum_wiring::build_app_from_env().await;
    // register user
    let email = format!(
        "pg-{}@example.com",
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    );
    let _ = app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/auth/register")
                .header("content-type", "application/json")
                .body(Body::from(format!(
                    r#"{{"email":"{}","password":"secret","name":"pg"}}"#,
                    email
                )))
                .unwrap(),
        )
        .await;
    let login_body = format!("email={}&password=secret", email.replace('@', "%40"));
    let res = app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/auth/login")
                .header("content-type", "application/x-www-form-urlencoded")
                .body(Body::from(login_body))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::OK);
    let bytes = axum::body::to_bytes(res.into_body(), 1024 * 1024)
        .await
        .unwrap();
    let v: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
    let token = v["access_token"].as_str().unwrap().to_string();
    assert!(v["user"]["permissions"].as_array().unwrap().is_empty());

    // protected endpoint must be 403
    let res = app
        .clone()
        .oneshot(
            Request::builder()
                .method("GET")
                .uri("/api/v2/germplasm/accessions")
                .header("authorization", format!("Bearer {}", token))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::FORBIDDEN);
}

#[tokio::test]
#[ignore = "requires DATABASE_URL"]
async fn pg_inactive_user_cannot_authenticate() {
    if std::env::var("DATABASE_URL").is_err() {
        return;
    }
    let url = std::env::var("DATABASE_URL").unwrap();
    let pool = sqlx::postgres::PgPoolOptions::new()
        .max_connections(1)
        .connect(&url)
        .await
        .unwrap();
    let app = aum_wiring::build_app_from_env().await;
    let email = format!(
        "inactive-{}@example.com",
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    );
    let _ = app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/auth/register")
                .header("content-type", "application/json")
                .body(Body::from(format!(
                    r#"{{"email":"{}","password":"secret","name":"inactive"}}"#,
                    email
                )))
                .unwrap(),
        )
        .await;
    let _ = sqlx::query("UPDATE users SET is_active=FALSE WHERE email=$1")
        .bind(&email)
        .execute(&pool)
        .await
        .unwrap();
    let login_body = format!("email={}&password=secret", email.replace('@', "%40"));
    let res = app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/auth/login")
                .header("content-type", "application/x-www-form-urlencoded")
                .body(Body::from(login_body))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::UNAUTHORIZED);
}

#[tokio::test]
#[ignore = "requires DATABASE_URL"]
async fn pg_unknown_user_cannot_authenticate() {
    if std::env::var("DATABASE_URL").is_err() {
        return;
    }
    let app = aum_wiring::build_app_from_env().await;
    let res = app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/auth/login")
                .header("content-type", "application/x-www-form-urlencoded")
                .body(Body::from(
                    "email=definitely-unknown@example.com&password=secret",
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::UNAUTHORIZED);
}
