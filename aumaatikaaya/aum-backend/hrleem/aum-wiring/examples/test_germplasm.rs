use axum::body::Body;
use axum::http::Request;
use tower::ServiceExt;

#[tokio::main]
async fn main() {
    let app = aum_wiring::build_app_from_env().await;

    // Register
    let _ = app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/auth/register")
                .header("content-type", "application/json")
                .body(Body::from(
                    r#"{"email":"testgerm4@example.com","password":"secret","name":"test"}"#,
                ))
                .unwrap(),
        )
        .await
        .unwrap();

    // Login
    let res = app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/auth/login")
                .header("content-type", "application/x-www-form-urlencoded")
                .body(Body::from("email=testgerm4%40example.com&password=secret"))
                .unwrap(),
        )
        .await
        .unwrap();
    let bytes = axum::body::to_bytes(res.into_body(), 1024 * 1024)
        .await
        .unwrap();
    let v: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
    let token = v["access_token"].as_str().unwrap().to_string();
    println!("Token: {}", token);

    // Create accession
    let res = app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/v2/germplasm/accessions")
                .header("authorization", format!("Bearer {}", token))
                .header("content-type", "application/json")
                .body(Body::from(r#"{"number":"DBACC4","name":"Persisted4"}"#))
                .unwrap(),
        )
        .await
        .unwrap();
    println!("Status: {}", res.status());
    let bytes = axum::body::to_bytes(res.into_body(), 1024 * 1024)
        .await
        .unwrap();
    println!("Body: {}", String::from_utf8_lossy(&bytes));
}
