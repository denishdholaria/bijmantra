# aum-graph

Optional graph capability for AuMaatiKaaya. All Neo4j driver usage and Cypher live here.

## Selected use case
Ancestry retrieval across up to 3 generations for a germplasm/accession.

## Source tables
- `accessions(id, tenant_id, number, name)`
- `pedigree(id, germplasm_id, parent1_id, parent2_id)`

## Equivalent PostgreSQL recursive query
```sql
WITH RECURSIVE edges(child, parent) AS (
  SELECT p.germplasm_id, p.parent1_id
  FROM pedigree p JOIN accessions a ON a.id = p.germplasm_id
  WHERE a.tenant_id = $tenant AND p.parent1_id IS NOT NULL
  UNION ALL
  SELECT p.germplasm_id, p.parent2_id
  FROM pedigree p JOIN accessions a ON a.id = p.germplasm_id
  WHERE a.tenant_id = $tenant AND p.parent2_id IS NOT NULL
),
anc(id, depth) AS (
  SELECT parent, 1 FROM edges WHERE child = $germplasm_id
  UNION ALL
  SELECT e.parent, a.depth + 1
  FROM anc a JOIN edges e ON e.child = a.id
  WHERE a.depth < 3
)
SELECT id, min(depth) AS depth
FROM anc
WHERE id IS NOT NULL
GROUP BY id;
```

This query produced identical ancestry results to the Neo4j traversal on the representative dataset.

## Notes
- Tenant isolation is enforced by joining `accessions` and filtering `tenant_id`.
- Projection is transactional and reconciles nodes/edges per tenant.
- Graph support is optional (`neo4j` Cargo feature, default off).
