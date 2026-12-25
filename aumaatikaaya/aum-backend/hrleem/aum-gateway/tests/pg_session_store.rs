use aum_gateway::{PgSessionStore, SessionStore};

#[tokio::test]
#[ignore = "requires DATABASE_URL"]
async fn pg_session_store_persists_and_switches() {
    let url = std::env::var("DATABASE_URL").expect("DATABASE_URL");
    let pool = sqlx::postgres::PgPoolOptions::new()
        .max_connections(2)
        .connect(&url)
        .await
        .expect("connect");
    let store = PgSessionStore::new(pool);
    store.migrate().await.expect("migrate");

    let user = "phase5-user";
    let first = store.create_session(user).await;
    let second = store.create_session(user).await;

    let sessions = store.list_sessions(user).await;
    assert_eq!(sessions.len(), 2);

    let switched = store.switch_session(user, second.id).await.unwrap();
    assert_eq!(switched.id, second.id);

    // Re-read from a fresh store instance sharing the same DB.
    let pool2 = sqlx::postgres::PgPoolOptions::new()
        .max_connections(2)
        .connect(&url)
        .await
        .expect("connect");
    let store2 = PgSessionStore::new(pool2);
    let sessions2 = store2.list_sessions(user).await;
    assert!(sessions2.iter().any(|session| session.id == first.id));
    assert!(sessions2.iter().any(|session| session.id == second.id));
}
