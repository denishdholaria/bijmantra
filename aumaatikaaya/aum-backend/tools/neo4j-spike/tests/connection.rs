use neo4rs::{ConfigBuilder, Graph};
use std::env;

#[tokio::test]
async fn neo4j_return_one() {
    let uri = match env::var("NEO4J_URI") {
        Ok(v) if !v.trim().is_empty() => v,
        _ => {
            eprintln!("NEO4J_URI not set; skipping Neo4j feasibility test");
            return;
        }
    };
    let user = env::var("NEO4J_USER").unwrap_or_else(|_| "neo4j".to_string());
    let password = match env::var("NEO4J_PASSWORD") {
        Ok(v) if !v.trim().is_empty() => v,
        _ => {
            eprintln!("NEO4J_PASSWORD not set; skipping Neo4j feasibility test");
            return;
        }
    };

    let config = ConfigBuilder::default()
        .uri(&uri)
        .user(&user)
        .password(&password)
        .build()
        .expect("invalid Neo4j config");
    let graph = Graph::connect(config).expect("Neo4j connection failed");

    let mut result = graph
        .execute(neo4rs::query("RETURN 1 AS n"))
        .await
        .expect("Neo4j query execution failed");
    let row = result
        .next()
        .await
        .expect("row fetch failed")
        .expect("no row returned");
    let value: i64 = row.get("n").expect("column n missing");
    assert_eq!(value, 1);
}
