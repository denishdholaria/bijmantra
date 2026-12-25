-- Verify effective privileges, including PUBLIC and column grants. Fail closed
-- if a deployment has extra role memberships, grants or missing protections.
WITH approved(name) AS (
    VALUES ('programs'), ('studies'), ('trials'), ('accessions'), ('accession_passports'),
           ('observation_units'), ('observations'), ('field_traits'), ('field_trait_variables'),
           ('variables'), ('samples'), ('traits'), ('methods'), ('scales')
)
SELECT current_user = 'aum_reevu_reader' AND session_user = current_user
    AND current_setting('transaction_read_only') = 'on'
    AND current_setting('row_security') = 'on'
    AND current_setting('search_path') = 'pg_catalog,reevu_research,pg_temp'
    AND coalesce(current_setting('app.current_tenant', true), '') = ''
    AND NOT has_database_privilege(current_database(), 'CREATE')
    AND NOT EXISTS (
        SELECT FROM pg_namespace WHERE has_schema_privilege(oid, 'CREATE')
    )
    AND (SELECT count(*) = 2 FROM pg_roles r
        WHERE rolname IN ('aum_reevu_reader', 'aum_reevu_views')
          AND rolcanlogin = (rolname = 'aum_reevu_reader')
          AND NOT (rolsuper OR rolbypassrls OR rolcreaterole OR rolcreatedb OR rolreplication OR rolinherit)
          AND NOT EXISTS (SELECT FROM pg_auth_members WHERE member = r.oid OR roleid = r.oid))
    AND NOT EXISTS (
        SELECT FROM approved a
        WHERE NOT EXISTS (
            SELECT FROM pg_class v JOIN pg_namespace ns ON ns.oid = v.relnamespace
            WHERE v.relname = a.name AND ns.nspname = 'reevu_research' AND v.relkind = 'v'
              AND ns.nspowner = 'aum_reevu_views'::regrole AND v.relowner = ns.nspowner
              AND 'security_barrier=true' = ANY(v.reloptions)
              AND has_table_privilege(v.oid, 'SELECT')
        ) OR (a.name NOT IN ('traits','methods','scales') AND NOT EXISTS (
            SELECT FROM pg_class src JOIN pg_namespace ns ON ns.oid = src.relnamespace
            WHERE ns.nspname = 'public' AND src.relname = a.name
              AND src.relrowsecurity AND src.relforcerowsecurity AND src.relowner <> 'aum_reevu_views'::regrole
        ))
    )
    AND NOT EXISTS (
        SELECT FROM pg_class c JOIN pg_namespace ns ON ns.oid = c.relnamespace
        WHERE ns.nspname NOT IN ('pg_catalog', 'information_schema')
          AND c.relkind IN ('r','p','v','m','f','S')
          AND (has_table_privilege(c.oid, 'DELETE,TRUNCATE,TRIGGER')
            OR has_any_column_privilege(c.oid, 'INSERT,UPDATE,REFERENCES')
            OR (has_any_column_privilege(c.oid, 'SELECT')
                AND (ns.nspname <> 'reevu_research' OR c.relname NOT IN (SELECT name FROM approved))))
    )
