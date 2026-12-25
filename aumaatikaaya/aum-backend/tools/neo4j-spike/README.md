# Neo4j Feasibility Spike (AuMaatiKaaya)

## Pinned versions
- Neo4j server image: `docker.io/library/neo4j:5.26.32` (resolved 5.26.32), image ID `935e57e0368ae63f4c4c045995de09e227aaa7851582399d3c875c53a6d8f9c5`
- Rust driver: `neo4rs = "0.9.0-rc.11"` (crate version 0.9.0-rc.11)
- Rust toolchain: 1.99.1 (edition 2024)
- Podman: 5.4.2

## Compatibility decision
- `neo4rs 0.9.0-rc.11` compiles against the existing workspace (edition 2024) and connects to Neo4j 5.26.x over Bolt.
- `Graph::connect` is synchronous in this driver version (not `.await`).
- Query API: `graph.execute(neo4rs::query(...))` returns a result whose `.next().await` yields rows.

## Run Neo4j locally
```bash
podman volume create neo4j-aum-data
# image digest: sha256:935e57e0368ae63f4c4c045995de09e227aaa7851582399d3c875c53a6d8f9c5
podman run -d --name neo4j-aum-spike --cgroup-manager=cgroupfs \
  -p 127.0.0.1:7474:7474 -p 127.0.0.1:7687:7687 \
  -e NEO4J_AUTH=neo4j/<password> \
  -v neo4j-aum-data:/data \
  docker.io/library/neo4j:5.26.32
```
Ports are bound to 127.0.0.1 only. Credentials come from the environment; never commit them.

## Run the connection test
```bash
NEO4J_URI=bolt://127.0.0.1:7687 \
NEO4J_USER=neo4j \
NEO4J_PASSWORD=<password> \
cargo test -p neo4j-spike -- --nocapture
```

## Optional graph status in the app
- `aum-wiring` has an optional `neo4j` Cargo feature (default off) that pulls in `neo4rs`.
- `/health` remains `ok` regardless of graph availability.
- `/health/graph` returns `ok`, `not_configured`, `invalid_config: ...`, or `unavailable: ...`.
- With the feature disabled, `/health/graph` returns `not_configured (neo4j feature disabled)`.
- The auth middleware allowlist includes `/health/graph`.

## Result
- Neo4j 5.26.32 started successfully under Podman.
- Data persisted across container restart (volume `neo4j-aum-data`).
- `RETURN 1` connection test passed.
- Missing/invalid graph configuration is handled explicitly and does not break the application (`/health` stays `ok`).
