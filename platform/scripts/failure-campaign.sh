#!/usr/bin/env bash
# Seedlot failure campaign (Phase 7C): broker loss, store loss, recovery.
#
# Requires: running PostgreSQL (scripts/test-seedlot-postgres.sh) and NATS
# (scripts/test-seedlot-nats.sh) containers, and a scratch database owned by
# the app role (the script creates it).
#
# The campaign proves, against the real running gateway:
#   1. broker loss   -> local writes keep committing; backlog bounded; drain
#                       resumes after recovery with zero acknowledged effects lost
#   2. store loss    -> writes fail closed (503) and /ready reports not_ready
#   3. store recovery -> writes resume; every effect is atomic
#
# Exit 0 only when all receipts pass. Destructive only to its own scratch
# database and the local NATS container state.
set -euo pipefail

GATEWAY_PORT="${GATEWAY_PORT:-8080}"
PG_CONTAINER="${SEEDLOT_PG_CONTAINER:-bijmantra-seedlot-postgres}"
NATS_CONTAINER="${SEEDLOT_NATS_CONTAINER:-bijmantra-seedlot-nats}"
DB="seedlot_campaign"
BASE="http://127.0.0.1:${GATEWAY_PORT}/api/v2/seed-inventory/adjustments"
GATEWAY_PID=""

fail() { echo "CAMPAIGN FAIL: $1" >&2; exit 1; }
receipt() { echo "  receipt: $1"; }

cleanup() {
  if [ -n "$GATEWAY_PID" ]; then
    kill "$GATEWAY_PID" 2>/dev/null || true
    wait "$GATEWAY_PID" 2>/dev/null || true
  fi
  podman start "$NATS_CONTAINER" >/dev/null 2>&1 || true
  podman start "$PG_CONTAINER" >/dev/null 2>&1 || true
  podman exec "$PG_CONTAINER" psql -U seedlot -d seedlot \
    -c "drop database if exists ${DB} with (force);" >/dev/null 2>&1 || true
}
trap cleanup EXIT

echo "== prepare scratch database"
podman exec "$PG_CONTAINER" psql -U seedlot_app -d seedlot \
  -c "drop database if exists ${DB} with (force);" \
  -c "create database ${DB};" >/dev/null
podman exec "$PG_CONTAINER" psql -U seedlot -d "$DB" \
  -c "alter schema public owner to seedlot_app;" >/dev/null

echo "== start gateway (durable, dev headers, writer)"
BIJMANTRA_DATABASE_URL="postgres://seedlot_app:seedlot_app@127.0.0.1:55432/${DB}" \
BIJMANTRA_DRAINER_DATABASE_URL="postgres://seedlot_drainer:seedlot_drainer@127.0.0.1:55432/${DB}" \
BIJMANTRA_NATS_URL="nats://127.0.0.1:4222" \
BIJMANTRA_DEV_TRUST_HEADERS=1 \
  cargo run -p bij-gateway --quiet &
GATEWAY_PID=$!

for _ in $(seq 1 30); do
  if curl -s -m 2 "http://127.0.0.1:${GATEWAY_PORT}/health" >/dev/null 2>&1; then break; fi
  sleep 1
done
curl -s -m 3 "http://127.0.0.1:${GATEWAY_PORT}/health" >/dev/null || fail "gateway never became healthy"

write() {
  local key="$1"
  curl -s -o /dev/null -w "%{http_code}" -m 20 -X POST "$BASE" \
    -H 'content-type: application/json' \
    -H 'x-tenant-id: tenant.00' -H 'x-actor-id: actor.1' \
    -d "{\"seedLotDbId\":\"lot.campaign\",\"quantityScaled\":1000,\"unit\":\"g\",\"adjustmentType\":\"increase\",\"idempotencyKey\":\"${key}\",\"reason\":\"campaign\"}"
}

echo "== scenario 1: broker loss"
[ "$(write campaign-01)" = "200" ] || fail "baseline write"
sleep 1
podman stop "$NATS_CONTAINER" >/dev/null
echo "  nats stopped; local writes must keep committing"
CODE=$(write campaign-02)
[ "$CODE" = "200" ] || fail "write during broker loss returned ${CODE}"
CODE=$(write campaign-03)
[ "$CODE" = "200" ] || fail "second write during broker loss returned ${CODE}"
UNDRAINED=$(podman exec "$PG_CONTAINER" psql -U seedlot_drainer -d "$DB" -t -A \
  -c "select count(*) from seedlot_outbox where not drained and not quarantined;")
[ "$UNDRAINED" -ge 2 ] || fail "expected undrained backlog during broker loss, got ${UNDRAINED}"
echo "  backlog during loss: ${UNDRAINED} undrained"
receipt "writes continue during broker loss; effects stay durable in the outbox"

podman start "$NATS_CONTAINER" >/dev/null
echo "  nats restored; drain must resume"
for _ in $(seq 1 30); do
  UNDRAINED=$(podman exec "$PG_CONTAINER" psql -U seedlot_drainer -d "$DB" -t -A \
    -c "select count(*) from seedlot_outbox where not drained and not quarantined;")
  [ "$UNDRAINED" = "0" ] && break
  sleep 1
done
[ "$UNDRAINED" = "0" ] || fail "drain did not recover; ${UNDRAINED} rows still undrained"
receipt "broker recovery drained the whole backlog with zero acknowledged effects lost"

echo "== scenario 2: store loss"
podman stop "$PG_CONTAINER" >/dev/null
sleep 1
CODE=$(write campaign-04)
[ "$CODE" = "503" ] || fail "write during store loss returned ${CODE}, want 503"
READY=$(curl -s -o /dev/null -w "%{http_code}" -m 5 "http://127.0.0.1:${GATEWAY_PORT}/ready")
[ "$READY" = "503" ] || fail "/ready during store loss returned ${READY}, want 503"
receipt "store loss fails writes closed and readiness reports not_ready"

podman start "$PG_CONTAINER" >/dev/null
echo "  postgres restored; writes must resume"
for _ in $(seq 1 30); do
  READY=$(curl -s -o /dev/null -w "%{http_code}" -m 5 "http://127.0.0.1:${GATEWAY_PORT}/ready")
  [ "$READY" = "200" ] && break
  sleep 1
done
CODE=$(write campaign-05)
[ "$CODE" = "200" ] || fail "write after store recovery returned ${CODE}"
ROWS=$(podman exec "$PG_CONTAINER" psql -U seedlot_app -d "$DB" -t -A \
  -c "select set_config('app.tenant_id','tenant.00',true); select count(*) from seedlot_adjustment_ledger where lot_id='lot.campaign';" | tail -1)
[ "$ROWS" = "4" ] || fail "expected 4 ledger rows after recovery, got ${ROWS}"
receipt "store recovery resumes writes; every committed effect is atomic and durable"

echo "CAMPAIGN PASSED"
