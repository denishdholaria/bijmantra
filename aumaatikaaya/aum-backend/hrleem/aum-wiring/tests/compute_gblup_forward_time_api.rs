use axum::body::Body;
use axum::http::{Request, StatusCode};
use tower::ServiceExt;

async fn bearer_token(app: &axum::Router) -> String {
    let suffix = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let email = format!("gblup-ft-api-{suffix}@example.test");
    let registration = app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/auth/register")
                .header("content-type", "application/json")
                .body(Body::from(format!(
                    r#"{{"email":"{email}","password":"secret","name":"gblup ft api test"}}"#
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
async fn authenticated_gblup_forward_time_run_returns_result() {
    let app = aum_wiring::build_app();
    let token = bearer_token(&app).await;
    let body = r##"{"genotype_ids":["g0","g1","g2","g3"],"grm":[[1.0,0.2,0.1,0.05],[0.2,1.0,0.3,0.1],[0.1,0.3,1.0,0.2],[0.05,0.1,0.2,1.0]],"phenotype_genotype_ids":["g0","g0","g1","g1","g0","g2","g1","g3"],"phenotype_values":[1.0,1.5,3.0,3.5,2.0,2.2,4.0,4.2],"fixed_effects":[[1.0],[1.0],[1.0],[1.0],[1.0],[1.0],[1.0],[1.0]],"fixed_effect_labels":["intercept"],"phenotype_cycle_ids":["C0","C0","C0","C0","C1","C1","C2","C2"],"phenotype_availability":[10,10,10,10,20,20,30,30],"cycles":[{"cycle_id":"C0","prediction_cutoff":15,"temporal_source":"test"},{"cycle_id":"C1","prediction_cutoff":25,"temporal_source":"test"},{"cycle_id":"C2","prediction_cutoff":35,"temporal_source":"test"}]}"##;
    let submitted = app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/v2/compute/gblup-forward-time")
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
    assert_eq!(run["status"], "succeeded");
    assert_eq!(run["method_id"], "bijmantra.genomics.gblup.forward_time");
    assert!(run["result"]["successful_windows"].as_u64().unwrap() > 0);
}
