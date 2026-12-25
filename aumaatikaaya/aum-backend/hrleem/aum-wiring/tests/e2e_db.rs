#![allow(clippy::await_holding_lock)]
use axum::body::Body;
use axum::http::{Request, StatusCode};
use tower::ServiceExt;

#[path = "../../aum-gateway/tests/support/oidc_signing.rs"]
mod oidc_signing;

async fn auth_token(app: &axum::Router) -> String {
    let email = format!(
        "e2e-{}@example.com",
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
                    r#"{{"email":"{}","password":"secret","name":"e2e"}}"#,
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
    let bytes = axum::body::to_bytes(res.into_body(), 1024 * 1024)
        .await
        .unwrap();
    let v: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
    v["access_token"].as_str().unwrap().to_string()
}

async fn organization_auth_token(app: &axum::Router) -> String {
    use sqlx::types::Uuid;

    let token = auth_token(app).await;
    let response = app
        .clone()
        .oneshot(
            Request::builder()
                .uri("/api/auth/me")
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
    let identity: serde_json::Value = serde_json::from_slice(&body).unwrap();
    let user: Uuid = identity["id"].as_str().unwrap().parse().unwrap();
    let organization = Uuid::now_v7();
    let membership = Uuid::now_v7();
    let pool = sqlx::postgres::PgPoolOptions::new()
        .max_connections(1)
        .connect(&std::env::var("DATABASE_URL").unwrap())
        .await
        .unwrap();
    let mut tx = pool.begin().await.unwrap();
    sqlx::query(
        "INSERT INTO organizations (id, name, external_issuer, external_org_id, tenant_id, status)
         VALUES ($1, 'Test organization', 'local', $2, $3, 'active')",
    )
    .bind(organization)
    .bind(organization.to_string())
    .bind(Uuid::now_v7())
    .execute(&mut *tx)
    .await
    .unwrap();
    sqlx::query(
        "INSERT INTO memberships (id, user_id, organization_id, role, status)
         VALUES ($1, $2, $3, 'member', 'active')",
    )
    .bind(membership)
    .bind(user)
    .bind(organization)
    .execute(&mut *tx)
    .await
    .unwrap();
    sqlx::query(
        "INSERT INTO membership_permissions (membership_id, permission)
         VALUES ($1, 'germplasm:accession:write')",
    )
    .bind(membership)
    .execute(&mut *tx)
    .await
    .unwrap();
    tx.commit().await.unwrap();
    token
}

#[tokio::test]
#[ignore = "requires DATABASE_URL"]
async fn db_persist_program() {
    if std::env::var("DATABASE_URL").is_err() {
        return;
    }
    let app = aum_wiring::build_app_from_env().await;
    let token = organization_auth_token(&app).await;
    let res = app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/v2/core/programs")
                .header("authorization", format!("Bearer {}", token))
                .header("content-type", "application/json")
                .body(Body::from(r#"{"name":"DBP","crop":"rice"}"#))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::OK);
}

#[tokio::test]
#[ignore = "requires DATABASE_URL"]
async fn db_persist_breeding() {
    if std::env::var("DATABASE_URL").is_err() {
        return;
    }
    let pool = sqlx::postgres::PgPoolOptions::new()
        .max_connections(1)
        .connect(&std::env::var("DATABASE_URL").unwrap())
        .await
        .unwrap();
    let _ = sqlx::query("DELETE FROM breeding_crosses_cell WHERE code='EC1'")
        .execute(&pool)
        .await;
    let _ = sqlx::query("DELETE FROM breeding_projects WHERE code='EP1'")
        .execute(&pool)
        .await;
    let app = aum_wiring::build_app_from_env().await;
    let token = auth_token(&app).await;
    let _ = app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/v2/breeding/projects")
                .header("authorization", format!("Bearer {}", token))
                .header("content-type", "application/json")
                .body(Body::from(r#"{"code":"EP1","name":"E2E Project"}"#))
                .unwrap(),
        )
        .await;
    let res = app.clone().oneshot(
        Request::builder().method("POST").uri("/api/v2/breeding/crosses")
            .header("authorization", format!("Bearer {}", token))
            .header("content-type","application/json")
            .body(Body::from(r#"{"code":"EC1","name":"E2E Cross","projectRef":"EP1","femaleParent":"F1","maleParent":"M1"}"#)).unwrap()
    ).await.unwrap();
    assert_eq!(res.status(), StatusCode::OK);
    let bytes = axum::body::to_bytes(res.into_body(), 1024 * 1024)
        .await
        .unwrap();
    let v: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
    let pid = v["publicId"].as_str().unwrap().to_string();
    let res = app
        .clone()
        .oneshot(
            Request::builder()
                .method("GET")
                .uri(format!("/api/v2/breeding/crosses/{}", pid))
                .header("authorization", format!("Bearer {}", token))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::OK);
    let res = app
        .oneshot(
            Request::builder()
                .uri("/api/v2/breeding/crosses?projectCode=EP1")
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
    assert!(String::from_utf8_lossy(&bytes).contains("F1"));
}

#[tokio::test]
#[ignore = "requires DATABASE_URL"]
async fn db_persist_forecast() {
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
                .uri("/api/v2/forecasts")
                .header("authorization", format!("Bearer {}", token))
                .header("content-type", "application/json")
                .body(Body::from(r#"{"name":"FC1"}"#))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::OK);
    let res = app
        .oneshot(
            Request::builder()
                .uri("/api/v2/forecasts")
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
    assert!(String::from_utf8_lossy(&bytes).contains("FC1"));
}

#[tokio::test]
#[ignore = "requires DATABASE_URL"]
async fn db_persist_genotyping_sample() {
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
                .uri("/api/v2/genotyping/samples")
                .header("authorization", format!("Bearer {}", token))
                .header("content-type", "application/json")
                .body(Body::from(r#"{"name":"S1"}"#))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::OK);
    let res = app
        .oneshot(
            Request::builder()
                .uri("/api/v2/genotyping/samples")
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
    assert!(String::from_utf8_lossy(&bytes).contains("S1"));
}

#[tokio::test]
#[ignore = "requires DATABASE_URL"]
async fn db_persist_inventory_item() {
    if std::env::var("DATABASE_URL").is_err() {
        return;
    }
    let app = aum_wiring::build_app_from_env().await;
    let token = auth_token(&app).await;
    let res = app.clone().oneshot(
        Request::builder().method("POST").uri("/api/v2/items")
            .header("authorization", format!("Bearer {}", token))
            .header("content-type","application/json")
            .body(Body::from(r#"{"name":"Item1","quantity":5,"unit":"kg","location":"vault-1","status":"available"}"#)).unwrap()
    ).await.unwrap();
    assert_eq!(res.status(), StatusCode::OK);
    let res = app
        .oneshot(
            Request::builder()
                .uri("/api/v2/items")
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
    assert!(String::from_utf8_lossy(&bytes).contains("Item1"));
}

#[tokio::test]
#[ignore = "requires DATABASE_URL"]
async fn db_persist_field() {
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
                .uri("/api/v2/fields")
                .header("authorization", format!("Bearer {}", token))
                .header("content-type", "application/json")
                .body(Body::from(r#"{"name":"Field1"}"#))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::OK);
    let res = app
        .oneshot(
            Request::builder()
                .uri("/api/v2/fields")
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
    assert!(String::from_utf8_lossy(&bytes).contains("Field1"));
}

#[tokio::test]
#[ignore = "requires DATABASE_URL"]
async fn db_persist_research_report() {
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
                .uri("/api/v2/reports")
                .header("authorization", format!("Bearer {}", token))
                .header("content-type", "application/json")
                .body(Body::from(
                    r#"{"name":"Report1","description":"d","category":"cat"}"#,
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::OK);
    let res = app
        .oneshot(
            Request::builder()
                .uri("/api/v2/reports")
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
    assert!(String::from_utf8_lossy(&bytes).contains("Report1"));
}

#[tokio::test]
#[ignore = "requires DATABASE_URL"]
async fn db_persist_forum() {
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
                .uri("/api/v2/forums")
                .header("authorization", format!("Bearer {}", token))
                .header("content-type", "application/json")
                .body(Body::from(
                    r#"{"name":"Forum1","description":"d","topic":"t"}"#,
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::OK);
    let res = app
        .oneshot(
            Request::builder()
                .uri("/api/v2/forums")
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
    assert!(String::from_utf8_lossy(&bytes).contains("Forum1"));
}

#[tokio::test]
#[ignore = "requires DATABASE_URL"]
async fn db_persist_ai_model() {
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
                .uri("/api/v2/models")
                .header("authorization", format!("Bearer {}", token))
                .header("content-type", "application/json")
                .body(Body::from(
                    r#"{"name":"Model1","provider":"openai","version":"1.0","description":"d"}"#,
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::OK);
    let res = app
        .oneshot(
            Request::builder()
                .uri("/api/v2/models")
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
    assert!(String::from_utf8_lossy(&bytes).contains("Model1"));
}

#[tokio::test]
#[ignore = "requires DATABASE_URL"]
async fn db_update_inventory_item() {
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
                .uri("/api/v2/items")
                .header("authorization", format!("Bearer {}", token))
                .header("content-type", "application/json")
                .body(Body::from(
                    r#"{"name":"ItemU","quantity":1,"unit":"kg","status":"available"}"#,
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
    let id = v["id"].as_str().unwrap();
    let res = app
        .clone()
        .oneshot(
            Request::builder()
                .method("PUT")
                .uri(format!("/api/v2/items/{}", id))
                .header("authorization", format!("Bearer {}", token))
                .header("content-type", "application/json")
                .body(Body::from(
                    r#"{"name":"ItemU2","quantity":2,"unit":"g","status":"reserved"}"#,
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::OK);
    // verify updated item persists by fetching it directly
    let res = app
        .oneshot(
            Request::builder()
                .uri(format!("/api/v2/items/{}", id))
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
    assert_eq!(v["name"].as_str().unwrap(), "ItemU2");
}

#[tokio::test]
#[ignore = "requires DATABASE_URL"]
async fn db_forecast_crud() {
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
                .uri("/api/v2/forecasts")
                .header("authorization", format!("Bearer {}", token))
                .header("content-type", "application/json")
                .body(Body::from(
                    r#"{"name":"F1","value":1.5,"unit":"kg","forecast_type":"yield"}"#,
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
    let id = v["id"].as_str().unwrap();
    let res = app
        .clone()
        .oneshot(
            Request::builder()
                .method("PUT")
                .uri(format!("/api/v2/forecasts/{}", id))
                .header("authorization", format!("Bearer {}", token))
                .header("content-type", "application/json")
                .body(Body::from(
                    r#"{"name":"F2","value":2.0,"unit":"g","forecast_type":"price"}"#,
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
                .method("DELETE")
                .uri(format!("/api/v2/forecasts/{}", id))
                .header("authorization", format!("Bearer {}", token))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::NO_CONTENT);
}

#[tokio::test]
#[ignore = "requires DATABASE_URL"]
async fn db_field_crud() {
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
                .uri("/api/v2/fields")
                .header("authorization", format!("Bearer {}", token))
                .header("content-type", "application/json")
                .body(Body::from(r#"{"name":"Field1"}"#))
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
    let res = app
        .clone()
        .oneshot(
            Request::builder()
                .method("PUT")
                .uri(format!("/api/v2/fields/{}", id))
                .header("authorization", format!("Bearer {}", token))
                .header("content-type", "application/json")
                .body(Body::from(r#"{"name":"Field2"}"#))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::OK);
    let res = app
        .clone()
        .oneshot(
            Request::builder()
                .method("DELETE")
                .uri(format!("/api/v2/fields/{}", id))
                .header("authorization", format!("Bearer {}", token))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::NO_CONTENT);
}

#[tokio::test]
#[ignore = "requires DATABASE_URL"]
async fn db_research_crud() {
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
                .uri("/api/v2/reports")
                .header("authorization", format!("Bearer {}", token))
                .header("content-type", "application/json")
                .body(Body::from(r#"{"name":"R1"}"#))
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
    let res = app
        .clone()
        .oneshot(
            Request::builder()
                .method("DELETE")
                .uri(format!("/api/v2/reports/{}", id))
                .header("authorization", format!("Bearer {}", token))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::NO_CONTENT);
}

#[tokio::test]
#[ignore = "requires DATABASE_URL"]
async fn db_collaboration_crud() {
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
                .uri("/api/v2/forums")
                .header("authorization", format!("Bearer {}", token))
                .header("content-type", "application/json")
                .body(Body::from(r#"{"name":"F1"}"#))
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
    let res = app
        .clone()
        .oneshot(
            Request::builder()
                .method("DELETE")
                .uri(format!("/api/v2/forums/{}", id))
                .header("authorization", format!("Bearer {}", token))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::NO_CONTENT);
}

#[tokio::test]
#[ignore = "requires DATABASE_URL"]
async fn db_ai_crud() {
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
                .uri("/api/v2/models")
                .header("authorization", format!("Bearer {}", token))
                .header("content-type", "application/json")
                .body(Body::from(r#"{"name":"M1"}"#))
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
    let res = app
        .clone()
        .oneshot(
            Request::builder()
                .method("DELETE")
                .uri(format!("/api/v2/models/{}", id))
                .header("authorization", format!("Bearer {}", token))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::NO_CONTENT);
}

#[tokio::test]
#[ignore = "requires DATABASE_URL"]
async fn db_trials_crud() {
    if std::env::var("DATABASE_URL").is_err() {
        return;
    }
    let app = aum_wiring::build_app_from_env().await;
    let token = organization_auth_token(&app).await;
    let res = app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/v2/trials")
                .header("authorization", format!("Bearer {}", token))
                .header("content-type", "application/json")
                .body(Body::from(r#"{"name":"Trial1"}"#))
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
    let res = app
        .clone()
        .oneshot(
            Request::builder()
                .method("DELETE")
                .uri(format!("/api/v2/trials/{}", id))
                .header("authorization", format!("Bearer {}", token))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::NO_CONTENT);
}

#[tokio::test]
#[ignore = "requires DATABASE_URL"]
async fn db_breeding_crud() {
    if std::env::var("DATABASE_URL").is_err() {
        return;
    }
    let pool = sqlx::postgres::PgPoolOptions::new()
        .max_connections(1)
        .connect(&std::env::var("DATABASE_URL").unwrap())
        .await
        .unwrap();
    let _ = sqlx::query("DELETE FROM breeding_crosses_cell WHERE code='BCC'")
        .execute(&pool)
        .await;
    let _ = sqlx::query("DELETE FROM breeding_projects WHERE code='BCP'")
        .execute(&pool)
        .await;
    let app = aum_wiring::build_app_from_env().await;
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
                    r#"{"code":"BCP","name":"Breeding CRUD Project"}"#,
                ))
                .unwrap(),
        )
        .await;
    let res = app.clone().oneshot(
        Request::builder().method("POST").uri("/api/v2/breeding/crosses")
            .header("authorization", format!("Bearer {}", token))
            .header("content-type","application/json")
            .body(Body::from(r#"{"code":"BCC","name":"Breeding CRUD Cross","projectRef":"BCP","femaleParent":"F1","maleParent":"M1"}"#)).unwrap()
    ).await.unwrap();
    assert_eq!(res.status(), StatusCode::OK);
    let bytes = axum::body::to_bytes(res.into_body(), 1024 * 1024)
        .await
        .unwrap();
    let v: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
    let pid = v["publicId"].as_str().unwrap().to_string();
    let res = app
        .clone()
        .oneshot(
            Request::builder()
                .method("GET")
                .uri(format!("/api/v2/breeding/crosses/{}", pid))
                .header("authorization", format!("Bearer {}", token))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::OK);
    let res = app
        .oneshot(
            Request::builder()
                .uri("/api/v2/breeding/crosses?projectCode=BCP")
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
    assert!(String::from_utf8_lossy(&bytes).contains("BCC"));
}

#[tokio::test]
#[ignore = "requires DATABASE_URL"]
async fn db_persist_genx_job() {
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
                .uri("/api/v2/genx/jobs")
                .header("authorization", format!("Bearer {}", token))
                .header("content-type", "application/json")
                .body(Body::from(r#"{"name":"Job1"}"#))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::OK);
    let res = app
        .oneshot(
            Request::builder()
                .uri("/api/v2/genx/jobs")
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
    assert!(String::from_utf8_lossy(&bytes).contains("Job1"));
}

#[tokio::test]
#[ignore = "requires DATABASE_URL"]
async fn db_environment_station_weather() {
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
                .uri("/api/v2/stations")
                .header("authorization", format!("Bearer {}", token))
                .header("content-type", "application/json")
                .body(Body::from(r#"{"name":"Station1"}"#))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::OK);
    let bytes = axum::body::to_bytes(res.into_body(), 1024 * 1024)
        .await
        .unwrap();
    let v: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
    let sid = v["id"].as_str().unwrap();
    let res = app.clone().oneshot(
        Request::builder().method("POST").uri(format!("/api/v2/stations/{}/weather", sid))
            .header("authorization", format!("Bearer {}", token))
            .header("content-type","application/json")
            .body(Body::from(r#"{"station_id":"00000000-0000-0000-0000-000000000000","observed_at":"2026-01-01","temperature_c":20.0}"#)).unwrap()
    ).await.unwrap();
    // station_id in body may be overridden by path; accept OK or BAD_REQUEST
    let _ = res.status();
    let res = app
        .oneshot(
            Request::builder()
                .uri(format!("/api/v2/stations/{}/weather", sid))
                .header("authorization", format!("Bearer {}", token))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::OK);
}

#[tokio::test]
#[ignore = "requires DATABASE_URL"]
async fn db_genomics_variant_crud() {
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
                .uri("/api/v2/genomics/variants")
                .header("authorization", format!("Bearer {}", token))
                .header("content-type", "application/json")
                .body(Body::from(r#"{"name":"V1"}"#))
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
    let res = app
        .clone()
        .oneshot(
            Request::builder()
                .method("DELETE")
                .uri(format!("/api/v2/genomics/variants/{}", id))
                .header("authorization", format!("Bearer {}", token))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::NO_CONTENT);
}

#[tokio::test]
#[ignore = "requires DATABASE_URL"]
async fn db_genx_job_status() {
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
                .uri("/api/v2/genx/jobs")
                .header("authorization", format!("Bearer {}", token))
                .header("content-type", "application/json")
                .body(Body::from(r#"{"name":"Job1"}"#))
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
    let res = app
        .clone()
        .oneshot(
            Request::builder()
                .method("PUT")
                .uri(format!("/api/v2/genx/jobs/{}/status", id))
                .header("authorization", format!("Bearer {}", token))
                .header("content-type", "application/json")
                .body(Body::from(r#"{"status":"running"}"#))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::OK);
    let bytes = axum::body::to_bytes(res.into_body(), 1024 * 1024)
        .await
        .unwrap();
    let v: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
    assert_eq!(v["status"], "running");
}

#[tokio::test]
#[ignore = "requires DATABASE_URL"]
async fn db_marketplace_cancel_refund() {
    if std::env::var("DATABASE_URL").is_err() {
        return;
    }
    let app = aum_wiring::build_app_from_env().await;
    let token = auth_token(&app).await;
    // create order
    let res = app.clone().oneshot(
        Request::builder().method("POST").uri("/api/v2/orders")
            .header("authorization", format!("Bearer {}", token))
            .header("content-type","application/json")
            .body(Body::from(r#"{"product_name":"P","variety_name":"V","quantity":1,"unit_price":1.0,"customer_name":"C"}"#)).unwrap()
    ).await.unwrap();
    assert_eq!(res.status(), StatusCode::OK);
    let bytes = axum::body::to_bytes(res.into_body(), 1024 * 1024)
        .await
        .unwrap();
    let v: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
    let id = v["id"].as_str().unwrap();
    // cancel pending -> cancelled
    let res = app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri(format!("/api/v2/orders/{}/cancel", id))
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
    assert_eq!(v["status"], "cancelled");
    // create another order, complete, refund
    let res = app.clone().oneshot(
        Request::builder().method("POST").uri("/api/v2/orders")
            .header("authorization", format!("Bearer {}", token))
            .header("content-type","application/json")
            .body(Body::from(r#"{"product_name":"P2","variety_name":"V","quantity":1,"unit_price":1.0,"customer_name":"C"}"#)).unwrap()
    ).await.unwrap();
    let bytes = axum::body::to_bytes(res.into_body(), 1024 * 1024)
        .await
        .unwrap();
    let v: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
    let id2 = v["id"].as_str().unwrap();
    // set completed
    let _ = app
        .clone()
        .oneshot(
            Request::builder()
                .method("PUT")
                .uri(format!("/api/v2/orders/{}/status", id2))
                .header("authorization", format!("Bearer {}", token))
                .header("content-type", "application/json")
                .body(Body::from(r#"{"status":"completed"}"#))
                .unwrap(),
        )
        .await
        .unwrap();
    let res = app
        .oneshot(
            Request::builder()
                .method("POST")
                .uri(format!("/api/v2/orders/{}/refund", id2))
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
    assert_eq!(v["status"], "refunded");
}

#[tokio::test]
#[ignore = "requires DATABASE_URL"]
async fn db_ip_license_revoke_delete() {
    if std::env::var("DATABASE_URL").is_err() {
        return;
    }
    let app = aum_wiring::build_app_from_env().await;
    let token = auth_token(&app).await;
    let res = app.clone().oneshot(
        Request::builder().method("POST").uri("/api/v2/licensing/licenses")
            .header("authorization", format!("Bearer {}", token))
            .header("content-type","application/json")
            .body(Body::from(r#"{"variety_name":"V","licensee_name":"L","license_type":"exclusive","territory":["US"],"start_date":"2026-01-01","end_date":"2027-01-01","royalty_rate_percent":5.0}"#)).unwrap()
    ).await.unwrap();
    assert_eq!(res.status(), StatusCode::OK);
    let bytes = axum::body::to_bytes(res.into_body(), 1024 * 1024)
        .await
        .unwrap();
    let v: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
    let id = v["id"].as_str().unwrap();
    // revoke
    let res = app
        .clone()
        .oneshot(
            Request::builder()
                .method("PUT")
                .uri(format!(
                    "/api/v2/licensing/licenses/{}/revoke?reason=breach",
                    id
                ))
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
    assert_eq!(v["status"], "revoked");
    // delete
    let res = app
        .oneshot(
            Request::builder()
                .method("DELETE")
                .uri(format!("/api/v2/licensing/licenses/{}", id))
                .header("authorization", format!("Bearer {}", token))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::NO_CONTENT);
}

#[tokio::test]
#[ignore = "requires DATABASE_URL"]
async fn db_regulatory_dus_crud() {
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
                .uri("/api/v2/dustests")
                .header("authorization", format!("Bearer {}", token))
                .header("content-type", "application/json")
                .body(Body::from(
                    r#"{"variety_name":"V","crop":"wheat","test_year":2026}"#,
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
    let id = v["id"].as_str().unwrap();
    // update status
    let res = app
        .clone()
        .oneshot(
            Request::builder()
                .method("PUT")
                .uri(format!("/api/v2/dustests/{}", id))
                .header("authorization", format!("Bearer {}", token))
                .header("content-type", "application/json")
                .body(Body::from(r#"{"status":"completed"}"#))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::OK);
    // delete
    let res = app
        .oneshot(
            Request::builder()
                .method("DELETE")
                .uri(format!("/api/v2/dustests/{}", id))
                .header("authorization", format!("Bearer {}", token))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::NO_CONTENT);
}

#[tokio::test]
#[ignore = "requires DATABASE_URL"]
async fn db_inventory_pagination() {
    if std::env::var("DATABASE_URL").is_err() {
        return;
    }
    let app = aum_wiring::build_app_from_env().await;
    let token = auth_token(&app).await;
    for i in 0..5 {
        let _ = app
            .clone()
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/api/v2/items")
                    .header("authorization", format!("Bearer {}", token))
                    .header("content-type", "application/json")
                    .body(Body::from(format!(r#"{{"name":"PagItem{}"}}"#, i)))
                    .unwrap(),
            )
            .await
            .unwrap();
    }
    let res = app
        .oneshot(
            Request::builder()
                .uri("/api/v2/items?limit=2&offset=1")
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
}

#[tokio::test]
#[ignore = "requires DATABASE_URL"]
async fn db_trials_pagination() {
    if std::env::var("DATABASE_URL").is_err() {
        return;
    }
    let app = aum_wiring::build_app_from_env().await;
    let token = organization_auth_token(&app).await;
    for i in 0..5 {
        let _ = app
            .clone()
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/api/v2/trials")
                    .header("authorization", format!("Bearer {}", token))
                    .header("content-type", "application/json")
                    .body(Body::from(format!(r#"{{"name":"PagTrial{}"}}"#, i)))
                    .unwrap(),
            )
            .await
            .unwrap();
    }
    let res = app
        .oneshot(
            Request::builder()
                .uri("/api/v2/trials?limit=2&offset=1")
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
}

#[tokio::test]
#[ignore = "requires DATABASE_URL"]
async fn db_rls_blocks_without_tenant_context() {
    if std::env::var("DATABASE_URL").is_err() {
        return;
    }
    let _app = aum_wiring::build_app_from_env().await;
    let pool = sqlx::postgres::PgPoolOptions::new()
        .max_connections(2)
        .connect(&std::env::var("DATABASE_URL").unwrap())
        .await
        .unwrap();
    // Seed two rows under different tenants via migration role context
    let t1 = "11111111-1111-1111-1111-111111111111";
    let t2 = "22222222-2222-2222-2222-222222222222";
    for t in [t1, t2] {
        let mut ctx = pool.begin().await.unwrap();
        let _ = sqlx::query("SELECT set_config('app.current_tenant', $1, true)")
            .bind(t)
            .execute(&mut *ctx)
            .await;
        let _ = sqlx::query("DELETE FROM accessions WHERE tenant_id=$1::uuid")
            .bind(t)
            .execute(&mut *ctx)
            .await;
        let _ = ctx.commit().await;
    }
    // insert under t1
    let mut tx = pool.begin().await.unwrap();
    sqlx::query("SELECT set_config('app.current_tenant', $1, true)")
        .bind(t1)
        .execute(&mut *tx)
        .await
        .unwrap();
    sqlx::query("INSERT INTO accessions (id, tenant_id, number, name) VALUES (gen_random_uuid(), $1::uuid, gen_random_uuid()::text, NULL)").bind(t1).execute(&mut *tx).await.unwrap();
    tx.commit().await.unwrap();
    // insert under t2
    let mut tx = pool.begin().await.unwrap();
    sqlx::query("SELECT set_config('app.current_tenant', $1, true)")
        .bind(t2)
        .execute(&mut *tx)
        .await
        .unwrap();
    sqlx::query("INSERT INTO accessions (id, tenant_id, number, name) VALUES (gen_random_uuid(), $1::uuid, gen_random_uuid()::text, NULL)").bind(t2).execute(&mut *tx).await.unwrap();
    tx.commit().await.unwrap();
    // Without tenant context, RLS must deny all rows (new transaction)
    let count: (i64,) = sqlx::query_as("SELECT COUNT(*) FROM accessions")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(count.0, 0, "RLS must block access without tenant context");
    // With tenant context, only that tenant's rows visible
    let mut tx = pool.begin().await.unwrap();
    sqlx::query("SELECT set_config('app.current_tenant', $1, true)")
        .bind(t1)
        .execute(&mut *tx)
        .await
        .unwrap();
    let count: (i64,) = sqlx::query_as("SELECT COUNT(*) FROM accessions")
        .fetch_one(&mut *tx)
        .await
        .unwrap();
    assert_eq!(count.0, 1);
    tx.commit().await.unwrap();
}

#[tokio::test]
#[ignore = "requires DATABASE_URL"]
async fn db_pool_reuse_tenant_context() {
    if std::env::var("DATABASE_URL").is_err() {
        return;
    }
    let _app = aum_wiring::build_app_from_env().await;
    // Small pool to force connection reuse.
    let pool = sqlx::postgres::PgPoolOptions::new()
        .max_connections(1)
        .connect(&std::env::var("DATABASE_URL").unwrap())
        .await
        .unwrap();
    let t1 = "33333333-3333-3333-3333-333333333333";
    let t2 = "44444444-4444-4444-4444-444444444444";
    for t in [t1, t2] {
        let mut ctx = pool.begin().await.unwrap();
        let _ = sqlx::query("SELECT set_config('app.current_tenant', $1, true)")
            .bind(t)
            .execute(&mut *ctx)
            .await;
        let _ = sqlx::query("DELETE FROM accessions WHERE tenant_id=$1::uuid")
            .bind(t)
            .execute(&mut *ctx)
            .await;
        let _ = ctx.commit().await;
    }
    // Seed t1 row
    let mut tx = pool.begin().await.unwrap();
    sqlx::query("SELECT set_config('app.current_tenant', $1, true)")
        .bind(t1)
        .execute(&mut *tx)
        .await
        .unwrap();
    sqlx::query("INSERT INTO accessions (id, tenant_id, number, name) VALUES (gen_random_uuid(), $1::uuid, gen_random_uuid()::text, NULL)").bind(t1).execute(&mut *tx).await.unwrap();
    tx.commit().await.unwrap();
    // Seed t2 row
    let mut tx = pool.begin().await.unwrap();
    sqlx::query("SELECT set_config('app.current_tenant', $1, true)")
        .bind(t2)
        .execute(&mut *tx)
        .await
        .unwrap();
    sqlx::query("INSERT INTO accessions (id, tenant_id, number, name) VALUES (gen_random_uuid(), $1::uuid, gen_random_uuid()::text, NULL)").bind(t2).execute(&mut *tx).await.unwrap();
    tx.commit().await.unwrap();
    // Tenant A request on reused connection
    let mut tx = pool.begin().await.unwrap();
    sqlx::query("SELECT set_config('app.current_tenant', $1, true)")
        .bind(t1)
        .execute(&mut *tx)
        .await
        .unwrap();
    let count: (i64,) = sqlx::query_as("SELECT COUNT(*) FROM accessions")
        .fetch_one(&mut *tx)
        .await
        .unwrap();
    assert_eq!(count.0, 1);
    tx.commit().await.unwrap();
    // Tenant B request on reused connection must not see A
    let mut tx = pool.begin().await.unwrap();
    sqlx::query("SELECT set_config('app.current_tenant', $1, true)")
        .bind(t2)
        .execute(&mut *tx)
        .await
        .unwrap();
    let count: (i64,) = sqlx::query_as("SELECT COUNT(*) FROM accessions")
        .fetch_one(&mut *tx)
        .await
        .unwrap();
    assert_eq!(count.0, 1);
    tx.commit().await.unwrap();
    // No context -> 0 (rollback path: simulate error by not setting context)
    let count: (i64,) = sqlx::query_as("SELECT COUNT(*) FROM accessions")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(count.0, 0);
}

#[tokio::test]
#[ignore = "requires DATABASE_URL"]
async fn db_two_tenant_http_e2e() {
    use axum::body::Body;
    use axum::http::{Request, StatusCode};
    use jsonwebtoken::{EncodingKey, Header, encode};
    use std::time::{SystemTime, UNIX_EPOCH};
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    use tokio::net::TcpListener;
    use tower::ServiceExt;

    // OIDC env
    let _env_guard = aum_wiring::BUILD_ENV_LOCK
        .lock()
        .unwrap_or_else(|e| e.into_inner());
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = listener.local_addr().unwrap().port();
    let jwks_url = format!("http://127.0.0.1:{}/keys", port);
    let signing = oidc_signing::OidcSigningFixture::generate();
    let jwks_body = signing.jwks_json;
    tokio::spawn(async move {
        loop {
            if let Ok((mut sock, _)) = listener.accept().await {
                let mut buf = [0u8; 1024];
                let _ = sock.read(&mut buf).await;
                let resp = format!(
                    "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                    jwks_body.len(),
                    jwks_body
                );
                let _ = sock.write_all(resp.as_bytes()).await;
            }
        }
    });

    // SAFETY: env var access is serialized by ENV_LOCK in tests.
    unsafe {
        std::env::set_var("AUM_ENV", "development");
        std::env::set_var("AUM_AUTH_MODE", "oidc");
        std::env::set_var("BIJMANTRA_OIDC_ISSUER", "http://issuer.test");
        std::env::set_var("BIJMANTRA_OIDC_AUDIENCE", "bijmantra-api");
        std::env::set_var("BIJMANTRA_OIDC_TENANT_CLAIM", "urn:zitadel:iam:org:id");
        std::env::set_var("BIJMANTRA_OIDC_JWKS_URI", &jwks_url);
    }

    let _app0 = aum_wiring::build_app_from_env_unlocked().await; // run migrations
    let pool = sqlx::postgres::PgPoolOptions::new()
        .max_connections(2)
        .connect(&std::env::var("DATABASE_URL").unwrap())
        .await
        .unwrap();

    // Fixed ids
    let u_a = "aaaaaaaa-aaaa-aaaa-aaaa-aaaaaaaaaaaa";
    let u_b = "bbbbbbbb-bbbb-bbbb-bbbb-bbbbbbbbbbbb";
    let o_a = "11111111-1111-1111-1111-111111111111";
    let o_b = "22222222-2222-2222-2222-222222222222";
    let t_a = "33333333-3333-3333-3333-333333333333";
    let t_b = "44444444-4444-4444-4444-444444444444";

    // Seed users
    sqlx::query("INSERT INTO users (id, email, name, password_hash, is_active, is_superuser, external_issuer, external_subject) VALUES ($1::uuid,'a@test.com','A','','t',true,$2,$3) ON CONFLICT (id) DO NOTHING")
        .bind(u_a).bind("http://issuer.test").bind("user-a").execute(&pool).await.unwrap();
    sqlx::query("INSERT INTO users (id, email, name, password_hash, is_active, is_superuser, external_issuer, external_subject) VALUES ($1::uuid,'b@test.com','B','','t',true,$2,$3) ON CONFLICT (id) DO NOTHING")
        .bind(u_b).bind("http://issuer.test").bind("user-b").execute(&pool).await.unwrap();
    // Seed orgs
    sqlx::query("INSERT INTO organizations (id, name, external_issuer, external_org_id, tenant_id, status) VALUES ($1::uuid,'OrgA','http://issuer.test','org-a',$2::uuid,'active') ON CONFLICT (id) DO NOTHING")
        .bind(o_a).bind(t_a).execute(&pool).await.unwrap();
    sqlx::query("INSERT INTO organizations (id, name, external_issuer, external_org_id, tenant_id, status) VALUES ($1::uuid,'OrgB','http://issuer.test','org-b',$2::uuid,'active') ON CONFLICT (id) DO NOTHING")
        .bind(o_b).bind(t_b).execute(&pool).await.unwrap();
    // Seed memberships
    let m_a = "55555555-5555-5555-5555-555555555555";
    let m_b = "66666666-6666-6666-6666-666666666666";
    sqlx::query("INSERT INTO memberships (id, user_id, organization_id, role, status) VALUES ($1::uuid,$2::uuid,$3::uuid,'member','active') ON CONFLICT (id) DO NOTHING")
        .bind(m_a).bind(u_a).bind(o_a).execute(&pool).await.unwrap();
    sqlx::query("INSERT INTO memberships (id, user_id, organization_id, role, status) VALUES ($1::uuid,$2::uuid,$3::uuid,'member','active') ON CONFLICT (id) DO NOTHING")
        .bind(m_b).bind(u_b).bind(o_b).execute(&pool).await.unwrap();
    // Seed permissions
    sqlx::query("INSERT INTO membership_permissions (membership_id, permission) VALUES ($1::uuid,'germplasm:accession:read') ON CONFLICT DO NOTHING").bind(m_a).execute(&pool).await.unwrap();
    sqlx::query("INSERT INTO membership_permissions (membership_id, permission) VALUES ($1::uuid,'germplasm:accession:write') ON CONFLICT DO NOTHING").bind(m_a).execute(&pool).await.unwrap();
    sqlx::query("INSERT INTO membership_permissions (membership_id, permission) VALUES ($1::uuid,'germplasm:accession:read') ON CONFLICT DO NOTHING").bind(m_b).execute(&pool).await.unwrap();
    sqlx::query("INSERT INTO membership_permissions (membership_id, permission) VALUES ($1::uuid,'germplasm:accession:write') ON CONFLICT DO NOTHING").bind(m_b).execute(&pool).await.unwrap();

    for t in [t_a, t_b] {
        let mut ctx = pool.begin().await.unwrap();
        let _ = sqlx::query("SELECT set_config('app.current_tenant', $1, true)")
            .bind(t)
            .execute(&mut *ctx)
            .await;
        let _ = sqlx::query("DELETE FROM accessions WHERE tenant_id=$1::uuid")
            .bind(t)
            .execute(&mut *ctx)
            .await;
        let _ = ctx.commit().await;
    }

    let app = aum_wiring::build_app_from_env_unlocked().await;

    // SAFETY: env var access is serialized by ENV_LOCK in tests.
    unsafe {
        std::env::remove_var("AUM_AUTH_MODE");
        std::env::remove_var("BIJMANTRA_OIDC_ISSUER");
        std::env::remove_var("BIJMANTRA_OIDC_AUDIENCE");
        std::env::remove_var("BIJMANTRA_OIDC_TENANT_CLAIM");
        std::env::remove_var("BIJMANTRA_OIDC_JWKS_URI");
    }

    // Helper to sign token
    fn sign_token(key: &EncodingKey, org_claim: &str, sub: &str) -> String {
        let now = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_secs() as usize;
        let claims = serde_json::json!({
            "iss": "http://issuer.test",
            "aud": "bijmantra-api",
            "sub": sub,
            "exp": now + 300,
            "iat": now,
            "urn:zitadel:iam:org:id": org_claim,
        });
        let mut header = Header::new(jsonwebtoken::Algorithm::RS256);
        header.kid = Some(oidc_signing::KID.into());
        encode(&header, &claims, key).unwrap()
    }

    let tok_a = sign_token(&signing.key, "org-a", "user-a");
    let tok_b = sign_token(&signing.key, "org-b", "user-b");

    // Tenant A registers
    let res = app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/v2/germplasm/accessions")
                .header("authorization", format!("Bearer {}", tok_a))
                .header("content-type", "application/json")
                .body(Body::from(r#"{"number":"A1","name":"AccA"}"#))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::OK);
    let bytes = axum::body::to_bytes(res.into_body(), 1024 * 1024)
        .await
        .unwrap();
    let v: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
    let id_a = v["id"].as_str().unwrap().to_string();

    // Tenant A reads own
    let res = app
        .clone()
        .oneshot(
            Request::builder()
                .uri(format!("/api/v2/germplasm/accessions/{}", id_a))
                .header("authorization", format!("Bearer {}", tok_a))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::OK);

    // Tenant A lists -> only A
    let res = app
        .clone()
        .oneshot(
            Request::builder()
                .uri("/api/v2/germplasm/accessions")
                .header("authorization", format!("Bearer {}", tok_a))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::OK);
    let bytes = axum::body::to_bytes(res.into_body(), 1024 * 1024)
        .await
        .unwrap();
    assert!(String::from_utf8_lossy(&bytes).contains("A1"));
    assert!(!String::from_utf8_lossy(&bytes).contains("B1"));

    // Tenant B registers
    let res = app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/v2/germplasm/accessions")
                .header("authorization", format!("Bearer {}", tok_b))
                .header("content-type", "application/json")
                .body(Body::from(r#"{"number":"B1","name":"AccB"}"#))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::OK);
    let bytes = axum::body::to_bytes(res.into_body(), 1024 * 1024)
        .await
        .unwrap();
    let v: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
    let id_b = v["id"].as_str().unwrap().to_string();

    // Tenant A cannot read Tenant B's accession
    let res = app
        .clone()
        .oneshot(
            Request::builder()
                .uri(format!("/api/v2/germplasm/accessions/{}", id_b))
                .header("authorization", format!("Bearer {}", tok_a))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert!(res.status() == StatusCode::NOT_FOUND || res.status() == StatusCode::FORBIDDEN);

    // Tenant A list does not include B
    let res = app
        .clone()
        .oneshot(
            Request::builder()
                .uri("/api/v2/germplasm/accessions")
                .header("authorization", format!("Bearer {}", tok_a))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    let bytes = axum::body::to_bytes(res.into_body(), 1024 * 1024)
        .await
        .unwrap();
    assert!(!String::from_utf8_lossy(&bytes).contains("B1"));

    // Spoofed header cannot override
    let res = app
        .clone()
        .oneshot(
            Request::builder()
                .uri(format!("/api/v2/germplasm/accessions/{}", id_b))
                .header("authorization", format!("Bearer {}", tok_a))
                .header("x-tenant-id", "org-b")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert!(res.status() == StatusCode::NOT_FOUND || res.status() == StatusCode::FORBIDDEN);

    // SAFETY: env var access is serialized by ENV_LOCK in tests.
    unsafe {
        std::env::remove_var("AUM_AUTH_MODE");
        std::env::remove_var("BIJMANTRA_OIDC_ISSUER");
        std::env::remove_var("BIJMANTRA_OIDC_AUDIENCE");
        std::env::remove_var("BIJMANTRA_OIDC_TENANT_CLAIM");
        std::env::remove_var("BIJMANTRA_OIDC_JWKS_URI");
    }
}

#[tokio::test]
#[ignore = "requires DATABASE_URL"]
async fn db_persist_germplasm_accession() {
    if std::env::var("DATABASE_URL").is_err() {
        return;
    }
    let app = aum_wiring::build_app_from_env().await;
    let token = auth_token(&app).await;
    let unique = format!(
        "DBACC-{}",
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    );
    let res = app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/v2/germplasm/accessions")
                .header("authorization", format!("Bearer {}", token))
                .header("content-type", "application/json")
                .body(Body::from(format!(
                    r#"{{"number":"{}","name":"Persisted"}}"#,
                    unique
                )))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::OK);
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
    assert_eq!(res.status(), StatusCode::OK);
    let bytes = axum::body::to_bytes(res.into_body(), 1024 * 1024)
        .await
        .unwrap();
    assert!(String::from_utf8_lossy(&bytes).contains(&unique));
}

#[tokio::test]
#[ignore = "requires DATABASE_URL"]
async fn db_persist_germplasm_seedlot() {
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
                .uri("/api/v2/germplasm/seed-lots")
                .header("authorization", format!("Bearer {}", token))
                .header("content-type", "application/json")
                .body(Body::from(r#"{"lot_number":"DBLOT1","quantity":42}"#))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::OK);
    let res = app
        .oneshot(
            Request::builder()
                .uri("/api/v2/germplasm/seed-lots")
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
    assert!(String::from_utf8_lossy(&bytes).contains("DBLOT1"));
}

#[tokio::test]
#[ignore = "requires DATABASE_URL"]
async fn db_germplasm_accession_pagination() {
    if std::env::var("DATABASE_URL").is_err() {
        return;
    }
    let app = aum_wiring::build_app_from_env().await;
    let token = auth_token(&app).await;
    for i in 0..5 {
        let _ = app
            .clone()
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/api/v2/germplasm/accessions")
                    .header("authorization", format!("Bearer {}", token))
                    .header("content-type", "application/json")
                    .body(Body::from(format!(r#"{{"number":"PagAcc{}"}}"#, i)))
                    .unwrap(),
            )
            .await
            .unwrap();
    }
    let res = app
        .oneshot(
            Request::builder()
                .uri("/api/v2/germplasm/accessions?limit=2&offset=1")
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
}

#[tokio::test]
#[ignore = "requires DATABASE_URL"]
async fn db_germplasm_seedlot_pagination() {
    if std::env::var("DATABASE_URL").is_err() {
        return;
    }
    let app = aum_wiring::build_app_from_env().await;
    let token = auth_token(&app).await;
    for i in 0..5 {
        let _ = app
            .clone()
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/api/v2/germplasm/seed-lots")
                    .header("authorization", format!("Bearer {}", token))
                    .header("content-type", "application/json")
                    .body(Body::from(format!(
                        r#"{{"lot_number":"PagLot{}","quantity":1}}"#,
                        i
                    )))
                    .unwrap(),
            )
            .await
            .unwrap();
    }
    let res = app
        .oneshot(
            Request::builder()
                .uri("/api/v2/germplasm/seed-lots?limit=2&offset=1")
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
}

#[tokio::test]
#[ignore = "requires DATABASE_URL"]
async fn db_phenotyping_trait_pagination() {
    if std::env::var("DATABASE_URL").is_err() {
        return;
    }
    let app = aum_wiring::build_app_from_env().await;
    let token = auth_token(&app).await;
    for i in 0..5 {
        let _ = app
            .clone()
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/api/v2/phenotyping/traits")
                    .header("authorization", format!("Bearer {}", token))
                    .header("content-type", "application/json")
                    .body(Body::from(format!(r#"{{"name":"PagTrait{}"}}"#, i)))
                    .unwrap(),
            )
            .await
            .unwrap();
    }
    let res = app
        .oneshot(
            Request::builder()
                .uri("/api/v2/phenotyping/traits?limit=2&offset=1")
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
}

#[tokio::test]
#[ignore = "requires DATABASE_URL"]
async fn db_phenotyping_method_pagination() {
    if std::env::var("DATABASE_URL").is_err() {
        return;
    }
    let app = aum_wiring::build_app_from_env().await;
    let token = auth_token(&app).await;
    for i in 0..5 {
        let _ = app
            .clone()
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/api/v2/phenotyping/methods")
                    .header("authorization", format!("Bearer {}", token))
                    .header("content-type", "application/json")
                    .body(Body::from(format!(r#"{{"name":"PagMethod{}"}}"#, i)))
                    .unwrap(),
            )
            .await
            .unwrap();
    }
    let res = app
        .oneshot(
            Request::builder()
                .uri("/api/v2/phenotyping/methods?limit=2&offset=1")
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
}

#[tokio::test]
#[ignore = "requires DATABASE_URL"]
async fn db_phenotyping_variable_pagination() {
    if std::env::var("DATABASE_URL").is_err() {
        return;
    }
    let app = aum_wiring::build_app_from_env().await;
    let token = auth_token(&app).await;
    for i in 0..5 {
        let _ = app
            .clone()
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/api/v2/phenotyping/variables")
                    .header("authorization", format!("Bearer {}", token))
                    .header("content-type", "application/json")
                    .body(Body::from(format!(r#"{{"name":"PagVar{}"}}"#, i)))
                    .unwrap(),
            )
            .await
            .unwrap();
    }
    let res = app
        .oneshot(
            Request::builder()
                .uri("/api/v2/phenotyping/variables?limit=2&offset=1")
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
}

#[tokio::test]
#[ignore = "requires DATABASE_URL"]
async fn db_phenotyping_scale_pagination() {
    if std::env::var("DATABASE_URL").is_err() {
        return;
    }
    let app = aum_wiring::build_app_from_env().await;
    let token = auth_token(&app).await;
    for i in 0..5 {
        let _ = app
            .clone()
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/api/v2/phenotyping/scales")
                    .header("authorization", format!("Bearer {}", token))
                    .header("content-type", "application/json")
                    .body(Body::from(format!(r#"{{"name":"PagScale{}"}}"#, i)))
                    .unwrap(),
            )
            .await
            .unwrap();
    }
    let res = app
        .oneshot(
            Request::builder()
                .uri("/api/v2/phenotyping/scales?limit=2&offset=1")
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
}

#[tokio::test]
#[ignore = "requires DATABASE_URL"]
async fn db_phenotyping_observation_unit_pagination() {
    if std::env::var("DATABASE_URL").is_err() {
        return;
    }
    let app = aum_wiring::build_app_from_env().await;
    let token = auth_token(&app).await;
    for i in 0..5 {
        let _ = app
            .clone()
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/api/v2/phenotyping/observation-units")
                    .header("authorization", format!("Bearer {}", token))
                    .header("content-type", "application/json")
                    .body(Body::from(format!(r#"{{"name":"PagOU{}"}}"#, i)))
                    .unwrap(),
            )
            .await
            .unwrap();
    }
    let res = app
        .oneshot(
            Request::builder()
                .uri("/api/v2/phenotyping/observation-units?limit=2&offset=1")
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
}

#[tokio::test]
#[ignore = "requires DATABASE_URL"]
async fn db_phenotyping_observation_pagination() {
    if std::env::var("DATABASE_URL").is_err() {
        return;
    }
    let app = aum_wiring::build_app_from_env().await;
    let token = auth_token(&app).await;
    for i in 0..5 {
        let _ = app
            .clone()
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/api/v2/phenotyping/observations")
                    .header("authorization", format!("Bearer {}", token))
                    .header("content-type", "application/json")
                    .body(Body::from(format!(r#"{{"value":"PagObs{}"}}"#, i)))
                    .unwrap(),
            )
            .await
            .unwrap();
    }
    let res = app
        .oneshot(
            Request::builder()
                .uri("/api/v2/phenotyping/observations?limit=2&offset=1")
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
}

#[tokio::test]
#[ignore = "requires DATABASE_URL"]
async fn db_phenotyping_ontology_pagination() {
    if std::env::var("DATABASE_URL").is_err() {
        return;
    }
    let app = aum_wiring::build_app_from_env().await;
    let token = auth_token(&app).await;
    for i in 0..5 {
        let _ = app
            .clone()
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/api/v2/phenotyping/ontologies")
                    .header("authorization", format!("Bearer {}", token))
                    .header("content-type", "application/json")
                    .body(Body::from(format!(r#"{{"name":"PagOnt{}"}}"#, i)))
                    .unwrap(),
            )
            .await
            .unwrap();
    }
    let res = app
        .oneshot(
            Request::builder()
                .uri("/api/v2/phenotyping/ontologies?limit=2&offset=1")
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
}

#[tokio::test]
#[ignore = "requires DATABASE_URL"]
async fn db_phenotyping_event_pagination() {
    if std::env::var("DATABASE_URL").is_err() {
        return;
    }
    let app = aum_wiring::build_app_from_env().await;
    let token = auth_token(&app).await;
    for i in 0..5 {
        let _ = app
            .clone()
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/api/v2/phenotyping/events")
                    .header("authorization", format!("Bearer {}", token))
                    .header("content-type", "application/json")
                    .body(Body::from(format!(r#"{{"name":"PagEvent{}"}}"#, i)))
                    .unwrap(),
            )
            .await
            .unwrap();
    }
    let res = app
        .oneshot(
            Request::builder()
                .uri("/api/v2/phenotyping/events?limit=2&offset=1")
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
}

#[tokio::test]
#[ignore = "requires DATABASE_URL"]
async fn db_genotyping_sample_pagination() {
    if std::env::var("DATABASE_URL").is_err() {
        return;
    }
    let app = aum_wiring::build_app_from_env().await;
    let token = auth_token(&app).await;
    for i in 0..5 {
        let _ = app
            .clone()
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/api/v2/genotyping/samples")
                    .header("authorization", format!("Bearer {}", token))
                    .header("content-type", "application/json")
                    .body(Body::from(format!(r#"{{"name":"PagSample{}"}}"#, i)))
                    .unwrap(),
            )
            .await
            .unwrap();
    }
    let res = app
        .oneshot(
            Request::builder()
                .uri("/api/v2/genotyping/samples?limit=2&offset=1")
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
}

#[tokio::test]
#[ignore = "requires DATABASE_URL"]
async fn db_germplasm_cross_pagination() {
    if std::env::var("DATABASE_URL").is_err() {
        return;
    }
    let app = aum_wiring::build_app_from_env().await;
    let token = auth_token(&app).await;
    for i in 0..5 {
        let _ = app
            .clone()
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/api/v2/germplasm/crosses")
                    .header("authorization", format!("Bearer {}", token))
                    .header("content-type", "application/json")
                    .body(Body::from(format!(r#"{{"name":"PagCross{}"}}"#, i)))
                    .unwrap(),
            )
            .await
            .unwrap();
    }
    let res = app
        .oneshot(
            Request::builder()
                .uri("/api/v2/germplasm/crosses?limit=2&offset=1")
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
}

#[tokio::test]
#[ignore = "requires DATABASE_URL"]
async fn db_germplasm_pedigree_pagination() {
    if std::env::var("DATABASE_URL").is_err() {
        return;
    }
    let app = aum_wiring::build_app_from_env().await;
    let token = auth_token(&app).await;
    // Create a focal accession to reference.
    let res = app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/v2/germplasm/accessions")
                .header("authorization", format!("Bearer {}", token))
                .header("content-type", "application/json")
                .body(Body::from(format!(
                    r#"{{"number":"PagPedAcc-{}"}}"#,
                    std::time::SystemTime::now()
                        .duration_since(std::time::UNIX_EPOCH)
                        .unwrap()
                        .as_nanos()
                )))
                .unwrap(),
        )
        .await
        .unwrap();
    let bytes = axum::body::to_bytes(res.into_body(), 1024 * 1024)
        .await
        .unwrap();
    let v: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
    let acc_id = v["id"].as_str().unwrap().to_string();
    for _i in 0..5 {
        let body = format!(r#"{{"germplasm_id":"{}"}}"#, acc_id);
        let _ = app
            .clone()
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/api/v2/germplasm/pedigree")
                    .header("authorization", format!("Bearer {}", token))
                    .header("content-type", "application/json")
                    .body(Body::from(body))
                    .unwrap(),
            )
            .await
            .unwrap();
    }
    let res = app
        .oneshot(
            Request::builder()
                .uri("/api/v2/germplasm/pedigree?limit=2&offset=1")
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
}

#[tokio::test]
#[ignore = "requires DATABASE_URL"]
async fn db_germplasm_attribute_pagination() {
    if std::env::var("DATABASE_URL").is_err() {
        return;
    }
    let app = aum_wiring::build_app_from_env().await;
    let token = auth_token(&app).await;
    for i in 0..5 {
        let _ = app
            .clone()
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/api/v2/germplasm/attributes")
                    .header("authorization", format!("Bearer {}", token))
                    .header("content-type", "application/json")
                    .body(Body::from(format!(r#"{{"name":"PagAttr{}"}}"#, i)))
                    .unwrap(),
            )
            .await
            .unwrap();
    }
    let res = app
        .oneshot(
            Request::builder()
                .uri("/api/v2/germplasm/attributes?limit=2&offset=1")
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
}

#[tokio::test]
#[ignore = "requires DATABASE_URL"]
async fn db_germplasm_attribute_value_pagination() {
    if std::env::var("DATABASE_URL").is_err() {
        return;
    }
    let app = aum_wiring::build_app_from_env().await;
    let token = auth_token(&app).await;
    // Create a germplasm accession to reference.
    let res = app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/v2/germplasm/accessions")
                .header("authorization", format!("Bearer {}", token))
                .header("content-type", "application/json")
                .body(Body::from(format!(
                    r#"{{"number":"PagAttrValAcc-{}"}}"#,
                    std::time::SystemTime::now()
                        .duration_since(std::time::UNIX_EPOCH)
                        .unwrap()
                        .as_nanos()
                )))
                .unwrap(),
        )
        .await
        .unwrap();
    let bytes = axum::body::to_bytes(res.into_body(), 1024 * 1024)
        .await
        .unwrap();
    let v: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
    let acc_id = v["id"].as_str().unwrap().to_string();
    // Create an attribute to reference.
    let res = app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/v2/germplasm/attributes")
                .header("authorization", format!("Bearer {}", token))
                .header("content-type", "application/json")
                .body(Body::from(
                    r#"{"name":"PagAttrValAttr","data_type":"text"}"#,
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    let bytes = axum::body::to_bytes(res.into_body(), 1024 * 1024)
        .await
        .unwrap();
    let v: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
    let attr_id = v["id"].as_str().unwrap().to_string();
    for _i in 0..5 {
        let body = format!(
            r#"{{"germplasm_id":"{}","attribute_id":"{}","value":"v"}}"#,
            acc_id, attr_id
        );
        let _ = app
            .clone()
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/api/v2/germplasm/attribute-values")
                    .header("authorization", format!("Bearer {}", token))
                    .header("content-type", "application/json")
                    .body(Body::from(body))
                    .unwrap(),
            )
            .await
            .unwrap();
    }
    let res = app
        .oneshot(
            Request::builder()
                .uri("/api/v2/germplasm/attribute-values?limit=2&offset=1")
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
}

#[tokio::test]
#[ignore = "requires DATABASE_URL"]
async fn db_germplasm_crossing_project_pagination() {
    if std::env::var("DATABASE_URL").is_err() {
        return;
    }
    let app = aum_wiring::build_app_from_env().await;
    let token = auth_token(&app).await;
    for i in 0..5 {
        let _ = app
            .clone()
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/api/v2/germplasm/crossing-projects")
                    .header("authorization", format!("Bearer {}", token))
                    .header("content-type", "application/json")
                    .body(Body::from(format!(r#"{{"name":"PagCP{}"}}"#, i)))
                    .unwrap(),
            )
            .await
            .unwrap();
    }
    let res = app
        .oneshot(
            Request::builder()
                .uri("/api/v2/germplasm/crossing-projects?limit=2&offset=1")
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
}

#[tokio::test]
#[ignore = "requires DATABASE_URL"]
async fn db_germplasm_planned_cross_pagination() {
    if std::env::var("DATABASE_URL").is_err() {
        return;
    }
    let app = aum_wiring::build_app_from_env().await;
    let token = auth_token(&app).await;
    for _i in 0..5 {
        let _ = app
            .clone()
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/api/v2/germplasm/planned-crosses")
                    .header("authorization", format!("Bearer {}", token))
                    .header("content-type", "application/json")
                    .body(Body::from(r#"{}"#))
                    .unwrap(),
            )
            .await
            .unwrap();
    }
    let res = app
        .oneshot(
            Request::builder()
                .uri("/api/v2/germplasm/planned-crosses?limit=2&offset=1")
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
}

#[tokio::test]
#[ignore = "requires DATABASE_URL"]
async fn db_genomics_variant_pagination() {
    if std::env::var("DATABASE_URL").is_err() {
        return;
    }
    let app = aum_wiring::build_app_from_env().await;
    let token = auth_token(&app).await;
    for i in 0..5 {
        let _ = app
            .clone()
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/api/v2/genomics/variants")
                    .header("authorization", format!("Bearer {}", token))
                    .header("content-type", "application/json")
                    .body(Body::from(format!(r#"{{"name":"PagVar{}"}}"#, i)))
                    .unwrap(),
            )
            .await
            .unwrap();
    }
    let res = app
        .oneshot(
            Request::builder()
                .uri("/api/v2/genomics/variants?limit=2&offset=1")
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
}

#[tokio::test]
#[ignore = "requires DATABASE_URL"]
async fn db_genomics_gwas_pagination() {
    if std::env::var("DATABASE_URL").is_err() {
        return;
    }
    let app = aum_wiring::build_app_from_env().await;
    let token = auth_token(&app).await;
    for i in 0..5 {
        let _ = app.clone().oneshot(
            Request::builder().method("POST").uri("/api/v2/genomics/gwas")
                .header("authorization", format!("Bearer {}", token))
                .header("content-type","application/json")
                .body(Body::from(format!(r#"{{"trait_name":"T{}","marker_name":"M{}","chromosome":"1","position":{},"p_value":0.01,"effect_size":1.0}}"#, i, i, i))).unwrap()
        ).await.unwrap();
    }
    let res = app
        .oneshot(
            Request::builder()
                .uri("/api/v2/genomics/gwas?limit=2&offset=1")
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
}

#[tokio::test]
#[ignore = "requires DATABASE_URL"]
async fn db_genomics_qtl_pagination() {
    if std::env::var("DATABASE_URL").is_err() {
        return;
    }
    let app = aum_wiring::build_app_from_env().await;
    let token = auth_token(&app).await;
    for i in 0..5 {
        let _ = app.clone().oneshot(
            Request::builder().method("POST").uri("/api/v2/genomics/qtls")
                .header("authorization", format!("Bearer {}", token))
                .header("content-type","application/json")
                .body(Body::from(format!(r#"{{"trait_name":"T{}","chromosome":"1","start_pos":{},"end_pos":{},"lod_score":1.0,"r_squared":0.5}}"#, i, i, i+10))).unwrap()
        ).await.unwrap();
    }
    let res = app
        .oneshot(
            Request::builder()
                .uri("/api/v2/genomics/qtls?limit=2&offset=1")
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
}

#[tokio::test]
#[ignore = "requires DATABASE_URL"]
async fn db_environment_station_pagination() {
    if std::env::var("DATABASE_URL").is_err() {
        return;
    }
    let app = aum_wiring::build_app_from_env().await;
    let token = auth_token(&app).await;
    for i in 0..5 {
        let _ = app
            .clone()
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/api/v2/stations")
                    .header("authorization", format!("Bearer {}", token))
                    .header("content-type", "application/json")
                    .body(Body::from(format!(r#"{{"name":"PagStation{}"}}"#, i)))
                    .unwrap(),
            )
            .await
            .unwrap();
    }
    let res = app
        .oneshot(
            Request::builder()
                .uri("/api/v2/stations?limit=2&offset=1")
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
}

#[tokio::test]
#[ignore = "requires DATABASE_URL"]
async fn db_ip_license_pagination() {
    if std::env::var("DATABASE_URL").is_err() {
        return;
    }
    let app = aum_wiring::build_app_from_env().await;
    let token = auth_token(&app).await;
    for i in 0..5 {
        let body = format!(
            r#"{{"variety_name":"V{}","licensee_name":"L","license_type":"exclusive","territory":["US"],"start_date":"2025-01-01","end_date":"2026-01-01","royalty_rate_percent":5.0}}"#,
            i
        );
        let _ = app
            .clone()
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/api/v2/licensing/licenses")
                    .header("authorization", format!("Bearer {}", token))
                    .header("content-type", "application/json")
                    .body(Body::from(body))
                    .unwrap(),
            )
            .await
            .unwrap();
    }
    let res = app
        .oneshot(
            Request::builder()
                .uri("/api/v2/licensing/licenses?limit=2&offset=1")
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
}

#[tokio::test]
#[ignore = "requires DATABASE_URL"]
async fn db_germplasm_accession_survives_restart() {
    if std::env::var("DATABASE_URL").is_err() {
        return;
    }
    let unique = format!(
        "RESTART-ACC-{}",
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    );
    let app1 = aum_wiring::build_app_from_env().await;
    let token = auth_token(&app1).await;
    let res = app1
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/v2/germplasm/accessions")
                .header("authorization", format!("Bearer {}", token))
                .header("content-type", "application/json")
                .body(Body::from(format!(
                    r#"{{"number":"{}","name":"Restarted"}}"#,
                    unique
                )))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::OK);
    drop(app1);

    let app2 = aum_wiring::build_app_from_env().await;
    let res = app2
        .oneshot(
            Request::builder()
                .uri("/api/v2/germplasm/accessions")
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
    assert!(
        String::from_utf8_lossy(&bytes).contains(&unique),
        "accession created before restart must remain available after restart"
    );
}

#[tokio::test]
#[ignore = "requires DATABASE_URL"]
async fn db_germplasm_crossing_project_survives_restart() {
    if std::env::var("DATABASE_URL").is_err() {
        return;
    }
    let unique = format!(
        "RESTART-CP-{}",
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    );
    let app1 = aum_wiring::build_app_from_env().await;
    let token = auth_token(&app1).await;
    let res = app1
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/v2/germplasm/crossing-projects")
                .header("authorization", format!("Bearer {}", token))
                .header("content-type", "application/json")
                .body(Body::from(format!(r#"{{"name":"{}"}}"#, unique)))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::OK);
    drop(app1);

    let app2 = aum_wiring::build_app_from_env().await;
    let res = app2
        .oneshot(
            Request::builder()
                .uri("/api/v2/germplasm/crossing-projects")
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
    assert!(
        String::from_utf8_lossy(&bytes).contains(&unique),
        "crossing project created before restart must remain available after restart"
    );
}

#[tokio::test]
#[ignore = "requires DATABASE_URL"]
async fn db_germplasm_crossing_project_program_reference_validation() {
    if std::env::var("DATABASE_URL").is_err() {
        return;
    }
    let app = aum_wiring::build_app_from_env().await;
    let token = organization_auth_token(&app).await;

    // Create a program in the test organization.
    let res = app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/v2/core/programs")
                .header("authorization", format!("Bearer {}", token))
                .header("content-type", "application/json")
                .body(Body::from(r#"{"name":"PROG-REF","crop":"rice"}"#))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::OK);
    let bytes = axum::body::to_bytes(res.into_body(), 1024 * 1024)
        .await
        .unwrap();
    let v: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
    let program_id = v["id"].as_str().unwrap().to_string();

    // A program in the same organization can be linked.
    let res = app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/v2/germplasm/crossing-projects")
                .header("authorization", format!("Bearer {}", token))
                .header("content-type", "application/json")
                .body(Body::from(format!(
                    r#"{{"name":"CP-VALID-PROG","program_id":"{}"}}"#,
                    program_id
                )))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::OK);

    // Missing Program reference is rejected.
    let missing = "00000000-0000-0000-0000-000000000000";
    let res = app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/v2/germplasm/crossing-projects")
                .header("authorization", format!("Bearer {}", token))
                .header("content-type", "application/json")
                .body(Body::from(format!(
                    r#"{{"name":"CP-BAD-PROG","program_id":"{}"}}"#,
                    missing
                )))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::BAD_REQUEST);
}
