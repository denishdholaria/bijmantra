//! Graph capability: pedigree projection to Neo4j and ancestry queries.
//!
//! Owner: BijMantra contributors.

#![warn(missing_docs)]

use async_trait::async_trait;
use aum_contracts::{ContractError, GraphAncestor, GraphStore, Result};
use neo4rs::Graph;
use sqlx::PgPool;
use std::collections::HashSet;
use uuid::Uuid;

/// Neo4j-backed graph store for pedigree projection and ancestry queries.
pub struct Neo4jGraphStore {
    graph: Graph,
    pool: PgPool,
}

impl Neo4jGraphStore {
    /// Create a new Neo4j graph store.
    pub fn new(graph: Graph, pool: PgPool) -> Self {
        Self { graph, pool }
    }
}

#[async_trait]
impl GraphStore for Neo4jGraphStore {
    async fn project_pedigree(&self, tenant_id: Uuid) -> Result<()> {
        // Establish a transaction-local tenant context so RLS on accessions applies.
        let mut tx = self
            .pool
            .begin()
            .await
            .map_err(|e| ContractError::Internal(e.to_string()))?;
        sqlx::query("SELECT set_config('app.current_tenant', $1, true)")
            .bind(tenant_id.to_string())
            .execute(&mut *tx)
            .await
            .map_err(|e| ContractError::Internal(e.to_string()))?;
        let (ctx,): (Option<String>,) =
            sqlx::query_as("SELECT NULLIF(current_setting('app.current_tenant', true), '')")
                .fetch_one(&mut *tx)
                .await
                .map_err(|e| ContractError::Internal(e.to_string()))?;
        if ctx.as_deref() != Some(&tenant_id.to_string()) {
            let _ = tx.rollback().await;
            return Err(ContractError::Internal(
                "tenant context not established".into(),
            ));
        }

        // Tenant-scoped source rows via accession ownership (no loading other tenants).
        let accession_rows: Vec<(Uuid,)> =
            sqlx::query_as("SELECT id FROM accessions WHERE tenant_id = $1")
                .bind(tenant_id)
                .fetch_all(&mut *tx)
                .await
                .map_err(|e| ContractError::Internal(e.to_string()))?;
        let tenant_accessions: HashSet<Uuid> = accession_rows.into_iter().map(|r| r.0).collect();

        let pedigree_rows: Vec<(Uuid, Uuid, Option<Uuid>, Option<Uuid>)> = sqlx::query_as(
            "SELECT p.id, p.germplasm_id, p.parent1_id, p.parent2_id              FROM pedigree p JOIN accessions a ON a.id = p.germplasm_id              WHERE a.tenant_id = $1",
        )
        .bind(tenant_id)
        .fetch_all(&mut *tx)
        .await
        .map_err(|e| ContractError::Internal(e.to_string()))?;
        tx.commit()
            .await
            .map_err(|e| ContractError::Internal(e.to_string()))?;

        // Desired node/edge sets.
        let mut desired_nodes: HashSet<Uuid> = HashSet::new();
        let mut desired_edges: Vec<(Uuid, Uuid)> = Vec::new();
        for (_ped_id, germplasm_id, parent1_id, parent2_id) in &pedigree_rows {
            if !tenant_accessions.contains(germplasm_id) {
                continue;
            }
            desired_nodes.insert(*germplasm_id);
            for parent_id in [parent1_id, parent2_id].into_iter().flatten() {
                if tenant_accessions.contains(parent_id) {
                    desired_nodes.insert(*parent_id);
                    desired_edges.push((*germplasm_id, *parent_id));
                }
            }
        }
        // Include isolated accessions as nodes too.
        for id in &tenant_accessions {
            desired_nodes.insert(*id);
        }

        // Reconcile within a single Neo4j transaction.
        let mut txn = self
            .graph
            .start_txn()
            .await
            .map_err(|e| ContractError::Internal(e.to_string()))?;

        // Merge desired nodes.
        for id in &desired_nodes {
            txn.run(
                neo4rs::query("MERGE (a:Accession {tenant_id: $t, id: $id})")
                    .param("t", tenant_id.to_string())
                    .param("id", id.to_string()),
            )
            .await
            .map_err(|e| ContractError::Internal(e.to_string()))?;
        }
        // Merge desired edges.
        for (child, parent) in &desired_edges {
            txn.run(
                neo4rs::query(
                    "MATCH (c:Accession {tenant_id: $t, id: $child}), (p:Accession {tenant_id: $t, id: $parent})                      MERGE (c)-[:PARENT]->(p)",
                )
                .param("t", tenant_id.to_string())
                .param("child", child.to_string())
                .param("parent", parent.to_string()),
            )
            .await
            .map_err(|e| ContractError::Internal(e.to_string()))?;
        }
        // Delete obsolete edges for this tenant.
        let desired_edge_list: Vec<Vec<String>> = desired_edges
            .iter()
            .map(|(c, p)| vec![c.to_string(), p.to_string()])
            .collect();
        txn.run(
            neo4rs::query(
                "MATCH (c:Accession {tenant_id: $t})-[r:PARENT]->(p:Accession {tenant_id: $t})                  WHERE NOT ([c.id, p.id] IN $desired) DELETE r",
            )
            .param("t", tenant_id.to_string())
            .param("desired", desired_edge_list),
        )
        .await
        .map_err(|e| ContractError::Internal(e.to_string()))?;
        // Delete obsolete nodes for this tenant.
        let desired_node_list: Vec<String> =
            desired_nodes.iter().map(|id| id.to_string()).collect();
        txn.run(
            neo4rs::query(
                "MATCH (a:Accession {tenant_id: $t}) WHERE NOT a.id IN $desired DETACH DELETE a",
            )
            .param("t", tenant_id.to_string())
            .param("desired", desired_node_list),
        )
        .await
        .map_err(|e| ContractError::Internal(e.to_string()))?;

        txn.commit()
            .await
            .map_err(|e| ContractError::Internal(e.to_string()))?;
        Ok(())
    }

    async fn ancestry(
        &self,
        tenant_id: Uuid,
        germplasm_id: Uuid,
        max_depth: u8,
    ) -> Result<Vec<GraphAncestor>> {
        let depth = max_depth.clamp(1, 3);
        let cypher = format!(
            "MATCH path = (a:Accession {{tenant_id: $t, id: $id}})-[:PARENT*1..{}]->(anc:Accession {{tenant_id: $t}}) \
             WHERE all(n IN nodes(path) WHERE n.tenant_id = $t) \
             RETURN anc.id AS id, min(length(path)) AS depth",
            depth
        );
        // Note: depth is clamped to 1..=3, so format! is safe from injection.
        let mut result = self
            .graph
            .execute(
                neo4rs::query(&cypher)
                    .param("t", tenant_id.to_string())
                    .param("id", germplasm_id.to_string()),
            )
            .await
            .map_err(|e| ContractError::Internal(e.to_string()))?;

        let mut out = Vec::new();
        while let Some(row) = result
            .next()
            .await
            .map_err(|e| ContractError::Internal(e.to_string()))?
        {
            let id_str: String = row
                .get("id")
                .map_err(|e| ContractError::Internal(e.to_string()))?;
            let id =
                Uuid::parse_str(&id_str).map_err(|e| ContractError::Internal(e.to_string()))?;
            let depth: i64 = row
                .get("depth")
                .map_err(|e| ContractError::Internal(e.to_string()))?;
            out.push(GraphAncestor {
                id,
                depth: depth as u8,
            });
        }
        Ok(out)
    }

    async fn descendants(
        &self,
        tenant_id: Uuid,
        germplasm_id: Uuid,
        max_depth: u8,
    ) -> Result<Vec<GraphAncestor>> {
        let depth = max_depth.clamp(1, 3);
        let cypher = format!(
            "MATCH path = (desc:Accession {{tenant_id: $t}})-[:PARENT*1..{}]->(a:Accession {{tenant_id: $t, id: $id}}) \
             WHERE all(n IN nodes(path) WHERE n.tenant_id = $t) \
             RETURN desc.id AS id, min(length(path)) AS depth",
            depth
        );
        let mut result = self
            .graph
            .execute(
                neo4rs::query(&cypher)
                    .param("t", tenant_id.to_string())
                    .param("id", germplasm_id.to_string()),
            )
            .await
            .map_err(|e| ContractError::Internal(e.to_string()))?;

        let mut out = Vec::new();
        while let Some(row) = result
            .next()
            .await
            .map_err(|e| ContractError::Internal(e.to_string()))?
        {
            let id_str: String = row
                .get("id")
                .map_err(|e| ContractError::Internal(e.to_string()))?;
            let id =
                Uuid::parse_str(&id_str).map_err(|e| ContractError::Internal(e.to_string()))?;
            let depth: i64 = row
                .get("depth")
                .map_err(|e| ContractError::Internal(e.to_string()))?;
            out.push(GraphAncestor {
                id,
                depth: depth as u8,
            });
        }
        Ok(out)
    }
}

#[allow(dead_code)]
async fn merge_node(graph: &Graph, tenant_id: Uuid, id: Uuid) -> Result<()> {
    graph
        .run(
            neo4rs::query("MERGE (a:Accession {tenant_id: $t, id: $id})")
                .param("t", tenant_id.to_string())
                .param("id", id.to_string()),
        )
        .await
        .map_err(|e| ContractError::Internal(e.to_string()))
}

#[allow(dead_code)]
async fn merge_edge(graph: &Graph, tenant_id: Uuid, child: Uuid, parent: Uuid) -> Result<()> {
    graph
        .run(
            neo4rs::query(
                "MATCH (c:Accession {tenant_id: $t, id: $child}), (p:Accession {tenant_id: $t, id: $parent}) \
                 MERGE (c)-[:PARENT]->(p)",
            )
            .param("t", tenant_id.to_string())
            .param("child", child.to_string())
            .param("parent", parent.to_string()),
        )
        .await
        .map_err(|e| ContractError::Internal(e.to_string()))
}
