#!/usr/bin/env bash
# Provision disposable PostgreSQL databases and run the platform workspace tests.
#
# Purpose
# -------
# The platform's persistence tests are deliberately destructive: they reset a
# schema with `drop schema public cascade` and then re-apply the owning cell's
# migrations. They also refuse to skip. Missing infrastructure fails the suite
# rather than reporting a pass it did not earn. That is the correct default for
# a fabric where row-level security is the second tenancy boundary, but it
# means "run the tests" is really "provision disposable infrastructure, then run
# the tests". This script is that provisioning step, made explicit and
# reproducible so CI and a developer machine execute the same sequence.
#
# Every database created here is disposable and disposable-only. Each carries
# the `bijmantra_test_` prefix, which is the same prefix the cell suites assert
# on before they will touch a schema.
#
# Usage
# -----
#   ADMIN_URL=postgres://user:pass@host:5432/postgres \
#   NATS_URL=nats://127.0.0.1:4222 \
#   platform/ci/run-workspace-tests.sh
#
#   --provision-only   create the roles and disposable databases, then exit.
#                      Useful to prepare a machine, or to run the suite in
#                      separate steps against already-provisioned infrastructure.
#
# Environment
# -----------
#   ADMIN_URL   PostgreSQL superuser URL used to create roles and databases.
#               Required.
#   NATS_URL    NATS URL for the JetStream exchange tests. When unset, the two
#               JetStream suites are reported as not run rather than failed,
#               because they require a real broker and must not be confused
#               with a broker outage inside the product.
#   APP_ROLE    Application role that owns cell schemas. Default seedlot_app.
#   APP_PASSWORD                 Default seedlot_app.
#   ADMIN_PASSWORD               Default seedlot.
#   SKIP_PODMAN_TESTS=1          Skip the container-level backup/restore test.
#               Set automatically when the container runtime is unavailable.
#
# The container-level backup/restore test shells out to `podman exec` against a
# named development container. It is the one persistence test that cannot run
# against an externally managed server, so it is skipped here when no container
# runtime is present and its skip is reported explicitly. It is not covered by
# any automated campaign today; it remains a manual destructive test.

set -euo pipefail

CI_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
PLATFORM_ROOT="$(cd "${CI_DIR}/.." && pwd)"
REPO_ROOT="$(cd "${PLATFORM_ROOT}/.." && pwd)"

APP_ROLE="${APP_ROLE:-seedlot_app}"
APP_PASSWORD="${APP_PASSWORD:-seedlot_app}"
ADMIN_PASSWORD="${ADMIN_PASSWORD:-seedlot}"
DRAINER_ROLES=(seedlot_drainer polyglot_drainer)

# Cells whose suites assert the `bijmantra_test_<cell>` database name through
# BIJMANTRA_TEST_POSTGRES_DSN. Each needs its own database, so each is run as a
# separate invocation.
MARKED_SUITES=(germplasm ontology trial phenotype breeding)

# Cells whose suites read a cell-specific URL variable and would otherwise fall
# back to the live database name. They are pointed at disposable databases here
# so a bare run can never reset a working schema.
UNMARKED_SUITES=(seedlot compute research polyglot)

: "${ADMIN_URL:?ADMIN_URL must be set to a PostgreSQL superuser URL}"
NATS_URL="${NATS_URL:-}"

psql_admin() {
  psql "${ADMIN_URL}" -v ON_ERROR_STOP=1 -q -X "$@"
}

log() { printf '%s\n' "$*" >&2; }

provision_roles() {
  # Identifiers are validated before use as defence in depth. psql variables are
  # passed through format('%I')/format('%L') so values are quoted, and are set
  # outside any dollar-quoted block because psql does not substitute variables
  # inside dollar quotes.
  if [[ ! "${APP_ROLE}" =~ ^[a-z_][a-z0-9_]*$ ]]; then
    log "unsafe application role name: ${APP_ROLE}"
    return 1
  fi

  log "provisioning application role ${APP_ROLE}"
  psql_admin -v app_role="${APP_ROLE}" -v app_password="${APP_PASSWORD}" <<'SQL'
select format('create role %I login createdb password %L', :'app_role', :'app_password')
where not exists (select from pg_roles where rolname = :'app_role')\gexec
select format('alter role %I login createdb password %L', :'app_role', :'app_password')\gexec
SQL

  for role in "${DRAINER_ROLES[@]}"; do
    if [[ ! "${role}" =~ ^[a-z_][a-z0-9_]*$ ]]; then
      log "unsafe drainer role name: ${role}"
      return 1
    fi
    # The drainer role is the deliberate, narrow tenancy exception: it may cross
    # row-level security so it can read and mark a cell's own produced events
    # across tenants, and it is granted no privileges on cell tables so it can
    # never read tenant data. Do not widen it.
    log "provisioning drainer role ${role}"
    psql_admin -v drainer_role="${role}" -v drainer_password="${role}" <<'SQL'
select format(
  'create role %I login nosuperuser bypassrls password %L',
  :'drainer_role', :'drainer_password')
where not exists (select from pg_roles where rolname = :'drainer_role')\gexec
SQL
  done
}

# Drop and recreate rather than create-if-absent.
#
# A suite that resets its schema and then migrates can be interrupted between
# the two, leaving tables in place with their migration bookkeeping dropped.
# Recreating the whole database makes that state unreachable: the next run
# starts from nothing. Creating only when absent let a poisoned database from an
# interrupted run survive, which is what produced a boot panic reading
# "relation ... already exists".
#
# These are disposable, per-cell databases that the suites already destroy a
# schema in on every test, so recreating them costs nothing and removes a whole
# class of order-dependent failure.
ensure_database() {
  local db="$1"
  if [[ ! "$db" =~ ^[a-z_][a-z0-9_]*$ ]]; then
    log "refusing unsafe disposable database name: $db"
    return 1
  fi
  psql_admin -v db_name="${db}" -v app_role="${APP_ROLE}" <<'SQL'
select pg_terminate_backend(pid) from pg_stat_activity
where datname = :'db_name' and pid <> pg_backend_pid();
select format('drop database if exists %I', :'db_name')\gexec
select format('create database %I owner %I', :'db_name', :'app_role')\gexec
alter database :"db_name" owner to :"app_role";
SQL
  # Connect by URL, not with -d: psql lets -d override a connection URI, which
  # would silently fall back to a local socket.
  psql "$(admin_url_for "${db}")" -v ON_ERROR_STOP=1 -q -X \
    -v app_role="${APP_ROLE}" <<'SQL'
alter schema public owner to :"app_role";
SQL
}

provision_databases() {
  log "provisioning disposable databases"
  for suite in "${MARKED_SUITES[@]}" "${UNMARKED_SUITES[@]}"; do
    ensure_database "bijmantra_test_${suite}"
  done

  # The control registry suites used to create this database themselves, behind
  # a per-binary OnceLock. Two binaries starting together both saw "absent" and
  # raced, and concurrent CREATE DATABASE surfaces as a unique violation rather
  # than the duplicate-database code the suites handled. Provisioning it here
  # makes the race impossible instead of tolerating it: the tests only consume.
  ensure_database bijmantra_test_control_registry

}

# Split ADMIN_URL into user[:password], host:port, so derived URLs keep whatever
# superuser the caller supplied rather than assuming the local development
# container's role name. The database path is dropped: every derived URL names
# its own database.
ADMIN_AUTHORITY="${ADMIN_URL#*://}"
ADMIN_USERPASS="${ADMIN_AUTHORITY%@*}"
ADMIN_HOSTPORT="${ADMIN_AUTHORITY##*@}"
ADMIN_HOSTPORT="${ADMIN_HOSTPORT%%/*}"

app_url_for() {
  printf 'postgres://%s:%s@%s/%s' \
    "${APP_ROLE}" "${APP_PASSWORD}" "${ADMIN_HOSTPORT}" "$1"
}

admin_url_for() {
  printf 'postgres://%s@%s/%s' "${ADMIN_USERPASS}" "${ADMIN_HOSTPORT}" "$1"
}

drainer_url_for() {
  printf 'postgres://%s:%s@%s/%s' "$1" "$1" "${ADMIN_HOSTPORT}" "$2"
}

run() {
  log "cargo $*"
  (cd "${PLATFORM_ROOT}" && cargo "$@")
}

# Run cargo with extra environment assignments. Assignments are passed as
# VAR=value arguments up to a `--` separator; the remainder is the cargo
# invocation. `env` cannot call a shell function, so the environment is applied
# to the cargo process itself.
run_with_env() {
  local envs=()
  while [[ $# -gt 0 && "$1" != "--" ]]; do
    envs+=("$1")
    shift
  done
  if [[ "${1:-}" == "--" ]]; then
    shift
  fi
  log "cargo $*"
  (cd "${PLATFORM_ROOT}" && env "${envs[@]}" cargo "$@")
}

run_lib_and_contract_tests() {
  run test --workspace --lib
  run test --workspace --test openapi_contract
}

run_marked_cell_suites() {
  for suite in "${MARKED_SUITES[@]}"; do
    log "cell suite: ${suite}"
    run_with_env "BIJMANTRA_TEST_POSTGRES_DSN=$(app_url_for "bijmantra_test_${suite}")" \
      -- test -p "bij-cell-${suite}" --test postgres_store -- --test-threads=1
  done
}

run_unmarked_cell_suites() {
  # The seedlot suite carries one container-level backup/restore test that
  # shells out to `podman exec` against a named development container. It
  # cannot run against an externally managed server, so it is skipped when no
  # container runtime is present and the skip is reported rather than hidden.
  local extra_args=()
  local skip_reason=""
  for suite in "${UNMARKED_SUITES[@]}"; do
    log "cell suite: ${suite}"
    extra_args=()
    db="bijmantra_test_${suite}"
    if [[ "${suite}" == "seedlot" ]]; then
      if [[ "${SKIP_PODMAN_TESTS:-0}" == "1" ]]; then
        skip_reason="SKIP_PODMAN_TESTS=1"
      elif ! command -v podman >/dev/null 2>&1; then
        skip_reason="no container runtime on PATH"
      fi
      if [[ -n "${skip_reason}" ]]; then
        extra_args+=(--skip backup_restore_preserves_acknowledged_entries)
        log "  skipping container-level backup/restore test (${skip_reason})"
      fi
    fi
    case "${suite}" in
      seedlot) var=TEST_DATABASE_URL ;;
      compute) var=COMPUTE_TEST_DATABASE_URL ;;
      research) var=RESEARCH_TEST_DATABASE_URL ;;
      polyglot) var=POLYGLOT_TEST_DATABASE_URL ;;
      *) log "no URL variable mapped for suite ${suite}"; return 1 ;;
    esac
    run_with_env "${var}=$(app_url_for "${db}")" \
      -- test -p "bij-cell-${suite}" --test postgres_store \
      -- --test-threads=1 "${extra_args[@]+"${extra_args[@]}"}"
  done
}

run_control_suite() {
  log "control registry suite"
  run_with_env \
    "TEST_REGISTRY_DATABASE_URL=$(app_url_for bijmantra_test_control_registry)" \
    "TEST_REGISTRY_MAINT_URL=$(app_url_for postgres)" \
    -- test -p bij-control
}

run_jetstream_suites() {
  if [[ -z "${NATS_URL}" ]]; then
    log "NATS_URL unset: skipping the two JetStream exchange suites"
    log "they require a real broker; a skip here is not a broker-outage result"
    return 0
  fi
  export BIJMANTRA_TEST_NATS_URL="${NATS_URL}"

  log "jetstream suite: seedlot"
  run_with_env \
    "BIJMANTRA_TEST_BOOTSTRAP_URL=$(admin_url_for postgres)" \
    "BIJMANTRA_TEST_APP_URL=$(app_url_for seedlot_exchange)" \
    "BIJMANTRA_TEST_DRAINER_URL=$(drainer_url_for seedlot_drainer seedlot_exchange)" \
    -- test -p bij-gateway --test jetstream_exchange -- --test-threads=1

  log "jetstream suite: polyglot"
  run_with_env \
    "BIJMANTRA_TEST_BOOTSTRAP_URL=$(admin_url_for postgres)" \
    "BIJMANTRA_TEST_APP_URL=$(app_url_for polyglot_exchange)" \
    "BIJMANTRA_TEST_DRAINER_URL=$(drainer_url_for polyglot_drainer polyglot_exchange)" \
    -- test -p bij-gateway-polyglot --test jetstream_exchange -- --test-threads=1
}

main() {
  if ! command -v psql >/dev/null 2>&1; then
    log "psql is required to provision disposable databases"
    return 1
  fi

  provision_roles
  provision_databases

  if [[ "${1:-}" == "--provision-only" ]]; then
    log "provisioning complete; not running tests"
    return 0
  fi

  run_lib_and_contract_tests
  run_marked_cell_suites
  run_unmarked_cell_suites
  run_control_suite
  run_jetstream_suites

  log ""
  log "workspace tests completed against disposable infrastructure"
  if [[ -z "${NATS_URL}" ]]; then
    log "NOT RUN: JetStream exchange suites (NATS_URL unset)"
  fi
  if [[ "${SKIP_PODMAN_TESTS:-0}" == "1" ]] || ! command -v podman >/dev/null 2>&1; then
    log "NOT RUN: seedlot container-level backup/restore test (needs podman against the development container)"
  fi
}

main "$@"
