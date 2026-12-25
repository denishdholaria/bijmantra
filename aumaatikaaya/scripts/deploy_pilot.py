"""Manual, host-local AuMaatiKaaya pilot release. No generic target or unattended mode."""

import argparse
import contextlib
import ctypes
import fcntl
import hashlib
import json
import os
import re
import shlex
import shutil
import subprocess
import sys
import tempfile
import time
from pathlib import Path
from urllib.parse import urlsplit

ROOT = Path(__file__).resolve().parents[1]
CONFIG = Path.home() / ".config/aum-pilot"
STATE = Path.home() / ".local/state/aum-pilot"
API = Path.home() / ".local/share/aum-pilot/aum-wiring"
WEB = Path("/srv/pilot-frontend/aumatikaya")
ORIGIN = "https://pilot.bijmantra.org"
LOCAL = "http://127.0.0.1:18182"
POD = ["podman", "--cgroup-manager=cgroupfs", "exec"]
PSQL = ["psql", "-XqAtw", "-v", "ON_ERROR_STOP=1"]
# Pin SQL, embedded migration owners and grants through Phenotyping 017.
# The restoration event insert now saves its reason. All seven upgrade paths retain identical SQL.
# Research reader provisioning remains a separate administrator operation.
# Only the provision_roles.sql header comment changed since d9faf0d.
REVIEWED = "3abf66370a7a5243e5b637228bd4c4fb1fb5c409"
MIGRATIONS = [
    "germplasm/migrations/010_seed_lot_tenant_key.sql",
    "phenotyping/migrations/015_plot_image_uploads.sql",
    "phenotyping/migrations/016_plot_image_metadata_reads.sql",
    "genotyping/migrations/017_plate_lab_handoffs.sql",
    "genotyping/migrations/018_lab_order_returns.sql",
    "seedbank/migrations/001_lot_movements.sql",
    "seedbank/migrations/002_lot_transfers.sql",
    "seedbank/migrations/003_brapi_transfer_batches.sql",
    "seedbank/migrations/004_lot_read_receipts.sql",
]
TABLES = (
    "plot_image_uploads",
    "plot_image_completions",
    "plot_image_content_reads",
    "plot_image_metadata_reads",
    "plate_lab_handoffs",
    "seedbank_lot_movements",
    "seedbank_lot_reads",
)
CLEAN = {
    k: os.environ[k]
    for k in (
        "PATH",
        "HOME",
        "USER",
        "XDG_RUNTIME_DIR",
        "DBUS_SESSION_BUS_ADDRESS",
        "LANG",
    )
    if k in os.environ
}


class Failure(Exception):
    pass


def require(ok, message):
    if not ok:
        raise Failure(message)


def run(*cmd, cwd=ROOT, env=CLEAN, data=None, out=subprocess.PIPE, timeout=60):
    # Never include arguments, environment, database output or raw stderr in diagnostics.
    try:
        result = subprocess.run(
            cmd,
            check=False,
            cwd=cwd,
            env=env,
            input=data,
            stdout=out,
            stderr=subprocess.PIPE,
            timeout=timeout,
        )
    except subprocess.TimeoutExpired:
        raise Failure(f"{cmd[0]} timed out") from None
    require(result.returncode == 0, f"{cmd[0]} failed (exit {result.returncode})")
    return result.stdout


def git(*args):
    return run("git", *args).decode().strip()


def revision():
    require(
        git("branch", "--show-current") == "main",
        "Use the integrated local main branch",
    )
    rev = git("rev-parse", "--verify", "HEAD^{commit}")
    print("Selected local main", rev, flush=True)
    require(
        not git("status", "--porcelain", "--untracked-files=all"),
        "Dirty checkout. Review and integrate changes first. No working files will be shipped.",
    )
    require(
        not git("rev-list", "--max-count=1", f"{rev}..origin/main"),
        "Local main is behind or diverged from the locally known origin/main",
    )
    return rev


def check_migration_revision(rev):
    run("git", "merge-base", "--is-ancestor", REVIEWED, rev)
    require(
        not git(
            "diff",
            "--name-only",
            REVIEWED,
            rev,
            "--",
            "aum-backend/**/*.sql",
            "aum-backend/**/pg.rs",
            "aum-backend/**/migrat*.rs",
        ),
        "Database source changed since the reviewed pilot delta. Review migration and rollback first.",
    )


PILOT_TRANSACTION = """BEGIN;
SET LOCAL lock_timeout='5s';
SET LOCAL statement_timeout='90s';
SET LOCAL ROLE aum_pilot_migrator;
SET LOCAL search_path=public;
"""


def migration_sql(rev, stage="legacy"):
    check_migration_revision(rev)
    require(stage in ("legacy", "collections", "lot-registration", "vault-registration"), "Unknown migration baseline")
    parts = []
    grants = ""
    created = ["seedbank_vault_registrations"]
    if stage == "legacy":
        parts.extend(git("show", f"{rev}:aum-backend/capabilities/aum-{name}") for name in MIGRATIONS)
        tables = ", ".join(TABLES)
        created.extend(TABLES)
        grants = f"""
REVOKE ALL ON TABLE {tables} FROM aum_pilot_runtime;
GRANT SELECT, INSERT ON TABLE {tables} TO aum_pilot_runtime;
"""
    if stage in ("legacy", "collections"):
        created.extend(["personal_notifications", "accession_field_collections"])
        parts.extend([
            git("show", f"{rev}:aum-backend/hrleem/aum-admin/migrations/001_personal_notifications.sql"),
            git("show", f"{rev}:aum-backend/capabilities/aum-germplasm/migrations/011_field_collections.sql"),
        ])
        grants += """
REVOKE ALL ON TABLE personal_notifications, accession_field_collections FROM aum_pilot_runtime;
GRANT SELECT, INSERT ON TABLE personal_notifications, accession_field_collections TO aum_pilot_runtime;
GRANT UPDATE (read_at, dismissed_at) ON TABLE personal_notifications TO aum_pilot_runtime;
"""
    if stage != "vault-registration":
        created.append("seed_lot_registrations")
        parts.append(git("show", f"{rev}:aum-backend/capabilities/aum-germplasm/migrations/012_seed_lot_registrations.sql"))
        grants += """
REVOKE ALL ON TABLE seed_lot_registrations FROM aum_pilot_runtime;
GRANT SELECT, INSERT ON TABLE seed_lot_registrations TO aum_pilot_runtime;
"""
    parts.append(git("show", f"{rev}:aum-backend/capabilities/aum-seedbank/migrations/005_vault_registrations.sql"))
    guards = " OR ".join(f"to_regclass('public.{t}') IS NOT NULL" for t in created)
    return (
        PILOT_TRANSACTION
        + f"""DO $$ BEGIN
 IF current_database() <> 'aum_pilot' OR {guards}
 THEN RAISE EXCEPTION 'Unexpected migration baseline'; END IF;
END $$;
"""
        + "\n".join(parts)
        + grants
        + """
REVOKE ALL ON TABLE seedbank_vault_registrations FROM aum_pilot_runtime;
GRANT SELECT, INSERT ON TABLE seedbank_vault_registrations TO aum_pilot_runtime;
COMMIT;
"""
    ).encode()


PRIVATE = ("conversations", "messages", "case_files", "run_events", "todos", "reevu_feedback")
READ_STATE = "conversation_read_state"
RECEIPTS = "reevu_tool_receipts"
# Only the old unowned mapping table is eligible. An unexpected policy could
# allow reads even after enabling RLS, so a policy always requires review.
THREAD_STATE = """coalesce((SELECT CASE
 WHEN c.relkind <> 'r' OR c.relowner <> 'aum_pilot_migrator'::regrole
 OR EXISTS (SELECT FROM pg_policy WHERE polrelid=c.oid)
 OR has_table_privilege('aum_pilot_runtime',c.oid,'TRUNCATE')
 OR (SELECT array_agg(attname::text ORDER BY attnum) FROM pg_attribute
     WHERE attrelid=c.oid AND attnum>0 AND NOT attisdropped)
    IS DISTINCT FROM ARRAY['conversation_id','codex_thread_id','updated_at'] THEN 'unexpected'
 WHEN relrowsecurity AND relforcerowsecurity THEN 'protected'
 WHEN NOT relrowsecurity AND NOT relforcerowsecurity THEN 'pending'
 ELSE 'unexpected' END
 FROM pg_class c WHERE c.oid=to_regclass('public.reevu_codex_threads')), 'absent')"""


# A policy name alone cannot establish that the tenant predicate still applies.
EVENT_READ_STATE = """coalesce((SELECT CASE WHEN
 c.relowner='aum_pilot_migrator'::regrole AND c.relkind='r' AND relrowsecurity AND relforcerowsecurity
 AND (SELECT array_agg(attname::text ORDER BY attnum) FROM pg_attribute
      WHERE attrelid=c.oid AND attnum>0 AND NOT attisdropped)
     = ARRAY['tenant_id','id','actor_issuer','actor_subject','source','event_ids','recorded_at']
 AND has_table_privilege('aum_pilot_runtime',c.oid,'SELECT')
 AND has_table_privilege('aum_pilot_runtime',c.oid,'INSERT')
 AND NOT has_any_column_privilege('aum_pilot_runtime',c.oid,'UPDATE')
 AND NOT has_table_privilege('aum_pilot_runtime',c.oid,'DELETE,TRUNCATE')
 AND (SELECT count(*)=1 AND bool_and(polname='tenant_isolation' AND polcmd='*'
      AND pg_get_expr(polqual,polrelid)=$policy$(tenant_id = (NULLIF(current_setting('app.current_tenant'::text, true), ''::text))::uuid)$policy$
      AND pg_get_expr(polwithcheck,polrelid)=pg_get_expr(polqual,polrelid))
      FROM pg_policy WHERE polrelid=c.oid)
 THEN 'ready' ELSE 'unexpected' END FROM pg_class c
 WHERE c.oid=to_regclass('public.plot_event_reads')), 'absent')"""


def deployment_schema():
    previous = schema()
    tables = ", ".join(f"'{t}'" for t in (*PRIVATE, READ_STATE, RECEIPTS))
    result = database(f"""BEGIN READ ONLY;
SELECT count(*), count(*) FILTER (WHERE
 relname NOT IN ('{READ_STATE}','{RECEIPTS}') AND NOT relrowsecurity AND NOT relforcerowsecurity
 AND NOT EXISTS (SELECT FROM pg_policy WHERE polrelid=c.oid)
 AND NOT EXISTS (SELECT FROM pg_attribute WHERE attrelid=c.oid AND attname IN ('reevu_actor','reevu_tenant'))),
 count(*) FILTER (WHERE relrowsecurity AND relforcerowsecurity
 AND (SELECT count(*) FROM pg_attribute WHERE attrelid=c.oid AND attname IN ('reevu_actor','reevu_tenant'))=2
 AND (SELECT array_agg(polname::text ORDER BY polname) FROM pg_policy WHERE polrelid=c.oid)
 = CASE WHEN relname='{RECEIPTS}' THEN ARRAY['reevu_owner','reevu_receipt_view'] ELSE ARRAY['reevu_owner'] END
 AND has_table_privilege('aum_pilot_runtime',c.oid,'SELECT')
 AND has_table_privilege('aum_pilot_runtime',c.oid,'INSERT')
 AND CASE WHEN relname='{RECEIPTS}' THEN NOT has_table_privilege('aum_pilot_runtime',c.oid,'UPDATE,DELETE,TRUNCATE')
          WHEN relname='{READ_STATE}' THEN has_table_privilege('aum_pilot_runtime',c.oid,'UPDATE')
          ELSE true END),
 bool_and(relowner='aum_pilot_migrator'::regrole AND relkind='r')
 FROM pg_class c WHERE relnamespace='public'::regnamespace AND relname IN ({tables});
SELECT {THREAD_STATE};
SELECT {EVENT_READ_STATE};
ROLLBACK;""".encode()).splitlines()
    require(len(result) == 3 and result[1] in ("absent", "pending", "protected"),
            "Unexpected legacy REEVU thread storage or policies")
    result, threads, event_reads = result
    if result == "6|6|0|t":
        previous = previous or "private-reevu"
    else:
        require(result == "8|0|8|t" and not previous, "Unexpected REEVU schema or privileges")
        previous = "reevu-threads" if threads == "pending" else None
    if event_reads == "absent":
        return previous or "plot-event-reads"
    require(event_reads == "ready" and not previous, "Unexpected plot event receipt schema or privileges")
    return None


def deployment_sql(rev, stage):
    if stage == "plot-event-reads":
        check_migration_revision(rev)
        prefix = PILOT_TRANSACTION
    else:
        prefix = reevu_upgrade_sql(rev, stage).decode().rsplit("COMMIT;", 1)[0]
    migration = git("show", f"{rev}:aum-backend/capabilities/aum-phenotyping/migrations/017_plot_event_reads.sql")
    return (prefix + f"""
DO $$ BEGIN
 IF current_database() <> 'aum_pilot' OR to_regclass('public.plot_event_reads') IS NOT NULL
 THEN RAISE EXCEPTION 'Unexpected plot event receipt baseline'; END IF;
END $$;
{migration}
REVOKE ALL ON TABLE plot_event_reads FROM aum_pilot_runtime;
GRANT SELECT, INSERT ON TABLE plot_event_reads TO aum_pilot_runtime;
COMMIT;
""").encode()


def reevu_upgrade_sql(rev, stage):
    # Use the same reviewed-source guard for both the standalone and cumulative upgrade.
    if stage in ("private-reevu", "reevu-threads"):
        check_migration_revision(rev)
        prefix = PILOT_TRANSACTION
    else:
        prefix = migration_sql(rev, stage).decode().rsplit("COMMIT;", 1)[0]
    if stage == "reevu-threads":
        return (prefix + f"""
LOCK TABLE public.reevu_codex_threads IN ACCESS EXCLUSIVE MODE;
DO $$ BEGIN
 IF current_database() <> 'aum_pilot' OR {THREAD_STATE} <> 'pending'
 OR to_regclass('public.reevu_tool_receipts') IS NULL
 THEN RAISE EXCEPTION 'Unexpected REEVU thread baseline'; END IF;
END $$;
ALTER TABLE public.reevu_codex_threads ENABLE ROW LEVEL SECURITY;
ALTER TABLE public.reevu_codex_threads FORCE ROW LEVEL SECURITY;
COMMIT;
""").encode()
    migration = git("show", f"{rev}:aum-backend/capabilities/aum-reevu/migrations/002_private_agent_data.sql")
    occupied = " OR ".join(f"EXISTS (SELECT FROM {t})" for t in PRIVATE)
    return (prefix + f"""
LOCK TABLE {', '.join(PRIVATE)} IN ACCESS EXCLUSIVE MODE;
DO $$ BEGIN
 IF current_database() <> 'aum_pilot' OR to_regclass('{RECEIPTS}') IS NOT NULL
 OR to_regclass('{READ_STATE}') IS NOT NULL OR {occupied}
 OR {THREAD_STATE} = 'unexpected'
 OR EXISTS (SELECT FROM pg_policies WHERE schemaname='public' AND tablename IN
 ({', '.join(repr(t) for t in PRIVATE)}))
 THEN RAISE EXCEPTION 'Unexpected or populated REEVU baseline. Review ownership first.'; END IF;
END $$;
CREATE TABLE conversation_read_state (conversation_id UUID PRIMARY KEY, last_read_message_id UUID);
{migration}
REVOKE ALL ON TABLE conversation_read_state, reevu_tool_receipts FROM aum_pilot_runtime;
GRANT SELECT, INSERT ON TABLE reevu_tool_receipts TO aum_pilot_runtime;
GRANT SELECT, INSERT, UPDATE ON TABLE conversation_read_state TO aum_pilot_runtime;
COMMIT;
""").encode()


def digest(path):
    with path.open("rb") as stream:
        return hashlib.file_digest(stream, "sha256").hexdigest()


def service(*args):
    return run("systemctl", "--user", *args).decode().strip()


def public_env():
    ids = json.loads((CONFIG / "identity-state.json").read_text())
    values = {
        "VITE_API_URL": ORIGIN,
        "VITE_SOCKET_URL": ORIGIN,
        "VITE_AUTH_PROVIDER": "zitadel",
        "VITE_LOCAL_PASSWORD_LOGIN_ENABLED": "false",
        "VITE_ZITADEL_ISSUER": ORIGIN,
    }
    for key, name in (
        ("organization", "ORG"),
        ("project", "PROJECT"),
        ("client", "CLIENT"),
    ):
        require(re.fullmatch(r"[0-9]+", ids[key]), f"Invalid pilot identity {key}")
        values[f"VITE_ZITADEL_{name}_ID"] = ids[key]
    return values


def check_restart_target():
    unit = "aum-pilot.service"

    def setting(key):
        return service("show", unit, "-p", key, "--value")

    require("path=" + str(API) + " " in setting("ExecStart"), "Unexpected pilot unit executable")
    files = [str(CONFIG / file) + " (ignore_errors=no)" for file in ("backend.env", "reevu.env")]
    require(setting("EnvironmentFiles").splitlines() == files, "Unexpected pilot environment files")
    settings = dict(item.split("=", 1) for item in shlex.split(setting("Environment")))
    for name in ("backend.env", "reevu.env"):
        for line in (CONFIG / name).read_text().splitlines():
            if line.strip() and not line.startswith("#"):
                key, sep, value = line.partition("=")
                require(sep and key == key.strip(), "Invalid environment file entry")
                if name == "reevu.env":
                    require(
                        not key.startswith(("AUM_", "BIJMANTRA_OIDC_")) and "DATABASE_URL" not in key,
                        "Unexpected pilot override in REEVU configuration",
                    )
                settings[key] = value
    for key, value in {
        "AUM_RUN_MIGRATIONS": "false",
        "AUM_AUTH_MODE": "oidc",
        "AUM_BIND_ADDR": "127.0.0.1:18182",
        "AUM_ENV": "production",
        "BIJMANTRA_OIDC_ISSUER": ORIGIN,
    }.items():
        require(settings.get(key) == value, f"Unsafe restart setting: {key}")
    check_database_urls(settings)


def check_database_urls(env):
    roles = {"DATABASE_URL": "aum_pilot_runtime", "WORKER_DATABASE_URL": "aum_pilot_worker"}
    if "REEVU_RESEARCH_DATABASE_URL" in env:
        roles["REEVU_RESEARCH_DATABASE_URL"] = "aum_reevu_reader"
    for key, role in roles.items():
        u = urlsplit(env[key])
        require(
            (u.scheme, u.hostname, u.port, u.path, u.username, u.query)
            == ("postgresql", "127.0.0.1", 5434, "/aum_pilot", role, "") and not u.fragment,
            f"Wrong pilot target or role in {key}",
        )


def running():
    pid = int(service("show", "aum-pilot.service", "-p", "MainPID", "--value"))
    require(pid > 0, "Pilot API is stopped")
    proc = Path("/proc") / str(pid)
    require((proc / "exe").samefile(API), "Unexpected running API executable")
    env = dict(
        item.split("=", 1) for item in (proc / "environ").read_bytes().decode().split("\0") if item
    )
    expected = {
        "AUM_ENV": "production",
        "AUM_AUTH_MODE": "oidc",
        "AUM_RUN_MIGRATIONS": "false",
        "AUM_BIND_ADDR": "127.0.0.1:18182",
        "BIJMANTRA_OIDC_ISSUER": ORIGIN,
        "BIJMANTRA_OIDC_AUDIENCE": public_env()["VITE_ZITADEL_PROJECT_ID"],
    }
    for key, val in expected.items():
        require(env.get(key) == val, f"Unexpected effective {key}")
    configured = dict(
        line.split("=", 1)
        for line in (CONFIG / "backend.env").read_text().splitlines()
        if "=" in line and not line.startswith("#")
    )
    require(
        all(
            configured.get(key)
            for key in (
                "DATABASE_URL",
                "WORKER_DATABASE_URL",
                "BIJMANTRA_OIDC_ISSUER",
                "BIJMANTRA_OIDC_AUDIENCE",
                "BIJMANTRA_OIDC_TENANT_CLAIM",
            )
        ),
        "Missing settings in pilot backend.env",
    )
    check_database_urls(env)
    require(
        all(env.get(k) == v for k, v in configured.items()),
        "Pilot backend.env differs from running API",
    )
    return digest(API)


def installed():
    binary = running()
    print("Running API SHA-256", binary)
    for path in sorted((STATE / "candidates").iterdir(), reverse=True):
        if not (path / "PROMOTED").exists() and not (path / "SOURCE.patch").exists():
            continue
        exe = path / "bin/aum-wiring"
        if (
            exe.is_file()
            and digest(exe) == binary
            and all(
                digest(WEB / f) == digest(path / "web" / f) for f in ("index.html", "service-worker.js")
            )
        ):
            base = (path / "BASE_REVISION").read_text().strip()
            patch = path / "SOURCE.patch"
            label = " + patch " + digest(patch) if patch.exists() and patch.stat().st_size else ""
            print("Installed pair", path.name, base + label)
            return path
    raise Failure("Unrecognized pilot API/browser pair. Reconcile package provenance first.")


def fetch(url):
    try:
        return run(
            "curl",
            "--noproxy",
            "*",
            "-sS",
            "--max-time",
            "10",
            "--write-out",
            "\n%{http_code}",
            url,
        ).rsplit(b"\n", 1)
    except Failure as err:
        raise Failure(f"{url} {err}") from None


def get(url):
    body, code = fetch(url)
    require(code == b"200", f"{url} returned HTTP {code.decode()}")
    return body


def health(web):
    for base in (LOCAL, ORIGIN + "/api/v2"):
        for route in ("/health", "/health/ready"):
            require(
                get(base + route).strip() == b"ok",
                f"Bad API response at {base + route}",
            )
    index = (web / "index.html").read_bytes()
    entry = re.search(rb'src="/(assets/[\w.-]+\.js)"', index)
    require(entry, "Missing browser entry chunk")
    for path in ("index.html", "service-worker.js", entry[1].decode()):
        require(
            get(ORIGIN + "/" + path) == (web / path).read_bytes(),
            "Served file mismatch: " + path,
        )
    require(get(ORIGIN + "/") == index, "Served root differs from selected browser")
    calls = json.loads(get(ORIGIN + "/brapi/v2/serverinfo"))["result"]["calls"]
    require(
        calls and fetch(ORIGIN + "/api/auth/me")[1] == b"401",
        "BrAPI or anonymous access check failed",
    )
    print(
        "API, web assets, anonymous denial and BrAPI OK",
        sum(len(c["methods"]) for c in calls),
        "operations",
    )
    check_identity()
    return profile(calls)


def profile(calls):
    operations = set()
    for entry in calls:
        require(
            entry["versions"] == ["2.1"] and "application/json" in entry["contentTypes"],
            "Unexpected BrAPI version or content type",
        )
        for method in entry["methods"]:
            operation = (method, entry["service"])
            require(operation not in operations, "Duplicate BrAPI operation")
            operations.add(operation)
    return frozenset(operations)


def same_profile(before, after):
    require(
        before == after,
        f"Unexpected BrAPI change. Missing {sorted(before - after)}, added {sorted(after - before)}",
    )


def compare_assets(web):
    assets = [f for f in web.rglob("*") if f.is_file()]
    for path in assets:
        rel = path.relative_to(web)
        require(
            (WEB / rel).is_file() and digest(path) == digest(WEB / rel), f"Deployed file mismatch: {rel}"
        )
    print(
        f"Checked {len(assets)} browser files against the release. Previous hashed chunks may coexist."
    )


def same_application(base, rev):
    require(re.fullmatch(r"[a-f0-9]{40}", base), "Invalid package revision")
    return not git("diff", "--name-only", base, rev, "--", "aum-backend", "aum-frontend")


def parity(candidate, operations):
    compare_assets(candidate / "web")
    base = (candidate / "BASE_REVISION").read_text().strip()
    rev = git("rev-parse", "HEAD")
    patch = candidate / "SOURCE.patch"
    aligned = not (patch.exists() and patch.stat().st_size) and same_application(base, rev)
    pending = deployment_schema()
    print("Application trees compared to local HEAD", rev, "match" if aligned else "differ or patched")
    print("Uncommitted files excluded:", "yes" if git("status", "--porcelain") else "none")
    print("Schema:", f"upgrade pending ({pending})" if pending else "reviewed upgrade applied")
    print("Advertised BrAPI operations:")
    for method, service_name in sorted(operations):
        print(f"  {method} /brapi/v2/{service_name}")
    pid = int(service("show", "aum-pilot.service", "-p", "MainPID", "--value"))
    settings = dict(
        v.split(b"=", 1) for v in (Path("/proc") / str(pid) / "environ").read_bytes().split(b"\0") if v
    )
    for flag in (
        "GERMPLASM_PROFILE",
        "SEED_LOT_TRANSACTIONS",
        "SEED_LOT_TRANSACTION_WRITES",
        "PLOT_IMAGE_READS",
    ):
        key = "AUM_BRAPI_" + flag
        print(key, "enabled" if settings.get(key.encode()) == b"1" else "off")
    print(
        "Plot image object storage settings:",
        "present"
        if all(
            settings.get(b"AUM_PLOT_IMAGE_S3_" + k)
            for k in (b"BUCKET", b"REGION", b"ENDPOINT", b"ACCESS_KEY", b"SECRET_KEY")
        )
        else "incomplete",
    )
    print("Active memberships with explicit grants (counts only)")
    print(
        database(b"""BEGIN READ ONLY;
WITH permissions(p) AS (VALUES ('germplasm:accession:read'),('germplasm:accession:write'),
 ('genotyping.read'),('genotyping.write'),('genotyping.lab_handoff.record'),
 ('seedbank:movement:read'),('seedbank:movement:write'),
 ('phenotyping:plot-image:read'),('phenotyping:plot-image:write'))
SELECT p,count(m.id) FROM permissions
 LEFT JOIN membership_permissions mp ON mp.permission=p
 LEFT JOIN memberships m ON m.id=mp.membership_id AND m.status='active'
 GROUP BY p ORDER BY p;
ROLLBACK;""")
    )
    require(aligned and not pending, "Release or database differs from the integrated application")


def check_identity():
    discovery = json.loads(get(ORIGIN + "/.well-known/openid-configuration"))
    require(
        discovery.get("issuer") == ORIGIN and discovery.get("jwks_uri") == ORIGIN + "/oauth/v2/keys",
        "Unexpected OIDC issuer or keys URI",
    )
    require(json.loads(get(discovery["jwks_uri"]))["keys"], "Missing OIDC keys")
    get(ORIGIN + "/ui/v2/login/healthy")
    print("OIDC discovery, keys and Login V2 OK")


def database(sql):
    return (
        run(
            *POD,
            "-i",
            "AuMatiKaya",
            *PSQL,
            "-U",
            "aum",
            "-d",
            "aum_pilot",
            data=sql,
            timeout=180,
        )
        .decode()
        .strip()
    )


def schema():
    tables = ", ".join(f"'{t}'" for t in TABLES)
    result = database(
        f"""BEGIN READ ONLY;
SELECT current_database()='aum_pilot' AND (SELECT relowner='aum_pilot_migrator'::regrole AND relforcerowsecurity
 FROM pg_class WHERE oid='accessions'::regclass) AND
 (SELECT NOT rolsuper AND NOT rolbypassrls FROM pg_roles WHERE rolname='aum_pilot_runtime');
SELECT count(*), count(*) FILTER (WHERE relforcerowsecurity AND relrowsecurity
 AND has_table_privilege('aum_pilot_runtime',oid,'SELECT')
 AND has_table_privilege('aum_pilot_runtime',oid,'INSERT')
 AND NOT has_table_privilege('aum_pilot_runtime',oid,'UPDATE,DELETE,TRUNCATE')),
 EXISTS (SELECT FROM pg_constraint WHERE conrelid='plate_return_receipts'::regclass
 AND conname='plate_return_lab_handoff' AND convalidated)
 FROM pg_class WHERE relnamespace='public'::regnamespace AND relname IN ({tables});
SELECT count(*), count(*) FILTER (WHERE relforcerowsecurity AND relrowsecurity
 AND relowner='aum_pilot_migrator'::regrole
 AND has_table_privilege('aum_pilot_runtime',oid,'SELECT')
 AND has_table_privilege('aum_pilot_runtime',oid,'INSERT')
 AND NOT has_table_privilege('aum_pilot_runtime',oid,'UPDATE,DELETE,TRUNCATE')
 AND (SELECT count(*)=1 FROM pg_policy WHERE polrelid=oid_ref.oid)
 AND NOT EXISTS (SELECT FROM pg_attribute WHERE attrelid=oid_ref.oid AND attnum>0 AND NOT attisdropped
     AND has_column_privilege('aum_pilot_runtime',attrelid,attnum,'UPDATE')
         IS DISTINCT FROM (oid_ref.relname='personal_notifications' AND attname IN ('read_at','dismissed_at'))))
 FROM pg_class oid_ref WHERE relnamespace='public'::regnamespace
 AND relname IN ('personal_notifications','accession_field_collections');
SELECT count(*), count(*) FILTER (WHERE relforcerowsecurity AND relrowsecurity
 AND relowner='aum_pilot_migrator'::regrole
 AND has_table_privilege('aum_pilot_runtime',oid,'SELECT')
 AND has_table_privilege('aum_pilot_runtime',oid,'INSERT')
 AND NOT has_any_column_privilege('aum_pilot_runtime',oid,'UPDATE')
 AND NOT has_table_privilege('aum_pilot_runtime',oid,'DELETE,TRUNCATE')
 AND (SELECT count(*)=1 AND bool_and(polname='registration_tenant') FROM pg_policy WHERE polrelid=r.oid)
 AND (SELECT count(*)=2 FROM pg_constraint WHERE conrelid=r.oid AND contype='f' AND convalidated))
 FROM pg_class r WHERE relnamespace='public'::regnamespace AND relname='seed_lot_registrations';
SELECT count(*), count(*) FILTER (WHERE relforcerowsecurity AND relrowsecurity
 AND relowner='aum_pilot_migrator'::regrole
 AND has_table_privilege('aum_pilot_runtime',oid,'SELECT')
 AND has_table_privilege('aum_pilot_runtime',oid,'INSERT')
 AND NOT has_any_column_privilege('aum_pilot_runtime',oid,'UPDATE')
 AND NOT has_table_privilege('aum_pilot_runtime',oid,'DELETE,TRUNCATE')
 AND (SELECT count(*)=1 AND bool_and(polname='vault_registration_tenant') FROM pg_policy WHERE polrelid=r.oid)
 AND (SELECT count(*)=1 FROM pg_constraint WHERE conrelid=r.oid AND contype='f' AND convalidated
      AND confrelid='public.seedbank_vaults'::regclass)
 AND EXISTS (SELECT FROM pg_index WHERE indrelid=r.oid AND indisunique AND indisvalid
      AND indexrelid=to_regclass('public.seedbank_vault_registration_label')))
 FROM pg_class r WHERE relnamespace='public'::regnamespace AND relname='seedbank_vault_registrations';
ROLLBACK;""".encode()
    )
    existing = f"t\n{len(TABLES)}|{len(TABLES)}|t"
    stages = {
        "t\n0|0|f\n0|0\n0|0\n0|0": "legacy",
        existing + "\n0|0\n0|0\n0|0": "collections",
        existing + "\n2|2\n0|0\n0|0": "lot-registration",
        existing + "\n2|2\n1|1\n0|0": "vault-registration",
        existing + "\n2|2\n1|1\n1|1": None,
    }
    require(result in stages, "Unexpected pilot schema or runtime grants. Manual review required.")
    return stages[result]


def preflight():
    for tool in (
        "git",
        "curl",
        "systemctl",
        "podman",
        "cargo",
        "bun",
        "tar",
        "pg_restore",
        "initdb",
        "pg_ctl",
        "psql",
    ):
        require(shutil.which(tool), f"Missing prerequisite: {tool}")
    for path in (
        WEB,
        API,
        STATE / "backups",
        STATE / "candidates",
        CONFIG / "backend.env",
        CONFIG / "reevu.env",
        CONFIG / "identity-state.json",
        STATE / "release.lock",
    ):
        require(
            path.exists() and path.owner() == Path.home().owner() and not path.is_symlink(),
            f"Missing or unexpected host path {path}",
        )
    for path in (WEB.parent, API.parent, STATE / "backups", STATE / "candidates"):
        require(os.access(path, os.W_OK), f"Not writable: {path}")
    require(
        service("show", "aum-pilot.service", "-p", "NeedDaemonReload", "--value") == "no",
        "Pending pilot service unit changes",
    )
    require(
        hasattr(ctypes.CDLL(None), "renameat2"),
        "Atomic web directory exchange unavailable",
    )
    for unit in ("aum-pilot-infra", "aum-pilot", "aum-pilot-proxy"):
        try:
            require(service("is-active", unit + ".service") == "active", "Inactive " + unit)
        except Failure:
            raise Failure("Inactive pilot service: " + unit) from None
    require(
        run("podman", "--cgroup-manager=cgroupfs", "port", "AuMatiKaya", "5432/tcp").strip()
        == b"127.0.0.1:5434",
        "Unexpected pilot PostgreSQL mapping",
    )
    for container, user, db in (
        ("AuMatiKaya", "aum", "aum_pilot"),
        ("aum-pilot-identity-db", "postgres", "zitadel"),
    ):
        run(*POD, container, "pg_dump", "--version")
        require(
            run(
                *POD,
                container,
                *PSQL,
                "-U",
                user,
                "-d",
                db,
                "-c",
                "SELECT current_database()",
            ).strip()
            == db.encode(),
            f"Wrong database: {db}",
        )
    check_restart_target()
    need = deployment_schema()
    print("Schema:", f"reviewed pilot upgrade pending ({need})" if need else "current")
    return need


def build(rev, candidate):
    with tempfile.TemporaryDirectory(dir=candidate) as tmp:
        src = Path(tmp)
        with (src / "source.tar").open("wb") as stream:
            run(
                "git",
                "archive",
                rev,
                "aum-backend",
                "aum-frontend",
                out=stream,
                timeout=300,
            )
        run("tar", "-xf", "source.tar", cwd=src, timeout=180)
        back, front = src / "aum-backend", src / "aum-frontend"
        for step, cmd, folder, env in (
            (
                "Rust",
                [
                    "cargo",
                    "build",
                    "--locked",
                    "--release",
                    "-p",
                    "aum-wiring",
                    "--bins",
                ],
                back,
                CLEAN,
            ),
            ("Bun dependencies", ["bun", "install", "--frozen-lockfile"], front, CLEAN),
            ("TypeScript", ["bun", "run", "typecheck"], front, CLEAN),
            ("Vite", ["bun", "run", "build"], front, CLEAN | public_env()),
        ):
            print("Building", step, flush=True)
            with (candidate / (step + ".log")).open("wb") as log:
                result = subprocess.run(
                    cmd, check=False, env=env, cwd=folder, stdout=log, stderr=subprocess.STDOUT
                )
                require(not result.returncode, f"{step} failed. Private log: {log.name}")
        (candidate / "bin").mkdir()
        for exe in ("aum-wiring", "migrate"):
            shutil.copy2(back / "target/release" / exe, candidate / "bin" / exe)
        shutil.copytree(front / "dist", candidate / "web")
        for path in ("index.html", "service-worker.js"):
            require(
                (candidate / "web" / path).stat().st_size,
                "Missing browser artifact " + path,
            )
        (candidate / "BASE_REVISION").write_text(rev + "\n")


@contextlib.contextmanager
def rehearsal_cluster():
    # Private Unix socket only. Restore as the owner without granting live access.
    with tempfile.TemporaryDirectory(prefix="aum-rehearsal-", dir="/tmp") as tmp:
        data = Path(tmp) / "data"
        env = CLEAN | {"PGHOST": tmp, "PGUSER": "bootstrap", "PGDATABASE": "aum_pilot"}
        run(
            "initdb",
            "-D",
            data,
            "-U",
            "bootstrap",
            "--auth-local=trust",
            "--auth-host=reject",
            "--no-locale",
            "--encoding=UTF8",
        )
        run(
            "pg_ctl",
            "-D",
            data,
            "-l",
            Path(tmp) / "pg.log",
            "-o",
            f"-h '' -k {tmp}",
            "-w",
            "start",
        )
        try:
            run(
                *PSQL,
                "-d",
                "postgres",
                env=env,
                data=b"""
CREATE ROLE aum_pilot_migrator BYPASSRLS;
CREATE ROLE aum_pilot_runtime;
CREATE ROLE aum_pilot_worker;
CREATE DATABASE aum_pilot OWNER aum_pilot_migrator;
""",
            )
            yield env
        finally:
            run("pg_ctl", "-D", data, "-m", "fast", "-w", "stop")


def verify_restore(archive, delta):
    with rehearsal_cluster() as env:
        run(
            "pg_restore",
            "--no-owner",
            "--no-acl",
            "--role=aum_pilot_migrator",
            "--exit-on-error",
            "-d",
            "aum_pilot",
            archive,
            env=env,
            timeout=1800,
        )
        count_query = (
            "SELECT (SELECT count(*) FROM seed_lots), (SELECT count(*) FROM plate_return_receipts), "
            "(SELECT count(*) FROM seedbank_vaults)"
        )
        before = run(*PSQL, "-c", count_query, env=env)
        if delta:
            run(*PSQL, data=delta, env=env, timeout=180)
            # The isolated restore omits ACLs. Exercise only grants in this delta.
            probes = b""
            if b"CREATE TABLE IF NOT EXISTS seedbank_vault_registrations" in delta:
                probes += b"SELECT vault_id, request_id, actor_subject FROM seedbank_vault_registrations LIMIT 0;"
            if b"CREATE TABLE IF NOT EXISTS plot_event_reads" in delta:
                require(run(*PSQL, "-c", f"SELECT {EVENT_READ_STATE}", env=env).strip() == b"ready",
                        "Unsafe plot event read receipts after rehearsal")
                probes += b"""
SET LOCAL app.current_tenant='00000000-0000-0000-0000-000000000001';
INSERT INTO plot_event_reads(tenant_id,id,actor_issuer,actor_subject,source,event_ids)
VALUES (current_setting('app.current_tenant')::uuid,gen_random_uuid(),'fixture','reviewer','native_list',ARRAY[gen_random_uuid()]);
SET LOCAL app.current_tenant='00000000-0000-0000-0000-000000000002';
DO $$ BEGIN
 IF NOT row_security_active('plot_event_reads') OR EXISTS (SELECT FROM plot_event_reads)
 THEN RAISE EXCEPTION 'Unexpected event receipt visibility'; END IF;
END $$;"""
            if b"CREATE TABLE conversation_read_state" in delta:
                probes += b"""SELECT conversation_id FROM conversation_read_state LIMIT 0;
SELECT request_id FROM reevu_tool_receipts LIMIT 0;
DO $$ BEGIN
 IF NOT row_security_active('reevu_tool_receipts') OR
 has_table_privilege(current_user,'reevu_tool_receipts','UPDATE,DELETE,TRUNCATE')
 THEN RAISE EXCEPTION 'Unsafe receipt permissions'; END IF;
END $$;"""
            if b"reevu_codex_threads" in delta:
                require(run(*PSQL, "-c", f"SELECT {THREAD_STATE}", env=env).strip() in (b"protected", b"absent"),
                        "Unprotected legacy REEVU thread mappings after rehearsal")
            if b"CREATE TABLE IF NOT EXISTS seed_lot_registrations" in delta:
                probes += b"SELECT lot_id, request_id, actor_subject FROM seed_lot_registrations LIMIT 0;"
            if b"CREATE TABLE IF NOT EXISTS personal_notifications" in delta:
                probes += b"""
SELECT accession_id FROM accession_field_collections LIMIT 0;
SELECT id FROM personal_notifications LIMIT 0;
UPDATE personal_notifications SET read_at=now(), dismissed_at=now() WHERE false;
"""
            run(*PSQL, env=env, data=b"BEGIN; SET LOCAL ROLE aum_pilot_runtime;" + probes + b"ROLLBACK;")
        require(
            before == run(*PSQL, "-c", count_query, env=env), "Rehearsal changed existing row counts"
        )
        run(
            *PSQL,
            "-c",
            "SELECT lab_handoff_id FROM plate_return_receipts LIMIT 0",
            env=env,
        )


def backup(dest, delta):
    (dest / "bin").mkdir()
    shutil.copy2(API, dest / "bin/aum-wiring")
    shutil.copytree(WEB, dest / "web")
    for container, user, db in (
        ("AuMatiKaya", "aum", "aum_pilot"),
        ("aum-pilot-identity-db", "postgres", "zitadel"),
    ):
        archive = dest / (db + ".dump")
        print("Backing up", db, flush=True)
        with archive.open("xb") as stream:
            run(
                *POD,
                container,
                "pg_dump",
                "-Fc",
                "-U",
                user,
                "-d",
                db,
                out=stream,
                timeout=1800,
            )
        run("pg_restore", "--exit-on-error", "--file=/dev/null", archive, timeout=1800)
    verify_restore(dest / "aum_pilot.dump", delta)


def checksums(root):
    paths = [root / "bin", root / "web", root / "BASE_REVISION", *root.glob("*.dump")]
    return "".join(
        f"{digest(p)}  {p.relative_to(root)}\n"
        for part in paths
        for p in (sorted(part.rglob("*")) if part.is_dir() else [part])
        if p.is_file()
    )


def stage_web(source):
    # Merge both generations before switching the shell so old tabs can still lazy-load.
    dest = Path(tempfile.mkdtemp(prefix=".aumatikaya-", dir=WEB.parent))
    for tree in (source, WEB):
        require(not any(p.is_symlink() for p in tree.rglob("*")), "Unexpected web root symlink")
    shutil.copytree(WEB, dest, dirs_exist_ok=True)
    for item in (source / "assets").iterdir():
        old = WEB / "assets" / item.name
        if old.is_file():
            require(digest(old) == digest(item), f"Conflicting asset: {item.name}")
    shutil.copytree(source, dest, dirs_exist_ok=True)
    for p in [dest, *(dest / item.relative_to(source) for item in source.rglob("*"))]:
        p.chmod(0o755 if p.is_dir() else 0o644)
    return dest


def exchange(other):
    # renameat2(RENAME_EXCHANGE) on the same filesystem leaves the old tree intact.
    result = ctypes.CDLL(None, use_errno=True).renameat2(-100, bytes(WEB), -100, bytes(other), 2)
    if result:
        raise OSError(ctypes.get_errno(), "Atomic web exchange failed")


def restart(binary):
    check_restart_target()
    with tempfile.NamedTemporaryFile(dir=API.parent, delete=False) as tmp:
        with binary.open("rb") as src:
            shutil.copyfileobj(src, tmp)
        os.fchmod(tmp.fileno(), 0o755)
    os.replace(tmp.name, API)
    service("restart", "aum-pilot.service")
    for _ in range(30):
        try:
            if get(LOCAL + "/health/ready").strip() == b"ok" and running() == digest(binary):
                service("start", "aum-pilot-proxy.service")
                return
        except Failure:
            pass
        time.sleep(1)
    raise Failure("Replacement API did not become ready")


def activate(candidate, previous, delta, expected_profile=None):
    web = stage_web(candidate / "web")
    # Keep the new chunks reachable even if a failed health check forces a back-out.
    back = stage_web(previous / "web")
    shutil.copytree(web / "assets", back / "assets", dirs_exist_ok=True)
    require(
        digest(API) == digest(previous / "bin/aum-wiring")
        and digest(WEB / "index.html") == digest(previous / "web/index.html"),
        "Pilot changed during staging",
    )
    if delta:
        print("Applying rehearsed pilot transaction")
        database(delta)
        require(not deployment_schema(), "Migration verification failed")
    switched = False
    try:
        restart(candidate / "bin/aum-wiring")
        exchange(web)
        switched = True
        actual_profile = health(candidate / "web")
        if expected_profile is not None:
            same_profile(expected_profile, actual_profile)
            compare_assets(candidate / "web")
            require(not deployment_schema(), "Pilot schema check failed after restart")
    except (Exception, KeyboardInterrupt):
        print(
            "Activation failed. Restoring previous application pair. Database left intact.",
            file=sys.stderr,
        )
        if switched:
            exchange(back)
        restart(previous / "bin/aum-wiring")
        health(previous / "web")
        print("Previous pair verified. Deployment failed.", file=sys.stderr)
        raise


def verified_package(directory, rev):
    candidate = Path(directory).resolve()
    require(
        candidate.parent == (STATE / "candidates").resolve()
        and candidate.owner() == Path.home().owner()
        and candidate.stat().st_mode & 0o077 == 0,
        "Select a private local pilot candidate",
    )
    require(
        not (candidate / "SOURCE.patch").exists()
        and not (candidate / "PROMOTED").exists()
        and not any(p.is_symlink() for p in candidate.rglob("*")),
        "Expected an unpublished, unpatched package",
    )
    base = (candidate / "BASE_REVISION").read_text().strip()
    require(same_application(base, rev), "Packaged backend or frontend differs from selected revision")
    require(
        checksums(candidate) == (candidate / "SHA256SUMS").read_text(), "Candidate checksum mismatch"
    )
    print("Prepared package", candidate.name, "built from", base, flush=True)
    return candidate


def deploy(rev, need, prepared=None):
    delta = deployment_sql(rev, need) if need else None
    candidate = verified_package(prepared, rev) if prepared else None
    require(
        sys.stdin.isatty()
        and input(f"Type deploy pilot {rev} to proceed: ") == "deploy pilot " + rev,
        "Deployment not confirmed",
    )
    stamp = time.strftime("%Y%m%dT%H%M%SZ", time.gmtime()) + "-" + rev[:12] + "."
    if candidate is None:
        candidate = Path(tempfile.mkdtemp(prefix=stamp, dir=STATE / "candidates"))
        build(rev, candidate)
        (candidate / "SHA256SUMS").write_text(checksums(candidate))
    with (STATE / "release.lock").open("r+") as lock:
        fcntl.flock(lock, fcntl.LOCK_EX | fcntl.LOCK_NB)
        require(
            revision() == rev and preflight() == need,
            "Target or source changed during build",
        )
        before = installed()
        expected_profile = health(before / "web")
        previous = Path(tempfile.mkdtemp(prefix=stamp, dir=STATE / "backups"))
        print("Recovery directory", previous, flush=True)
        backup(previous, delta)
        (previous / "SHA256SUMS").write_text(checksums(previous))
        require(
            checksums(candidate) == (candidate / "SHA256SUMS").read_text(),
            "Candidate checksum mismatch",
        )
        require(
            revision() == rev and installed() == before and deployment_schema() == need,
            "Source or pilot changed",
        )
        activate(candidate, previous, delta, expected_profile)
        (candidate / "PROMOTED").write_text(rev + "\n")
        print("Verified pilot deployment", rev, candidate)


def rollback(path):
    previous = Path(path).resolve()
    require(
        previous.parent == (STATE / "backups").resolve(),
        "Select a pilot backup directory",
    )
    require(
        (previous / "SHA256SUMS").read_text() == checksums(previous),
        "Invalid recovery checksums",
    )
    require(
        sys.stdin.isatty()
        and input(f"Type rollback pilot {previous.name} to restore only the application: ")
        == "rollback pilot " + previous.name,
        "Recovery not confirmed",
    )
    with (STATE / "release.lock").open("r+") as lock:
        fcntl.flock(lock, fcntl.LOCK_EX | fcntl.LOCK_NB)
        require((previous / "SHA256SUMS").read_text() == checksums(previous), "Recovery files changed")
        other = stage_web(previous / "web")
        restart(previous / "bin/aum-wiring")
        exchange(other)
        health(previous / "web")
        print("Recovered application pair from", previous, "Database unchanged.")


def check_browser():
    # Keep the pilot operator identity out of build environments, command lines and receipts.
    login = CONFIG / "pilot-login.env"
    require(
        login.is_file()
        and not login.is_symlink()
        and login.owner() == Path.home().owner()
        and not login.stat().st_mode & 0o077,
        "Missing or unsafe private pilot login file",
    )
    env = CLEAN.copy()
    for line in login.read_text().splitlines():
        key, _, value = line.partition("=")
        if key in ("PILOT_LOGIN", "PILOT_PASSWORD"):
            values = shlex.split(value)
            require(len(values) == 1, "Invalid pilot login setting")
            env[key] = values[0]
    node = shutil.which("node") or str(Path.home() / ".local/share/mise/installs/node/24/bin/node")
    require(
        Path(node).is_file() and (ROOT / "aum-frontend/e2e/node_modules/@playwright/test").is_dir(),
        "Install Node and the locked Playwright dependencies in aum-frontend/e2e",
    )
    require(
        subprocess.run(
            [node, ROOT / "scripts/check-pilot-ui.mjs"], env=env, cwd=ROOT, check=False
        ).returncode
        == 0,
        "Signed-in browser checks failed. See the page results above.",
    )


def main():
    os.umask(0o077)
    parser = argparse.ArgumentParser(description=__doc__)
    modes = parser.add_mutually_exclusive_group(required=True)
    for flag in ("status", "parity", "check-ui", "dry-run", "deploy"):
        modes.add_argument("--" + flag, action="store_true")
    modes.add_argument(
        "--rollback",
        metavar="BACKUP",
        help="restore only the saved pilot API and browser",
    )
    parser.add_argument(
        "--prepared",
        metavar="DIR",
        help="use an already built private pilot candidate with identical application trees",
    )
    args = parser.parse_args()
    if args.prepared and not (args.deploy or args.dry_run):
        parser.error("--prepared requires --deploy or --dry-run")
    print("Pilot only", ORIGIN, flush=True)
    if args.check_ui:
        check_identity()
        check_browser()
        return
    if args.rollback:
        rollback(args.rollback)
        return
    if args.status or args.parity:
        current = installed()
        operations = health(current / "web")
        if args.parity:
            parity(current, operations)
        return
    print("Plan: archive local main, build Rust + Bun, verify backups and isolated restore,")
    print("apply reviewed schema if needed, switch API + browser, verify services or back out.")
    failures = []
    try:
        rev = revision()
        migration_sql(rev)
    except Failure as err:
        failures.append(str(err))
    for check in (preflight, lambda: health(installed() / "web")):
        try:
            result = check()
            if check is preflight:
                need = result
        except (Failure, OSError, ValueError, KeyError) as err:
            failures.append(
                str(err)
                if isinstance(err, (OSError, Failure))
                else "Invalid or missing pilot configuration or response"
            )
    if failures:
        raise Failure("\n".join(failures))
    if args.deploy:
        deploy(rev, need, args.prepared)
    else:
        if args.prepared:
            verified_package(args.prepared, rev)
        print("Dry run passed. No changes made.")


if __name__ == "__main__":
    try:
        main()
    except (Failure, OSError, KeyboardInterrupt, EOFError, ValueError, KeyError) as err:
        sys.exit(
            f"Pilot check or deployment FAILED: {err if isinstance(err, (Failure, OSError)) else type(err).__name__}"
        )
