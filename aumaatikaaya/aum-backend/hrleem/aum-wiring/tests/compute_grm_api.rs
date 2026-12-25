use axum::body::Body;
use axum::http::{Request, StatusCode};
use tower::ServiceExt;

async fn bearer_token(app: &axum::Router) -> String {
    let suffix = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let email = format!("compute-{suffix}@example.test");
    let registration = app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/auth/register")
                .header("content-type", "application/json")
                .body(Body::from(format!(
                    r#"{{"email":"{email}","password":"secret","name":"compute test"}}"#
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
async fn authenticated_grm_run_returns_and_reads_back_a_real_result() {
    let app = aum_wiring::build_app();
    let token = bearer_token(&app).await;
    let submitted = app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/v2/compute/grm")
                .header("authorization", format!("Bearer {token}"))
                .header("content-type", "application/json")
                .body(Body::from(r#"{"individual_ids":["line-a","line-b","line-c"],"marker_ids":["marker-1"],"genotypes":[[0.0],[1.0],[2.0]]}"#))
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
    assert_eq!(run["method_id"], "bijmantra.genomics.grm.vanraden1");
    assert_eq!(run["method_version"], "1.0.0");
    assert_eq!(run["input_sha256"].as_str().unwrap().len(), 64);
    assert_eq!(run["input"]["individual_ids"][0], "line-a");
    assert_eq!(run["result"]["individual_ids"][2], "line-c");
    assert_eq!(run["result"]["marker_ids"][0], "marker-1");
    assert_eq!(run["events"].as_array().unwrap().len(), 2);
    let actual = &run["result"]["matrix"];
    let expected = [[2.0, 0.0, -2.0], [0.0, 0.0, 0.0], [-2.0, 0.0, 2.0]];
    for (i, row) in expected.iter().enumerate() {
        for (j, value) in row.iter().enumerate() {
            assert!((actual[i][j].as_f64().unwrap() - value).abs() <= 1e-12);
        }
    }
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
    assert_eq!(persisted["id"], id);
    assert_eq!(persisted["input_sha256"], run["input_sha256"]);
    assert_eq!(persisted["result"], run["result"]);

    let invalid = app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/v2/compute/grm")
                .header("authorization", format!("Bearer {token}"))
                .header("content-type", "application/json")
                .body(Body::from(
                    r#"{"individual_ids":["a","b"],"marker_ids":["m"],"genotypes":[[0.0],[2.1]]}"#,
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(invalid.status(), StatusCode::BAD_REQUEST);
}

#[tokio::test]
async fn grm_requires_authentication() {
    let response = aum_wiring::build_app()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/v2/compute/grm")
                .header("content-type", "application/json")
                .body(Body::from(
                    r#"{"individual_ids":["a","b"],"marker_ids":["m"],"genotypes":[[0.0],[2.0]]}"#,
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::UNAUTHORIZED);
}

#[tokio::test]
async fn scientific_kernel_rejection_is_a_failed_retrievable_run() {
    let app = aum_wiring::build_app();
    let token = bearer_token(&app).await;
    let response = app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/v2/compute/grm")
                .header("authorization", format!("Bearer {token}"))
                .header("content-type", "application/json")
                .body(Body::from(
                    r#"{"individual_ids":["a","b"],"marker_ids":["m"],"genotypes":[[0.0],[0.0]]}"#,
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::UNPROCESSABLE_ENTITY);
    let bytes = axum::body::to_bytes(response.into_body(), 1024 * 1024)
        .await
        .unwrap();
    let error: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
    let run_id = error["run_id"].as_str().unwrap();
    assert!(
        error["error"]
            .as_str()
            .unwrap()
            .contains("informative marker")
    );

    let result = app
        .oneshot(
            Request::builder()
                .uri(format!("/api/v2/compute/runs/{run_id}"))
                .header("authorization", format!("Bearer {token}"))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(result.status(), StatusCode::OK);
    let bytes = axum::body::to_bytes(result.into_body(), 1024 * 1024)
        .await
        .unwrap();
    let run: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
    assert_eq!(run["status"], "failed");
    assert!(run["result"].is_null());
    assert_eq!(run["events"].as_array().unwrap().len(), 2);
}
