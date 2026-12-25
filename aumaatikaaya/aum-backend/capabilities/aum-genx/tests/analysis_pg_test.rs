use aum_genx::{AnalysisRunStatus, AnalysisRunStore, PgAnalysisRunStore};
use axum::body::{Body, to_bytes};
use axum::extract::State;
use axum::http::{Request, StatusCode};
use axum::middleware::{self, Next};
use axum::response::Response;
use sqlx::postgres::PgPoolOptions;
use tower::ServiceExt;
use uuid::Uuid;

async fn inject_test_identity(
    State(user): State<aum_gateway::AuthenticatedUser>,
    mut request: Request<Body>,
    next: Next,
) -> Response {
    request.extensions_mut().insert(user);
    next.run(request).await
}

/// Manually run only against a dedicated disposable DB:
/// `AUM_TEST_DATABASE_URL=... cargo test -p aum-genx --test analysis_pg_test -- --ignored`.
#[tokio::test]
#[ignore = "requires a dedicated disposable PostgreSQL database"]
async fn tenant_run_survives_reconnect_and_rls_hides_other_tenants() {
    let url = std::env::var("AUM_TEST_DATABASE_URL")
        .expect("set AUM_TEST_DATABASE_URL to a dedicated disposable database");
    let pool = PgPoolOptions::new()
        .max_connections(2)
        .connect(&url)
        .await
        .unwrap();
    let role: (bool, bool) =
        sqlx::query_as("SELECT rolsuper, rolbypassrls FROM pg_roles WHERE rolname=current_user")
            .fetch_one(&pool)
            .await
            .unwrap();
    assert!(
        !role.0 && !role.1,
        "runtime test role must be subject to RLS"
    );

    let store = PgAnalysisRunStore::new(pool.clone());
    store.migrate().await.unwrap();
    let tenant_a = Uuid::now_v7();
    let tenant_b = Uuid::now_v7();
    let user = aum_gateway::AuthenticatedUser {
        subject: "integration-test-actor".into(),
        email: "integration-test@example.test".into(),
        issuer: "analysis-pg-test".into(),
        tenant_claim: tenant_a.to_string(),
        tenant_id: Some(tenant_a),
        permissions: vec![
            "compute:analysis:run".into(),
            "compute:analysis:read".into(),
        ],
        is_admin: false,
    };
    let app =
        aum_genx::analysis::routes(std::sync::Arc::new(PgAnalysisRunStore::new(pool.clone())))
            .layer(middleware::from_fn_with_state(user, inject_test_identity));
    let submitted = app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/compute/grm")
                .header("content-type", "application/json")
                .body(Body::from(
                    r#"{"individual_ids":["line-a","line-b"],"marker_ids":["marker-1"],"genotypes":[[0.0],[2.0]]}"#,
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(submitted.status(), StatusCode::CREATED);
    let body = to_bytes(submitted.into_body(), 1024 * 1024).await.unwrap();
    let response: serde_json::Value = serde_json::from_slice(&body).unwrap();
    let run_id = Uuid::parse_str(response["id"].as_str().unwrap()).unwrap();
    assert_eq!(response["status"], "succeeded");
    assert_eq!(response["input_sha256"].as_str().unwrap().len(), 64);
    assert_eq!(response["result"]["matrix"][0][1], -2.0);
    assert_eq!(response["events"].as_array().unwrap().len(), 2);
    assert_eq!(
        response["events"][0]["details"]["input_sha256"],
        response["input_sha256"]
    );

    let retrieved = app
        .oneshot(
            Request::builder()
                .uri(format!("/compute/runs/{run_id}"))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(retrieved.status(), StatusCode::OK);
    let body = to_bytes(retrieved.into_body(), 1024 * 1024).await.unwrap();
    let retrieved: serde_json::Value = serde_json::from_slice(&body).unwrap();
    assert_eq!(retrieved["id"], run_id.to_string());
    assert_eq!(retrieved["input_sha256"], response["input_sha256"]);
    assert_eq!(retrieved["result"]["matrix"][0][1], -2.0);

    drop(store);
    pool.close().await;
    let reconnected_pool = PgPoolOptions::new()
        .max_connections(2)
        .connect(&url)
        .await
        .unwrap();
    let reconnected = PgAnalysisRunStore::new(reconnected_pool.clone());
    let persisted = reconnected.get(tenant_a, run_id).await.unwrap();
    assert_eq!(persisted.status, AnalysisRunStatus::Succeeded);
    assert_eq!(persisted.result.unwrap()["matrix"][0][1], -2.0);
    assert!(reconnected.get(tenant_b, run_id).await.is_err());

    let mut tx = reconnected_pool.begin().await.unwrap();
    sqlx::query("SELECT set_config('app.current_tenant', $1, true)")
        .bind(tenant_b.to_string())
        .execute(&mut *tx)
        .await
        .unwrap();
    let visible: (i64,) = sqlx::query_as("SELECT count(*) FROM compute_analysis_runs WHERE id=$1")
        .bind(run_id)
        .fetch_one(&mut *tx)
        .await
        .unwrap();
    assert_eq!(visible.0, 0);
    tx.rollback().await.unwrap();

    let mut cross_tenant_write = reconnected_pool.begin().await.unwrap();
    sqlx::query("SELECT set_config('app.current_tenant', $1, true)")
        .bind(tenant_b.to_string())
        .execute(&mut *cross_tenant_write)
        .await
        .unwrap();
    let forbidden_write = sqlx::query(
        "INSERT INTO compute_analysis_runs (id,tenant_id,actor_subject,method_id,method_version,implementation_version,input_sha256,status,input,submitted_at) \
         VALUES ($1,$2,'attacker','test.method','1','test',repeat('0',64),'running','{}'::jsonb,1)",
    )
    .bind(Uuid::now_v7())
    .bind(tenant_a)
    .execute(&mut *cross_tenant_write)
    .await;
    assert!(
        forbidden_write.is_err(),
        "RLS must reject writes for another tenant"
    );
    cross_tenant_write.rollback().await.unwrap();

    // The run and its initial audit event are committed in one transaction.
    // A bad event foreign key must roll back the already-inserted run.
    let partial_tenant = Uuid::now_v7();
    let partial_run_id = Uuid::now_v7();
    let mut partial = reconnected_pool.begin().await.unwrap();
    sqlx::query("SELECT set_config('app.current_tenant', $1, true)")
        .bind(partial_tenant.to_string())
        .execute(&mut *partial)
        .await
        .unwrap();
    sqlx::query(
        "INSERT INTO compute_analysis_runs (id,tenant_id,actor_subject,method_id,method_version,implementation_version,input_sha256,status,input,submitted_at) \
         VALUES ($1,$2,'test-actor','test.method','1','test',repeat('0',64),'running','{}'::jsonb,1)",
    )
    .bind(partial_run_id)
    .bind(partial_tenant)
    .execute(&mut *partial)
    .await
    .unwrap();
    let invalid_event = sqlx::query(
        "INSERT INTO compute_analysis_run_events (id,tenant_id,run_id,actor_subject,event_type,details,created_at) \
         VALUES ($1,$2,$3,'test-actor','submitted','{}'::jsonb,1)",
    )
    .bind(Uuid::now_v7())
    .bind(partial_tenant)
    .bind(Uuid::now_v7())
    .execute(&mut *partial)
    .await;
    assert!(
        invalid_event.is_err(),
        "foreign key must reject orphan events"
    );
    partial.rollback().await.unwrap();
    assert!(
        reconnected
            .get(partial_tenant, partial_run_id)
            .await
            .is_err()
    );

    let mut cleanup = reconnected_pool.begin().await.unwrap();
    sqlx::query("SELECT set_config('app.current_tenant', $1, true)")
        .bind(tenant_a.to_string())
        .execute(&mut *cleanup)
        .await
        .unwrap();
    sqlx::query("DELETE FROM compute_analysis_run_events WHERE tenant_id=$1 AND run_id=$2")
        .bind(tenant_a)
        .bind(run_id)
        .execute(&mut *cleanup)
        .await
        .unwrap();
    sqlx::query("DELETE FROM compute_analysis_runs WHERE tenant_id=$1 AND id=$2")
        .bind(tenant_a)
        .bind(run_id)
        .execute(&mut *cleanup)
        .await
        .unwrap();
    cleanup.commit().await.unwrap();
}

#[tokio::test]
#[ignore = "requires a dedicated disposable PostgreSQL database"]
async fn gblup_run_survives_reconnect_and_rls_hides_other_tenants() {
    let url = std::env::var("AUM_TEST_DATABASE_URL")
        .expect("set AUM_TEST_DATABASE_URL to a dedicated disposable database");
    let pool = PgPoolOptions::new()
        .max_connections(2)
        .connect(&url)
        .await
        .unwrap();
    let role: (bool, bool) =
        sqlx::query_as("SELECT rolsuper, rolbypassrls FROM pg_roles WHERE rolname=current_user")
            .fetch_one(&pool)
            .await
            .unwrap();
    assert!(
        !role.0 && !role.1,
        "runtime test role must be subject to RLS"
    );

    let tenant_a = Uuid::now_v7();
    let tenant_b = Uuid::now_v7();
    let user = aum_gateway::AuthenticatedUser {
        subject: "integration-test-actor".into(),
        email: "integration-test@example.test".into(),
        issuer: "analysis-pg-test".into(),
        tenant_claim: tenant_a.to_string(),
        tenant_id: Some(tenant_a),
        permissions: vec![
            "compute:analysis:run".into(),
            "compute:analysis:read".into(),
        ],
        is_admin: false,
    };
    let store = PgAnalysisRunStore::new(pool.clone());
    store.migrate().await.unwrap();
    let app =
        aum_genx::analysis::routes(std::sync::Arc::new(PgAnalysisRunStore::new(pool.clone())))
            .layer(middleware::from_fn_with_state(user, inject_test_identity));

    let body = r#"{"genotype_ids":["g0","g1"],"grm":[[1.0,0.2],[0.2,1.0]],"phenotype_genotype_ids":["g0","g0","g1","g1"],"phenotype_values":[1.0,1.5,3.0,3.5],"fixed_effects":[[1.0],[1.0],[1.0],[1.0]],"fixed_effect_labels":["intercept"]}"#;
    let submitted = app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/compute/gblup")
                .header("content-type", "application/json")
                .body(Body::from(body))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(submitted.status(), StatusCode::CREATED);
    let bytes = to_bytes(submitted.into_body(), 1024 * 1024).await.unwrap();
    let response: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
    let run_id = Uuid::parse_str(response["id"].as_str().unwrap()).unwrap();
    assert_eq!(response["status"], "succeeded");
    assert_eq!(
        response["method_id"],
        "bijmantra.genomics.gblup.single_trait"
    );
    assert!((response["result"]["fixed_effects"][0].as_f64().unwrap() - 2.25).abs() < 1e-9);
    assert_eq!(response["events"].as_array().unwrap().len(), 2);

    let retrieved = app
        .oneshot(
            Request::builder()
                .uri(format!("/compute/runs/{run_id}"))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(retrieved.status(), StatusCode::OK);

    drop(store);
    pool.close().await;
    let reconnected_pool = PgPoolOptions::new()
        .max_connections(2)
        .connect(&url)
        .await
        .unwrap();
    let reconnected = PgAnalysisRunStore::new(reconnected_pool.clone());
    let persisted = reconnected.get(tenant_a, run_id).await.unwrap();
    assert_eq!(persisted.status, AnalysisRunStatus::Succeeded);
    assert!(
        (persisted.result.unwrap()["fixed_effects"][0]
            .as_f64()
            .unwrap()
            - 2.25)
            .abs()
            < 1e-9
    );
    assert!(reconnected.get(tenant_b, run_id).await.is_err());

    let mut tx = reconnected_pool.begin().await.unwrap();
    sqlx::query("SELECT set_config('app.current_tenant', $1, true)")
        .bind(tenant_b.to_string())
        .execute(&mut *tx)
        .await
        .unwrap();
    let visible: (i64,) = sqlx::query_as("SELECT count(*) FROM compute_analysis_runs WHERE id=$1")
        .bind(run_id)
        .fetch_one(&mut *tx)
        .await
        .unwrap();
    assert_eq!(visible.0, 0);
    tx.rollback().await.unwrap();

    let mut cleanup = reconnected_pool.begin().await.unwrap();
    sqlx::query("SELECT set_config('app.current_tenant', $1, true)")
        .bind(tenant_a.to_string())
        .execute(&mut *cleanup)
        .await
        .unwrap();
    sqlx::query("DELETE FROM compute_analysis_run_events WHERE tenant_id=$1 AND run_id=$2")
        .bind(tenant_a)
        .bind(run_id)
        .execute(&mut *cleanup)
        .await
        .unwrap();
    sqlx::query("DELETE FROM compute_analysis_runs WHERE tenant_id=$1 AND id=$2")
        .bind(tenant_a)
        .bind(run_id)
        .execute(&mut *cleanup)
        .await
        .unwrap();
    cleanup.commit().await.unwrap();
}

#[tokio::test]
#[ignore = "requires a dedicated disposable PostgreSQL database"]
async fn gblup_cv_run_survives_reconnect_and_rls_hides_other_tenants() {
    let url = std::env::var("AUM_TEST_DATABASE_URL")
        .expect("set AUM_TEST_DATABASE_URL to a dedicated disposable database");
    let pool = sqlx::postgres::PgPoolOptions::new()
        .max_connections(2)
        .connect(&url)
        .await
        .unwrap();
    let tenant_a = uuid::Uuid::now_v7();
    let tenant_b = uuid::Uuid::now_v7();
    let user = aum_gateway::AuthenticatedUser {
        subject: "integration-test-actor".into(),
        email: "integration-test@example.test".into(),
        issuer: "analysis-pg-test".into(),
        tenant_claim: tenant_a.to_string(),
        tenant_id: Some(tenant_a),
        permissions: vec![
            "compute:analysis:run".into(),
            "compute:analysis:read".into(),
        ],
        is_admin: false,
    };
    let store = aum_genx::PgAnalysisRunStore::new(pool.clone());
    store.migrate().await.unwrap();
    let app = aum_genx::analysis::routes(std::sync::Arc::new(aum_genx::PgAnalysisRunStore::new(
        pool.clone(),
    )))
    .layer(axum::middleware::from_fn_with_state(
        user,
        inject_test_identity,
    ));
    let body = r##"{"genotype_ids":["g0","g1","g2"],"grm":[[1.0,0.2,0.1],[0.2,1.0,0.3],[0.1,0.3,1.0]],"phenotype_genotype_ids":["g0","g0","g1","g1","g2"],"phenotype_values":[1.0,1.5,3.0,3.5,2.0],"fixed_effects":[[1.0],[1.0],[1.0],[1.0],[1.0]],"fixed_effect_labels":["intercept"],"folds":3,"repetitions":2,"seed":7}"##;
    let submitted = app
        .clone()
        .oneshot(
            axum::http::Request::builder()
                .method("POST")
                .uri("/compute/gblup-cv")
                .header("content-type", "application/json")
                .body(axum::body::Body::from(body))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(submitted.status(), axum::http::StatusCode::CREATED);
    let bytes = axum::body::to_bytes(submitted.into_body(), 1024 * 1024)
        .await
        .unwrap();
    let response: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
    let run_id = uuid::Uuid::parse_str(response["id"].as_str().unwrap()).unwrap();
    assert_eq!(response["status"], "succeeded");
    assert_eq!(response["method_id"], "bijmantra.genomics.gblup.cv1");
    assert!(
        response["result"]["aggregate"]["successful_folds"]
            .as_u64()
            .unwrap()
            > 0
    );
    let retrieved = app
        .oneshot(
            axum::http::Request::builder()
                .uri(format!("/compute/runs/{run_id}"))
                .body(axum::body::Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(retrieved.status(), axum::http::StatusCode::OK);
    drop(store);
    pool.close().await;
    let reconnected_pool = sqlx::postgres::PgPoolOptions::new()
        .max_connections(2)
        .connect(&url)
        .await
        .unwrap();
    let reconnected = aum_genx::PgAnalysisRunStore::new(reconnected_pool.clone());
    let persisted = reconnected.get(tenant_a, run_id).await.unwrap();
    assert_eq!(persisted.status, aum_genx::AnalysisRunStatus::Succeeded);
    assert!(reconnected.get(tenant_b, run_id).await.is_err());
    let mut cleanup = reconnected_pool.begin().await.unwrap();
    sqlx::query("SELECT set_config('app.current_tenant', $1, true)")
        .bind(tenant_a.to_string())
        .execute(&mut *cleanup)
        .await
        .unwrap();
    sqlx::query("DELETE FROM compute_analysis_run_events WHERE tenant_id=$1 AND run_id=$2")
        .bind(tenant_a)
        .bind(run_id)
        .execute(&mut *cleanup)
        .await
        .unwrap();
    sqlx::query("DELETE FROM compute_analysis_runs WHERE tenant_id=$1 AND id=$2")
        .bind(tenant_a)
        .bind(run_id)
        .execute(&mut *cleanup)
        .await
        .unwrap();
    cleanup.commit().await.unwrap();
}

#[tokio::test]
#[ignore = "requires a dedicated disposable PostgreSQL database"]
async fn gblup_lfo_run_survives_reconnect_and_rls_hides_other_tenants() {
    let url = std::env::var("AUM_TEST_DATABASE_URL")
        .expect("set AUM_TEST_DATABASE_URL to a dedicated disposable database");
    let pool = sqlx::postgres::PgPoolOptions::new()
        .max_connections(2)
        .connect(&url)
        .await
        .unwrap();
    let tenant_a = uuid::Uuid::now_v7();
    let tenant_b = uuid::Uuid::now_v7();
    let user = aum_gateway::AuthenticatedUser {
        subject: "integration-test-actor".into(),
        email: "integration-test@example.test".into(),
        issuer: "analysis-pg-test".into(),
        tenant_claim: tenant_a.to_string(),
        tenant_id: Some(tenant_a),
        permissions: vec![
            "compute:analysis:run".into(),
            "compute:analysis:read".into(),
        ],
        is_admin: false,
    };
    let store = aum_genx::PgAnalysisRunStore::new(pool.clone());
    store.migrate().await.unwrap();
    let app = aum_genx::analysis::routes(std::sync::Arc::new(aum_genx::PgAnalysisRunStore::new(
        pool.clone(),
    )))
    .layer(axum::middleware::from_fn_with_state(
        user,
        inject_test_identity,
    ));
    let body = r##"{"genotype_ids":["g0","g1","g2","g3"],"grm":[[1.0,0.2,0.1,0.05],[0.2,1.0,0.3,0.1],[0.1,0.3,1.0,0.2],[0.05,0.1,0.2,1.0]],"phenotype_genotype_ids":["g0","g0","g1","g1","g2","g2","g3"],"phenotype_values":[1.0,1.5,3.0,3.5,2.0,2.2,4.0],"fixed_effects":[[1.0],[1.0],[1.0],[1.0],[1.0],[1.0],[1.0]],"fixed_effect_labels":["intercept"],"genotype_family_ids":["FamA","FamA","FamB","FamB"],"min_family_size":1}"##;
    let submitted = app
        .clone()
        .oneshot(
            axum::http::Request::builder()
                .method("POST")
                .uri("/compute/gblup-lfo")
                .header("content-type", "application/json")
                .body(axum::body::Body::from(body))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(submitted.status(), axum::http::StatusCode::CREATED);
    let bytes = axum::body::to_bytes(submitted.into_body(), 1024 * 1024)
        .await
        .unwrap();
    let response: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
    let run_id = uuid::Uuid::parse_str(response["id"].as_str().unwrap()).unwrap();
    assert_eq!(response["status"], "succeeded");
    assert_eq!(response["method_id"], "bijmantra.genomics.gblup.lfo");
    assert!(response["result"]["successful_families"].as_u64().unwrap() > 0);
    let retrieved = app
        .oneshot(
            axum::http::Request::builder()
                .uri(format!("/compute/runs/{run_id}"))
                .body(axum::body::Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(retrieved.status(), axum::http::StatusCode::OK);
    drop(store);
    pool.close().await;
    let reconnected_pool = sqlx::postgres::PgPoolOptions::new()
        .max_connections(2)
        .connect(&url)
        .await
        .unwrap();
    let reconnected = aum_genx::PgAnalysisRunStore::new(reconnected_pool.clone());
    let persisted = reconnected.get(tenant_a, run_id).await.unwrap();
    assert_eq!(persisted.status, aum_genx::AnalysisRunStatus::Succeeded);
    assert!(reconnected.get(tenant_b, run_id).await.is_err());
    let mut cleanup = reconnected_pool.begin().await.unwrap();
    sqlx::query("SELECT set_config('app.current_tenant', $1, true)")
        .bind(tenant_a.to_string())
        .execute(&mut *cleanup)
        .await
        .unwrap();
    sqlx::query("DELETE FROM compute_analysis_run_events WHERE tenant_id=$1 AND run_id=$2")
        .bind(tenant_a)
        .bind(run_id)
        .execute(&mut *cleanup)
        .await
        .unwrap();
    sqlx::query("DELETE FROM compute_analysis_runs WHERE tenant_id=$1 AND id=$2")
        .bind(tenant_a)
        .bind(run_id)
        .execute(&mut *cleanup)
        .await
        .unwrap();
    cleanup.commit().await.unwrap();
}

#[tokio::test]
#[ignore = "requires a dedicated disposable PostgreSQL database"]
async fn gblup_forward_time_run_survives_reconnect_and_rls_hides_other_tenants() {
    let url = std::env::var("AUM_TEST_DATABASE_URL")
        .expect("set AUM_TEST_DATABASE_URL to a dedicated disposable database");
    let pool = sqlx::postgres::PgPoolOptions::new()
        .max_connections(2)
        .connect(&url)
        .await
        .unwrap();
    let tenant_a = uuid::Uuid::now_v7();
    let tenant_b = uuid::Uuid::now_v7();
    let user = aum_gateway::AuthenticatedUser {
        subject: "integration-test-actor".into(),
        email: "integration-test@example.test".into(),
        issuer: "analysis-pg-test".into(),
        tenant_claim: tenant_a.to_string(),
        tenant_id: Some(tenant_a),
        permissions: vec![
            "compute:analysis:run".into(),
            "compute:analysis:read".into(),
        ],
        is_admin: false,
    };
    let store = aum_genx::PgAnalysisRunStore::new(pool.clone());
    store.migrate().await.unwrap();
    let app = aum_genx::analysis::routes(std::sync::Arc::new(aum_genx::PgAnalysisRunStore::new(
        pool.clone(),
    )))
    .layer(axum::middleware::from_fn_with_state(
        user,
        inject_test_identity,
    ));
    let body = r##"{"genotype_ids":["g0","g1","g2","g3"],"grm":[[1.0,0.2,0.1,0.05],[0.2,1.0,0.3,0.1],[0.1,0.3,1.0,0.2],[0.05,0.1,0.2,1.0]],"phenotype_genotype_ids":["g0","g0","g1","g1","g0","g2","g1","g3"],"phenotype_values":[1.0,1.5,3.0,3.5,2.0,2.2,4.0,4.2],"fixed_effects":[[1.0],[1.0],[1.0],[1.0],[1.0],[1.0],[1.0],[1.0]],"fixed_effect_labels":["intercept"],"phenotype_cycle_ids":["C0","C0","C0","C0","C1","C1","C2","C2"],"phenotype_availability":[10,10,10,10,20,20,30,30],"cycles":[{"cycle_id":"C0","prediction_cutoff":15,"temporal_source":"test"},{"cycle_id":"C1","prediction_cutoff":25,"temporal_source":"test"},{"cycle_id":"C2","prediction_cutoff":35,"temporal_source":"test"}]}"##;
    let submitted = app
        .clone()
        .oneshot(
            axum::http::Request::builder()
                .method("POST")
                .uri("/compute/gblup-forward-time")
                .header("content-type", "application/json")
                .body(axum::body::Body::from(body))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(submitted.status(), axum::http::StatusCode::CREATED);
    let bytes = axum::body::to_bytes(submitted.into_body(), 1024 * 1024)
        .await
        .unwrap();
    let response: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
    let run_id = uuid::Uuid::parse_str(response["id"].as_str().unwrap()).unwrap();
    assert_eq!(response["status"], "succeeded");
    assert_eq!(
        response["method_id"],
        "bijmantra.genomics.gblup.forward_time"
    );
    assert!(response["result"]["successful_windows"].as_u64().unwrap() > 0);
    let retrieved = app
        .oneshot(
            axum::http::Request::builder()
                .uri(format!("/compute/runs/{run_id}"))
                .body(axum::body::Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(retrieved.status(), axum::http::StatusCode::OK);
    drop(store);
    pool.close().await;
    let reconnected_pool = sqlx::postgres::PgPoolOptions::new()
        .max_connections(2)
        .connect(&url)
        .await
        .unwrap();
    let reconnected = aum_genx::PgAnalysisRunStore::new(reconnected_pool.clone());
    let persisted = reconnected.get(tenant_a, run_id).await.unwrap();
    assert_eq!(persisted.status, aum_genx::AnalysisRunStatus::Succeeded);
    assert!(reconnected.get(tenant_b, run_id).await.is_err());
    let mut cleanup = reconnected_pool.begin().await.unwrap();
    sqlx::query("SELECT set_config('app.current_tenant', $1, true)")
        .bind(tenant_a.to_string())
        .execute(&mut *cleanup)
        .await
        .unwrap();
    sqlx::query("DELETE FROM compute_analysis_run_events WHERE tenant_id=$1 AND run_id=$2")
        .bind(tenant_a)
        .bind(run_id)
        .execute(&mut *cleanup)
        .await
        .unwrap();
    sqlx::query("DELETE FROM compute_analysis_runs WHERE tenant_id=$1 AND id=$2")
        .bind(tenant_a)
        .bind(run_id)
        .execute(&mut *cleanup)
        .await
        .unwrap();
    cleanup.commit().await.unwrap();
}

#[tokio::test]
#[ignore = "requires a dedicated disposable PostgreSQL database"]
async fn gblup_multi_environment_run_survives_reconnect_and_rls_hides_other_tenants() {
    let url = std::env::var("AUM_TEST_DATABASE_URL")
        .expect("set AUM_TEST_DATABASE_URL to a dedicated disposable database");
    let pool = PgPoolOptions::new()
        .max_connections(2)
        .connect(&url)
        .await
        .unwrap();
    let store = PgAnalysisRunStore::new(pool.clone());
    store.migrate().await.unwrap();
    let tenant_a = Uuid::now_v7();
    let tenant_b = Uuid::now_v7();
    let user = aum_gateway::AuthenticatedUser {
        subject: "integration-test-actor".into(),
        email: "integration-test@example.test".into(),
        issuer: "analysis-pg-test".into(),
        tenant_claim: tenant_a.to_string(),
        tenant_id: Some(tenant_a),
        permissions: vec![
            "compute:analysis:run".into(),
            "compute:analysis:read".into(),
        ],
        is_admin: false,
    };
    let app =
        aum_genx::analysis::routes(std::sync::Arc::new(PgAnalysisRunStore::new(pool.clone())))
            .layer(middleware::from_fn_with_state(user, inject_test_identity));
    let body = r#"{"genotype_ids":["g0","g1"],"environment_ids":["E0","E1"],"grm":[[1.0,0.3],[0.3,1.0]],"phenotype_genotype_ids":["g0","g1","g0","g1"],"phenotype_environment_ids":["E0","E0","E1","E1"],"phenotype_values":[1.0,3.0,2.0,4.0],"fixed_effects":[[1.0,0.0],[1.0,0.0],[1.0,1.0],[1.0,1.0]],"fixed_effect_labels":["intercept","env1"]}"#;
    let submitted = app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/compute/gblup-multi-environment")
                .header("content-type", "application/json")
                .body(Body::from(body))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(submitted.status(), StatusCode::CREATED);
    let bytes = to_bytes(submitted.into_body(), 1024 * 1024).await.unwrap();
    let response: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
    let run_id = Uuid::parse_str(response["id"].as_str().unwrap()).unwrap();
    assert_eq!(response["status"], "succeeded");
    assert_eq!(
        response["method_id"],
        "bijmantra.genomics.gblup.multi_environment"
    );
    assert!(response["result"]["residual_variance"].as_f64().unwrap() > 0.0);

    drop(store);
    pool.close().await;
    let reconnected_pool = PgPoolOptions::new()
        .max_connections(2)
        .connect(&url)
        .await
        .unwrap();
    let reconnected = PgAnalysisRunStore::new(reconnected_pool.clone());
    let persisted = reconnected.get(tenant_a, run_id).await.unwrap();
    assert_eq!(persisted.status, AnalysisRunStatus::Succeeded);
    assert!(
        persisted.result.unwrap()["genomic_variance"]
            .as_f64()
            .unwrap()
            >= 0.0
    );
    assert!(reconnected.get(tenant_b, run_id).await.is_err());
    reconnected_pool.close().await;
}
