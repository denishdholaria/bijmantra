-- Provision production-like database roles for AuMaatiKaaya.
--
-- Run as a database superuser or role-administration authority against the
-- target database after the application migrations have created the search
-- tables. Passwords are deliberately not managed here; see
-- ../docs/search-worker-role-runbook.md for credential handling.

-- Migration / table-owner role (DDL + RLS bypass for schema management only).
-- Passwords must be supplied via deployment secrets, not this script.
-- Example (run as superuser, with passwords from your secret manager):
--   CREATE ROLE aum_migrator LOGIN PASSWORD :'migrator_password' NOSUPERUSER NOBYPASSRLS;
--   ALTER ROLE aum_migrator BYPASSRLS;
--   CREATE ROLE aum_runtime LOGIN PASSWORD :'runtime_password' NOSUPERUSER NOBYPASSRLS;
DO $$
BEGIN
    IF NOT EXISTS (SELECT 1 FROM pg_roles WHERE rolname = 'aum_migrator') THEN
        RAISE EXCEPTION 'Create aum_migrator with a secret-managed password before running this script';
    END IF;
    IF NOT EXISTS (SELECT 1 FROM pg_roles WHERE rolname = 'aum_runtime') THEN
        RAISE EXCEPTION 'Create aum_runtime with a secret-managed password before running this script';
    END IF;
END $$;

-- Grants: runtime can use schema and DML on owned tables, but does not own them.
GRANT USAGE ON SCHEMA public TO aum_runtime;
GRANT SELECT, INSERT, UPDATE, DELETE ON ALL TABLES IN SCHEMA public TO aum_runtime;
ALTER DEFAULT PRIVILEGES IN SCHEMA public GRANT SELECT, INSERT, UPDATE, DELETE ON TABLES TO aum_runtime;

-- The current well assignment is derived from the original placement and its
-- append-only corrections. The API role only reads or adds these records.
REVOKE ALL ON TABLE plate_well_assignments, plate_well_corrections FROM aum_runtime;
GRANT SELECT, INSERT ON TABLE plate_well_assignments, plate_well_corrections TO aum_runtime;
REVOKE ALL ON TABLE plate_map_events FROM aum_runtime;
GRANT SELECT, INSERT ON TABLE plate_map_events TO aum_runtime;
REVOKE ALL ON TABLE plate_submission_manifests FROM aum_runtime;
GRANT SELECT, INSERT ON TABLE plate_submission_manifests TO aum_runtime;
REVOKE ALL ON TABLE plate_return_receipts FROM aum_runtime;
GRANT SELECT, INSERT ON TABLE plate_return_receipts TO aum_runtime;
REVOKE ALL ON TABLE plate_manifest_exports FROM aum_runtime;
GRANT SELECT, INSERT ON TABLE plate_manifest_exports TO aum_runtime;
REVOKE ALL ON TABLE plate_lab_handoffs FROM aum_runtime;
GRANT SELECT, INSERT ON TABLE plate_lab_handoffs TO aum_runtime;
REVOKE ALL ON TABLE accession_passports, accession_passport_imports, accession_passport_exports, accession_passport_reads FROM aum_runtime;
GRANT SELECT, INSERT ON TABLE accession_passports, accession_passport_imports, accession_passport_exports, accession_passport_reads TO aum_runtime;
REVOKE ALL ON TABLE accession_csv_imports FROM aum_runtime;
GRANT SELECT, INSERT ON TABLE accession_csv_imports TO aum_runtime;
REVOKE ALL ON TABLE plot_layout_batches FROM aum_runtime;
GRANT SELECT, INSERT ON TABLE plot_layout_batches TO aum_runtime;
REVOKE ALL ON TABLE field_measurement_batches, field_measurement_corrections FROM aum_runtime;
GRANT SELECT, INSERT ON TABLE field_measurement_batches, field_measurement_corrections TO aum_runtime;
REVOKE ALL ON TABLE field_measurement_exports FROM aum_runtime;
GRANT SELECT, INSERT ON TABLE field_measurement_exports TO aum_runtime;
REVOKE ALL ON TABLE field_measurement_reads FROM aum_runtime;
GRANT SELECT, INSERT ON TABLE field_measurement_reads TO aum_runtime;
REVOKE ALL ON TABLE field_measurement_creations FROM aum_runtime;
GRANT SELECT, INSERT ON TABLE field_measurement_creations TO aum_runtime;
REVOKE ALL ON TABLE traits, methods, scales, variables, field_trait_variables FROM aum_runtime;
GRANT SELECT, INSERT ON TABLE traits, methods, scales, variables, field_trait_variables TO aum_runtime;
REVOKE ALL ON TABLE cross_executions, pedigree_parentage_revisions FROM aum_runtime;
GRANT SELECT, INSERT ON TABLE cross_executions, pedigree_parentage_revisions TO aum_runtime;
REVOKE ALL ON TABLE events FROM aum_runtime;
GRANT SELECT, INSERT ON TABLE events TO aum_runtime;
REVOKE UPDATE, DELETE, TRUNCATE ON TABLE reevu_tool_receipts FROM aum_runtime;
REVOKE ALL ON TABLE images FROM aum_runtime;
REVOKE ALL ON TABLE plot_image_uploads, plot_image_completions, plot_image_content_reads FROM aum_runtime;
GRANT SELECT, INSERT ON TABLE plot_image_uploads, plot_image_completions, plot_image_content_reads TO aum_runtime;
REVOKE ALL ON TABLE plot_image_metadata_reads FROM aum_runtime;
GRANT SELECT, INSERT ON TABLE plot_image_metadata_reads TO aum_runtime;
REVOKE ALL ON TABLE plot_event_reads FROM aum_runtime;
GRANT SELECT, INSERT ON TABLE plot_event_reads TO aum_runtime;
REVOKE ALL ON TABLE genome_maps, map_linkage_groups, marker_positions FROM aum_runtime;
GRANT SELECT, INSERT ON TABLE genome_maps, map_linkage_groups, marker_positions TO aum_runtime;
REVOKE ALL ON TABLE genotype_datasets, variant_sets, variants, call_sets, calls FROM aum_runtime;
GRANT SELECT, INSERT ON TABLE genotype_datasets, variant_sets, variants, call_sets, calls TO aum_runtime;
REVOKE ALL ON TABLE seedbank_lot_movements, seedbank_lot_reads FROM aum_runtime;
GRANT SELECT, INSERT ON TABLE seedbank_lot_movements, seedbank_lot_reads TO aum_runtime;
REVOKE ALL ON TABLE seedbank_vault_registrations FROM aum_runtime;
GRANT SELECT, INSERT ON TABLE seedbank_vault_registrations TO aum_runtime;
REVOKE ALL ON TABLE seed_lot_registrations FROM aum_runtime;
GRANT SELECT, INSERT ON TABLE seed_lot_registrations TO aum_runtime;
REVOKE ALL ON TABLE accession_field_collections FROM aum_runtime;
GRANT SELECT, INSERT ON TABLE accession_field_collections TO aum_runtime;
REVOKE ALL ON TABLE personal_notifications FROM aum_runtime;
GRANT SELECT, INSERT, UPDATE (read_at, dismissed_at) ON TABLE personal_notifications TO aum_runtime;


-- The search worker is a separate LOGIN identity. CREATE ROLE without a
-- password leaves no usable password credential; establish one out of band.
-- NOINHERIT is defense in depth. The loop below also removes any direct role
-- memberships, so SET ROLE cannot be used to acquire another role's grants.
DO $$
DECLARE
    parent_role TEXT;
BEGIN
    IF NOT EXISTS (SELECT 1 FROM pg_roles WHERE rolname = 'aum_worker') THEN
        CREATE ROLE aum_worker LOGIN NOSUPERUSER NOCREATEDB NOCREATEROLE
            NOINHERIT NOREPLICATION BYPASSRLS;
    ELSE
        ALTER ROLE aum_worker LOGIN NOSUPERUSER NOCREATEDB NOCREATEROLE
            NOINHERIT NOREPLICATION BYPASSRLS;
    END IF;

    FOR parent_role IN
        SELECT parent.rolname
        FROM pg_auth_members membership
        JOIN pg_roles parent ON parent.oid = membership.roleid
        JOIN pg_roles member ON member.oid = membership.member
        WHERE member.rolname = 'aum_worker'
    LOOP
        EXECUTE format('REVOKE %I FROM aum_worker', parent_role);
    END LOOP;
END $$;

-- A PUBLIC CREATE grant on the application schema would let the worker create
-- persistent objects despite its direct grants. Do not silently change PUBLIC
-- (which could affect other deployments); fail closed and require the operator
-- to harden that schema explicitly before continuing.
DO $$
BEGIN
    IF has_schema_privilege('aum_worker', 'public', 'CREATE') THEN
        RAISE EXCEPTION
            'aum_worker has CREATE on schema public (directly or via PUBLIC); revoke it before provisioning';
    END IF;
END $$;

-- Remove any direct worker grants accumulated by an earlier deployment, then
-- restore only the privileges justified by the search-worker SQL.
DO $$
BEGIN
    EXECUTE format('REVOKE ALL PRIVILEGES ON DATABASE %I FROM aum_worker', current_database());
END $$;
REVOKE ALL PRIVILEGES ON SCHEMA public FROM aum_worker;
REVOKE ALL PRIVILEGES ON ALL TABLES IN SCHEMA public FROM aum_worker;
REVOKE ALL PRIVILEGES ON ALL SEQUENCES IN SCHEMA public FROM aum_worker;

DO $$
BEGIN
    EXECUTE format('GRANT CONNECT ON DATABASE %I TO aum_worker', current_database());
END $$;
GRANT USAGE ON SCHEMA public TO aum_worker;
GRANT SELECT ON TABLE brapi_search_jobs TO aum_worker;
GRANT UPDATE (
    status,
    attempt_count,
    started_at,
    lease_owner,
    lease_expires_at,
    lease_token,
    total_count,
    completed_at,
    error
) ON TABLE brapi_search_jobs TO aum_worker;
-- DELETE predicates use job_id, so PostgreSQL also requires SELECT on that
-- column. Do not grant result-payload reads or table-wide SELECT.
GRANT INSERT, DELETE, SELECT (job_id) ON TABLE brapi_search_results TO aum_worker;

-- Do not mask an unsafe pre-existing default privilege or PUBLIC table grant.
-- The script intentionally does not add a default privilege for aum_worker:
-- a future worker-owned search table must receive an explicit, reviewed grant.
DO $$
BEGIN
    IF EXISTS (
        SELECT 1
        FROM pg_default_acl defaults
        CROSS JOIN LATERAL aclexplode(defaults.defaclacl) privilege
        JOIN pg_roles grantee ON grantee.oid = privilege.grantee
        WHERE grantee.rolname = 'aum_worker'
    ) THEN
        RAISE EXCEPTION
            'aum_worker receives a default privilege; revoke that default privilege before provisioning';
    END IF;

    IF EXISTS (
        SELECT 1
        FROM pg_class relation
        JOIN pg_namespace schema ON schema.oid = relation.relnamespace
        CROSS JOIN LATERAL aclexplode(COALESCE(relation.relacl, acldefault('r', relation.relowner))) privilege
        WHERE schema.nspname = 'public'
          AND relation.relkind IN ('r', 'p', 'v', 'm', 'f')
          AND relation.relname NOT IN ('brapi_search_jobs', 'brapi_search_results')
          AND privilege.grantee = 0
          AND privilege.privilege_type IN ('SELECT', 'INSERT', 'UPDATE', 'DELETE')
    ) THEN
        RAISE EXCEPTION
            'PUBLIC has DML privilege on a non-search application relation; remove it before provisioning aum_worker';
    END IF;

    IF EXISTS (
        SELECT 1
        FROM pg_class relation
        JOIN pg_namespace schema ON schema.oid = relation.relnamespace
        JOIN pg_roles owner ON owner.oid = relation.relowner
        WHERE schema.nspname = 'public'
          AND relation.relkind IN ('r', 'p', 'v', 'm', 'S', 'f')
          AND owner.rolname = 'aum_worker'
    ) OR EXISTS (
        SELECT 1
        FROM pg_namespace schema
        JOIN pg_roles owner ON owner.oid = schema.nspowner
        WHERE schema.nspname = 'public' AND owner.rolname = 'aum_worker'
    ) THEN
        RAISE EXCEPTION
            'aum_worker owns an application relation or schema; transfer ownership to aum_migrator before provisioning';
    END IF;
END $$;

-- Ownership remains with aum_migrator (set via ALTER TABLE ... OWNER TO aum_migrator in deployment).
-- Example: ALTER TABLE accessions OWNER TO aum_migrator;
