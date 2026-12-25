-- Only server-resolved memberships establish ownership. Previously unowned rows
-- stay quarantined (NULL) until ownership can be established independently.
CREATE TABLE IF NOT EXISTS reevu_tool_receipts (
    request_id uuid NOT NULL,
    step integer NOT NULL CHECK (step BETWEEN 1 AND 6),
    tool text NOT NULL,
    outcome text NOT NULL CHECK (outcome IN ('ok','denied','failed')),
    arguments_sha256 text NOT NULL,
    result_sha256 text,
    source_ids jsonb NOT NULL,
    duration_ms bigint NOT NULL,
    executed_at timestamptz NOT NULL DEFAULT clock_timestamp(),
    PRIMARY KEY (request_id,step)
);

DO $$
DECLARE
    t text;
    predicate text := 'reevu_tenant = nullif(current_setting(''app.current_tenant'',true),'''')::uuid
                       AND reevu_actor = nullif(current_setting(''app.reevu_actor'',true),'''')';
BEGIN
    FOREACH t IN ARRAY ARRAY['conversations','messages','conversation_read_state','case_files',
                              'run_events','todos','reevu_feedback','reevu_tool_receipts']
    LOOP
        EXECUTE format('ALTER TABLE %I ADD COLUMN IF NOT EXISTS reevu_tenant uuid,
                         ADD COLUMN IF NOT EXISTS reevu_actor text', t);
        EXECUTE format('ALTER TABLE %I ALTER COLUMN reevu_tenant SET DEFAULT nullif(current_setting(''app.current_tenant'',true),'''')::uuid,
                        ALTER COLUMN reevu_actor SET DEFAULT nullif(current_setting(''app.reevu_actor'',true),'''')',t);
        EXECUTE format('ALTER TABLE %I ENABLE ROW LEVEL SECURITY',t);
        EXECUTE format('ALTER TABLE %I FORCE ROW LEVEL SECURITY',t);
        EXECUTE format('DROP POLICY IF EXISTS reevu_owner ON %I',t);
        IF t = 'reevu_tool_receipts' THEN
            EXECUTE format('CREATE POLICY reevu_owner ON %I FOR INSERT WITH CHECK (%s)',t,predicate);
            EXECUTE format('DROP POLICY IF EXISTS reevu_receipt_view ON %I',t);
            EXECUTE format('CREATE POLICY reevu_receipt_view ON %I FOR SELECT USING (%s)',t,predicate);
        ELSE
            EXECUTE format('CREATE POLICY reevu_owner ON %I USING (%s) WITH CHECK (%s)',t,predicate,predicate);
        END IF;
        EXECUTE format('CREATE INDEX IF NOT EXISTS %I ON %I (reevu_tenant,reevu_actor)',t || '_reevu_owner',t);
    END LOOP;
END $$;

-- Legacy mappings were keyed by a client string and have no owner. No API
-- reads them. Retain the table for recovery, denying application role access.
ALTER TABLE IF EXISTS reevu_codex_threads ENABLE ROW LEVEL SECURITY;
ALTER TABLE IF EXISTS reevu_codex_threads FORCE ROW LEVEL SECURITY;
