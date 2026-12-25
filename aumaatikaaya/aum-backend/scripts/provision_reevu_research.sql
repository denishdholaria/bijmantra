-- Run as the database administrator AFTER the capability migrations.
-- Provision the reader's credential separately. No application role memberships
-- or privileges are needed. Do not grant the reader access to base tables.
BEGIN;
SET LOCAL search_path = pg_catalog;
DO $$
BEGIN
    IF NOT EXISTS (SELECT FROM pg_roles WHERE rolname = 'aum_reevu_reader') THEN
        CREATE ROLE aum_reevu_reader LOGIN NOINHERIT NOSUPERUSER NOCREATEDB NOCREATEROLE NOREPLICATION NOBYPASSRLS;
    END IF;
    IF NOT EXISTS (SELECT FROM pg_roles WHERE rolname = 'aum_reevu_views') THEN
        CREATE ROLE aum_reevu_views NOLOGIN NOINHERIT NOSUPERUSER NOCREATEDB NOCREATEROLE NOREPLICATION NOBYPASSRLS;
    END IF;
    IF EXISTS (
        SELECT FROM pg_roles r
        WHERE rolname IN ('aum_reevu_reader', 'aum_reevu_views')
          AND (rolcanlogin <> (rolname = 'aum_reevu_reader') OR rolsuper OR rolbypassrls
               OR rolcreaterole OR rolcreatedb OR rolreplication OR rolinherit
               OR EXISTS (SELECT FROM pg_auth_members WHERE member = r.oid OR roleid = r.oid))
    ) THEN
        RAISE EXCEPTION 'REEVU roles must be dedicated, unprivileged and have no memberships';
    END IF;
    EXECUTE format('GRANT CONNECT ON DATABASE %I TO aum_reevu_reader', current_database());
END $$;

ALTER ROLE aum_reevu_reader SET default_transaction_read_only = on;
ALTER ROLE aum_reevu_reader SET search_path = pg_catalog, reevu_research, pg_temp;
CREATE SCHEMA IF NOT EXISTS reevu_research AUTHORIZATION aum_reevu_views;
REVOKE ALL ON SCHEMA reevu_research FROM PUBLIC;
GRANT USAGE ON SCHEMA public TO aum_reevu_views;
GRANT USAGE ON SCHEMA reevu_research TO aum_reevu_reader;

-- Names and shapes follow the existing typed Pg*Store queries. The reader
-- resolves these views through a fixed search_path without public fallback.
-- Every tenant-bearing source also has its owner's forced row-level policy.
DO $$
DECLARE
    view_name text;
    fields text;
    projection text;
BEGIN
    IF NOT EXISTS (SELECT FROM pg_namespace WHERE nspname = 'reevu_research'
                   AND nspowner = 'aum_reevu_views'::regrole)
       OR has_schema_privilege('aum_reevu_reader', 'public', 'CREATE')
       OR has_schema_privilege('aum_reevu_reader', 'reevu_research', 'CREATE') THEN
        RAISE EXCEPTION 'Unexpected REEVU schema ownership or CREATE privilege';
    END IF;
    FOR view_name, fields IN SELECT * FROM (VALUES
        ('programs', 'tenant_id,id,name,crop,abbreviation,objective'),
        ('studies', 'tenant_id,id,name,program_id,trial_id,code,description,study_type,location_id,season_id,layout_refs'),
        ('trials', 'tenant_id,id,name,study_id,program_id,description,trial_type,common_crop_name,start_date,end_date,active'),
        ('accessions', 'tenant_id,id,number,name,lifecycle_status'),
        ('accession_passports', 'tenant_id,accession_id,batch_id'),
        ('observation_units', 'tenant_id,id,name,study_id,accession_id,layout_id,layout_replicate,layout_grid_row,layout_grid_column'),
        ('observations', 'tenant_id,id,observation_unit_id,accession_id,variable_id,value,unit,trait_name,field_trait_id,revision'),
        ('field_traits', 'tenant_id,id,name,unit'),
        ('field_trait_variables', 'tenant_id,field_trait_id,variable_id'),
        ('variables', 'tenant_id,id,name,trait_id,method_id,scale_id,external_reference'),
        ('samples', 'tenant_id')
    ) AS approved(source_name, source_columns)
    LOOP
        IF NOT EXISTS (
            SELECT FROM pg_class WHERE oid = format('public.%I', view_name)::regclass
                AND relrowsecurity AND relforcerowsecurity AND relowner <> 'aum_reevu_views'::regrole
        ) THEN
            RAISE EXCEPTION 'Missing forced RLS or unexpected owner on %', view_name;
        END IF;
        EXECUTE format('GRANT SELECT (%s) ON public.%I TO aum_reevu_views', fields, view_name);
        projection := fields;
        IF view_name = 'accessions' THEN
            -- Existing accession adapters also select private retirement fields.
            -- Leave their optional values empty in the research projection.
            projection := fields || ',NULL::timestamptz AS retired_at,NULL::uuid AS retired_by,
                NULL::text AS retirement_reason,NULL::text AS retirement_note,NULL::uuid AS superseded_by_accession_id';
        END IF;
        EXECUTE format(
            'CREATE OR REPLACE VIEW reevu_research.%I WITH (security_barrier=true) AS
             SELECT %s FROM public.%I WHERE tenant_id = NULLIF(current_setting(''app.current_tenant'',true),'''')::uuid
             AND tenant_id <> ''00000000-0000-0000-0000-000000000000''::uuid',
            view_name, projection, view_name);
        EXECUTE format('ALTER VIEW reevu_research.%I OWNER TO aum_reevu_views', view_name);
        EXECUTE format('GRANT SELECT ON reevu_research.%I TO aum_reevu_reader', view_name);
    END LOOP;

    -- Vocabulary components are shared. Expose a component only when an
    -- authorized organization variable references it.
    FOR view_name, fields IN SELECT * FROM (VALUES
        ('traits', 'id,name,description'),
        ('methods', 'id,name,description'),
        ('scales', 'id,name,data_type,unit')
    ) AS vocabulary(source_name, source_columns)
    LOOP
        EXECUTE format('GRANT SELECT (%s) ON public.%I TO aum_reevu_views', fields, view_name);
        EXECUTE format(
            'CREATE OR REPLACE VIEW reevu_research.%I WITH (security_barrier=true) AS
             SELECT %s FROM public.%I component WHERE EXISTS (
                SELECT FROM reevu_research.variables v WHERE v.%I = component.id)',
            view_name, fields, view_name, rtrim(view_name, 's') || '_id');
        EXECUTE format('ALTER VIEW reevu_research.%I OWNER TO aum_reevu_views', view_name);
        EXECUTE format('GRANT SELECT ON reevu_research.%I TO aum_reevu_reader', view_name);
    END LOOP;
END $$;
COMMIT;
