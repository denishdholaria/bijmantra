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
                    r#"{"email":"breedtest@example.com","password":"secret","name":"test"}"#,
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
                .body(Body::from("email=breedtest%40example.com&password=secret"))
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
async fn breeding_project_create_and_list() {
    let app = aum_wiring::build_app();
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
                    r#"{"code":"TP1","name":"Test Project","crossingYear":2026}"#,
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::OK);
    let res = app
        .clone()
        .oneshot(
            Request::builder()
                .method("GET")
                .uri("/api/v2/breeding/projects?page=1&pageSize=20")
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
    assert_eq!(v["pagination"]["total"], 1);
    assert_eq!(v["data"][0]["code"], "TP1");
}

#[tokio::test]
async fn breeding_cross_filter_by_project() {
    let app = aum_wiring::build_app();
    let token = auth_token(&app).await;
    let _ = app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/v2/breeding/projects")
                .header("authorization", format!("Bearer {}", token))
                .header("content-type", "application/json")
                .body(Body::from(r#"{"code":"TP2","name":"Test Project 2"}"#))
                .unwrap(),
        )
        .await;
    let _ = app.clone().oneshot(
        Request::builder().method("POST").uri("/api/v2/breeding/crosses")
            .header("authorization", format!("Bearer {}", token))
            .header("content-type", "application/json")
            .body(Body::from(r#"{"code":"TC1","name":"Test Cross","projectRef":"TP2","femaleParent":"f","maleParent":"m"}"#)).unwrap()
    ).await;
    let res = app
        .clone()
        .oneshot(
            Request::builder()
                .method("GET")
                .uri("/api/v2/breeding/crosses?projectCode=TP2&page=1&pageSize=20")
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
    assert_eq!(v["pagination"]["total"], 1);
    assert_eq!(v["data"][0]["projectRef"], "TP2");
}

#[tokio::test]
async fn breeding_project_idempotency_replay() {
    let app = aum_wiring::build_app();
    let token = auth_token(&app).await;
    let first = app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/v2/breeding/projects")
                .header("authorization", format!("Bearer {}", token))
                .header("content-type", "application/json")
                .body(Body::from(
                    r#"{"code":"IP1","name":"Idempotent Project","idempotencyKey":"k1"}"#,
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(first.status(), StatusCode::OK);
    let first_bytes = axum::body::to_bytes(first.into_body(), 1024 * 1024)
        .await
        .unwrap();
    let first_v: serde_json::Value = serde_json::from_slice(&first_bytes).unwrap();
    assert_eq!(first_v["replayed"], false);

    let replay = app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/v2/breeding/projects")
                .header("authorization", format!("Bearer {}", token))
                .header("content-type", "application/json")
                .body(Body::from(
                    r#"{"code":"IP1","name":"Idempotent Project","idempotencyKey":"k1"}"#,
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(replay.status(), StatusCode::OK);
    let replay_bytes = axum::body::to_bytes(replay.into_body(), 1024 * 1024)
        .await
        .unwrap();
    let replay_v: serde_json::Value = serde_json::from_slice(&replay_bytes).unwrap();
    assert_eq!(replay_v["replayed"], true);
    assert_eq!(replay_v["publicId"], first_v["publicId"]);
}

#[tokio::test]
async fn breeding_project_idempotency_conflict() {
    let app = aum_wiring::build_app();
    let token = auth_token(&app).await;
    let _ = app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/v2/breeding/projects")
                .header("authorization", format!("Bearer {}", token))
                .header("content-type", "application/json")
                .body(Body::from(
                    r#"{"code":"IP2","name":"Idempotent Project 2","idempotencyKey":"k2"}"#,
                ))
                .unwrap(),
        )
        .await;
    let conflict = app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/v2/breeding/projects")
                .header("authorization", format!("Bearer {}", token))
                .header("content-type", "application/json")
                .body(Body::from(
                    r#"{"code":"IP2","name":"Changed Name","idempotencyKey":"k2"}"#,
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(conflict.status(), StatusCode::CONFLICT);
}

#[tokio::test]
async fn breeding_project_duplicate_code() {
    let app = aum_wiring::build_app();
    let token = auth_token(&app).await;
    let _ = app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/v2/breeding/projects")
                .header("authorization", format!("Bearer {}", token))
                .header("content-type", "application/json")
                .body(Body::from(r#"{"code":"DUPP","name":"Dup Project"}"#))
                .unwrap(),
        )
        .await;
    let dup = app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/v2/breeding/projects")
                .header("authorization", format!("Bearer {}", token))
                .header("content-type", "application/json")
                .body(Body::from(r#"{"code":"DUPP","name":"Dup Project 2"}"#))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(dup.status(), StatusCode::UNPROCESSABLE_ENTITY);
}

#[tokio::test]
async fn breeding_protected_requires_auth() {
    let app = aum_wiring::build_app();
    let res = app
        .clone()
        .oneshot(
            Request::builder()
                .method("GET")
                .uri("/api/v2/breeding/projects")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::UNAUTHORIZED);
}
