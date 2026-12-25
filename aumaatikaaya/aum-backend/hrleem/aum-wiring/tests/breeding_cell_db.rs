use axum::body::Body;
use axum::http::{Request, StatusCode};
use tower::ServiceExt;

async fn auth_token(app: &axum::Router) -> String {
    let _ = app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/auth/register")
                .header("content-type", "application/json")
                .body(Body::from(
                    r#"{"email":"breeddb@example.com","password":"secret","name":"breeddb"}"#,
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
                .body(Body::from("email=breeddb%40example.com&password=secret"))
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

#[tokio::test]
#[ignore = "requires DATABASE_URL"]
async fn db_breeding_project_persist_and_idempotency() {
    if std::env::var("DATABASE_URL").is_err() {
        return;
    }
    let app = aum_wiring::build_app_from_env().await;
    let token = auth_token(&app).await;
    let res = app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/v2/breeding/projects")
                .header("authorization", format!("Bearer {}", token))
                .header("content-type", "application/json")
                .body(Body::from(
                    r#"{"code":"DBP2","name":"DB Project","idempotencyKey":"dbk2"}"#,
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
    assert_eq!(v["replayed"], false);

    let res = app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/v2/breeding/projects")
                .header("authorization", format!("Bearer {}", token))
                .header("content-type", "application/json")
                .body(Body::from(
                    r#"{"code":"DBP2","name":"DB Project","idempotencyKey":"dbk2"}"#,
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
    assert_eq!(v["replayed"], true);

    let res = app
        .clone()
        .oneshot(
            Request::builder()
                .uri("/api/v2/breeding/projects?search=DBP2")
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
    assert!(v["pagination"]["total"].as_u64().unwrap() >= 1);
}

#[tokio::test]
#[ignore = "requires DATABASE_URL"]
async fn db_breeding_cross_duplicate_code() {
    if std::env::var("DATABASE_URL").is_err() {
        return;
    }
    let app = aum_wiring::build_app_from_env().await;
    let token = auth_token(&app).await;
    let _ = app.clone().oneshot(
        Request::builder().method("POST").uri("/api/v2/breeding/crosses")
            .header("authorization", format!("Bearer {}", token))
            .header("content-type", "application/json")
            .body(Body::from(r#"{"code":"DBC1","name":"DB Cross","projectRef":"P","femaleParent":"f","maleParent":"m"}"#)).unwrap()
    ).await;
    let res = app.clone().oneshot(
        Request::builder().method("POST").uri("/api/v2/breeding/crosses")
            .header("authorization", format!("Bearer {}", token))
            .header("content-type", "application/json")
            .body(Body::from(r#"{"code":"DBC1","name":"DB Cross 2","projectRef":"P","femaleParent":"f","maleParent":"m"}"#)).unwrap()
    ).await.unwrap();
    assert_eq!(res.status(), StatusCode::UNPROCESSABLE_ENTITY);
}
