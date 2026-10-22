#!/usr/bin/env bash
# Composition probe: one realistic breeding workflow across six existing
# cells using only their frozen public contracts.
#
# Chain: germplasm accessions (parents) -> ontology variable
# (trait+method+scale) -> trial program+study -> phenotype unit (opaque
# germplasmRef/studyRef) + observation (checked unitRef, opaque
# variableRef) -> compute job (opaque sourceRefs) -> breeding project +
# cross (checked projectRef, opaque parents).
#
# Requires: running PostgreSQL (bijmantra-seedlot-postgres) on 127.0.0.1:55432.
# No NATS needed (none of these six gateways drain). Destructive only to its
# own `comp_*` scratch databases.
#
# Exit 0 only when every link composes and every stored ref round-trips.
# A skipped opaque ref or a rejected write is a FINDING about contract
# composition, reported as PROBE FAIL with the exact step.
set -euo pipefail

PG_CONTAINER="${SEEDLOT_PG_CONTAINER:-bijmantra-seedlot-postgres}"
APP="seedlot_app:seedlot_app@127.0.0.1:55432"
DEV_HEADERS=(-H 'x-tenant-id: tenant.00' -H 'x-actor-id: actor.1')

fail() { echo "PROBE FAIL: $1" >&2; exit 1; }
receipt() { echo "  receipt: $1"; }

PIDS=""

cleanup() {
  # shellcheck disable=SC2086
  for pid in $PIDS; do kill "$pid" 2>/dev/null || true; done
  wait 2>/dev/null || true
  for db in comp_germplasm comp_ontology comp_trial comp_phenotype comp_compute comp_breeding; do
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
  local bin="$1" port="$2" db="$3"
  BIJMANTRA_DATABASE_URL="postgres://${APP}/${db}" \
  BIJMANTRA_DEV_TRUST_HEADERS=1 \
  cargo run -p "$bin" --quiet >/tmp/opencode/"$bin".log 2>&1 &
  PIDS="$PIDS $!"
  for _ in $(seq 1 60); do
    if curl -s -m 2 "http://127.0.0.1:${port}/ready" | grep -q '"status":"ready"'; then return 0; fi
    sleep 1
  done
  fail "$bin never became ready (see /tmp/opencode/$bin.log)"
}

# post <url> <json> -> prints body; fails the probe on non-200.
post() {
  local url="$1" json="$2"
  local body code
  body=$(curl -s -m 20 -X POST "$url" -H 'content-type: application/json' \
    "${DEV_HEADERS[@]}" -d "$json" -w '\n%{http_code}')
  code=$(printf '%s' "$body" | tail -1)
  body=$(printf '%s' "$body" | head -n -1)
  [ "$code" = "200" ] || fail "POST $url -> HTTP $code: $(printf '%s' "$body" | head -c 300)"
  printf '%s' "$body"
}

pubid() { python3 -c "import json,sys; print(json.load(sys.stdin)['publicId'])"; }

echo "== prepare scratch databases"
for db in comp_germplasm comp_ontology comp_trial comp_phenotype comp_compute comp_breeding; do
  mkdb "$db"
done

echo "== boot six gateways"
cd "$(dirname "$0")/.."
start_gateway bij-gateway-germplasm 8082 comp_germplasm
start_gateway bij-gateway-ontology 8083 comp_ontology
start_gateway bij-gateway-trial 8084 comp_trial
start_gateway bij-gateway-phenotype 8085 comp_phenotype
start_gateway bij-gateway-compute 8086 comp_compute
start_gateway bij-gateway-breeding 8087 comp_breeding
echo "  six gateways ready"

echo "== link 1: germplasm parents"
PUB_M=$(post http://127.0.0.1:8082/api/v2/germplasm/accessions '{"accessionNumber":"COMP-M","genus":"Oryza","species":"sativa","idempotencyKey":"comp-g-01"}' | pubid)
PUB_F=$(post http://127.0.0.1:8082/api/v2/germplasm/accessions '{"accessionNumber":"COMP-F","genus":"Oryza","species":"sativa","idempotencyKey":"comp-g-02"}' | pubid)
receipt "mother + father accessions: $PUB_M $PUB_F"

echo "== link 2: ontology variable (trait+method+scale)"
PUB_T=$(post http://127.0.0.1:8083/api/v2/ontology/traits '{"code":"COMP-T","name":"Composition height","traitClass":"Morphological","idempotencyKey":"comp-o-01"}' | pubid)
PUB_MDM=$(post http://127.0.0.1:8083/api/v2/ontology/methods '{"code":"COMP-MDM","name":"Ruler","methodClass":"Measurement","idempotencyKey":"comp-o-02"}' | pubid)
PUB_S=$(post http://127.0.0.1:8083/api/v2/ontology/scales '{"code":"COMP-S","name":"Centimeters","datatype":"numeric","unit":"cm","idempotencyKey":"comp-o-03"}' | pubid)
PUB_V=$(post http://127.0.0.1:8083/api/v2/ontology/variables "{\"code\":\"COMP-V\",\"name\":\"Height var\",\"traitId\":\"$PUB_T\",\"methodId\":\"$PUB_MDM\",\"scaleId\":\"$PUB_S\",\"idempotencyKey\":\"comp-o-04\"}" | pubid)
receipt "variable $PUB_V binds trait+method+scale"

echo "== link 3: trial program + study"
PUB_P=$(post http://127.0.0.1:8084/api/v2/trials/programs '{"code":"COMP-P","name":"Composition program","idempotencyKey":"comp-t-01"}' | pubid)
PUB_TRIAL=$(post http://127.0.0.1:8084/api/v2/trials/trials "{\"code\":\"COMP-TR\",\"name\":\"Composition trial\",\"programId\":\"$PUB_P\",\"idempotencyKey\":\"comp-t-02\"}" | pubid)
receipt "study $PUB_TRIAL under program $PUB_P"

echo "== link 4: phenotype unit + observation (cross-cell refs)"
PUB_U=$(post http://127.0.0.1:8085/api/v2/phenotype/units "{\"code\":\"COMP-U\",\"name\":\"Plot 1\",\"germplasmRef\":\"$PUB_M\",\"studyRef\":\"$PUB_TRIAL\",\"idempotencyKey\":\"comp-p-01\"}" | pubid)
PUB_O=$(post http://127.0.0.1:8085/api/v2/phenotype/observations "{\"code\":\"COMP-O\",\"variableRef\":\"$PUB_V\",\"unitRef\":\"$PUB_U\",\"value\":\"142\",\"idempotencyKey\":\"comp-p-02\"}" | pubid)
receipt "observation $PUB_O carries ontology variable + in-tenant unit"

echo "== link 5: compute job over the observation"
PUB_J=$(post http://127.0.0.1:8086/api/v2/compute/jobs "{\"code\":\"COMP-J\",\"method\":\"mcmaster-wilhelm\",\"baseTempMilli\":10000,\"daily\":[{\"tmaxMilli\":25000,\"tminMilli\":15000}],\"sourceRefs\":[\"$PUB_O\"],\"idempotencyKey\":\"comp-c-01\"}" | pubid)
receipt "compute job $PUB_J cites observation $PUB_O"

echo "== link 6: breeding project + cross (opaque parents)"
PUB_B=$(post http://127.0.0.1:8087/api/v2/breeding/projects '{"code":"COMP-B","name":"Composition block","idempotencyKey":"comp-b-01"}' | pubid)
PUB_X=$(post http://127.0.0.1:8087/api/v2/breeding/crosses "{\"code\":\"COMP-X\",\"name\":\"M x F\",\"projectRef\":\"$PUB_B\",\"femaleParent\":\"$PUB_M\",\"maleParent\":\"$PUB_F\",\"idempotencyKey\":\"comp-b-02\"}" | pubid)
receipt "cross $PUB_X binds project + both germplasm parents"

echo "== verify: stored refs round-trip"
CHECK=$(curl -s -m 10 "http://127.0.0.1:8085/api/v2/phenotype/observations/$PUB_O" "${DEV_HEADERS[@]}")
[ "$(printf '%s' "$CHECK" | python3 -c "import json,sys; d=json.load(sys.stdin); print(d['variableRef'], d['unitRef'])")" = "$PUB_V $PUB_U" ] \
  || fail "observation refs did not round-trip: $CHECK"
CHECK=$(curl -s -m 10 "http://127.0.0.1:8086/api/v2/compute/jobs/$PUB_J" "${DEV_HEADERS[@]}")
[ "$(printf '%s' "$CHECK" | python3 -c "import json,sys; print(json.load(sys.stdin)['sourceRefs'])")" = "['$PUB_O']" ] \
  || fail "compute sourceRefs did not round-trip: $CHECK"
CHECK=$(curl -s -m 10 "http://127.0.0.1:8087/api/v2/breeding/crosses/$PUB_X" "${DEV_HEADERS[@]}")
[ "$(printf '%s' "$CHECK" | python3 -c "import json,sys; d=json.load(sys.stdin); print(d['projectRef'], d['femaleParent'], d['maleParent'])")" = "$PUB_B $PUB_M $PUB_F" ] \
  || fail "cross refs did not round-trip: $CHECK"
receipt "observation, compute, and cross refs all round-trip verbatim"

echo "COMPOSITION PROBE PASSED"
