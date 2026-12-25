use axum::body::Body;
use axum::http::{Request, StatusCode};
use tower::ServiceExt;

async fn bearer_token(app: &axum::Router) -> String {
    let suffix = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let email = format!("gblup-api-{suffix}@example.test");
    let registration = app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/auth/register")
                .header("content-type", "application/json")
                .body(Body::from(format!(
                    r#"{{"email":"{email}","password":"secret","name":"gblup api test"}}"#
                )))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(registration.status(), StatusCode::OK);
    let login = app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/auth/login")
                .header("content-type", "application/x-www-form-urlencoded")
                .body(Body::from(format!("email={email}&password=secret")))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(login.status(), StatusCode::OK);
    let bytes = axum::body::to_bytes(login.into_body(), 1024 * 1024)
        .await
        .unwrap();
    serde_json::from_slice::<serde_json::Value>(&bytes).unwrap()["access_token"]
        .as_str()
        .unwrap()
        .to_owned()
}

#[tokio::test]
async fn authenticated_gblup_run_returns_and_reads_back_a_real_result() {
    let app = aum_wiring::build_app();
    let token = bearer_token(&app).await;
    let body = r#"{"genotype_ids":["g0","g1"],"grm":[[1.0,0.2],[0.2,1.0]],"phenotype_genotype_ids":["g0","g0","g1","g1"],"phenotype_values":[1.0,1.5,3.0,3.5],"fixed_effects":[[1.0],[1.0],[1.0],[1.0]],"fixed_effect_labels":["intercept"]}"#;
    let submitted = app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/v2/compute/gblup")
                .header("authorization", format!("Bearer {token}"))
                .header("content-type", "application/json")
                .body(Body::from(body))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(submitted.status(), StatusCode::CREATED);
    let bytes = axum::body::to_bytes(submitted.into_body(), 1024 * 1024)
        .await
        .unwrap();
    let run: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
    let id = run["id"].as_str().unwrap();
    assert_eq!(run["status"], "succeeded");
    assert_eq!(run["method_id"], "bijmantra.genomics.gblup.single_trait");
    assert_eq!(run["method_version"], "1.0.0");
    assert!((run["result"]["fixed_effects"][0].as_f64().unwrap() - 2.25).abs() < 1e-9);
    assert!((run["result"]["genomic_variance"].as_f64().unwrap() - 2.421875).abs() < 1e-7);
    assert!((run["result"]["residual_variance"].as_f64().unwrap() - 0.125).abs() < 1e-9);
    assert!((run["result"]["breeding_values"][0].as_f64().unwrap() + 0.96875).abs() < 1e-9);
    assert!((run["result"]["breeding_values"][1].as_f64().unwrap() - 0.96875).abs() < 1e-9);
    assert_eq!(run["events"].as_array().unwrap().len(), 2);

    let retrieved = app
        .clone()
        .oneshot(
            Request::builder()
                .uri(format!("/api/v2/compute/runs/{id}"))
                .header("authorization", format!("Bearer {token}"))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(retrieved.status(), StatusCode::OK);
    let bytes = axum::body::to_bytes(retrieved.into_body(), 1024 * 1024)
        .await
        .unwrap();
    let persisted: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
    assert_eq!(persisted["result"], run["result"]);

    let invalid = app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/v2/compute/gblup")
                .header("authorization", format!("Bearer {token}"))
                .header("content-type", "application/json")
                .body(Body::from(
                    r#"{"genotype_ids":["g0","g1"],"grm":[[1.0,0.2],[0.2,1.0]],"phenotype_genotype_ids":["g0","g1"],"phenotype_values":[1.0,2.0],"fixed_effects":[[1.0,2.0],[1.0,2.0]],"fixed_effect_labels":["a","b"]}"#,
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(invalid.status(), StatusCode::UNPROCESSABLE_ENTITY);
    let bytes = axum::body::to_bytes(invalid.into_body(), 1024 * 1024)
        .await
        .unwrap();
    let error: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
    let run_id = error["run_id"].as_str().unwrap();
    let failed = app
        .oneshot(
            Request::builder()
                .uri(format!("/api/v2/compute/runs/{run_id}"))
                .header("authorization", format!("Bearer {token}"))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(failed.status(), StatusCode::OK);
    let bytes = axum::body::to_bytes(failed.into_body(), 1024 * 1024)
        .await
        .unwrap();
    let persisted: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
    assert_eq!(persisted["status"], "failed");
    assert!(persisted["result"].is_null());
}

#[tokio::test]
async fn gblup_requires_authentication() {
    let response = aum_wiring::build_app()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/v2/compute/gblup")
                .header("content-type", "application/json")
                .body(Body::from(
                    r#"{"genotype_ids":["g0","g1"],"grm":[[1.0,0.0],[0.0,1.0]],"phenotype_genotype_ids":["g0","g1"],"phenotype_values":[1.0,2.0],"fixed_effects":[[1.0],[1.0]],"fixed_effect_labels":["intercept"]}"#,
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::UNAUTHORIZED);
}
