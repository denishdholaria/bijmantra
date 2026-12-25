use aum_contracts::{GraphStore, PedigreeStore};
use aum_graph::Neo4jGraphStore;
use neo4rs::{ConfigBuilder, Graph};
use sqlx::postgres::PgPoolOptions;
use std::env;
use uuid::Uuid;

async fn setup_pool() -> Option<sqlx::PgPool> {
    let url = env::var("DATABASE_URL").ok()?;
    if url.trim().is_empty() {
        return None;
    }
    let pool = PgPoolOptions::new()
        .max_connections(5)
        .connect(&url)
        .await
        .ok()?;
    sqlx::raw_sql(
        r#"
        CREATE TABLE IF NOT EXISTS accessions (
            id UUID PRIMARY KEY,
            tenant_id UUID NOT NULL,
            number TEXT NOT NULL,
            name TEXT,
            UNIQUE (tenant_id, number)
        );
        ALTER TABLE accessions ENABLE ROW LEVEL SECURITY;
        ALTER TABLE accessions FORCE ROW LEVEL SECURITY;
        DO $$ BEGIN
          IF NOT EXISTS (SELECT 1 FROM pg_policies WHERE tablename='accessions' AND policyname='tenant_isolation') THEN
            CREATE POLICY tenant_isolation ON accessions
              USING (tenant_id = NULLIF(current_setting('app.current_tenant', true), ''::text)::uuid);
          END IF;
        END $$;
        CREATE TABLE IF NOT EXISTS pedigree (
            id UUID PRIMARY KEY,
            tenant_id UUID NOT NULL,
            germplasm_id UUID NOT NULL,
            parent1_id UUID,
            parent2_id UUID
        );
        "#,
    )
    .execute(&pool)
    .await
    .ok()?;
    Some(pool)
}

fn neo4j_env() -> Option<(String, String, String)> {
    let uri = env::var("NEO4J_URI")
        .ok()
        .filter(|s| !s.trim().is_empty())?;
    let user = env::var("NEO4J_USER").unwrap_or_else(|_| "neo4j".to_string());
    let password = env::var("NEO4J_PASSWORD")
        .ok()
        .filter(|s| !s.trim().is_empty())?;
    Some((uri, user, password))
}

#[tokio::test]
async fn ancestry_projection_and_isolation() {
    let Some(pool) = setup_pool().await else {
        eprintln!("Skipping: DATABASE_URL not set");
        return;
    };
    let Some((uri, user, password)) = neo4j_env() else {
        eprintln!("Skipping: NEO4J_* not set");
        return;
    };

    let tenant_a = Uuid::now_v7();
    let tenant_b = Uuid::now_v7();
    let root = Uuid::now_v7();
    let parent = Uuid::now_v7();
    let child = Uuid::now_v7();
    let other = Uuid::now_v7();

    for (tid, ids) in [
        (tenant_a, vec![root, parent, child]),
        (tenant_b, vec![other]),
    ] {
        let mut tx = pool.begin().await.unwrap();
        sqlx::query("SELECT set_config('app.current_tenant', $1, true)")
            .bind(tid.to_string())
            .execute(&mut *tx)
            .await
            .unwrap();
        for id in ids {
            sqlx::query("INSERT INTO accessions (id, tenant_id, number, name) VALUES ($1, $2, $3, $4) ON CONFLICT (id) DO NOTHING")
                .bind(id)
                .bind(tid)
                .bind(format!("ACC-{}", id))
                .bind("test")
                .execute(&mut *tx)
                .await
                .unwrap();
        }
        tx.commit().await.unwrap();
    }

    let pedigree_store = aum_germplasm::PgPedigreeStore::new(pool.clone());
    pedigree_store.migrate().await.unwrap();
    pedigree_store
        .register(
            tenant_a,
            aum_contracts::RegisterPedigree {
                germplasm_id: parent,
                parent1_id: Some(root),
                parent2_id: None,
            },
        )
        .await
        .unwrap();
    pedigree_store
        .register(
            tenant_a,
            aum_contracts::RegisterPedigree {
                germplasm_id: child,
                parent1_id: Some(parent),
                parent2_id: None,
            },
        )
        .await
        .unwrap();

    let config = ConfigBuilder::default()
        .uri(&uri)
        .user(&user)
        .password(&password)
        .build()
        .unwrap();
    let graph = Graph::connect(config).unwrap();
    let store = Neo4jGraphStore::new(graph.clone(), pool.clone());

    // Project twice.
    store.project_pedigree(tenant_a).await.unwrap();
    store.project_pedigree(tenant_a).await.unwrap();

    // Idempotency: count nodes for tenant A.
    let mut result = graph
        .execute(
            neo4rs::query("MATCH (a:Accession {tenant_id: $t}) RETURN count(a) AS c")
                .param("t", tenant_a.to_string()),
        )
        .await
        .unwrap();
    let row = result.next().await.unwrap().unwrap();
    let count: i64 = row.get("c").unwrap();
    assert_eq!(count, 3);

    // Ancestry for child.
    let ancestors = store.ancestry(tenant_a, child, 3).await.unwrap();
    let by_id: std::collections::HashMap<Uuid, u8> =
        ancestors.iter().map(|a| (a.id, a.depth)).collect();
    assert_eq!(by_id.get(&parent), Some(&1));
    assert_eq!(by_id.get(&root), Some(&2));

    // Tenant isolation.
    let b_ancestors = store.ancestry(tenant_b, other, 3).await.unwrap();
    assert!(b_ancestors.is_empty());
    let cross = store.ancestry(tenant_b, child, 3).await.unwrap();
    assert!(cross.is_empty());
}

#[tokio::test]
async fn projection_reconciles_changes() {
    let Some(pool) = setup_pool().await else {
        return;
    };
    let Some((uri, user, password)) = neo4j_env() else {
        return;
    };

    let tenant = Uuid::now_v7();
    let a = Uuid::now_v7();
    let b = Uuid::now_v7();
    let child = Uuid::now_v7();
    let missing_parent = Uuid::now_v7();

    // Seed accessions.
    {
        let mut tx = pool.begin().await.unwrap();
        sqlx::query("SELECT set_config('app.current_tenant', $1, true)")
            .bind(tenant.to_string())
            .execute(&mut *tx)
            .await
            .unwrap();
        for id in [a, b, child] {
            sqlx::query("INSERT INTO accessions (id, tenant_id, number, name) VALUES ($1,$2,$3,$4) ON CONFLICT (id) DO NOTHING")
                .bind(id).bind(tenant).bind(format!("ACC-{}", id)).bind("test").execute(&mut *tx).await.unwrap();
        }
        tx.commit().await.unwrap();
    }

    let pedigree_store = aum_germplasm::PgPedigreeStore::new(pool.clone());
    pedigree_store.migrate().await.unwrap();

    // Initial: child -> a
    let p1 = pedigree_store
        .register(
            tenant,
            aum_contracts::RegisterPedigree {
                germplasm_id: child,
                parent1_id: Some(a),
                parent2_id: None,
            },
        )
        .await
        .unwrap();

    let config = ConfigBuilder::default()
        .uri(&uri)
        .user(&user)
        .password(&password)
        .build()
        .unwrap();
    let graph = Graph::connect(config).unwrap();
    let store = Neo4jGraphStore::new(graph.clone(), pool.clone());

    store.project_pedigree(tenant).await.unwrap();
    let mut result = graph.execute(neo4rs::query("MATCH (:Accession {tenant_id: $t, id: $c})-[:PARENT]->(p:Accession {tenant_id: $t}) RETURN p.id AS id").param("t", tenant.to_string()).param("c", child.to_string())).await.unwrap();
    let row = result.next().await.unwrap().unwrap();
    let pid: String = row.get("id").unwrap();
    assert_eq!(pid, a.to_string());

    // Change parent from a to b.
    sqlx::query("UPDATE pedigree SET parent1_id = $1 WHERE id = $2")
        .bind(b)
        .bind(p1.id)
        .execute(&pool)
        .await
        .unwrap();
    store.project_pedigree(tenant).await.unwrap();
    let mut result = graph.execute(neo4rs::query("MATCH (:Accession {tenant_id: $t, id: $c})-[:PARENT]->(p:Accession {tenant_id: $t}) RETURN p.id AS id").param("t", tenant.to_string()).param("c", child.to_string())).await.unwrap();
    let row = result.next().await.unwrap().unwrap();
    let pid: String = row.get("id").unwrap();
    assert_eq!(pid, b.to_string());
    // Old edge gone.
    let mut result = graph.execute(neo4rs::query("MATCH (:Accession {tenant_id: $t, id: $c})-[:PARENT]->(:Accession {tenant_id: $t, id: $a}) RETURN count(*) AS c").param("t", tenant.to_string()).param("c", child.to_string()).param("a", a.to_string())).await.unwrap();
    let row = result.next().await.unwrap().unwrap();
    let c: i64 = row.get("c").unwrap();
    assert_eq!(c, 0);

    // Delete pedigree record -> edge removed.
    sqlx::query("DELETE FROM pedigree WHERE id = $1")
        .bind(p1.id)
        .execute(&pool)
        .await
        .unwrap();
    store.project_pedigree(tenant).await.unwrap();
    let mut result = graph
        .execute(
            neo4rs::query(
                "MATCH (:Accession {tenant_id: $t, id: $c})-[:PARENT]->() RETURN count(*) AS c",
            )
            .param("t", tenant.to_string())
            .param("c", child.to_string()),
        )
        .await
        .unwrap();
    let row = result.next().await.unwrap().unwrap();
    let c: i64 = row.get("c").unwrap();
    assert_eq!(c, 0);

    // Missing parent: pedigree references missing_parent (not in accessions) -> no edge, no crash.
    let p2_id = Uuid::now_v7();
    {
        let mut tx = pool.begin().await.unwrap();
        sqlx::query("SELECT set_config('app.current_tenant', $1, true)")
            .bind(tenant.to_string())
            .execute(&mut *tx)
            .await
            .unwrap();
        sqlx::query("INSERT INTO pedigree (id, tenant_id, germplasm_id, parent1_id, parent2_id) VALUES ($1,$2,$3,$4,$5)")
            .bind(p2_id)
            .bind(tenant)
            .bind(child)
            .bind(missing_parent)
            .bind(Option::<Uuid>::None)
            .execute(&mut *tx)
            .await
            .unwrap();
        tx.commit().await.unwrap();
    }
    let p2 = aum_contracts::Pedigree {
        id: p2_id,
        tenant_id: tenant,
        germplasm_id: child,
        parent1_id: Some(missing_parent),
        parent2_id: None,
    };
    store.project_pedigree(tenant).await.unwrap();
    let mut result = graph.execute(neo4rs::query("MATCH (:Accession {tenant_id: $t, id: $c})-[:PARENT]->(:Accession {id: $m}) RETURN count(*) AS c").param("t", tenant.to_string()).param("c", child.to_string()).param("m", missing_parent.to_string())).await.unwrap();
    let row = result.next().await.unwrap().unwrap();
    let c: i64 = row.get("c").unwrap();
    assert_eq!(c, 0);
    // cleanup
    sqlx::query("DELETE FROM pedigree WHERE id = $1")
        .bind(p2.id)
        .execute(&pool)
        .await
        .unwrap();

    // Cycle: a->b, b->a (both in accessions). Projection should not hang; ancestry finite.
    let pa = pedigree_store
        .register(
            tenant,
            aum_contracts::RegisterPedigree {
                germplasm_id: a,
                parent1_id: Some(b),
                parent2_id: None,
            },
        )
        .await
        .unwrap();
    let pb = pedigree_store
        .register(
            tenant,
            aum_contracts::RegisterPedigree {
                germplasm_id: b,
                parent1_id: Some(a),
                parent2_id: None,
            },
        )
        .await
        .unwrap();
    store.project_pedigree(tenant).await.unwrap();
    let ancestors = store.ancestry(tenant, a, 3).await.unwrap();
    // finite result (no panic/timeout)
    assert!(ancestors.len() <= 2);
    // cleanup
    sqlx::query("DELETE FROM pedigree WHERE id = ANY($1)")
        .bind(vec![pa.id, pb.id])
        .execute(&pool)
        .await
        .unwrap();
    store.project_pedigree(tenant).await.unwrap();
}
