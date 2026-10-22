# End A Acceptance — First Usable Backend (seedlot transactional cell)

Status: **ACCEPTED** (2026-09-02). Scope: the seedlot transactional cell
slice. End A proves the first usable backend path; it authorizes nothing
about other capabilities, the AI cell, or product expansion.

Each checklist item states what is implemented, what is tested, what is
measured, and what remains assumed.

## Checklist

### 1. PostgreSQL is the authoritative seedlot store — IMPLEMENTED, TESTED

- One-writer ledger + local audit + outbox in one atomic transaction
  (`platform/cells/seedlot/src/pg.rs`).
- RLS-enforced tenancy under the non-superuser `seedlot_app` runtime role;
  the drainer role reads the outbox across tenants but can never read the
  ledger (integration-tested).
- Verified against PostgreSQL 19 Beta 3 (Podman): 9 repository tests
  including idempotency, concurrency conflict, RLS isolation, migration
  compatibility, and backup/restore.

### 2. Real OIDC identity builds trusted request context — IMPLEMENTED, TESTED

- Provider-neutral JWT verification against issuer JWKS at the boundary
  (`platform/boundary/src/auth.rs`); issuer/audience/exp enforced; HMAC
  alg-confusion rejected; the verified token's tenant wins over client
  headers.
- Dev header trust exists only under `BIJMANTRA_DEV_TRUST_HEADERS=1`;
  default is fail-closed 401. 16 gateway auth tests.
- Assumed: Keycloak realm configuration values are fixtures; the
  `identity_tenancy` cell (org/user persistence) is still deferred.

### 3. Every accepted command creates ledger, audit, and outbox atomically — IMPLEMENTED, TESTED

- `commit_once` resolves idempotency, allocates the tenant-local sequence,
  and inserts all three rows in one transaction; replay returns the existing
  entry; a reused key with a different payload is `idempotency_conflict`
  (409). Cell + repository tests, live smoke.

### 4. JetStream publication and replay are verified — IMPLEMENTED, TESTED

- Ack-before-mark-drained; `Nats-Msg-Id` dedup collapses the crash window;
  poison rows quarantine without blocking healthy rows; durable consumer
  offsets survive reconnect; consumer-side projection dedupes by `event_id`.
  6 drainer unit tests + 7 exchange integration tests against real NATS.

### 5. React seedlot workflow uses only the Rust backend — IMPLEMENTED, TESTED

- `frontend/src/capabilities/seed-operations/data/seedlotAdjustments.ts`
  speaks the frozen OpenAPI contract; the adjustment panel writes through it
  with loading/error/retry/conflict/success states (9 frontend tests).
- Vite proxies `/api/v2/seed-inventory` to the Rust gateway (verified live:
  write + read through the browser-origin URL against real PostgreSQL and
  NATS with no Python process in the path).
- Assumed: full browser automation (Playwright) for this workflow is not yet
  written; the path is proven at the contract, unit, and proxy level.

### 6. Backup/restore and schema evolution are verified — IMPLEMENTED, TESTED

- `pg_dump`/restore preservation and non-destructive v1→v2 migration
  compatibility are repository-tested (9 tests). Contract-free contraction
  is rejected in the scientific slice; the seedlot schema expands only.

### 7. One-writer transfer and control-plane loss are verified — IMPLEMENTED, TESTED

- In-process placement control plane (`platform/control/`): one writer per
  shard through a zero-writer gap, stale-epoch denial, LKG rollback, bounded
  autonomy window. 8 deterministic control tests + 1 gateway lease-gate
  test + live non-writer/writer smoke (403 `not_writer` / 200).
- The multi-process extraction remains deferred until the second cell type
  (per plan).

### 8. Provisional latency, throughput, RTO/RPO measured or revised — MEASURED, PARTIALLY ASSUMED

- Measured (live, idle local gateway): write p50 33ms / p95 91ms / p99
  129ms; read p50 59ms / p95 164ms / p99 203ms — within the ADR-002
  provisional bar (p95 < 300ms).
- Assumed (`requires_decision`): throughput at 500 req/s, RTO ≤ 5min /
  RPO ≤ 60s, staffing, and cost remain provisional fixture values pending
  real-workload measurement.

### 9. No runtime dependency on the Python backend — VERIFIED

- The seedlot write/read path touches Rust gateway → PostgreSQL → NATS
  JetStream only. The legacy Python backend is not in the request path.

### 10. Documentation states implemented/tested/measured/assumed separately — DONE

- This document; the frozen OpenAPI contract with drift tests; runbooks
  (`platform/docs/RUNBOOKS.md`) with provisional budgets marked
  `requires_decision`; the phase evidence trail in
  `.ai/tasks/RUST-BACKEND-IMPLEMENTATION-PLAN.md`.

## Verification receipts

- `cargo test --workspace` (platform/): 87 tests pass (kernel 17, control 8,
  seedlot cell 6, PostgreSQL repository 9, gateway 37, exchange 7, contract
  3); `cargo clippy --workspace --all-targets` clean; `cargo fmt --check`
  clean.
- `cargo audit`: 0 findings (JWT backend on aws_lc_rs; RUSTSEC-2023-0071
  allowlisted with documented lock-file-only rationale).
- Frontend: 9 seed-operations tests pass; capability boundary check clean.
- `platform/scripts/failure-campaign.sh`: PASSED (broker loss + store loss
  scenarios with receipts; campaign found and fixed the pool acquire-timeout
  gap).
- `platform/scripts/perf-smoke.sh`: PASS (write p95 91ms within bar).

## Explicitly not accepted by End A

- Any capability beyond seedlot inventory adjustments.
- Product expansion, the AI/REEVU cell, or the germplasm cell (next slices).
- Promotion of provisional budget values to product thresholds.
- Python-backend parity, migration, or cutover requirements.
