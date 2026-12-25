#!/usr/bin/env bash
set -euo pipefail

# The integration test migrates the supplied database. Give it a private
# Unix-socket cluster and never use any database URL from the environment.
scratch=$(mktemp -d /tmp/aum-assurance-pg.XXXXXX)
started=false
cleanup() {
  if "$started"; then
    pg_ctl -D "$scratch/data" -m immediate -w stop >/dev/null || return
  fi
  rm -r -- "$scratch"
}
trap cleanup EXIT

initdb -D "$scratch/data" -U bootstrap --auth-local=trust --auth-host=reject --no-locale --encoding=UTF8 >/dev/null
pg_ctl -D "$scratch/data" -l "$scratch/postgres.log" -o "-F -h '' -k $scratch" -w start >/dev/null
started=true
env -u PGHOSTADDR -u PGSERVICE psql -X --host "$scratch" --port 5432 --username bootstrap --dbname postgres --set ON_ERROR_STOP=1 <<'SQL'
CREATE ROLE assurance LOGIN NOSUPERUSER NOBYPASSRLS;
CREATE DATABASE assurance OWNER assurance;
SQL

export AUM_TEST_DATABASE_URL="postgresql://assurance@localhost:5432/assurance?host=$scratch"
pg_ctl --version
cargo test --locked -p aum-genx --test analysis_pg_test -- \
  gblup_run_survives_reconnect_and_rls_hides_other_tenants --ignored --exact
