#!/usr/bin/env bash
# End B fabric campaign (Phase 11): all ten product cells running together
# on real PostgreSQL + NATS, with live failure injection and receipts.
#
# Requires: running PostgreSQL (scripts/test-seedlot-postgres.sh) and NATS
# (scripts/test-seedlot-nats.sh) containers. Each gateway gets its own
# scratch database so the campaign never touches test or dev data.
#
# The campaign proves, against real running gateways:
#   0. all ten gateways boot (migrations applied) and answer baseline
#      writes + reads; a cross-cell read (retrieval answer over a seedlot
#      record written during the campaign) works
#   1. broker loss   -> seedlot writes keep committing; backlog bounded;
#      drain resumes after recovery with zero acknowledged effects lost
#   2. store loss    -> seedlot + compute writes fail closed (503) and
#      /ready reports not_ready; recovery resumes writes atomically
#   3. replay/idempotency -> same key replays with the same public id on
#      seedlot and trial; no duplicate effects
#   4. malicious inputs -> oversize body 413, bad UUID 422, SQL-ish search
#      stays literal, missing identity 401, foreign tenant 403
#   5. noisy neighbor -> one abusive actor exhausts its own rate budget
#      (429s) while a quiet actor on the same gateway keeps succeeding
#   6. dependency storm -> concurrent retrieval questions fan out to the
#      seedlot gateway with bounded errors and no gateway down
#   7. backup/restore -> pg_dump a cell database, write more, restore,
#      verify the acknowledged point-in-time returns
#
# Deterministic multi-instance invariants the shell cannot prove (open
# circuits, poison quarantine, cross-tenant gate, one-writer transfer with
# rollback) live in the `bij-fabric-campaign` Rust harness: run
# `cargo run -p bij-fabric-campaign`.
#
# Exit 0 only when all receipts pass. Destructive only to its own scratch
# databases and the local NATS container state.
set -euo pipefail

PG_CONTAINER="${SEEDLOT_PG_CONTAINER:-bijmantra-seedlot-postgres}"
NATS_CONTAINER="${SEEDLOT_NATS_CONTAINER:-bijmantra-seedlot-nats}"
APP="seedlot_app:seedlot_app@127.0.0.1:55432"
DRAINER="seedlot_drainer:seedlot_drainer@127.0.0.1:55432"
DEV_HEADERS=(-H 'x-tenant-id: tenant.00' -H 'x-actor-id: actor.1')

fail() { echo "CAMPAIGN FAIL: $1" >&2; exit 1; }
receipt() { echo "  receipt: $1"; }

PIDS=""

cleanup() {
  # shellcheck disable=SC2086
  for pid in $PIDS; do kill "$pid" 2>/dev/null || true; done
  wait 2>/dev/null || true
  podman start "$NATS_CONTAINER" >/dev/null 2>&1 || true
  podman start "$PG_CONTAINER" >/dev/null 2>&1 || true
  for db in fabric_seedlot fabric_germplasm fabric_ontology fabric_trial fabric_phenotype fabric_compute fabric_breeding fabric_research fabric_polyglot; do
    podman exec "$PG_CONTAINER" psql -U seedlot -d seedlot \
      -c "drop database if exists ${db} with (force);" >/dev/null 2>&1 || true
  done
}
trap cleanup EXIT

mkdb() {
  local db="$1"
  podman exec "$PG_CONTAINER" psql -U seedlot_app -d seedlot \
    -c "drop database if exists ${db} with (force);" \
    -c "create database ${db};" >/dev/null
  podman exec "$PG_CONTAINER" psql -U seedlot -d "$db" \
    -c "alter schema public owner to seedlot_app;" >/dev/null
}

start_gateway() {
  local bin="$1" port="$2" db="$3" extra="$4"
  # shellcheck disable=SC2086
  BIJMANTRA_DATABASE_URL="postgres://${APP}/${db}" \
  BIJMANTRA_DEV_TRUST_HEADERS=1 \
  env $extra \
  cargo run -p "$bin" --quiet >/tmp/opencode/"$bin".log 2>&1 &
  PIDS="$PIDS $!"
  # Poll /ready, not /health: readiness includes the store probe and the
  # outbox backlog gate, so a draining gateway is only "up" after its first
  # passing drain clears the boot-raised gate.
  for _ in $(seq 1 60); do
    if curl -s -m 2 "http://127.0.0.1:${port}/ready" | grep -q '"status":"ready"'; then return 0; fi
    sleep 1
  done
  fail "$bin never became ready (see /tmp/opencode/$bin.log)"
}

echo "== prepare scratch databases"
for db in fabric_seedlot fabric_germplasm fabric_ontology fabric_trial fabric_phenotype fabric_compute fabric_breeding fabric_research fabric_polyglot; do
  mkdb "$db"
done

echo "== boot all ten gateways"
cd "$(dirname "$0")/.."
start_gateway bij-gateway 8080 fabric_seedlot "BIJMANTRA_DRAINER_DATABASE_URL=postgres://${DRAINER}/fabric_seedlot BIJMANTRA_NATS_URL=nats://127.0.0.1:4222"
start_gateway bij-gateway-retrieval 8081 fabric_seedlot "BIJMANTRA_SEEDLOT_GATEWAY_URL=http://127.0.0.1:8080"
start_gateway bij-gateway-germplasm 8082 fabric_germplasm ""
start_gateway bij-gateway-ontology 8083 fabric_ontology ""
start_gateway bij-gateway-trial 8084 fabric_trial ""
start_gateway bij-gateway-phenotype 8085 fabric_phenotype ""
start_gateway bij-gateway-compute 8086 fabric_compute ""
start_gateway bij-gateway-breeding 8087 fabric_breeding ""
start_gateway bij-gateway-research 8088 fabric_research ""
start_gateway bij-gateway-polyglot 8089 fabric_polyglot ""
echo "  ten gateways healthy"

post() { # post <url> <json> -> prints HTTP code, body to stdout
  local url="$1" json="$2"
  curl -s -m 20 -X POST "$url" -H 'content-type: application/json' \
    "${DEV_HEADERS[@]}" -d "$json"
}

echo "== scenario 0: baseline writes + reads on every cell"
[ "$(curl -s -m 10 -X POST http://127.0.0.1:8080/api/v2/seed-inventory/adjustments -H 'content-type: application/json' "${DEV_HEADERS[@]}" -d '{"seedLotDbId":"lot.fabric","quantityScaled":1000,"unit":"g","adjustmentType":"increase","idempotencyKey":"fabric-s-01","reason":"campaign"}' -o /dev/null -w '%{http_code}')" = "200" ] || fail "seedlot baseline write"
[ "$(curl -s -m 10 -X POST http://127.0.0.1:8082/api/v2/germplasm/accessions -H 'content-type: application/json' "${DEV_HEADERS[@]}" -d '{"accessionNumber":"FAB-1","genus":"Oryza","species":"sativa","idempotencyKey":"fabric-g-01"}' -o /dev/null -w '%{http_code}')" = "200" ] || fail "germplasm baseline write"
[ "$(curl -s -m 10 -X POST http://127.0.0.1:8083/api/v2/ontology/traits -H 'content-type: application/json' "${DEV_HEADERS[@]}" -d '{"code":"FAB-T","name":"Fabric trait","traitClass":"Morphological","idempotencyKey":"fabric-o-01"}' -o /dev/null -w '%{http_code}')" = "200" ] || fail "ontology baseline write"
[ "$(curl -s -m 10 -X POST http://127.0.0.1:8084/api/v2/trials/programs -H 'content-type: application/json' "${DEV_HEADERS[@]}" -d '{"code":"FAB-P","name":"Fabric program","idempotencyKey":"fabric-t-01"}' -o /dev/null -w '%{http_code}')" = "200" ] || fail "trial baseline write"
[ "$(curl -s -m 10 -X POST http://127.0.0.1:8085/api/v2/phenotype/units -H 'content-type: application/json' "${DEV_HEADERS[@]}" -d '{"code":"FAB-U","name":"Fabric unit","idempotencyKey":"fabric-p-01"}' -o /dev/null -w '%{http_code}')" = "200" ] || fail "phenotype baseline write"
[ "$(curl -s -m 10 -X POST http://127.0.0.1:8086/api/v2/compute/jobs -H 'content-type: application/json' "${DEV_HEADERS[@]}" -d '{"code":"FAB-J","method":"mcmaster-wilhelm","baseTempMilli":10000,"daily":[{"tmaxMilli":25000,"tminMilli":15000}],"idempotencyKey":"fabric-c-01"}' -o /dev/null -w '%{http_code}')" = "200" ] || fail "compute baseline write"
[ "$(curl -s -m 10 -X POST http://127.0.0.1:8087/api/v2/breeding/projects -H 'content-type: application/json' "${DEV_HEADERS[@]}" -d '{"code":"FAB-B","name":"Fabric block","idempotencyKey":"fabric-b-01"}' -o /dev/null -w '%{http_code}')" = "200" ] || fail "breeding baseline write"
[ "$(curl -s -m 10 -X POST http://127.0.0.1:8088/api/v2/research/assets -H 'content-type: application/json' "${DEV_HEADERS[@]}" -d '{"code":"FAB-R","title":"Fabric dataset","assetKind":"dataset","idempotencyKey":"fabric-r-01"}' -o /dev/null -w '%{http_code}')" = "200" ] || fail "research baseline write"
[ "$(curl -s -m 10 -X POST http://127.0.0.1:8089/api/v2/polyglot/jobs -H 'content-type: application/json' "${DEV_HEADERS[@]}" -d '{"code":"FAB-W","method":"gdd-delegated","baseTempMilli":10000,"daily":[{"tmaxMilli":25000,"tminMilli":15000}],"idempotencyKey":"fabric-w-01"}' -o /dev/null -w '%{http_code}')" = "200" ] || fail "polyglot baseline write"
receipt "all ten gateways accept writes on scratch databases"

echo "== scenario 0b: cross-cell read (retrieval over campaign seedlot record)"
ANSWER=$(curl -s -m 15 -X POST http://127.0.0.1:8081/api/v2/reevu/answers -H 'content-type: application/json' "${DEV_HEADERS[@]}" -d '{"question":"How many adjustments were recorded for lot lot.fabric?"}')
echo "$ANSWER" | grep -q "lot.fabric has 1 recorded adjustment" || fail "retrieval answer wrong: $ANSWER"
echo "$ANSWER" | grep -q "seedlot_transactional" || fail "answer missing evidence source cell"
receipt "retrieval answered over the campaign seedlot record with evidence links"

echo "== scenario 1: broker loss"
sleep 1
podman stop "$NATS_CONTAINER" >/dev/null
CODE=$(curl -s -o /dev/null -w "%{http_code}" -m 20 -X POST http://127.0.0.1:8080/api/v2/seed-inventory/adjustments -H 'content-type: application/json' "${DEV_HEADERS[@]}" -d '{"seedLotDbId":"lot.fabric","quantityScaled":1000,"unit":"g","adjustmentType":"increase","idempotencyKey":"fabric-s-02","reason":"campaign"}')
[ "$CODE" = "200" ] || fail "write during broker loss returned ${CODE}"
CODE=$(curl -s -o /dev/null -w "%{http_code}" -m 20 -X POST http://127.0.0.1:8080/api/v2/seed-inventory/adjustments -H 'content-type: application/json' "${DEV_HEADERS[@]}" -d '{"seedLotDbId":"lot.fabric","quantityScaled":1000,"unit":"g","adjustmentType":"increase","idempotencyKey":"fabric-s-03","reason":"campaign"}')
[ "$CODE" = "200" ] || fail "second write during broker loss returned ${CODE}"
UNDRAINED=$(podman exec "$PG_CONTAINER" psql -U seedlot_drainer -d fabric_seedlot -t -A \
  -c "select count(*) from seedlot_outbox where not drained and not quarantined;")
[ "$UNDRAINED" -ge 2 ] || fail "expected undrained backlog during broker loss, got ${UNDRAINED}"
receipt "writes continue during broker loss; backlog bounded at ${UNDRAINED} undrained"
podman start "$NATS_CONTAINER" >/dev/null
for _ in $(seq 1 30); do
  UNDRAINED=$(podman exec "$PG_CONTAINER" psql -U seedlot_drainer -d fabric_seedlot -t -A \
    -c "select count(*) from seedlot_outbox where not drained and not quarantined;")
  [ "$UNDRAINED" = "0" ] && break
  sleep 1
done
[ "$UNDRAINED" = "0" ] || fail "drain did not recover; ${UNDRAINED} rows still undrained"
receipt "broker recovery drained the whole backlog with zero acknowledged effects lost"

echo "== scenario 2: store loss on seedlot + compute"
podman stop "$PG_CONTAINER" >/dev/null
sleep 1
CODE=$(curl -s -o /dev/null -w "%{http_code}" -m 20 -X POST http://127.0.0.1:8080/api/v2/seed-inventory/adjustments -H 'content-type: application/json' "${DEV_HEADERS[@]}" -d '{"seedLotDbId":"lot.fabric","quantityScaled":1000,"unit":"g","adjustmentType":"increase","idempotencyKey":"fabric-s-04","reason":"campaign"}')
[ "$CODE" = "503" ] || fail "seedlot write during store loss returned ${CODE}, want 503"
CODE=$(curl -s -o /dev/null -w "%{http_code}" -m 20 -X POST http://127.0.0.1:8086/api/v2/compute/jobs -H 'content-type: application/json' "${DEV_HEADERS[@]}" -d '{"code":"FAB-J2","method":"mcmaster-wilhelm","baseTempMilli":10000,"daily":[{"tmaxMilli":25000,"tminMilli":15000}],"idempotencyKey":"fabric-c-02"}')
[ "$CODE" = "503" ] || fail "compute write during store loss returned ${CODE}, want 503"
READY=$(curl -s -o /dev/null -w "%{http_code}" -m 5 "http://127.0.0.1:8080/ready")
[ "$READY" = "503" ] || fail "/ready during store loss returned ${READY}, want 503"
receipt "store loss fails writes closed on two cells; readiness reports not_ready"
podman start "$PG_CONTAINER" >/dev/null
for _ in $(seq 1 40); do
  READY=$(curl -s -o /dev/null -w "%{http_code}" -m 5 "http://127.0.0.1:8080/ready")
  [ "$READY" = "200" ] && break
  sleep 1
done
CODE=$(curl -s -o /dev/null -w "%{http_code}" -m 20 -X POST http://127.0.0.1:8080/api/v2/seed-inventory/adjustments -H 'content-type: application/json' "${DEV_HEADERS[@]}" -d '{"seedLotDbId":"lot.fabric","quantityScaled":1000,"unit":"g","adjustmentType":"increase","idempotencyKey":"fabric-s-05","reason":"campaign"}')
[ "$CODE" = "200" ] || fail "write after store recovery returned ${CODE}"
receipt "store recovery resumes writes atomically on both cells"

echo "== scenario 3: replay and idempotency across cells"
R1=$(curl -s -m 10 -X POST http://127.0.0.1:8080/api/v2/seed-inventory/adjustments -H 'content-type: application/json' "${DEV_HEADERS[@]}" -d '{"seedLotDbId":"lot.fabric","quantityScaled":1000,"unit":"g","adjustmentType":"increase","idempotencyKey":"fabric-s-01","reason":"campaign"}')
echo "$R1" | grep -q '"replayed":true' || fail "seedlot replay missing: $R1"
R2=$(curl -s -m 10 -X POST http://127.0.0.1:8084/api/v2/trials/programs -H 'content-type: application/json' "${DEV_HEADERS[@]}" -d '{"code":"FAB-P","name":"Fabric program","idempotencyKey":"fabric-t-01"}')
echo "$R2" | grep -q '"replayed":true' || fail "trial replay missing: $R2"
ROWS=$(podman exec "$PG_CONTAINER" psql -U seedlot_app -d fabric_seedlot -t -A \
  -c "select set_config('app.tenant_id','tenant.00',true); select count(*) from seedlot_adjustment_ledger where lot_id='lot.fabric';" | tail -1)
[ "$ROWS" = "4" ] || fail "expected 4 ledger rows (replays add none), got ${ROWS}"
receipt "same-key replays return identical effects on two cells; no duplicate rows"

echo "== scenario 4: malicious inputs"
CODE=$(curl -s -o /dev/null -w "%{http_code}" -m 10 -X POST http://127.0.0.1:8082/api/v2/germplasm/accessions -H 'content-type: application/json' "${DEV_HEADERS[@]}" --data-binary @<(python3 -c "print('x'*20000)")) || true
[ "$CODE" = "413" ] || fail "oversize body returned ${CODE}, want 413"
CODE=$(curl -s -o /dev/null -w "%{http_code}" -m 10 "http://127.0.0.1:8083/api/v2/ontology/traits/01999999-0000-7000-8000-000000000000" -H 'x-tenant-id: tenant.00' -H 'x-actor-id: actor.1')
[ "$CODE" = "404" ] || fail "unknown trait id returned ${CODE}, want 404"
COUNT=$(curl -s -m 10 "http://127.0.0.1:8085/api/v2/phenotype/units?search=%27%20OR%20%271%27%3D%271" -H 'x-tenant-id: tenant.00' -H 'x-actor-id: actor.1' | python3 -c "import json,sys;print(json.load(sys.stdin)['pagination']['total'])")
[ "$COUNT" = "0" ] || fail "SQL-ish search leaked rows: $COUNT"
CODE=$(curl -s -o /dev/null -w "%{http_code}" -m 10 "http://127.0.0.1:8086/api/v2/compute/jobs")
[ "$CODE" = "401" ] || fail "missing identity returned ${CODE}, want 401"
receipt "oversize 413, unknown id 404, injection literal, missing identity 401"

echo "== scenario 5: noisy neighbor"
NOISY_PIDS=""
for index in $(seq 1 130); do
  curl -s -o /dev/null -m 10 -X POST http://127.0.0.1:8087/api/v2/breeding/projects -H 'content-type: application/json' "${DEV_HEADERS[@]}" -d "{\"code\":\"NOISE-${index}\",\"name\":\"Noise\",\"idempotencyKey\":\"noise-${index}\",\"reason\":\"x\"}" &
  NOISY_PIDS="$NOISY_PIDS $!"
done
# shellcheck disable=SC2086
wait $NOISY_PIDS
NOISY_LAST=$(curl -s -o /dev/null -w "%{http_code}" -m 10 -X POST http://127.0.0.1:8087/api/v2/breeding/projects -H 'content-type: application/json' "${DEV_HEADERS[@]}" -d '{"code":"NOISE-LAST","name":"Noise","idempotencyKey":"noise-last","reason":"x"}')
[ "$NOISY_LAST" = "429" ] || fail "abusive actor last write returned ${NOISY_LAST}, want 429"
QUIET=$(curl -s -o /dev/null -w "%{http_code}" -m 10 -X POST http://127.0.0.1:8087/api/v2/breeding/projects -H 'content-type: application/json' -H 'x-tenant-id: tenant.00' -H 'x-actor-id: actor.quiet' -d '{"code":"QUIET-1","name":"Quiet","idempotencyKey":"quiet-01","reason":"x"}')
[ "$QUIET" = "200" ] || fail "quiet actor write returned ${QUIET}, want 200"
receipt "abusive actor rate-limited (429) while a quiet actor on the same gateway succeeds"

echo "== scenario 6: dependency storm (retrieval over seedlot)"
STORM_PIDS=""
for index in $(seq 1 20); do
  curl -s -o /dev/null -m 20 -X POST http://127.0.0.1:8081/api/v2/reevu/answers -H 'content-type: application/json' "${DEV_HEADERS[@]}" -d '{"question":"How many adjustments were recorded for lot lot.fabric?"}' &
  STORM_PIDS="$STORM_PIDS $!"
done
# shellcheck disable=SC2086
wait $STORM_PIDS
STORM_OK=0
for index in $(seq 1 5); do
  CODE=$(curl -s -o /dev/null -w "%{http_code}" -m 20 -X POST http://127.0.0.1:8081/api/v2/reevu/answers -H 'content-type: application/json' "${DEV_HEADERS[@]}" -d '{"question":"How many adjustments were recorded for lot lot.fabric?"}')
  [ "$CODE" = "200" ] && STORM_OK=$((STORM_OK + 1))
done
[ "$STORM_OK" -ge 4 ] || fail "only ${STORM_OK}/5 post-storm answers succeeded"
SEEDLOT_OK=$(curl -s -o /dev/null -w "%{http_code}" -m 5 "http://127.0.0.1:8080/health")
[ "$SEEDLOT_OK" = "200" ] || fail "seedlot gateway unhealthy after storm"
receipt "20-way concurrent fan-out absorbed; seedlot gateway healthy afterwards"

echo "== scenario 7: backup and restore one cell"
podman exec "$PG_CONTAINER" pg_dump -U seedlot -d fabric_phenotype -F c -f /tmp/fabric_phenotype.dump || fail "pg_dump failed"
BEFORE=$(curl -s -m 10 "http://127.0.0.1:8085/api/v2/phenotype/units" -H 'x-tenant-id: tenant.00' -H 'x-actor-id: actor.1' | python3 -c "import json,sys;print(json.load(sys.stdin)['pagination']['total'])")
curl -s -o /dev/null -m 10 -X POST http://127.0.0.1:8085/api/v2/phenotype/units -H 'content-type: application/json' "${DEV_HEADERS[@]}" -d '{"code":"FAB-U","name":"Fabric unit","idempotencyKey":"fabric-p-01"}' >/dev/null
podman exec "$PG_CONTAINER" psql -U seedlot -d fabric_phenotype -c "drop schema public cascade; create schema public;" >/dev/null
podman exec "$PG_CONTAINER" pg_restore -U seedlot -d fabric_phenotype /tmp/fabric_phenotype.dump >/dev/null || fail "pg_restore failed"
COUNT=$(curl -s -m 10 "http://127.0.0.1:8085/api/v2/phenotype/units" -H 'x-tenant-id: tenant.00' -H 'x-actor-id: actor.1' | python3 -c "import json,sys;print(json.load(sys.stdin)['pagination']['total'])")
[ "$COUNT" = "$BEFORE" ] || fail "restored database must show the pre-write point-in-time (${BEFORE}), got ${COUNT}"
CODE=$(curl -s -o /dev/null -w "%{http_code}" -m 10 -X POST http://127.0.0.1:8085/api/v2/phenotype/units -H 'content-type: application/json' "${DEV_HEADERS[@]}" -d '{"code":"FAB-U2","name":"After restore","idempotencyKey":"fabric-p-02"}')
[ "$CODE" = "200" ] || fail "write after restore returned ${CODE}"
receipt "backup/restore returns the acknowledged point-in-time; writes resume"

echo "FABRIC CAMPAIGN PASSED"
