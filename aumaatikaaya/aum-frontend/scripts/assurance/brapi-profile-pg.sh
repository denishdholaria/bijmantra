#!/usr/bin/env bash
set -euo pipefail

if [[ $# -eq 1 && ( "$1" == browser-passport || "$1" == passport-restart || "$1" == browser-plate || "$1" == browser-lineage || "$1" == search-roles ) ]]; then
  scenario=$1
else
  if [[ $# -lt 1 || $# -gt 2 || ! -f "$1" ]]; then
    printf 'Supply browser-passport, passport-restart, browser-plate, browser-lineage, search-roles, or a pinned BrAPI v2.1 OpenAPI JSON file and optionally passport, browser, reference-browser, seed-lot-exchange, or vcf-limits.\n' >&2
    exit 2
  fi
  scenario=${2:-compatibility}
  spec=$(realpath -- "$1")
fi
passport_config=playwright.seedbank-pilot.config.ts
if [[ "$scenario" == passport-restart ]]; then
  scenario=browser-passport
  passport_config=playwright.passport-restart.config.ts
  # Empty means core only. Unset means every populated optional field.
  export AUM_BRAPI_GERMPLASM_OPTIONAL_FIELDS=''
fi
case "$scenario" in
  passport|browser-passport) export AUM_BRAPI_GERMPLASM_PROFILE=1 ;;
  compatibility|browser|browser-plate|browser-lineage|reference-browser|seed-lot-exchange|vcf-limits|search-roles) export AUM_BRAPI_GERMPLASM_PROFILE=0 ;;
  *) printf 'Expected compatibility, passport, browser, browser-passport, browser-plate, browser-lineage, reference-browser, seed-lot-exchange, vcf-limits, or search-roles.\n' >&2; exit 2 ;;
esac
export AUM_BRAPI_SEED_LOT_TRANSACTIONS=0
export AUM_BRAPI_SEED_LOT_TRANSACTION_WRITES=0
if [[ "$scenario" == seed-lot-exchange ]]; then
  AUM_BRAPI_SEED_LOT_TRANSACTIONS=1
  AUM_BRAPI_SEED_LOT_TRANSACTION_WRITES=1
fi
export BRAPI_VCF_LIMITS=0
if [[ "$scenario" == vcf-limits ]]; then BRAPI_VCF_LIMITS=1; fi
script_dir=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
backend=$(cd "$script_dir/../../../aum-backend" && pwd)
frontend=$(cd "$script_dir/../.." && pwd)
scratch=$(mktemp -d /tmp/aum-brapi-profile.XXXXXX)
db=aum_seedbank_pilot_passport_profile
if [[ "$scenario" == browser-plate ]]; then db=aum_plates_pilot_assurance; fi
if [[ "$scenario" == browser-lineage ]]; then db=aum_cross_lineage_pilot_assurance; fi
password=$(openssl rand -hex 24)
api=''
review_api=''
web=''
started=false

stop_review_api() {
  if [[ -n "$review_api" ]]; then
    kill -TERM "$review_api" 2>/dev/null || true
    wait "$review_api" 2>/dev/null || true
    review_api=''
  fi
}

cleanup() {
  stop_review_api
  if [[ -n "$web" ]]; then
    kill -TERM -- "-$web" 2>/dev/null || true
    wait "$web" 2>/dev/null || true
  fi
  if [[ -n "$api" ]]; then
    kill -TERM "$api" 2>/dev/null || true
    wait "$api" 2>/dev/null || true
  fi
  if "$started"; then
    pg_ctl -D "$scratch/data" -m immediate -w stop >/dev/null || return
  fi
  rm -r -- "$scratch"
}
trap cleanup EXIT
trap 'exit 130' INT
trap 'exit 143' TERM

read -r dbport apiport webport reviewport < <(python3 - <<'PY'
import socket
with socket.socket() as database, socket.socket() as api, socket.socket() as web, socket.socket() as review:
    for listener in (database, api, web, review):
        listener.bind(("127.0.0.1", 0))
    print(database.getsockname()[1], api.getsockname()[1], web.getsockname()[1], review.getsockname()[1])
PY
)

(cd "$backend" && cargo build --offline --locked -p aum-wiring --bins)
export PATH="$(pg_config --bindir):$PATH"
pg_ctl --version
initdb -D "$scratch/data" -U bootstrap --auth-local=trust --auth-host=scram-sha-256 --no-locale --encoding=UTF8 >/dev/null
pg_ctl -D "$scratch/data" -l "$scratch/postgres.log" -o "-h 127.0.0.1 -p $dbport -k $scratch" -w start >/dev/null
started=true

export PGHOST="$scratch" PGPORT="$dbport" PGUSER=bootstrap
unset PGHOSTADDR PGSERVICE
psql -X -d postgres -v ON_ERROR_STOP=1 -v password="$password" -v database="$db" <<'SQL'
CREATE ROLE aum_migrator LOGIN NOSUPERUSER BYPASSRLS PASSWORD :'password';
CREATE ROLE aum_runtime LOGIN NOSUPERUSER NOBYPASSRLS PASSWORD :'password';
CREATE ROLE aum_worker LOGIN NOSUPERUSER BYPASSRLS PASSWORD :'password';
CREATE DATABASE :"database" OWNER aum_migrator;
SQL

export PGDATABASE="$db"
export WORKER_DATABASE_URL="postgresql://aum_worker:$password@127.0.0.1:$dbport/$db"
export AUM_ENV=development AUM_AUTH_MODE=local JWT_SECRET
JWT_SECRET=$(openssl rand -hex 32)
migration_url="postgresql://aum_migrator:$password@127.0.0.1:$dbport/$db"
runtime_url="postgresql://aum_runtime:$password@127.0.0.1:$dbport/$db"
if ! env -i PATH="$PATH" AUM_ENV=production MIGRATOR_DATABASE_URL="$migration_url" \
  "$backend/target/debug/migrate" >"$scratch/migrate.log" 2>&1; then
  tail -n 35 "$scratch/migrate.log" >&2
  exit 1
fi
psql -X -v ON_ERROR_STOP=1 -f "$backend/scripts/provision_roles.sql" >/dev/null
if [[ "$scenario" == search-roles ]]; then
  cd "$backend"
  APP_DATABASE_URL="$runtime_url" cargo test --offline --locked -p aum-search --test pg_restricted -- --ignored
  exit
fi
export DATABASE_URL="$runtime_url" AUM_RUN_MIGRATIONS=false AUM_BIND_ADDR="127.0.0.1:$apiport"
"$backend/target/debug/aum-wiring" >"$scratch/api.log" 2>&1 &
api=$!

export BRAPI_FIXTURE_URL="http://127.0.0.1:$apiport"
wait_http() {
  local url=$1 child=$2 log=$3
  for (( attempt=0; attempt<45; attempt++ )); do
    kill -0 "$child" 2>/dev/null || break
    if curl --noproxy '*' -fsS --max-time 2 "$url" >/dev/null 2>&1; then return; fi
    sleep 1
  done
  tail -n 30 "$log" >&2
  return 1
}
restore_fixture() {
  local restore_db=$1
  pg_dump -Fc -d "$db" -f "$scratch/pilot.dump"
  psql -X -d postgres -v ON_ERROR_STOP=1 -c "CREATE DATABASE $restore_db OWNER aum_migrator" >/dev/null
  pg_restore -d "$restore_db" --exit-on-error "$scratch/pilot.dump"
  psql -X -d postgres -v ON_ERROR_STOP=1 -c "ALTER DATABASE $db WITH ALLOW_CONNECTIONS false" >/dev/null
  export DATABASE_URL="postgresql://aum_runtime:$password@127.0.0.1:$dbport/$restore_db"
  export WORKER_DATABASE_URL="postgresql://aum_worker:$password@127.0.0.1:$dbport/$restore_db"
}
wait_http "$BRAPI_FIXTURE_URL/health" "$api" "$scratch/api.log"
if [[ "$scenario" == seed-lot-exchange ]]; then
  export BRAPI_SEED_LOT_EXCHANGE_STATE="$scratch/seed-lot-exchange.json"
  umask 077
  python3 -B "$script_dir/brapi-profile-client.py" "$spec"
  kill -TERM "$api"
  wait "$api" || true
  api=''
  restore_fixture aum_seedlot_exchange_restore
  pg_ctl -D "$scratch/data" -m fast -w restart >/dev/null
  "$backend/target/debug/aum-wiring" >"$scratch/api-restart.log" 2>&1 &
  api=$!
  wait_http "$BRAPI_FIXTURE_URL/health" "$api" "$scratch/api-restart.log"
  python3 -B "$script_dir/brapi-profile-client.py" "$spec"
elif [[ "$scenario" == reference-browser ]]; then
  export BRAPI_REFERENCE_BROWSER_STATE="$scratch/reference-catalog.json"
  export BRAPI_OPENING_REVIEW_DIR="$scratch/opening-review"
  mkdir -m 700 "$BRAPI_OPENING_REVIEW_DIR"
  python3 -B "$script_dir/brapi-profile-client.py" "$spec"
  kill -TERM "$api"
  wait "$api" || true
  api=''
  printf 'Restoring the reference fixture and restarting PostgreSQL.\n'
  restore_fixture aum_seedlot_reference_restore
  pg_ctl -D "$scratch/data" -m fast -w restart >/dev/null
  restored_scope=$(psql -XAt -v ON_ERROR_STOP=1 -d "$DATABASE_URL" <<'SQL'
SELECT current_user = 'aum_runtime' AND NOT rolsuper AND NOT rolbypassrls,
       (SELECT count(*) FROM pg_class
        WHERE oid IN ('public.seed_lots'::regclass, 'public.seedbank_inventory'::regclass,
                      'public.accessions'::regclass, 'public.seedbank_vaults'::regclass)
          AND relrowsecurity AND relforcerowsecurity),
       (SELECT count(*) FROM public.seed_lots),
       (SELECT count(*) FROM public.seedbank_inventory),
       (SELECT count(*) FROM public.accessions),
       (SELECT count(*) FROM public.seedbank_vaults)
FROM pg_roles WHERE rolname = current_user;
SQL
  )
  if [[ "$restored_scope" != 't|4|0|0|0|0' ]]; then
    printf 'Unexpected runtime role or row visibility on restored inventory.\n' >&2
    exit 1
  fi
  mkdir -m 700 "$scratch/restored-reviews"
  for expected in "$BRAPI_OPENING_REVIEW_DIR"/*.csv; do
    scope=${expected##*/}
    tenant=${scope%.csv}
    review_dir=$(PILOT_RESTORE_DATABASE_URL="$DATABASE_URL" \
      python3 "$backend/scripts/export_seed_lot_opening_review.py" \
      --tenant-id "$tenant" --restore-id aum_seedlot_reference_restore \
      --output-root "$scratch/restored-reviews")
    cmp "$expected" "$review_dir/seed-lot-opening-review.csv"
    (cd "$review_dir" && sha256sum --strict -c SHA256SUMS >/dev/null)
    python3 - "$review_dir" "$tenant" "$expected" <<'PY'
import csv
import json
import stat
import sys
from datetime import datetime, timedelta
from pathlib import Path

review_dir, tenant, original = sys.argv[1:]
review = Path(review_dir)
assert {path.name for path in review.iterdir()} == {
    "seed-lot-opening-review.csv", "review.json", "SHA256SUMS",
}
assert stat.S_IMODE(review.stat().st_mode) == 0o700
assert all(stat.S_IMODE(path.stat().st_mode) == 0o600 for path in review.iterdir())
metadata = json.loads((review / "review.json").read_text(encoding="utf-8"))
with open(original, newline="", encoding="utf-8") as file:
    assert metadata["record_count"] == sum(1 for _ in csv.DictReader(file))
assert metadata["tenant_id"] == tenant
assert metadata["restore_id"] == "aum_seedlot_reference_restore"
assert datetime.fromisoformat(metadata["exported_at"]).utcoffset() == timedelta(0)
PY
  done
  cp -a "$review_dir" "$scratch/changed-review"
  printf '\n' >>"$scratch/changed-review/seed-lot-opening-review.csv"
  if (cd "$scratch/changed-review" && sha256sum --strict -c SHA256SUMS >/dev/null 2>&1); then
    printf 'Unexpected checksum success after changing a worksheet.\n' >&2
    exit 1
  fi
  mkdir -m 700 "$scratch/failed-reviews"
  if PILOT_RESTORE_DATABASE_URL="${DATABASE_URL%/*}/aum_seedlot_nonexistent_fixture" \
      python3 "$backend/scripts/export_seed_lot_opening_review.py" \
      --tenant-id "$tenant" --restore-id missing_fixture --output-root "$scratch/failed-reviews" \
      >"$scratch/failed-review.log" 2>&1; then
    printf 'Unexpected stocktake export success for a missing restore.\n' >&2
    exit 1
  fi
  if [[ -n $(find "$scratch/failed-reviews" -mindepth 1 -print -quit) ]]; then
    printf 'Stocktake export left partial files after a failed connection.\n' >&2
    exit 1
  fi
  printf 'Verified private stocktake exports for both tenants and the empty scope after restore, checksum mismatch detection, and cleanup after a failed export.\n'
  "$backend/target/debug/aum-wiring" >"$scratch/api-restart.log" 2>&1 &
  api=$!
  wait_http "$BRAPI_FIXTURE_URL/health" "$api" "$scratch/api-restart.log"
  BRAPI_REFERENCE_RESTORE_CHECK=1 python3 -B "$script_dir/brapi-profile-client.py" "$spec"
elif [[ "$scenario" != browser && "$scenario" != browser-passport && "$scenario" != browser-plate && "$scenario" != browser-lineage ]]; then
  python3 -B "$script_dir/brapi-profile-client.py" "$spec"
  exit
fi

export SEEDBANK_PILOT_BASE_URL="http://127.0.0.1:$webport"
setsid env -u DATABASE_URL -u WORKER_DATABASE_URL -u JWT_SECRET \
  AUM_DEV_API_TARGET="$BRAPI_FIXTURE_URL" VITE_AUTH_PROVIDER=local VITE_API_URL="$SEEDBANK_PILOT_BASE_URL" \
  VITE_API_BASE_URL="$SEEDBANK_PILOT_BASE_URL" AUM_MODULE_ASSURANCE=0 \
  bash -c 'cd "$1" && exec bun run dev --host 127.0.0.1 --port "$2" --strictPort' \
  _ "$frontend" "$webport" >"$scratch/web.log" 2>&1 &
web=$!
wait_http "$SEEDBANK_PILOT_BASE_URL/login" "$web" "$scratch/web.log"
cd "$frontend/e2e"
if [[ "$scenario" == reference-browser ]]; then
  export REFERENCE_PILOT_BASE_URL="$SEEDBANK_PILOT_BASE_URL"
  bun run test --config=playwright.reference-catalog.config.ts --output=test-results/reference-catalog-restart
  exit
fi
if [[ "$scenario" == seed-lot-exchange ]]; then
  export REFERENCE_PILOT_BASE_URL="$SEEDBANK_PILOT_BASE_URL"
  bun run test --config=playwright.reference-catalog.config.ts --output=test-results/seed-lot-exchange --grep 'moves stock between two lots'
  kill -TERM "$api"
  wait "$api" || true
  AUM_BRAPI_SEED_LOT_TRANSACTION_WRITES=0 "$backend/target/debug/aum-wiring" >"$scratch/api-read-only.log" 2>&1 &
  api=$!
  wait_http "$BRAPI_FIXTURE_URL/health" "$api" "$scratch/api-read-only.log"
  BRAPI_SEED_LOT_READ_ONLY_CHECK=1 python3 -B "$script_dir/brapi-profile-client.py" "$spec"
  exit
fi
if [[ "$scenario" == browser-lineage ]]; then
  export LINEAGE_PILOT_BASE_URL="$SEEDBANK_PILOT_BASE_URL" LINEAGE_PILOT_DATABASE_URL="$runtime_url"
  export LINEAGE_PILOT_STATE="$scratch/lineage.json" LINEAGE_PILOT_PASSWORD
  LINEAGE_PILOT_PASSWORD=$(openssl rand -hex 24)
  bun run test --config=playwright.cross-lineage.config.ts --output=test-results/cross-lineage --grep-invert 'after restart'
  kill -TERM "$api"
  wait "$api" || true
  pg_ctl -D "$scratch/data" -m fast -w restart
  "$backend/target/debug/aum-wiring" >"$scratch/api-restart.log" 2>&1 &
  api=$!
  wait_http "$BRAPI_FIXTURE_URL/health" "$api" "$scratch/api-restart.log"
  bun run test --config=playwright.cross-lineage.config.ts --output=test-results/cross-lineage-restart --grep 'after restart'
  exit
fi
if [[ "$scenario" == browser-plate ]]; then
  export PLATE_PILOT_BASE_URL="$SEEDBANK_PILOT_BASE_URL" PLATE_PILOT_DATABASE_URL="$runtime_url"
  export PLATE_PILOT_STATE="$scratch/plate-state.json" PLATE_MAP_PILOT_STATE="$scratch/plate-map.json"
  bun run test --config=playwright.plate-registry.config.ts --output=test-results/plate-map --grep-invert 'after the API restart'
  kill -TERM "$api"
  wait "$api" || true
  pg_ctl -D "$scratch/data" -m fast -w restart
  "$backend/target/debug/aum-wiring" >"$scratch/api-restart.log" 2>&1 &
  api=$!
  wait_http "$BRAPI_FIXTURE_URL/health" "$api" "$scratch/api-restart.log"
  bun run test --config=playwright.plate-registry.config.ts --output=test-results/plate-map-restart --grep 'after the API restart'
  exit
fi
# Preserve full and restricted browser evidence independently.
passport_output=test-results/accession-passports
if [[ "$passport_config" == playwright.passport-restart.config.ts ]]; then
  passport_output=test-results/accession-passports-core
elif [[ "$scenario" == browser-passport && -v AUM_BRAPI_GERMPLASM_OPTIONAL_FIELDS ]]; then
  passport_output=test-results/accession-passports-restricted
fi
unset SEEDBANK_REVIEW_API
export SEEDBANK_PILOT_DATABASE_URL="$runtime_url" SEEDBANK_PILOT_PASSPORT_PROFILE="$AUM_BRAPI_GERMPLASM_PROFILE"
if [[ "$scenario" == browser-passport ]]; then
  # Exercise a projection change between preview and commit on the same disposable database.
  export SEEDBANK_REVIEW_API="http://127.0.0.1:$reviewport"
  # For the restricted field fixture, change only the optional fields.
  # For the full profile, change to the compatibility projection instead.
  review_profile=0
  if [[ "${AUM_BRAPI_GERMPLASM_OPTIONAL_FIELDS:-}" == genus,countryOfOriginCode ]]; then
    review_profile=1
  fi
  env -u AUM_BRAPI_GERMPLASM_OPTIONAL_FIELDS AUM_BIND_ADDR="127.0.0.1:$reviewport" AUM_BRAPI_GERMPLASM_PROFILE="$review_profile" \
    "$backend/target/debug/aum-wiring" >"$scratch/review-api.log" 2>&1 &
  review_api=$!
  wait_http "$SEEDBANK_REVIEW_API/health" "$review_api" "$scratch/review-api.log"
  export SEEDBANK_PILOT_RESTART_STATE="$scratch/restart.json" SEEDBANK_PILOT_TEST_PASSWORD
  SEEDBANK_PILOT_TEST_PASSWORD=$(openssl rand -hex 24)
fi
bun run test --config="$passport_config" --output="$passport_output" \
  --grep-invert 'after API restart'
stop_review_api
unset SEEDBANK_REVIEW_API
if [[ "$scenario" == browser-passport ]]; then
  kill -TERM "$api"
  wait "$api" || true
  api=''
  printf 'Restarting PostgreSQL and the API before recovering the Seed Bank import.\n'
  pg_ctl -D "$scratch/data" -m fast -w restart >/dev/null
  "$backend/target/debug/aum-wiring" >"$scratch/api-restart.log" 2>&1 &
  api=$!
  wait_http "$BRAPI_FIXTURE_URL/health" "$api" "$scratch/api-restart.log"
  bun run test --config="$passport_config" --output="$passport_output-restart" \
    --grep 'after API restart'

  kill -TERM "$api"
  wait "$api" || true
  api=''
  printf 'Restoring the Seed Bank backup into a second isolated database.\n'
  restore_fixture aum_seedbank_pilot_passport_restore
  export SEEDBANK_PILOT_DATABASE_URL="$DATABASE_URL"
  "$backend/target/debug/aum-wiring" >"$scratch/api-restore.log" 2>&1 &
  api=$!
  wait_http "$BRAPI_FIXTURE_URL/health" "$api" "$scratch/api-restore.log"
  bun run test --config="$passport_config" --output="$passport_output-restore" \
    --grep 'after API restart'
fi
