"""No live service, deployment path, or real database is touched."""

import json
import os
import tempfile
import unittest
from pathlib import Path
from unittest.mock import call, patch

import deploy_pilot as d


class Pilot(unittest.TestCase):
    def setUp(self):
        tmp = tempfile.TemporaryDirectory()
        self.addCleanup(tmp.cleanup)
        self.root = Path(tmp.name)
        mock = patch.multiple(d, WEB=self.root / "live", API=self.root / "api", STATE=self.root)
        mock.start()
        self.addCleanup(mock.stop)

    def test_database_target_is_pilot_only(self):
        env = {
            "DATABASE_URL": "postgresql://aum_pilot_runtime@127.0.0.1:5434/aum_pilot",
            "WORKER_DATABASE_URL": "postgresql://aum_pilot_worker@127.0.0.1:5434/aum_pilot",
        }
        d.check_database_urls(env)
        env["REEVU_RESEARCH_DATABASE_URL"] = "postgresql://aum_reevu_reader@127.0.0.1:5434/aum_pilot"
        d.check_database_urls(env)
        with self.assertRaises(d.Failure):
            d.check_database_urls(env | {"REEVU_RESEARCH_DATABASE_URL": env["DATABASE_URL"]})
        for key in env:
            for other in (
                "remote.invalid:5434/aum_pilot",
                "127.0.0.1:5434/production",
                "127.0.0.1:5434/aum_pilot?host=remote.invalid",
            ):
                with self.assertRaises(d.Failure):
                    d.check_database_urls(env | {key: env[key].split("@")[0] + "@" + other})

    def test_missing_tool(self):
        with (
            patch("shutil.which", return_value=None),
            self.assertRaisesRegex(d.Failure, "git"),
        ):
            d.preflight()

    def test_only_clean_integrated_main(self):
        for answers in (
            ["other"],
            ["main", "rev", "?? changes"],
            ["main", "rev", "", "newer"],
        ):
            with (
                patch.object(d, "git", side_effect=answers),
                self.assertRaises(d.Failure),
            ):
                d.revision()
        with patch.object(d, "git", side_effect=["main", "rev", "", ""]):
            self.assertEqual(d.revision(), "rev")

    def test_build_uses_committed_archive_for_both_components(self):
        # Exercise the actual Git archive and packaging, substituting only the compilers.
        original = d.subprocess.run

        def compiler(cmd, **kwargs):
            if cmd[0] not in ("cargo", "bun"):
                return original(cmd, **kwargs)
            cwd = kwargs["cwd"]
            self.assertFalse((cwd / ".env").exists())
            if cmd[0] == "cargo":
                self.assertIn("--locked", cmd)
                binary = cwd / "target/release"
                binary.mkdir(parents=True)
                for name in ("aum-wiring", "migrate"):
                    (binary / name).write_bytes((cwd / "Cargo.toml").read_bytes())
            elif cmd[-1] == "build":
                self.assertEqual(kwargs["env"]["VITE_API_URL"], d.ORIGIN)
                web = cwd / "dist"
                web.mkdir()
                for name in ("index.html", "service-worker.js"):
                    (web / name).write_bytes((cwd / "package.json").read_bytes())
            return d.subprocess.CompletedProcess(cmd, 0)

        with (
            patch.object(d.subprocess, "run", side_effect=compiler),
            patch.object(d, "public_env", return_value={"VITE_API_URL": d.ORIGIN}),
        ):
            d.build(d.REVIEWED, self.root)
        for out, source in [
            ("web/index.html", "aum-frontend/package.json"),
            ("bin/aum-wiring", "aum-backend/Cargo.toml"),
        ]:
            self.assertEqual(
                (self.root / out).read_bytes(), d.run("git", "show", f"{d.REVIEWED}:{source}")
            )
        self.assertEqual((self.root / "BASE_REVISION").read_text().strip(), d.REVIEWED)

    def test_declined_and_noninteractive(self):
        with (
            patch("sys.stdin.isatty", return_value=False),
            self.assertRaises(d.Failure),
        ):
            d.deploy("rev", False)
        with (
            patch("sys.stdin.isatty", return_value=True),
            patch("builtins.input", return_value="yes"),
            self.assertRaises(d.Failure),
        ):
            d.deploy("rev", False)

    def test_profile_requires_same_operations_even_with_same_count(self):
        def entry(name):
            return {
                "service": name,
                "methods": ["GET"],
                "versions": ["2.1"],
                "contentTypes": ["application/json"],
            }

        baseline = d.profile([entry("programs"), entry("studies")])
        d.same_profile(baseline, d.profile([entry("studies"), entry("programs")]))
        with self.assertRaisesRegex(d.Failure, "BrAPI change"):
            d.same_profile(baseline, d.profile([entry("programs"), entry("samples")]))
        with self.assertRaisesRegex(d.Failure, "Duplicate"):
            d.profile([entry("studies"), entry("studies")])

    def test_release_asset_drift(self):
        source = self.root / "package"
        source.mkdir()
        d.WEB.mkdir()
        (source / "chunk.js").write_text("expected")
        (d.WEB / "chunk.js").write_text("old")
        with self.assertRaisesRegex(d.Failure, "mismatch"):
            d.compare_assets(source)
        (d.WEB / "chunk.js").write_text("expected")
        (d.WEB / "retained.js").write_text("older")
        d.compare_assets(source)

    def test_prepared_release_must_match_source_and_contents(self):
        candidate = self.root / "candidates" / "sample"
        candidate.mkdir(mode=0o700, parents=True)
        (candidate / "BASE_REVISION").write_text(d.REVIEWED)
        (candidate / "SHA256SUMS").write_text(d.checksums(candidate))
        with (
            patch.object(d, "same_application", return_value=False),
            self.assertRaisesRegex(d.Failure, "differs"),
        ):
            d.verified_package(candidate, d.REVIEWED)
        (candidate / "web").mkdir()
        (candidate / "web/index.html").write_text("changed")
        with self.assertRaisesRegex(d.Failure, "checksum"):
            d.verified_package(candidate, d.REVIEWED)

    def test_unknown_migrations(self):
        with (
            patch.object(d, "run", return_value=b"changed.sql"),
            self.assertRaisesRegex(d.Failure, "Database source"),
        ):
            d.migration_sql("rev")

    def test_dry_run_never_deploys(self):
        with (
            patch("sys.argv", ["pilot", "--dry-run"]),
            patch.object(d, "revision", return_value="rev"),
            patch.object(d, "migration_sql"),
            patch.object(d, "preflight"),
            patch.object(d, "health"),
            patch.object(d, "installed", return_value=self.root),
            patch.object(d, "deploy") as deploy,
        ):
            mask = os.umask(0o077)
            try:
                d.main()
            finally:
                os.umask(mask)
            deploy.assert_not_called()

    def test_health_rejects_spa_fallback_and_oidc_outage(self):
        d.WEB.mkdir()
        (d.WEB / "index.html").write_bytes(b'<script src="/assets/app.js">')
        (d.WEB / "assets").mkdir()
        (d.WEB / "assets/app.js").write_bytes(b"js")
        (d.WEB / "service-worker.js").write_bytes(b"worker")
        with (
            patch.object(d, "get", return_value=b"<html>"),
            self.assertRaisesRegex(d.Failure, "API"),
        ):
            d.health(d.WEB)

        def fake(url):
            path = url.removeprefix(d.ORIGIN).strip("/")
            if "health" in path:
                return b"ok"
            if "serverinfo" in path:
                return b'{"result":{"calls":[{"methods":["GET"]}]}}'
            if "openid" in path:
                raise d.Failure("502")
            return (d.WEB / (path or "index.html")).read_bytes()

        with (
            patch.object(d, "get", side_effect=fake),
            patch.object(d, "fetch", return_value=(b"", b"401")),
            self.assertRaisesRegex(d.Failure, "502"),
        ):
            d.health(d.WEB)

    def test_pilot_zitadel_discovery_and_login(self):
        discovery = {"issuer": d.ORIGIN, "jwks_uri": d.ORIGIN + "/oauth/v2/keys"}
        with patch.object(
            d, "get", side_effect=[json.dumps(discovery), b'{"keys":[{"kid":"test"}]}', b"ok"]
        ) as get:
            d.check_identity()
            self.assertEqual(
                get.call_args_list,
                [
                    call(d.ORIGIN + "/.well-known/openid-configuration"),
                    call(d.ORIGIN + "/oauth/v2/keys"),
                    call(d.ORIGIN + "/ui/v2/login/healthy"),
                ],
            )

    def test_reject_unexpected_identity_endpoints_before_key_fetch(self):
        discovery = {"issuer": d.ORIGIN, "jwks_uri": d.ORIGIN + "/oauth/v2/keys"}
        for override in (
            {"issuer": "https://other.invalid"},
            {"jwks_uri": "https://other.invalid/oauth/v2/keys"},
            {"jwks_uri": d.ORIGIN + "/oidc/v1/keys"},
        ):
            with patch.object(d, "get", return_value=json.dumps(discovery | override)) as get:
                with self.assertRaisesRegex(d.Failure, "Unexpected OIDC"):
                    d.check_identity()
                get.assert_called_once()

    def test_failed_activation_restores_pair_retains_files_and_reports_failure(self):
        old, new = self.root / "old", self.root / "new"
        for path in (old, new):
            (path / "bin").mkdir(parents=True)
            (path / "bin/aum-wiring").write_text(path.name)
            (path / "web/assets").mkdir(parents=True)
            (path / "web/index.html").write_text(path.name)
            (path / "web/assets" / path.name).write_text("chunk")
        d.shutil.copytree(old / "web", d.WEB)
        (d.WEB / "preserve").write_text("keep")
        d.API.write_text("old")
        with (
            patch.object(d, "health", side_effect=[d.Failure("OIDC"), None]) as health,
            patch.object(d, "restart") as restart,
            patch.object(d, "database") as db,
        ):
            with self.assertRaisesRegex(d.Failure, "OIDC"):
                d.activate(new, old, None)
            db.assert_not_called()
            self.assertEqual(health.call_args_list, [call(new / "web"), call(old / "web")])
            self.assertEqual(
                restart.call_args_list,
                [call(new / "bin/aum-wiring"), call(old / "bin/aum-wiring")],
            )
        self.assertEqual((d.WEB / "index.html").read_text(), "old")
        self.assertEqual((d.WEB / "preserve").read_text(), "keep")
        self.assertEqual({p.name for p in (d.WEB / "assets").iterdir()}, {"old", "new"})

    def test_failed_backup_prevents_activation(self):
        for name in ("backups", "candidates"):
            (self.root / name).mkdir()
        (self.root / "release.lock").touch()
        revision = "a" * 40
        with (
            patch("sys.stdin.isatty", return_value=True),
            patch("builtins.input", return_value="deploy pilot " + revision),
            patch.object(d, "build"),
            patch.object(d, "revision", return_value=revision),
            patch.object(d, "preflight", return_value=False),
            patch.object(d, "installed", return_value=self.root),
            patch.object(d, "health"),
            patch.object(d, "backup", side_effect=d.Failure("archive")),
            patch.object(d, "activate") as activate,
        ):
            with self.assertRaisesRegex(d.Failure, "archive"):
                d.deploy(revision, False)
            activate.assert_not_called()

    def test_incomplete_or_unexpected_database_refused(self):
        for report in ("f\n0|0|f", "t\n1|1|f", "t\n7|6|t"):
            with patch.object(d, "database", return_value=report), self.assertRaises(d.Failure):
                d.schema()

    def test_private_reevu_upgrade(self):
        delta = d.deployment_sql(d.REVIEWED, "private-reevu")
        self.assertNotIn(b"seedbank_vault_registrations", delta)
        with d.rehearsal_cluster() as env:
            def query(sql):
                return d.run(*d.PSQL, data=sql, env=env).decode().strip()

            for table in d.PRIVATE:
                query(f"SET ROLE aum_pilot_migrator; CREATE TABLE {table}(id int); GRANT SELECT, INSERT ON {table} TO aum_pilot_runtime;".encode())
            with patch.object(d, "schema", return_value=None), patch.object(d, "database", side_effect=query):
                self.assertEqual(d.deployment_schema(), "private-reevu")
                query(b"INSERT INTO conversations VALUES (1)")
                with self.assertRaises(d.Failure):
                    query(delta)
                self.assertEqual(query(b"SELECT id FROM conversations"), "1")
                query(b"DELETE FROM conversations WHERE id=1")
                query(delta)
                self.assertIsNone(d.deployment_schema())
                with self.assertRaises(d.Failure):
                    query(delta)
                self.assertEqual(query(b"""BEGIN; SET LOCAL ROLE aum_pilot_runtime;
SET LOCAL app.current_tenant='00000000-0000-0000-0000-000000000001';
SET LOCAL app.reevu_actor='owner';
INSERT INTO conversation_read_state(conversation_id) VALUES(gen_random_uuid());
SELECT count(*) FROM conversation_read_state;
SET LOCAL app.reevu_actor='other';
SELECT count(*) FROM conversation_read_state;
ROLLBACK;"""), "1\n0")
                query(b"GRANT UPDATE ON reevu_tool_receipts TO aum_pilot_runtime")
                with self.assertRaises(d.Failure):
                    d.deployment_schema()

    def test_plot_event_reads_after_private_reevu(self):
        delta = d.deployment_sql(d.REVIEWED, "plot-event-reads")
        self.assertNotIn(b"reevu", delta)
        archive = self.root / "before_event_reads.dump"
        with d.rehearsal_cluster() as env:
            def query(sql):
                return d.run(*d.PSQL, data=sql, env=env).decode().strip()

            for table in d.PRIVATE:
                query(f"SET ROLE aum_pilot_migrator; CREATE TABLE {table}(id int); GRANT SELECT, INSERT ON {table} TO aum_pilot_runtime;".encode())
            query(d.reevu_upgrade_sql(d.REVIEWED, "private-reevu"))
            query(b"""SET ROLE aum_pilot_migrator;
CREATE TABLE seed_lots(id uuid);
CREATE TABLE seedbank_vaults(id uuid);
CREATE TABLE plate_return_receipts(lab_handoff_id uuid);
CREATE TABLE events(id uuid);
INSERT INTO events VALUES (gen_random_uuid());""")
            with patch.object(d, "schema", return_value=None), patch.object(d, "database", side_effect=query):
                self.assertEqual(d.deployment_schema(), "plot-event-reads")
                d.run("pg_dump", "-Fc", "-f", archive, env=env)
                query(delta)
                self.assertIsNone(d.deployment_schema())
                self.assertEqual(query(b"SELECT count(*) FROM events; SELECT count(*) FROM plot_event_reads;"), "1\n0")
                with self.assertRaises(d.Failure):
                    query(delta)
                query(b"GRANT UPDATE (source) ON plot_event_reads TO aum_pilot_runtime")
                with self.assertRaises(d.Failure):
                    d.deployment_schema()
                query(b"REVOKE UPDATE (source) ON plot_event_reads FROM aum_pilot_runtime")
                query(b"ALTER POLICY tenant_isolation ON plot_event_reads USING (true)")
                with self.assertRaises(d.Failure):
                    d.deployment_schema()
        d.verify_restore(archive, delta)

    def test_legacy_reevu_threads_quarantine(self):
        delta = d.deployment_sql(d.REVIEWED, "reevu-threads")
        archive = self.root / "before_reevu_threads.dump"
        with d.rehearsal_cluster() as env:
            def query(sql):
                return d.run(*d.PSQL, data=sql, env=env).decode().strip()

            for table in d.PRIVATE:
                query(f"SET ROLE aum_pilot_migrator; CREATE TABLE {table}(id int); GRANT SELECT, INSERT ON {table} TO aum_pilot_runtime;".encode())
            query(d.reevu_upgrade_sql(d.REVIEWED, "private-reevu"))
            # Reproduce an already private pilot with the old, unscoped mapping table.
            query(b"""SET ROLE aum_pilot_migrator;
CREATE TABLE reevu_codex_threads (
    conversation_id text PRIMARY KEY, codex_thread_id text NOT NULL,
    updated_at timestamptz NOT NULL DEFAULT now());
GRANT SELECT, INSERT ON reevu_codex_threads TO aum_pilot_runtime;
INSERT INTO reevu_codex_threads VALUES ('legacy', 'thread-1');
CREATE TABLE seed_lots(id uuid);
CREATE TABLE seedbank_vaults(id uuid);
CREATE TABLE plate_return_receipts(lab_handoff_id uuid);
""")
            with patch.object(d, "schema", return_value=None), patch.object(d, "database", side_effect=query):
                self.assertEqual(d.deployment_schema(), "reevu-threads")
                query(b"CREATE POLICY unexpected ON reevu_codex_threads USING (true)")
                with self.assertRaises(d.Failure):
                    d.deployment_schema()
                with self.assertRaises(d.Failure):
                    query(delta)
                query(b"DROP POLICY unexpected ON reevu_codex_threads")
                d.run("pg_dump", "-Fc", "-f", archive, env=env)
                query(delta)
                self.assertIsNone(d.deployment_schema())
                with self.assertRaises(d.Failure):
                    query(delta)
                self.assertEqual(query(b"""SET ROLE aum_pilot_runtime;
SELECT row_security_active('reevu_codex_threads');
SELECT count(*) FROM reevu_codex_threads;"""), "t\n0")
                with self.assertRaises(d.Failure):
                    query(b"""SET ROLE aum_pilot_runtime;
INSERT INTO reevu_codex_threads VALUES ('new', 'thread-2');""")
                self.assertEqual(query(b"""SET ROLE aum_pilot_migrator;
SELECT conversation_id, codex_thread_id FROM reevu_codex_threads;"""), "legacy|thread-1")
                query(b"CREATE POLICY unexpected ON reevu_codex_threads USING (true)")
                with self.assertRaises(d.Failure):
                    d.deployment_schema()
        d.verify_restore(archive, delta)

    def test_collection_upgrade_is_additive(self):
        for state, expected in (
            ("0|0\n0|0\n0|0", "collections"), ("2|2\n0|0\n0|0", "lot-registration"),
            ("2|2\n1|1\n0|0", "vault-registration"), ("2|2\n1|1\n1|1", None),
        ):
            with patch.object(d, "database", return_value="t\n7|7|t\n" + state):
                self.assertEqual(d.schema(), expected)
        for state in ("1|1\n0|0\n0|0", "2|1\n0|0\n0|0", "2|0\n0|0\n0|0", "2|2\n1|0\n0|0",
                      "0|0\n1|1\n0|0", "2|2\n0|0\n1|1", "2|2\n1|1\n1|0"):
            with patch.object(d, "database", return_value="t\n7|7|t\n" + state), self.assertRaises(d.Failure):
                d.schema()
        delta = d.migration_sql(d.REVIEWED, "collections")
        self.assertIn(b"personal_notifications", delta)
        self.assertIn(b"accession_field_collections", delta)
        self.assertNotIn(b"plate_return_receipts", delta)
        self.assertNotIn(b"DROP ", delta)

    def test_lot_and_vault_registration_rehearsal(self):
        delta = d.migration_sql(d.REVIEWED, "lot-registration")
        self.assertIn(b"seed_lot_registrations", delta)
        for excluded in (b"personal_notifications", b"accession_field_collections", b"DROP ", b"DELETE ", b"TRUNCATE "):
            self.assertNotIn(excluded, delta)
        archive = self.root / "before_lot_registration.dump"
        with d.rehearsal_cluster() as env:
            d.run(*d.PSQL, env=env, data=b"""
CREATE TABLE accessions(tenant_id uuid,id uuid,PRIMARY KEY(tenant_id,id));
CREATE TABLE seed_lots(tenant_id uuid,id uuid,quantity bigint,PRIMARY KEY(tenant_id,id));
INSERT INTO seed_lots VALUES(gen_random_uuid(),gen_random_uuid(),123);
CREATE TABLE seedbank_vaults(tenant_id uuid,id uuid,PRIMARY KEY(tenant_id,id));
INSERT INTO seedbank_vaults VALUES(gen_random_uuid(),gen_random_uuid());
CREATE TABLE plate_return_receipts(lab_handoff_id uuid);
""")
            d.run("pg_dump", "-Fc", "-f", archive, env=env)
        d.verify_restore(archive, delta)
        with d.rehearsal_cluster() as env:
            d.run("pg_restore", "--no-owner", "--role=aum_pilot_migrator", "--exit-on-error",
                  "-d", "aum_pilot", archive, env=env)
            d.run(*d.PSQL, data=delta, env=env)
            def query(sql):
                return d.run(*d.PSQL, data=sql, env=env).decode().strip()
            self.assertEqual(query(b"""SELECT quantity FROM seed_lots;
SELECT count(*) FROM seed_lot_registrations;
SELECT count(*) FROM seedbank_vaults;
SELECT count(*) FROM seedbank_vault_registrations;
SELECT has_table_privilege('aum_pilot_runtime','seed_lot_registrations','UPDATE,DELETE,TRUNCATE');"""),
                             "123\n0\n1\n0\nf")
            with self.assertRaises(d.Failure):
                d.run(*d.PSQL, data=delta, env=env)

    def test_vault_only_upgrade_preserves_prior_receipts_and_locations(self):
        delta = d.migration_sql(d.REVIEWED, "vault-registration")
        for excluded in (b"seed_lot_registrations", b"personal_notifications", b"DROP ", b"DELETE ", b"TRUNCATE "):
            self.assertNotIn(excluded, delta)
        archive = self.root / "before_vault_registration.dump"
        with d.rehearsal_cluster() as env:
            def query(sql):
                return d.run(*d.PSQL, data=sql, env=env).decode().strip()

            query(b"""
SET ROLE aum_pilot_migrator;
CREATE TABLE seed_lots(id uuid);
CREATE TABLE plate_return_receipts(lab_handoff_id uuid);
CREATE TABLE seed_lot_registrations(reason text);
INSERT INTO seed_lot_registrations VALUES('Existing lot');
CREATE TABLE seedbank_vaults(tenant_id uuid,id uuid,name text,PRIMARY KEY(tenant_id,id));
INSERT INTO seedbank_vaults VALUES(gen_random_uuid(),gen_random_uuid(),'Existing vault');
""")
            d.run("pg_dump", "-Fc", "-f", archive, env=env)
            query(delta)
            self.assertEqual(query(b"""SELECT reason FROM seed_lot_registrations;
SELECT name FROM seedbank_vaults;
SELECT count(*) FROM seedbank_vault_registrations;
SELECT has_table_privilege('aum_pilot_runtime','seedbank_vault_registrations','UPDATE,DELETE,TRUNCATE');"""),
                             "Existing lot\nExisting vault\n0\nf")
            with self.assertRaises(d.Failure):
                query(delta)
        d.verify_restore(archive, delta)

    def test_schema_upgrade_disposable_postgres(self):
        delta = d.migration_sql(d.REVIEWED)
        archive = self.root / "synthetic.dump"
        with d.rehearsal_cluster() as env:
            d.run(
                *d.PSQL,
                env=env,
                data=b"""
SET ROLE aum_pilot_migrator;
CREATE TABLE users(id uuid PRIMARY KEY);
CREATE TABLE accessions(tenant_id uuid,id uuid,PRIMARY KEY(tenant_id,id));
ALTER TABLE accessions ENABLE ROW LEVEL SECURITY;
ALTER TABLE accessions FORCE ROW LEVEL SECURITY;
CREATE TABLE seed_lots(tenant_id uuid,id uuid);
INSERT INTO seed_lots VALUES(gen_random_uuid(),gen_random_uuid());
CREATE TABLE seedbank_vaults(tenant_id uuid,id uuid,PRIMARY KEY(tenant_id,id));
CREATE TABLE observation_units(tenant_id uuid,assigned_study_id uuid,id uuid,PRIMARY KEY(tenant_id,assigned_study_id,id));
CREATE TABLE plate_submission_manifests(tenant_id uuid,plate_id uuid,id uuid,PRIMARY KEY(tenant_id,plate_id,id));
CREATE TABLE plate_manifest_exports(tenant_id uuid,id uuid,PRIMARY KEY(tenant_id,id));
CREATE TABLE plate_return_receipts(tenant_id uuid,plate_id uuid,manifest_id uuid,source_sha256 text,recorded_at timestamptz);
INSERT INTO plate_return_receipts VALUES(gen_random_uuid(),gen_random_uuid(),gen_random_uuid(),'legacy',now());
""",
            )
            d.run("pg_dump", "-Fc", "-f", archive, env=env)
            def query(sql):
                return d.run(*d.PSQL, data=sql, env=env).decode().strip()

            with patch.object(d, "database", side_effect=query):
                self.assertEqual(d.schema(), "legacy")
                query(delta)
                self.assertIsNone(d.schema())
                query(b"GRANT UPDATE (reason) ON seedbank_vault_registrations TO aum_pilot_runtime")
                with self.assertRaises(d.Failure):
                    d.schema()
                query(b"REVOKE UPDATE (reason) ON seedbank_vault_registrations FROM aum_pilot_runtime")
                self.assertIsNone(d.schema())
                query(b"GRANT UPDATE (reason) ON seed_lot_registrations TO aum_pilot_runtime")
                with self.assertRaises(d.Failure):
                    d.schema()
        d.verify_restore(archive, delta)


if __name__ == "__main__":
    unittest.main()
