# Seedlot Cell Runbooks

Operational runbooks for the seedlot transactional cell boundary. Each entry
states the symptom, the verification commands, the recovery steps, the blast
radius, and the closure receipt. Values marked `requires_decision` are
provisional and must be remeasured before product acceptance.

## 1. Lease expiry (`lease_expired`, HTTP 503)

- Symptom: writes return `503 lease_expired`; `/health` shows `leaseOk=false`.
- Cause: the control plane has not renewed the lease within `lease_secs`
  (default 10s). Usually a crashed or partitioned control plane, or clock
  skew between control plane and gateway.
- Verify: `curl /health` → `leaseOk`; gateway log for `lease renewal failed`.
- Recover: restore the control plane / network; renewal resumes automatically
  (the gateway renews every `lease_secs/2`). Fix clock skew at the source.
- Blast radius: writes fail closed; reads keep serving (the read gate does not
  check the lease).
- Receipt: `POST /api/v2/seed-inventory/adjustments` returns 200 again and
  `/health` shows `leaseOk=true`.

## 2. Control-plane loss and the autonomy window (`autonomy_window_expired`, HTTP 503)

- Symptom: writes return `503 autonomy_window_expired` after a bounded delay;
  reads healthy throughout.
- Cause: control plane unreachable for longer than
  `lease_secs + autonomy_window_secs` (default 30s) after the last lease.
- Verify: `/health` `leaseOk=false`; control-plane process down.
- Recover: restore the control plane; the lease renews and the window resets.
  Do NOT raise the window as a fix for an unhealthy control plane.
- Blast radius: within the window the healthy data plane keeps serving; beyond
  it writes fail closed. No writes are ever fabricated.
- Receipt: writes succeed after control-plane recovery; autonomy deadline
  extended (visible via renewed lease in `/health`).

## 3. Broker outage (NATS JetStream down)

- Symptom: outbox rows stop draining (`drained=false` grows); no consumer
  updates; writes still succeed.
- Cause: NATS/JetStream unreachable.
- Verify: `select count(*) from seedlot_outbox where not drained and not quarantined;`
  growth; drainer log lines `outbox drain failed: storage_unavailable`.
- Recover: restore NATS. The drainer retries automatically; `Nats-Msg-Id`
  dedup collapses any double publish.
- Blast radius: local writes and reads continue while the backlog stays under
  `BIJMANTRA_OUTBOX_MAX_BACKLOG` (default 10,000 `requires_decision`). Above
  the bound the write path fails closed (`event_backlog_exceeded`) until the
  backlog drains.
- Receipt: undrained count returns to zero; consumers receive all events.

### 3a. Broker down at boot (draining gateways only)

- Symptom: a freshly booted seedlot/polyglot gateway reports `/ready` 503
  `not_ready` (`backlog_ok=false`, `store_ok=true`) with an EMPTY outbox;
  writes fail closed (`event_backlog_exceeded`) while reads serve. Gateway
  log repeats `NATS JetStream unreachable at ...; serving reads only until
  the broker returns` every `BIJMANTRA_NATS_RETRY_MS` (default 5s).
- Distinguish from a mid-run outage (§3): here the undrained count stays
  zero — the gate was raised at boot and no write has been accepted yet,
  so there is nothing to lose.
- Recover: start the broker. The background retry connects and the first
  passing drain clears the gate automatically; no gateway restart needed.
- Receipt: `/ready` → 200, a write succeeds, and its event drains
  (exactly-once per `event_id` dedup).

## 4. Store outage (PostgreSQL down)

- Symptom: writes/reads return `503 storage_unavailable`; `/ready` returns
  503 `not_ready` (`store_ok=false`).
- Verify: `curl /ready`; PostgreSQL container status.
- Recover: restore PostgreSQL; no action needed in the gateway — the store
  recovers on the next request. If the failure was destructive, run the
  restore runbook instead.
- Blast radius: full data-plane outage for this cell; no partial writes
  (every commit is atomic).
- Receipt: `curl /ready` → 200 and a write succeeds.

## 5. Poison events (quarantine)

- Symptom: `seedlot_outbox.quarantined=true` rows with `quarantine_reason`.
- Cause: an outbox row the cell contract does not accept (unsupported kind,
  schema version, or empty payload) — e.g., a buggy producer or manual edit.
- Verify: `select id, quarantine_reason from seedlot_outbox where quarantined;`
- Recover: inspect the reason. Fix the producer. Do NOT un-quarantine a row
  by hand: the drainer would re-derive the same decision. Healthy rows
  continue to drain past quarantined ones.
- Blast radius: the poisoned event is not published; everything else drains.
- Receipt: no new quarantine rows; the fixed producer's events publish.

## 6. Authority transfer and rollback (one writer per shard)

- Symptom: a second instance is taking over a shard; or a transfer failed and
  no instance holds the shard.
- Verify: `/health` per instance shows `writer` and `epoch`.
- Recover: coordinate transfer with the control plane: old instance
  `step_down` (epoch advances, zero-writer gap) → new instance `accept_writer`
  at the new epoch. On failure, `rollback` restores the last-known-good
  authority. Never hand-edit writer flags on a running instance.
- Blast radius: at most one writer per shard at any instant; transfer passes
  through a zero-writer gap.
- Receipt: exactly one instance reports `writer=true` and the same `epoch`.

## 7. Restore (PostgreSQL backup/restore)

- Symptom: data loss or corruption in the seedlot database.
- Verify: confirm the backup archive integrity before restoring.
- Recover: restore per the repository test procedure
  (`platform/cells/seedlot/tests/postgres_store.rs` restore test uses
  `pg_dump`/restore): stop writes (the non-writer instance refuses them
  automatically), restore, verify ledger rows via the API, resume.
- Blast radius: full cell outage during restore; the ledger is append-only so
  a restore returns an acknowledged point-in-time, never a merge.
- Receipt: repository test `restore` path passes; API returns the expected
  ledger rows.

## Provisional operator budgets (`requires_decision`)

| Budget | Provisional value | Owner | Notes |
| --- | --- | --- | --- |
| Lease | 10s | control plane | renewed every 5s by the gateway |
| Autonomy window | 30s after last lease | control plane | S16 simulation default |
| Outbox backlog bound | 10,000 undrained rows | drainer | env `BIJMANTRA_OUTBOX_MAX_BACKLOG` |
| Drain poll | 500ms | drainer | env `BIJMANTRA_OUTBOX_POLL_MS` |
| Request body limit | 16 KiB | boundary | frozen in the OpenAPI contract |
| Write rate budget | 120 / min per verified identity | boundary | fixed window, per instance |
| Readiness store ping | 500ms | boundary | /ready |

All values are fixtures until a real workload measurement replaces them; none
is product authority.
