#!/usr/bin/env bash
set -euo pipefail

case "${1-}" in
  fieldbook) scenario='two teammates can record' ;;
  batch) scenario='one batch saves a representative 24-reading field sheet' ;;
  references) scenario='pilot users can edit breeding records' ;;
  layout) scenario='imports an atomic plot layout' ;;
  synthetic-cotton) scenario='accepts the synthetic cotton scientist workflow' ;;
  variables) scenario='records plant height with a standardized variable' ;;
  exchange|pilot|pilot-oidc|pilot-extended) scenario='exchanges a BrAPI fieldbook batch' ;;
  pilot-upgrade) scenario='creates linked records on the earlier release' ;;
  events) scenario='records an attributed plot event' ;;
  images) scenario='reports that plot images are quarantined' ;;
  image-uploads) scenario='reserves a plot image when object storage denies the upload' ;;
  *) printf 'Select fieldbook, batch, references, layout, variables, synthetic-cotton, exchange, events, images, image-uploads, pilot, pilot-oidc, pilot-extended, or pilot-upgrade.\n' >&2; exit 2 ;;
esac

frontend=$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)
backend="$frontend/../aum-backend"
api_backend="$backend"
if [[ "$1" == pilot-upgrade ]]; then
  if [[ $# -ne 2 || ! -x "$2/target/debug/migrate" || ! -x "$2/target/debug/aum-wiring" || ! -f "$2/scripts/provision_roles.sql" ]]; then
    printf 'Supply the built historical backend directory documented in the upgrade rehearsal.\n' >&2
    exit 2
  fi
  api_backend=$(cd "$2" && pwd)
  if [[ "$api_backend" == "$(cd "$backend" && pwd)" ]]; then
    printf 'Supply a separate historical backend directory.\n' >&2
    exit 2
  fi
fi
scratch=$(mktemp -d /tmp/aum-assurance-field.XXXXXX)
database=aum_breeding_isolation_assurance
database_password=$(openssl rand -hex 24)
jwt_secret=$(openssl rand -hex 32)
api=''
web=''
started=false
export PATH="$(pg_config --bindir):$PATH"
output="$scratch/results"
provisioned=false
runtime_role=assurance
worker_role=assurance_worker
migrate_at_startup=true
passport_profile=0
export BREEDING_LINKED_PILOT=0
export BREEDING_EXTENDED_PILOT=0
if [[ "$1" == fieldbook || "$1" == references || "$1" == layout || "$1" == variables || "$1" == synthetic-cotton || "$1" == exchange || "$1" == events || "$1" == images || "$1" == image-uploads || "$1" == pilot* ]]; then
  provisioned=true
  runtime_role=aum_runtime
  worker_role=aum_worker
  migrate_at_startup=false
  if [[ "$1" == fieldbook ]]; then
    output="$frontend/e2e/test-results/fieldbook-creation"
    export BREEDING_FIELD_CREATION_STATE="$scratch/fieldbook-creation.json"
  elif [[ "$1" == references ]]; then
    output="$frontend/e2e/test-results/study-references"
    export BRAPI_SEARCH_SYNC_MAX_RESULTS=1
  elif [[ "$1" == layout ]]; then
    output="$frontend/e2e/test-results/plot-layout"
    export BREEDING_LAYOUT_STATE="$scratch/layout-state.json" BREEDING_LAYOUT_PASSWORD
    BREEDING_LAYOUT_PASSWORD=$(openssl rand -hex 24)
  elif [[ "$1" == synthetic-cotton ]]; then
    output="$frontend/e2e/test-results/synthetic-cotton"
  elif [[ "$1" == variables ]]; then
    output="$frontend/e2e/test-results/standard-variables"
  elif [[ "$1" == events ]]; then
    output="$frontend/e2e/test-results/plot-events"
    export BREEDING_EVENTS_STATE="$scratch/events-state.json" BREEDING_EVENTS_PASSWORD
    BREEDING_EVENTS_PASSWORD=$(openssl rand -hex 24)
  elif [[ "$1" == images ]]; then
    output="$frontend/e2e/test-results/plot-images-quarantine"
    export BREEDING_IMAGE_STATE="$scratch/images-state.json" BREEDING_IMAGE_PASSWORD
    BREEDING_IMAGE_PASSWORD=$(openssl rand -hex 24)
  elif [[ "$1" == image-uploads ]]; then
    output="$frontend/e2e/test-results/plot-image-uploads"
    export BREEDING_PLOT_IMAGE_STATE="$scratch/plot-image-state.json" BREEDING_PLOT_IMAGE_PASSWORD
    BREEDING_PLOT_IMAGE_PASSWORD=$(openssl rand -hex 24)
  elif [[ "$1" == pilot-upgrade ]]; then
    output="$frontend/e2e/test-results/plant-sciences-upgrade"
    passport_profile=1
    export BREEDING_UPGRADE_STATE="$scratch/upgrade-state.json" BREEDING_UPGRADE_PASSWORD
    BREEDING_UPGRADE_PASSWORD=$(openssl rand -hex 24)
  else
    output="$frontend/e2e/test-results/fieldbook-exchange"
    if [[ "$1" == pilot* ]]; then
      output="$frontend/e2e/test-results/linked-plant-sciences-pilot"
      passport_profile=1
      BREEDING_LINKED_PILOT=1
      if [[ "$1" == pilot-oidc ]]; then
        output="$frontend/e2e/test-results/linked-plant-sciences-oidc"
      elif [[ "$1" == pilot-extended ]]; then
        output="$frontend/e2e/test-results/extended-plant-sciences-pilot"
        BREEDING_EXTENDED_PILOT=1
      fi
    fi
    export BREEDING_EXCHANGE_STATE="$scratch/exchange-state.json" BREEDING_EXCHANGE_PASSWORD
    BREEDING_EXCHANGE_PASSWORD=$(openssl rand -hex 24)
  fi
fi

cleanup() {
  if [[ -n "$web" ]]; then kill -TERM -- "-$web" 2>/dev/null || true; fi
  if [[ -n "$api" ]]; then kill -TERM -- "-$api" 2>/dev/null || true; fi
  if [[ -n "${plot_image_instance-}" ]]; then plot_image_cleanup; fi
  if "$started"; then pg_ctl -D "$scratch/data" -m immediate -w stop >/dev/null || return; fi
  rm -r -- "$scratch"
}
trap cleanup EXIT
trap 'exit 130' INT
trap 'exit 143' TERM
if [[ "$1" == image-uploads || "$1" == pilot-extended ]]; then
  unset PGHOSTADDR PGSERVICE
  source "$backend/scripts/plot_image_storage_fixture.sh"
  plot_image_init "${2-}" "$scratch"
  plot_image_create_storage primary
  plot_image_export_api_config
  export BREEDING_PLOT_IMAGE_PNG="$scratch/original.png"
fi
if [[ "$1" == pilot-extended ]]; then
  export AUM_BRAPI_SEED_LOT_TRANSACTIONS=1 AUM_BRAPI_SEED_LOT_TRANSACTION_WRITES=0
  export AUM_BRAPI_PLOT_IMAGE_READS=1
elif [[ "$1" == image-uploads ]]; then
  export AUM_BRAPI_PLOT_IMAGE_READS=0
  export BREEDING_BRAPI_IMAGE_SPEC="${BREEDING_BRAPI_IMAGE_SPEC:-$backend/../.dev/brapi-v2.1-pinned.json}"
  if [[ ! -r "$BREEDING_BRAPI_IMAGE_SPEC" ]]; then
    printf 'Supply the pinned BrAPI OpenAPI artifact in BREEDING_BRAPI_IMAGE_SPEC.\n' >&2
    exit 2
  fi
  BREEDING_BRAPI_IMAGE_SPEC=$(realpath -- "$BREEDING_BRAPI_IMAGE_SPEC")
fi

wait_http() {
  local url=$1 child=$2 log=$3
  for (( attempt=0; attempt<60; attempt++ )); do
    kill -0 "$child" 2>/dev/null || break
    if curl --noproxy '*' --silent --fail --max-time 2 "$url" >/dev/null; then return; fi
    sleep 1
  done
  tail -n 30 "$log" >&2
  return 1
}

read -r dbport apiport webport < <(python3 - <<'PY'
import socket
ports = [socket.socket() for _ in range(3)]
for port in ports:
    port.bind(("127.0.0.1", 0))
print(*(port.getsockname()[1] for port in ports))
PY
)

(cd "$backend" && cargo build --locked -p aum-wiring --bins)
initdb -D "$scratch/data" -U bootstrap --auth-local=trust --auth-host=scram-sha-256 --no-locale --encoding=UTF8 >/dev/null
pg_options="-F -h 127.0.0.1 -p $dbport -k $scratch"
if [[ "$1" == references ]]; then pg_options+=" -c log_statement=all"; fi
pg_ctl -D "$scratch/data" -l "$scratch/postgres.log" -o "$pg_options" -w start >/dev/null
started=true
fixture_psql=(env -u PGHOSTADDR -u PGSERVICE psql -X -h "$scratch" -p "$dbport" -U bootstrap -v ON_ERROR_STOP=1)
"${fixture_psql[@]}" -d postgres -v password="$database_password" -v provisioned="$provisioned" <<'SQL'
\if :provisioned
CREATE ROLE aum_migrator LOGIN NOSUPERUSER BYPASSRLS PASSWORD :'password';
CREATE ROLE aum_runtime LOGIN NOSUPERUSER NOBYPASSRLS PASSWORD :'password';
CREATE ROLE aum_worker LOGIN NOSUPERUSER BYPASSRLS PASSWORD :'password';
CREATE DATABASE aum_breeding_isolation_assurance OWNER aum_migrator;
\else
CREATE ROLE assurance LOGIN NOSUPERUSER NOBYPASSRLS PASSWORD :'password';
CREATE ROLE assurance_worker LOGIN NOSUPERUSER BYPASSRLS PASSWORD :'password';
CREATE DATABASE aum_breeding_isolation_assurance OWNER assurance;
\endif
SQL
pg_ctl --version

local_database="postgresql://$runtime_role:$database_password@127.0.0.1:$dbport/$database"
worker_database="postgresql://$worker_role:$database_password@127.0.0.1:$dbport/$database"
if "$provisioned"; then
  migration_url="postgresql://aum_migrator:$database_password@127.0.0.1:$dbport/$database"
  if [[ "$1" == images ]]; then
    "${fixture_psql[@]}" -d "$database" <<'SQL'
SET ROLE aum_migrator;
CREATE TABLE images (id UUID PRIMARY KEY, name TEXT NOT NULL, content_url TEXT);
INSERT INTO images VALUES ('4f6a9eb6-a03c-4c84-9a91-34fd29132cf8', 'Legacy image fixture', 'https://example.test/legacy-image');
GRANT SELECT ON images TO PUBLIC;
GRANT UPDATE (content_url) ON images TO aum_runtime;
GRANT SELECT (content_url) ON images TO aum_worker;
SQL
  fi
  migration_env=(AUM_ENV=production)
  if [[ "$1" == pilot-upgrade ]]; then
    # The historical migrator constructs the router and requires a distinct worker identity.
    migration_env=(AUM_ENV=development AUM_AUTH_MODE=local WORKER_DATABASE_URL="$worker_database" JWT_SECRET="$jwt_secret")
  fi
  if ! env -i PATH="$PATH" "${migration_env[@]}" MIGRATOR_DATABASE_URL="$migration_url" \
    "$api_backend/target/debug/migrate" >"$scratch/migrate.log" 2>&1; then
    tail -n 32 "$scratch/migrate.log" >&2
    exit 1
  fi
  if [[ "$1" == references ]]; then
    if ! env -i PATH="$PATH" AUM_ENV=production DATABASE_URL="$migration_url" AUM_RUN_MIGRATIONS=false \
      "$backend/target/debug/migrate" >"$scratch/migrate-repeat.log" 2>&1; then
      tail -n 32 "$scratch/migrate-repeat.log" >&2
      exit 1
    fi
    if ! awk '
      /CREATE TABLE IF NOT EXISTS brapi_search_jobs/ { migration_seen = 1 }
      /UPDATE brapi_search_jobs SET status=|DELETE FROM brapi_search_results WHERE job_id/ { worker_seen = 1 }
      END { exit !(migration_seen && !worker_seen) }
    ' "$scratch/postgres.log"; then
      printf 'Expected logged search schema setup without search worker queries.\n' >&2
      exit 1
    fi
    printf 'Standalone migration and repeat passed without search worker queries.\n'
  fi
  "${fixture_psql[@]}" -d "$database" -f "$api_backend/scripts/provision_roles.sql" >/dev/null
fi

verify_image_quarantine() {
  "${fixture_psql[@]}" -d "$1" <<'SQL'
SET ROLE aum_migrator;
DO $$
DECLARE
    runtime_identity text;
BEGIN
    IF NOT EXISTS (SELECT FROM images WHERE id = '4f6a9eb6-a03c-4c84-9a91-34fd29132cf8'
        AND name = 'Legacy image fixture' AND content_url = 'https://example.test/legacy-image')
        OR (SELECT count(*) FROM images) <> 1 THEN
        RAISE EXCEPTION 'Legacy fixture must remain intact and no route may create a row';
    END IF;
    IF NOT EXISTS (SELECT FROM pg_class WHERE oid = 'images'::regclass
        AND relrowsecurity AND relforcerowsecurity)
        OR NOT EXISTS (SELECT FROM pg_policies WHERE schemaname = 'public' AND tablename = 'images'
            AND policyname = 'quarantine_unowned_images' AND permissive = 'RESTRICTIVE'
            AND cmd = 'ALL' AND qual = 'false' AND with_check = 'false') THEN
        RAISE EXCEPTION 'Expected the forced legacy image quarantine policy';
    END IF;
    FOREACH runtime_identity IN ARRAY ARRAY['aum_runtime', 'aum_worker'] LOOP
        IF has_any_column_privilege(runtime_identity, 'images', 'SELECT, INSERT, UPDATE, REFERENCES')
            OR has_table_privilege(runtime_identity, 'images', 'DELETE, TRUNCATE, TRIGGER') THEN
            RAISE EXCEPTION 'Unexpected legacy image grant for %', runtime_identity;
        END IF;
    END LOOP;
END $$;
SQL
}

if [[ "$1" == images ]]; then
  env -u PGHOSTADDR -u PGSERVICE psql -X -q "$migration_url" -v ON_ERROR_STOP=1 \
    -f "$backend/capabilities/aum-phenotyping/migrations/010_quarantine_legacy_images.sql"
  verify_image_quarantine "$database"
fi

verify_pilot_audit_grants() {
  env -u PGHOSTADDR -u PGSERVICE psql -X -q "$local_database" -v ON_ERROR_STOP=1 <<'SQL'
DO $$
DECLARE
    stream regclass;
BEGIN
    IF current_user <> 'aum_runtime' OR EXISTS (
        SELECT FROM pg_roles WHERE rolname = current_user AND (rolsuper OR rolbypassrls)
    ) THEN
        RAISE EXCEPTION 'Expected the restricted aum_runtime role';
    END IF;
    FOREACH stream IN ARRAY ARRAY['field_measurement_batches'::regclass,
                                  'field_measurement_corrections'::regclass,
                                  'accession_passport_imports'::regclass,
                                  'accession_passport_reads'::regclass,
                                  'accession_passport_exports'::regclass] LOOP
        IF NOT EXISTS (SELECT FROM pg_class WHERE oid = stream AND relrowsecurity AND relforcerowsecurity) THEN
            RAISE EXCEPTION 'Expected forced tenant RLS on pilot history table %', stream;
        END IF;
        IF NOT has_table_privilege(stream, 'SELECT') OR NOT has_table_privilege(stream, 'INSERT')
            OR has_any_column_privilege(stream, 'UPDATE')
            OR has_table_privilege(stream, 'DELETE, TRUNCATE') THEN
            RAISE EXCEPTION 'Expected SELECT and INSERT only on pilot history table %', stream;
        END IF;
    END LOOP;
END $$;
SQL
}

if [[ "$1" == pilot-oidc ]]; then verify_pilot_audit_grants; fi
start_api() {
  local log=$1
  local -a storage=()
  if [[ $# == 2 ]]; then
    storage=(AUM_PLOT_IMAGE_S3_ACCESS_KEY="$2")
  fi
  setsid env "${storage[@]}" DATABASE_URL="$local_database" WORKER_DATABASE_URL="$worker_database" \
    AUM_ENV=development AUM_AUTH_MODE=local AUM_RUN_MIGRATIONS="$migrate_at_startup" \
    AUM_BRAPI_GERMPLASM_PROFILE="$passport_profile" \
    JWT_SECRET="$jwt_secret" AUM_BIND_ADDR="127.0.0.1:$apiport" \
    "$api_backend/target/debug/aum-wiring" >"$log" 2>&1 &
  api=$!
  wait_http "http://127.0.0.1:$apiport/health" "$api" "$log"
}
if [[ "$1" == image-uploads ]]; then
  start_api "$scratch/api.log" invalid-fixture-key
else
  start_api "$scratch/api.log"
fi

expect_health() {
  local path=$1 expected_status=$2 expected_body=$3 actual_status
  actual_status=$(curl --noproxy '*' --silent --show-error --max-time 4 \
    --output "$scratch/health-body" --write-out '%{http_code}' "http://127.0.0.1:$apiport$path")
  if [[ "$actual_status" != "$expected_status" || "$(<"$scratch/health-body")" != "$expected_body" ]]; then
    printf 'Expected %s to return %s %s, received HTTP %s.\n' \
      "$path" "$expected_status" "$expected_body" "$actual_status" >&2
    return 1
  fi
}

if [[ "$1" == references ]]; then
  expect_health /health/ready 200 ok
  for role in aum_runtime aum_worker; do
    "${fixture_psql[@]}" -q -d "$database" -v role_name="$role" <<'SQL' >/dev/null
ALTER ROLE :"role_name" NOLOGIN;
SELECT pg_terminate_backend(pid, 5000)
FROM pg_stat_activity WHERE datname = current_database() AND usename = :'role_name';
SQL
    expect_health /health/ready 503 unavailable
    expect_health /health 200 ok
    "${fixture_psql[@]}" -q -d "$database" -v role_name="$role" <<'SQL'
ALTER ROLE :"role_name" LOGIN;
SQL
    wait_http "http://127.0.0.1:$apiport/health/ready" "$api" "$scratch/api.log"
  done

  pg_ctl -D "$scratch/data" -m fast -w stop >/dev/null
  started=false
  expect_health /health/ready 503 unavailable
  expect_health /health 200 ok
  pg_ctl -D "$scratch/data" -l "$scratch/postgres.log" -o "$pg_options" -w start >/dev/null
  started=true
  wait_http "http://127.0.0.1:$apiport/health/ready" "$api" "$scratch/api.log"
  expect_health /health/ready 200 ok
  printf 'Anonymous database readiness and recovery passed without an API restart.\n'
fi

setsid env -u AUM_PLOT_IMAGE_S3_ACCESS_KEY -u AUM_PLOT_IMAGE_S3_SECRET_KEY \
  AUM_DEV_API_TARGET="http://127.0.0.1:$apiport" VITE_AUTH_PROVIDER=local VITE_API_URL="http://127.0.0.1:$webport" \
  VITE_API_BASE_URL="http://127.0.0.1:$webport" AUM_MODULE_ASSURANCE=0 \
  bash -c 'cd "$1" && exec bun run dev --host 127.0.0.1 --port "$2" --strictPort' _ "$frontend" "$webport" >"$scratch/web.log" 2>&1 &
web=$!
wait_http "http://127.0.0.1:$webport/" "$web" "$scratch/web.log"

cd "$frontend/e2e"
run_browser() {
  if ! env -u PGHOSTADDR -u PGSERVICE -u AUM_PLOT_IMAGE_S3_ACCESS_KEY -u AUM_PLOT_IMAGE_S3_SECRET_KEY \
    BREEDING_ISOLATION_DATABASE_URL="$local_database" \
    BREEDING_ISOLATION_BASE_URL="http://127.0.0.1:$webport" \
    bunx --no-install playwright test --config playwright.breeding-isolation.config.ts --grep "$1" --output "$2"; then
    tail -n 16 "$scratch/postgres.log"
    return 1
  fi
}
plot_image_inventory() {
  "${fixture_psql[@]}" -d "$1" -qAt -F $'\t' <<'SQL'
BEGIN READ ONLY;
SELECT u.tenant_id, u.id, u.byte_length, u.sha256,
       CASE WHEN c.image_id IS NULL THEN 'pending' ELSE 'completed' END
FROM plot_image_uploads u LEFT JOIN plot_image_completions c
    ON (c.tenant_id, c.image_id) = (u.tenant_id, u.id)
ORDER BY u.tenant_id, u.id;
ROLLBACK;
SQL
}

verify_image_blob() {
  local file=$1 expected_size=$2 expected_digest=$3 digest
  digest=$(sha256sum "$file")
  if [[ $(wc -c <"$file") != "$expected_size" || "${digest%% *}" != "$expected_digest" ]]; then
    printf 'Plot image backup bytes differ from the PostgreSQL inventory.\n' >&2
    return 1
  fi
}

archive_plot_images() {
  local db=$1 archive=$2 tenant image_id size digest state object status presence
  mkdir "$archive"
  plot_image_inventory "$db" >"$scratch/source-objects.tsv"
  if [[ ! -s "$scratch/source-objects.tsv" ]]; then
    printf 'Expected an image reservation in the backup inventory.\n' >&2
    return 1
  fi
  while IFS=$'\t' read -r tenant image_id size digest state; do
    object="$plot_image_bucket/plot-images/$tenant/$image_id.png"
    status=$(plot_image_signed_request GET "$object" /dev/null "$scratch/export-object")
    if [[ "$state" == pending && "$status" == 404 ]]; then
      presence=absent
    else
      plot_image_expect_status 200 "$status" "Export $state image"
      verify_image_blob "$scratch/export-object" "$size" "$digest"
      mv "$scratch/export-object" "$archive/$tenant-$image_id.png"
      presence=present
    fi
    printf '%s\t%s\t%s\t%s\t%s\t%s\n' "$tenant" "$image_id" "$size" "$digest" "$state" "$presence"
  done <"$scratch/source-objects.tsv" >"$archive/objects.tsv"
}

restore_plot_images() {
  local db=$1 archive=$2 tenant image_id size digest state presence object file
  plot_image_inventory "$db" >"$scratch/restored-objects.tsv"
  cut -f1-5 "$archive/objects.tsv" >"$scratch/archived-objects.tsv"
  cmp "$scratch/archived-objects.tsv" "$scratch/restored-objects.tsv"
  while IFS=$'\t' read -r tenant image_id size digest state presence; do
    object="$plot_image_bucket/plot-images/$tenant/$image_id.png"
    file="$archive/$tenant-$image_id.png"
    plot_image_expect_status 404 "$(plot_image_signed_request GET "$object" /dev/null /dev/null)" 'Check empty restore bucket'
    if [[ "$presence" == absent && "$state" == pending && ! -e "$file" ]]; then
      printf 'Restored pending reservation without inventing image bytes.\n'
      continue
    fi
    if [[ "$presence" != present ]]; then
      printf 'Invalid plot image backup state.\n' >&2
      return 1
    fi
    verify_image_blob "$file" "$size" "$digest"
    plot_image_expect_status 200 "$(plot_image_create_png "$object" "$file" /dev/null)" "Restore $state image"
    plot_image_expect_status 403 "$(plot_image_anonymous_status "$object")" 'Anonymous restored image access'
    printf 'Restored %s image in private storage.\n' "$state"
  done <"$archive/objects.tsv"
}

# Called with the API stopped. Fence both source services before restoring
# into a new database and empty volume. Import bytes separately so that the
# browser can also exercise the metadata-only recovery window.
prepare_image_restore() {
  local source_db=$1 destination_db=$2 archive=$3 label=$4
  archive_plot_images "$source_db" "$archive"
  pg_dump -h "$scratch" -p "$dbport" -U bootstrap -Fc -f "$archive/postgres.dump" "$source_db"
  (cd "$archive" && sha256sum postgres.dump objects.tsv >SHA256SUMS)
  plot_image_stop_storage
  "${fixture_psql[@]}" -d postgres -c "ALTER DATABASE $source_db WITH ALLOW_CONNECTIONS false" >/dev/null
  (cd "$archive" && sha256sum --strict -c SHA256SUMS >/dev/null)
  "${fixture_psql[@]}" -d postgres -c "CREATE DATABASE $destination_db OWNER aum_migrator" >/dev/null
  pg_restore -h "$scratch" -p "$dbport" -U bootstrap -d "$destination_db" --exit-on-error "$archive/postgres.dump"
  plot_image_create_storage "$label"
  plot_image_export_api_config
  local_database="postgresql://$runtime_role:$database_password@127.0.0.1:$dbport/$destination_db"
  worker_database="postgresql://$worker_role:$database_password@127.0.0.1:$dbport/$destination_db"
}

# Hold the reservation write or metadata read after admission. Only revoke
# the synthetic writer's grant once the application query is waiting on us.
revoke_image_grant_when_blocked() {
  "${fixture_psql[@]}" -d "$1" <<'SQL'
BEGIN;
SET LOCAL statement_timeout = '90s';
DO $$
DECLARE
  target regclass;
  waiting_mode text;
  permission_name text;
  affected integer;
BEGIN
  CASE current_database()
    WHEN 'aum_breeding_isolation_image_reserved' THEN
      LOCK TABLE plot_image_uploads IN SHARE MODE;
      target := 'plot_image_uploads'::regclass;
      waiting_mode := 'RowExclusiveLock';
      permission_name := 'phenotyping:plot-image:write';
    WHEN 'aum_breeding_isolation_plot_image_restore' THEN
      LOCK TABLE plot_image_completions IN ACCESS EXCLUSIVE MODE;
      target := 'plot_image_completions'::regclass;
      waiting_mode := 'AccessShareLock';
      permission_name := 'phenotyping:plot-image:read';
    ELSE
      RAISE EXCEPTION 'Expected an isolated plot image fixture';
  END CASE;
  WHILE NOT EXISTS (
    SELECT FROM pg_locks l
    WHERE l.relation = target AND l.mode = waiting_mode AND NOT l.granted
      AND pg_backend_pid() = ANY(pg_blocking_pids(l.pid))
  ) LOOP
    PERFORM pg_sleep(0.02);
  END LOOP;
  DELETE FROM membership_permissions p USING memberships m, users u
    WHERE p.membership_id=m.id AND m.user_id=u.id AND u.email LIKE 'image-writer-%@example.test'
      AND p.permission=permission_name;
  GET DIAGNOSTICS affected = ROW_COUNT;
  IF affected <> 1 THEN RAISE EXCEPTION 'Expected one fixture grant'; END IF;
END $$;
COMMIT;
SQL
}

run_browser "$scenario" "$output"
if [[ "$1" == pilot-upgrade ]]; then
  kill -TERM -- "-$api"
  wait "$api" || true
  api=''
  restore_database=aum_breeding_isolation_upgrade_restore
  # Match a deployment that grants the export table directly to its runtime role.
  "${fixture_psql[@]}" -d "$database" <<'SQL'
CREATE ROLE aum_upgrade_export_runtime NOSUPERUSER NOBYPASSRLS;
GRANT USAGE ON SCHEMA public TO aum_upgrade_export_runtime;
GRANT SELECT, INSERT ON public.accession_passport_exports TO aum_upgrade_export_runtime;
SQL
  pg_dump -h "$scratch" -p "$dbport" -U bootstrap -Fc -f "$scratch/upgrade.dump" "$database"
  "${fixture_psql[@]}" -d postgres -c "CREATE DATABASE $restore_database OWNER aum_migrator" >/dev/null
  pg_restore -h "$scratch" -p "$dbport" -U bootstrap -d "$restore_database" --exit-on-error "$scratch/upgrade.dump"
  "${fixture_psql[@]}" -d postgres -c "ALTER DATABASE $database WITH ALLOW_CONNECTIONS false" >/dev/null
  local_database="postgresql://$runtime_role:$database_password@127.0.0.1:$dbport/$restore_database"
  worker_database="postgresql://$worker_role:$database_password@127.0.0.1:$dbport/$restore_database"
  migration_url="postgresql://aum_migrator:$database_password@127.0.0.1:$dbport/$restore_database"
  for attempt in initial repeat; do
    if ! env -i PATH="$PATH" AUM_ENV=production MIGRATOR_DATABASE_URL="$migration_url" \
      "$backend/target/debug/migrate" >"$scratch/upgrade-$attempt.log" 2>&1; then
      tail -n 32 "$scratch/upgrade-$attempt.log" >&2
      exit 1
    fi
  done
  upgrade_tenant=$(python3 - "$BREEDING_UPGRADE_STATE" <<'PY'
import json, sys, uuid
with open(sys.argv[1]) as fixture:
    print(uuid.UUID(json.load(fixture)['tenant']))
PY
)
  "${fixture_psql[@]}" -q -d "$restore_database" -v tenant="$upgrade_tenant" <<'SQL'
BEGIN;
SET LOCAL ROLE aum_upgrade_export_runtime;
SET LOCAL app.current_tenant TO :'tenant';
DO $$
DECLARE
    new_receipts integer;
BEGIN
    IF pg_has_role('aum_runtime', 'USAGE')
       OR has_any_column_privilege('public.accession_passport_exports', 'UPDATE')
       OR has_table_privilege('public.accession_passport_exports', 'DELETE, TRUNCATE') THEN
        RAISE EXCEPTION 'Expected an independent append-only export role';
    END IF;
    INSERT INTO public.accession_passport_exports
        (tenant_id, id, actor_issuer, actor_subject, accession_ids, csv_sha256)
    SELECT tenant_id, gen_random_uuid(), actor_issuer, actor_subject, accession_ids, repeat('a', 64)
    FROM public.accession_passport_exports WHERE csv_sha256 IS NULL;
    GET DIAGNOSTICS new_receipts = ROW_COUNT;
    IF new_receipts <> 1 THEN
        RAISE EXCEPTION 'Expected one historical receipt and one new export using the restored grants';
    END IF;
END $$;
ROLLBACK;
SQL
  printf 'Verified a directly granted runtime role before reapplying grants on the restored database.\n'
  "${fixture_psql[@]}" -d "$restore_database" -f "$backend/scripts/provision_roles.sql" >/dev/null
  pg_ctl -D "$scratch/data" -m fast -w restart >/dev/null
  api_backend="$backend"
  start_api "$scratch/api-upgrade.log"
  expect_health /health/ready 200 ok
  run_browser 'reconciles the historical records after the database upgrade' "$output-restored"
  exit
fi
if [[ "$1" == references ]]; then
  if ! awk '
    /permission denied for table brapi_search_(jobs|results)/ { denied = 1 }
    END { exit denied }
  ' "$scratch/postgres.log"; then
    printf 'Expected the provisioned search workers to run without permission errors.\n' >&2
    exit 1
  fi
fi
if [[ "$1" == fieldbook ]]; then
  kill -TERM -- "-$api"
  wait "$api" || true
  pg_ctl -D "$scratch/data" -m fast -w restart >/dev/null
  start_api "$scratch/api-restart.log"
  run_browser 'recovers individual measurement attribution' "$output-restart"
fi
if [[ "$1" == images ]]; then
  verify_image_quarantine "$database"
  printf 'Restoring the legacy image quarantine and its grants into a second isolated database.\n'
  kill -TERM -- "-$api"
  wait "$api" || true
  api=''
  restore_database=aum_breeding_isolation_images_restore
  pg_dump -h "$scratch" -p "$dbport" -U bootstrap -Fc -f "$scratch/images.dump" "$database"
  "${fixture_psql[@]}" -d postgres -c "CREATE DATABASE $restore_database OWNER aum_migrator" >/dev/null
  pg_restore -h "$scratch" -p "$dbport" -U bootstrap -d "$restore_database" --exit-on-error "$scratch/images.dump"
  "${fixture_psql[@]}" -d postgres -c "ALTER DATABASE $database WITH ALLOW_CONNECTIONS false" >/dev/null
  verify_image_quarantine "$restore_database"
  local_database="postgresql://$runtime_role:$database_password@127.0.0.1:$dbport/$restore_database"
  worker_database="postgresql://$worker_role:$database_password@127.0.0.1:$dbport/$restore_database"
  start_api "$scratch/api-images-restore.log"
  expect_health /health/ready 200 ok
  run_browser 'preserves plot image quarantine after backup restore' "$output-restore"
  verify_image_quarantine "$restore_database"
fi
if [[ "$1" == events ]]; then
  kill -TERM -- "-$api"
  wait "$api" || true
  api=''
  "${fixture_psql[@]}" -d "$database" -c 'SET ROLE aum_migrator' \
    -f "$backend/capabilities/aum-phenotyping/migrations/017_plot_event_reads.sql" >/dev/null
  restore_database=aum_breeding_isolation_events_restore
  pg_dump -h "$scratch" -p "$dbport" -U bootstrap -Fc -f "$scratch/events.dump" "$database"
  "${fixture_psql[@]}" -d postgres -c "CREATE DATABASE $restore_database OWNER aum_migrator" >/dev/null
  pg_restore -h "$scratch" -p "$dbport" -U bootstrap -d "$restore_database" --exit-on-error "$scratch/events.dump"
  "${fixture_psql[@]}" -d postgres -c "ALTER DATABASE $database WITH ALLOW_CONNECTIONS false" >/dev/null
  local_database="postgresql://$runtime_role:$database_password@127.0.0.1:$dbport/$restore_database"
  worker_database="postgresql://$worker_role:$database_password@127.0.0.1:$dbport/$restore_database"
  pg_ctl -D "$scratch/data" -m fast -w restart >/dev/null
  start_api "$scratch/api-restart.log"
  run_browser 'reads the plot event after PostgreSQL and API restart' "$output-restart"
  "${fixture_psql[@]}" -d "$restore_database" -c 'REVOKE INSERT ON plot_event_reads FROM aum_runtime' >/dev/null
  run_browser 'withholds measured events when read receipts cannot be recorded' "$output-read-failure"
fi
if [[ "$1" == image-uploads ]]; then
  kill -TERM -- "-$api"
  wait "$api" || true
  api=''
  "${fixture_psql[@]}" -d "$database" -c 'SET ROLE aum_migrator' \
    -f "$backend/capabilities/aum-phenotyping/migrations/015_plot_image_uploads.sql" \
    -f "$backend/capabilities/aum-phenotyping/migrations/016_plot_image_metadata_reads.sql" >/dev/null
  read -r pending_tenant pending_id < <(
    "${fixture_psql[@]}" -d "$database" -qAt -F ' ' -c 'SELECT tenant_id,id FROM plot_image_uploads'
  )
  pending_object="$plot_image_bucket/plot-images/$pending_tenant/$pending_id.png"
  plot_image_expect_status 404 "$(plot_image_signed_request GET "$pending_object" /dev/null /dev/null)" 'Check reservation before object upload'
  reserved_db=aum_breeding_isolation_image_reserved
  prepare_image_restore "$database" "$reserved_db" "$scratch/reserved" reserved
  database=$reserved_db
  restore_plot_images "$database" "$scratch/reserved"
  plot_image_expect_status 404 "$(plot_image_signed_request GET "$pending_object" /dev/null /dev/null)" 'Restored reservation without bytes'
  "${fixture_psql[@]}" -d "$database" -c 'REVOKE INSERT ON plot_image_completions FROM aum_runtime' >/dev/null
  export AUM_BRAPI_PLOT_IMAGE_READS=1
  start_api "$scratch/api-images-completion-denied.log"
  run_browser 'withholds a stored plot image when completion cannot be recorded' "$output-completion-failure"

  kill -TERM -- "-$api"
  wait "$api" || true
  api=''
  plot_image_expect_status 200 "$(plot_image_signed_request GET "$pending_object" /dev/null "$scratch/pending-object.png")" 'Read stored pending image'
  cmp "$BREEDING_PLOT_IMAGE_PNG" "$scratch/pending-object.png"
  printf 'Verified that the pending image bytes reached object storage before completion failed.\n'
  "${fixture_psql[@]}" -d "$database" -c 'GRANT INSERT ON plot_image_completions TO aum_runtime' >/dev/null
  pg_ctl -D "$scratch/data" -m fast -w restart >/dev/null
  start_api "$scratch/api-images-authorized.log"
  revoke_image_grant_when_blocked "$database" &
  barrier=$!
  run_browser 'withholds a stored plot image when write access is revoked' "$output-write-revoked"
  wait "$barrier"
  kill -TERM -- "-$api"
  wait "$api" || true
  api=''
  pending_db=aum_breeding_isolation_image_pending
  prepare_image_restore "$database" "$pending_db" "$scratch/pending" pending
  database=$pending_db
  restore_plot_images "$database" "$scratch/pending"
  plot_image_expect_status 200 "$(plot_image_signed_request GET "$pending_object" /dev/null "$scratch/restored-pending.png")" 'Restored pending bytes'
  cmp "$BREEDING_PLOT_IMAGE_PNG" "$scratch/restored-pending.png"
  start_api "$scratch/api-images-pending.log"
  run_browser 'preserves a private pending upload across restore' "$output-pending-restore"
  "${fixture_psql[@]}" -d "$database" <<'SQL'
INSERT INTO membership_permissions (membership_id, permission)
  SELECT m.id, 'phenotyping:plot-image:write' FROM memberships m JOIN users u ON u.id=m.user_id
  WHERE u.email LIKE 'image-writer-%@example.test' AND current_database()='aum_breeding_isolation_image_pending';
SQL
  run_browser 'retries the reserved plot image and verifies authenticated download' "$output-retry"

  kill -TERM -- "-$api"
  wait "$api" || true
  api=''
  snapshot="$scratch/plot-image-backup"
  restore_database=aum_breeding_isolation_plot_image_restore
  prepare_image_restore "$database" "$restore_database" "$snapshot" restore
  start_api "$scratch/api-image-restore.log"
  run_browser 'withholds plot image content before the archived object is restored' "$output-metadata-only"
  restore_plot_images "$restore_database" "$snapshot"
  run_browser 'recovers the plot image from restored metadata and objects' "$output-restore"
  revoke_image_grant_when_blocked "$restore_database" &
  barrier=$!
  run_browser 'revokes access during a plot image download' "$output-in-flight"
  wait "$barrier"
fi
if [[ "$1" == layout ]]; then
  kill -TERM -- "-$api"
  wait "$api" || true
  start_api "$scratch/api-restart.log"
  run_browser 'reads layout after API restart' "$output-restart"
fi
if [[ "$1" == exchange || "$1" == pilot* ]]; then
  kill -TERM -- "-$api"
  wait "$api" || true
  if [[ "$1" == pilot* ]]; then
    printf 'Restarting PostgreSQL and the API for the linked pilot.\n'
    pg_ctl -D "$scratch/data" -m fast -w restart >/dev/null
  fi
  start_api "$scratch/api-restart.log"
  run_browser 'reconciles the fieldbook after API restart' "$output-restart"

  printf 'Restoring the fieldbook fixture into a second isolated database.\n'
  kill -TERM -- "-$api"
  wait "$api" || true
  api=''
  restore_database=aum_breeding_isolation_exchange_restore
  pg_dump -h "$scratch" -p "$dbport" -U bootstrap -Fc -f "$scratch/exchange.dump" "$database"
  if [[ "$1" == pilot-extended ]]; then
    archive_plot_images "$database" "$scratch/extended-image-backup"
    plot_image_stop_storage
  fi
  "${fixture_psql[@]}" -d postgres -c "CREATE DATABASE $restore_database OWNER aum_migrator" >/dev/null
  pg_restore -h "$scratch" -p "$dbport" -U bootstrap -d "$restore_database" --exit-on-error "$scratch/exchange.dump"
  if [[ "$1" == pilot-oidc || "$1" == pilot-extended ]]; then
    "${fixture_psql[@]}" -d postgres -c "ALTER DATABASE $database WITH ALLOW_CONNECTIONS false" >/dev/null
  fi
  if [[ "$1" == pilot-extended ]]; then
    plot_image_create_storage restore
    plot_image_export_api_config
    restore_plot_images "$restore_database" "$scratch/extended-image-backup"
    printf 'Restored the original linked plot image into a separate private bucket.\n'
  fi
  local_database="postgresql://$runtime_role:$database_password@127.0.0.1:$dbport/$restore_database"
  worker_database="postgresql://$worker_role:$database_password@127.0.0.1:$dbport/$restore_database"
  start_api "$scratch/api-restore.log"
  run_browser 'reconciles the fieldbook after API restart' "$output-restore"
  if [[ "$1" == pilot-oidc ]]; then
    verify_pilot_audit_grants
    kill -TERM -- "-$api"
    wait "$api" || true
    setsid env -i PATH="$PATH" DATABASE_URL="$local_database" WORKER_DATABASE_URL="$worker_database" \
      PILOT_API_BINARY="$backend/target/debug/aum-wiring" PILOT_PG_SOCKET="$scratch" PGPORT="$dbport" \
      bun --no-env-file "$frontend/scripts/assurance/field-pilot-oidc.mjs" "$BREEDING_EXCHANGE_STATE" "$apiport" &
    api=$!
    wait "$api"
    api=''
  fi
fi
