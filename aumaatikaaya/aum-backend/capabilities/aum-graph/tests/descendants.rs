use aum_contracts::GraphStore;
use aum_graph::Neo4jGraphStore;
use neo4rs::{ConfigBuilder, Graph};
use sqlx::postgres::PgPoolOptions;
use std::env;
use uuid::Uuid;

#[tokio::test]
async fn descendants_smoke() {
    let url = match env::var("DATABASE_URL") {
        Ok(v) if !v.trim().is_empty() => v,
        _ => {
            eprintln!("skip");
            return;
        }
    };
    let (uri, user, password) = match (
        env::var("NEO4J_URI"),
        env::var("NEO4J_USER"),
        env::var("NEO4J_PASSWORD"),
    ) {
        (Ok(u), _, Ok(p)) if !u.trim().is_empty() && !p.trim().is_empty() => (
            u,
            env::var("NEO4J_USER").unwrap_or_else(|_| "neo4j".into()),
            p,
        ),
        _ => {
            eprintln!("skip");
            return;
        }
    };
    let pool = PgPoolOptions::new()
        .max_connections(2)
        .connect(&url)
        .await
        .unwrap();
    let config = ConfigBuilder::default()
        .uri(&uri)
        .user(&user)
        .password(&password)
        .build()
        .unwrap();
    let graph = Graph::connect(config).unwrap();
    let store = Neo4jGraphStore::new(graph, pool);
    let tenant = Uuid::now_v7();
    let id = Uuid::now_v7();
    // Should not panic; may be empty.
    let _ = store.descendants(tenant, id, 3).await.unwrap();
}
