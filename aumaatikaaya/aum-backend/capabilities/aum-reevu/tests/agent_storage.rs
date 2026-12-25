//! Exercise the real REEVU router. The ignored test owns a fresh disposable
//! PostgreSQL database and requires a role without superuser or BYPASSRLS.
use aum_gateway::AuthenticatedUser;
use aum_reevu::{
    AppState, PgCaseFileStore, PgConversationStore, PgFeedbackStore, PgMessageStore,
    PgRunEventStore, PgTodoStore, pg, routes, tools::ToolRegistry,
};
use axum::{Router, body::Body, http::Request};
use http_body_util::BodyExt;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use sqlx::{PgPool, Postgres, Transaction, postgres::PgPoolOptions};
use std::sync::Arc;
use tower::ServiceExt;
use uuid::Uuid;

fn app(pool: Option<PgPool>) -> Router {
    routes(AppState::new(Arc::new(ToolRegistry::new()), pool))
}

fn owner() -> AuthenticatedUser {
    AuthenticatedUser {
        issuer: "test-issuer".into(),
        subject: "actor".into(),
        email: "shared@example.test".into(),
        tenant_id: Some(Uuid::from_u128(1)),
        tenant_claim: "untrusted".into(),
        permissions: vec![],
        is_admin: false,
    }
}

fn others() -> [AuthenticatedUser; 3] {
    [
        AuthenticatedUser {
            tenant_id: Some(Uuid::from_u128(2)),
            ..owner()
        },
        AuthenticatedUser {
            subject: "other".into(),
            ..owner()
        },
        AuthenticatedUser {
            issuer: "other".into(),
            ..owner()
        },
    ]
}

struct Client<'a> {
    app: &'a Router,
    user: Option<AuthenticatedUser>,
}

impl<'a> Client<'a> {
    fn new(app: &'a Router, user: AuthenticatedUser) -> Self {
        Self {
            app,
            user: Some(user),
        }
    }

    async fn request(&self, method: &str, path: &str, body: Value, status: u16) -> Value {
        let mut req = Request::builder()
            .method(method)
            .uri(format!("/reevu/{path}"))
            .header("content-type", "application/json")
            .body(if body.is_null() {
                Body::empty()
            } else {
                Body::from(body.to_string())
            })
            .unwrap();
        if let Some(user) = &self.user {
            req.extensions_mut().insert(user.clone());
        }
        let response = self.app.clone().oneshot(req).await.unwrap();
        let actual = response.status();
        let bytes = response.into_body().collect().await.unwrap().to_bytes();
        assert_eq!(actual, status, "{method} {path}: {bytes:?}");
        if bytes.is_empty() {
            Value::Null
        } else {
            serde_json::from_slice(&bytes).unwrap()
        }
    }

    async fn get(&self, path: &str) -> Value {
        self.request("GET", path, Value::Null, 200).await
    }

    async fn post(&self, path: &str, input: Value) -> Value {
        self.request("POST", path, input, 200).await
    }

    async fn tool(&self, name: &str, args: Value, status: u16) -> Value {
        self.request(
            "POST",
            "tools/call",
            json!({"name":name, "input":args.to_string()}),
            status,
        )
        .await
    }
}

async fn check_private_routes(app: &Router) {
    Client { app, user: None }
        .request("GET", "conversations", Value::Null, 401)
        .await;
    for invalid in [
        AuthenticatedUser {
            tenant_id: None,
            ..owner()
        },
        AuthenticatedUser {
            tenant_id: Some(Uuid::nil()),
            ..owner()
        },
        AuthenticatedUser {
            subject: " ".into(),
            ..owner()
        },
    ] {
        Client::new(app, invalid)
            .request("GET", "conversations", Value::Null, 403)
            .await;
    }
    let me = Client::new(app, owner());
    assert_eq!(me.get("conversations").await, json!([]));
    let conversation = me.post("conversations", json!({"title":"private"})).await;
    let id = conversation["id"].as_str().unwrap();
    let path = format!("conversations/{id}");
    let messages = format!("{path}/messages");
    let message_input = json!({"conversation_id":id, "role":"user", "content":"private message"});
    let message = me.post(&messages, message_input.clone()).await;
    assert_eq!(
        me.post(&format!("{path}/read"), Value::Null).await["last_read_message_id"],
        message["id"]
    );
    let case_input = json!({"title":"private case", "conversation_id":id});
    let case = me.post("cases", case_input.clone()).await;
    let case_id = case["id"].as_str().unwrap();
    let event_input = json!({"case_id":case_id, "event_type":"review", "payload":"private data"});
    let event = me.post("run-events", event_input.clone()).await;
    let todo = me.post("todos", json!({"title":"private task"})).await;
    let start = format!("todos/{}/start", todo["id"].as_str().unwrap());
    let feedback = me
        .post("feedback", json!({"message":"private", "rating":4}))
        .await;
    let replay = format!("run-events/replay?case_id={case_id}");

    for user in others() {
        let other = Client::new(app, user);
        for list in [
            "conversations",
            "cases",
            "run-events",
            &replay,
            "todos",
            "feedback",
        ] {
            assert_eq!(other.get(list).await, json!([]), "{list}");
        }
        assert_eq!(other.get("feedback/summary").await["count"], 0);
        assert_eq!(other.get("events").await["events"], json!([]));
        for forbidden in [
            &path,
            &messages,
            &format!("{messages}?limit=1"),
            &format!("{path}/read-state"),
            &format!("cases/{case_id}"),
        ] {
            other.request("GET", forbidden, Value::Null, 404).await;
        }
        other
            .request("PUT", &path, json!({"title":"overwrite"}), 404)
            .await;
        other
            .request("POST", &messages, message_input.clone(), 404)
            .await;
        for action in ["read", "unread"] {
            other
                .request("POST", &format!("{path}/{action}"), Value::Null, 404)
                .await;
        }
        other
            .request("POST", "cases", case_input.clone(), 404)
            .await;
        other
            .request("POST", "run-events", event_input.clone(), 404)
            .await;
        assert_eq!(other.post(&start, Value::Null).await, false);

        // A valid path under the caller's own account cannot authorize the
        // foreign conversation_id supplied in the message body.
        let own = other
            .post("conversations", json!({"title":"separate"}))
            .await;
        let own_messages = format!("conversations/{}/messages", own["id"].as_str().unwrap());
        other
            .request("POST", &own_messages, message_input.clone(), 400)
            .await;
        assert_eq!(other.get(&own_messages).await, json!([]));
    }

    assert_eq!(me.get(&path).await, conversation);
    assert_eq!(me.get("conversations").await, json!([conversation]));
    assert_eq!(me.get(&messages).await, json!([message]));
    assert_eq!(
        me.get(&format!("{path}/read-state")).await["unread_count"],
        0
    );
    assert_eq!(me.get(&format!("cases/{case_id}")).await, case);
    assert_eq!(me.get(&replay).await, json!([event]));
    assert_eq!(me.get("feedback").await, json!([feedback]));
    assert_eq!(me.get("todos").await, json!([todo]));
    assert_eq!(me.post(&start, Value::Null).await, true);
}

const SECRET: &str = "private argument and report body";

async fn check_tool_routes(app: &Router) -> Value {
    let me = Client::new(app, owner());
    let reply = me
        .tool("generate_report", json!({"text":SECRET}), 200)
        .await;
    let result: Value = serde_json::from_str(reply.as_str().unwrap()).unwrap();
    assert!(result["artifact"]["data_base64"].is_string());
    let bad = me
        .tool("calculate_statistics", json!({"values":[SECRET]}), 400)
        .await;
    assert_eq!(bad["error"]["code"], "invalid_tool_input");
    let denied = me.tool(SECRET, json!({"text":SECRET}), 403).await;
    assert_eq!(denied["error"]["code"], "tool_not_allowed");
    result
}

#[tokio::test]
async fn memory_routes_isolate_tenants_subjects_and_issuers() {
    let app = app(None);
    check_private_routes(&app).await;
    check_tool_routes(&app).await;
}

async fn connect(url: &str) -> PgPool {
    // All actors use the very same connection. Session-scoped identities would leak.
    PgPoolOptions::new()
        .max_connections(1)
        .connect(url)
        .await
        .unwrap()
}

async fn migrate(pool: &PgPool) {
    let safe: bool = sqlx::query_scalar(
        "SELECT NOT rolsuper AND NOT rolbypassrls AND NOT EXISTS (
         SELECT 1 FROM pg_tables WHERE schemaname = ANY(current_schemas(false))
         ) FROM pg_roles WHERE rolname = current_user",
    )
    .fetch_one(pool)
    .await
    .unwrap();
    assert!(
        safe,
        "AUM_TEST_DATABASE_URL must be an empty disposable database with a restricted role"
    );

    for first in [true, false] {
        PgConversationStore::new(pool.clone())
            .migrate()
            .await
            .unwrap();
        PgMessageStore::new(pool.clone()).migrate().await.unwrap();
        PgCaseFileStore::new(pool.clone()).migrate().await.unwrap();
        PgRunEventStore::new(pool.clone()).migrate().await.unwrap();
        PgTodoStore::new(pool.clone()).migrate().await.unwrap();
        PgFeedbackStore::new(pool.clone()).migrate().await.unwrap();
        if first {
            sqlx::raw_sql(
                "INSERT INTO conversations VALUES ('00000000-0000-0000-0000-000000000001','legacy');
                 INSERT INTO messages VALUES (gen_random_uuid(),'00000000-0000-0000-0000-000000000001','user','legacy');
                 INSERT INTO conversation_read_state VALUES ('00000000-0000-0000-0000-000000000001',NULL);
                 INSERT INTO case_files VALUES (gen_random_uuid(),'legacy',NULL);
                 INSERT INTO run_events VALUES (gen_random_uuid(),NULL,'legacy',NULL);
                 INSERT INTO todos VALUES (gen_random_uuid(),'legacy','Pending',false);
                 INSERT INTO reevu_feedback VALUES (gen_random_uuid(),'legacy',2,NULL);"
            ).execute(pool).await.unwrap();
        }
        pg::migrate_private_storage(pool).await.unwrap();
    }
    let protected: bool = sqlx::query_scalar(
        "SELECT bool_and(row_security_active(t::regclass)) FROM unnest(ARRAY[
        'conversations','messages','conversation_read_state','case_files','run_events',
        'todos','reevu_feedback','reevu_tool_receipts']) AS t",
    )
    .fetch_one(pool)
    .await
    .unwrap();
    assert!(protected);
}

async fn scoped(pool: &PgPool, user: &AuthenticatedUser) -> Transaction<'static, Postgres> {
    let mut tx = pool.begin().await.unwrap();
    sqlx::query(
        "SELECT set_config('app.current_tenant',$1,true),set_config('app.reevu_actor',$2,true)",
    )
    .bind(user.tenant_id.unwrap().to_string())
    .bind(json!([user.issuer, user.subject]).to_string())
    .execute(&mut *tx)
    .await
    .unwrap();
    tx
}

async fn check_unscoped(pool: &PgPool) {
    let clean: bool = sqlx::query_scalar(
        "SELECT nullif(current_setting('app.reevu_actor',true),'') IS NULL
           AND nullif(current_setting('app.current_tenant',true),'') IS NULL
           AND NOT EXISTS (SELECT FROM conversations)
           AND NOT EXISTS (SELECT FROM reevu_tool_receipts)",
    )
    .fetch_one(pool)
    .await
    .unwrap();
    assert!(
        clean,
        "pooled session retained a REEVU identity or saw private rows"
    );
}

fn digest(value: Value) -> String {
    Sha256::digest(value.to_string().as_bytes())
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

async fn check_receipts(pool: &PgPool, result: &Value) {
    for user in others() {
        let mut tx = scoped(pool, &user).await;
        let n: i64 = sqlx::query_scalar("SELECT count(*) FROM reevu_tool_receipts")
            .fetch_one(&mut *tx)
            .await
            .unwrap();
        assert_eq!(n, 0);
        tx.commit().await.unwrap();
    }
    let mut tx = scoped(pool, &owner()).await;
    let receipts: Vec<Value> =
        sqlx::query_scalar("SELECT to_jsonb(t) FROM reevu_tool_receipts t ORDER BY outcome")
            .fetch_all(&mut *tx)
            .await
            .unwrap();
    assert_eq!(receipts.len(), 3);
    for (row, (outcome, name, args)) in receipts.iter().zip([
        ("denied", "unavailable", json!({"text":SECRET})),
        ("failed", "calculate_statistics", json!({"values":[SECRET]})),
        ("ok", "generate_report", json!({"text":SECRET})),
    ]) {
        assert_eq!(row["step"], 1);
        assert_eq!(row["outcome"], outcome);
        assert_eq!(row["tool"], name);
        assert_eq!(row["source_ids"], json!([]));
        assert_eq!(row["arguments_sha256"], digest(args));
        assert!(!row.to_string().contains(SECRET));
        assert!(
            !row.to_string()
                .contains(result["artifact"]["data_base64"].as_str().unwrap())
        );
        if outcome == "ok" {
            assert_eq!(row["request_id"], result["request_id"]);
            assert_eq!(row["result_sha256"], result["result_sha256"]);
            assert_eq!(
                row["result_sha256"],
                digest(json!({"output":result["output"],"artifact":result["artifact"]}))
            );
        } else {
            assert!(row["result_sha256"].is_null());
        }
    }
    for statement in [
        "UPDATE reevu_tool_receipts SET tool = 'rewrite'",
        "DELETE FROM reevu_tool_receipts",
    ] {
        let changed = sqlx::query(statement).execute(&mut *tx).await.unwrap();
        assert_eq!(changed.rows_affected(), 0, "receipts must be append-only");
    }
    tx.commit().await.unwrap();
}

#[tokio::test]
#[ignore = "migrates an empty disposable AUM_TEST_DATABASE_URL using a restricted role"]
async fn postgres_private_routes_and_durable_receipts() {
    let url = std::env::var("AUM_TEST_DATABASE_URL").unwrap();
    let pool = connect(&url).await;
    migrate(&pool).await;
    let router = app(Some(pool.clone()));
    let legacy = format!("conversations/{}", Uuid::from_u128(1));
    Client::new(&router, owner())
        .request("GET", &legacy, Value::Null, 404)
        .await;
    check_private_routes(&router).await;
    check_unscoped(&pool).await;
    let result = check_tool_routes(&router).await;
    check_unscoped(&pool).await;
    pool.close().await;

    let pool = connect(&url).await;
    let router = app(Some(pool.clone()));
    let me = Client::new(&router, owner());
    assert_eq!(me.get("conversations").await[0]["title"], "private");
    check_receipts(&pool, &result).await;
    check_unscoped(&pool).await;

    // Fail only new receipt inserts, after successful execution of the same tool.
    sqlx::query("ALTER TABLE reevu_tool_receipts ADD CONSTRAINT reject_new CHECK(false) NOT VALID")
        .execute(&pool)
        .await
        .unwrap();
    let error = me
        .tool("generate_report", json!({"text":SECRET}), 503)
        .await;
    assert_eq!(error["error"]["code"], "receipt_failed");
    assert!(!error.to_string().contains(SECRET));
    assert!(
        !error
            .to_string()
            .contains(result["artifact"]["data_base64"].as_str().unwrap())
    );
    assert!(error.get("artifact").is_none() && error.get("output").is_none());
    check_unscoped(&pool).await;
    check_receipts(&pool, &result).await;
    pool.close().await;
}
