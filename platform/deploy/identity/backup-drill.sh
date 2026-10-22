#!/usr/bin/env bash
# Identity cell backup/restore drill.
#
# Proves a backup is actually restorable, not merely that pg_dump exited 0.
# Dumps the live identity database, restores it into a scratch database,
# boots a second Zitadel against the restored copy, and authenticates on it.
#
# Usage: ./backup-drill.sh [--keep]
set -euo pipefail

cd "$(dirname "${BASH_SOURCE[0]}")"
source .env
source .bootstrap.env 2>/dev/null || true

KEEP=false
[[ "${1:-}" == "--keep" ]] && KEEP=true

COMPOSE=(podman compose -p bijmantra-identity -f compose.zitadel.yaml
         --podman-args=--cgroup-manager=cgroupfs)
PG=bijmantra-identity_postgres_1
TEST_CONTAINER=bijmantra-identity-restore-test
TEST_DB=zitadel_restore_test
STAMP="$(date -u +%Y%m%dT%H%M%SZ)"
DUMP="identity-backup-$STAMP.dump"

cleanup() {
  if [[ "$KEEP" == false ]]; then
    podman rm -f "$TEST_CONTAINER" >/dev/null 2>&1 || true
    podman exec "$PG" psql -U postgres -d postgres -tAc \
      "drop database if exists $TEST_DB" >/dev/null 2>&1 || true
  fi
}
trap cleanup EXIT

echo "==> 1/5 dump live identity database -> $DUMP"
podman exec "$PG" pg_dump -U postgres -d zitadel -Fc > "$DUMP"
echo "    size: $(du -h "$DUMP" | cut -f1)"

echo "==> 2/5 restore into scratch database $TEST_DB"
podman exec "$PG" psql -U postgres -d postgres -tAc \
  "drop database if exists $TEST_DB" >/dev/null
podman exec "$PG" psql -U postgres -d postgres -tAc \
  "create database $TEST_DB" >/dev/null
cat "$DUMP" | podman exec -i "$PG" pg_restore -U postgres -d "$TEST_DB"

count() {
  podman exec "$PG" psql -U postgres -d "$1" -tAc \
    "select (select count(*) from projections.projects4)||' projects / '||(select count(*) from projections.project_roles4)||' roles / '||(select count(*) from projections.login_names3_users)||' login names'"
}
LIVE="$(count zitadel)"
RESTORED="$(count "$TEST_DB")"
echo "    live:     $LIVE"
echo "    restored: $RESTORED"
[[ "$LIVE" == "$RESTORED" ]] || { echo "ROW COUNTS DIFFER" >&2; exit 1; }

echo "==> 3/5 boot a second Zitadel against the restored copy"
podman rm -f "$TEST_CONTAINER" >/dev/null 2>&1 || true
podman --cgroup-manager=cgroupfs run -d --name "$TEST_CONTAINER" \
  --network bijmantra-identity -p 127.0.0.1:18090:8080 --user 0 \
  -e ZITADEL_PORT=8080 -e ZITADEL_EXTERNALDOMAIN=localhost \
  -e ZITADEL_EXTERNALPORT=18090 -e ZITADEL_EXTERNALSECURE=false \
  -e ZITADEL_TLS_ENABLED=false \
  -e "ZITADEL_DATABASE_POSTGRES_DSN=postgresql://postgres:${ZITADEL_DB_PASSWORD}@10.89.0.50:5432/${TEST_DB}?sslmode=disable" \
  ghcr.io/zitadel/zitadel@sha256:15543f7a80c3e37905fe8c7db56af7ed2a9ece256704322c1449d7e8453afdab \
  start --masterkey "$ZITADEL_MASTERKEY" >/dev/null

for _ in $(seq 1 40); do
  code=$(curl -s -o /dev/null -w "%{http_code}" -H "Host: localhost:18090" \
    http://127.0.0.1:18090/.well-known/openid-configuration || true)
  [[ "$code" == "200" ]] && break
  sleep 3
done
[[ "$code" == "200" ]] || { echo "restored instance never became ready" >&2; exit 1; }
echo "    discovery: 200"

echo "==> 4/5 authenticate on the restored instance"
TOKEN_JSON=$(curl -s -H "Host: localhost:18090" -X POST \
  http://127.0.0.1:18090/oauth/v2/token \
  --data-urlencode "grant_type=client_credentials" \
  --data-urlencode "client_id=${ZITADEL_MATRIX_USER:-spike-matrix}" \
  --data-urlencode "client_secret=${ZITADEL_MATRIX_SECRET:?run bootstrap.sh first}" \
  --data-urlencode "scope=openid")
echo "$TOKEN_JSON" | python3 -c "
import json, sys, base64
d = json.load(sys.stdin)
if 'access_token' not in d:
    raise SystemExit('auth failed on restored instance: ' + json.dumps(d)[:200])
at = d['access_token']
p = at.split('.')[1]; p += '=' * (-len(p) % 4)
c = json.loads(base64.urlsafe_b64decode(p))
print('    issued JWT for sub', c['sub'], '| ttl', c['exp'] - c['iat'], 's')
"

echo "==> 5/5 drop drill artifacts"
echo "PASS: backup restores and authenticates. Dump kept at $DUMP"