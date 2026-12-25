CREATE TABLE IF NOT EXISTS compute_analysis_runs (
    id UUID NOT NULL,
    tenant_id UUID NOT NULL,
    actor_subject TEXT NOT NULL,
    method_id TEXT NOT NULL,
    method_version TEXT NOT NULL,
    implementation_version TEXT NOT NULL,
    input_sha256 TEXT,
    status TEXT NOT NULL CHECK (status IN ('running', 'succeeded', 'failed')),
    input JSONB NOT NULL,
    result JSONB,
    error TEXT,
    submitted_at BIGINT NOT NULL,
    completed_at BIGINT,
    PRIMARY KEY (tenant_id, id),
    CHECK (
        (status = 'running' AND result IS NULL AND error IS NULL AND completed_at IS NULL)
        OR (status = 'succeeded' AND result IS NOT NULL AND error IS NULL AND completed_at IS NOT NULL)
        OR (status = 'failed' AND result IS NULL AND error IS NOT NULL AND completed_at IS NOT NULL)
    )
);

-- This migration is also applied to existing development databases. Historical
-- inputs remain readable but are not assigned a fabricated digest.
ALTER TABLE compute_analysis_runs
    ADD COLUMN IF NOT EXISTS input_sha256 TEXT;

DO $$ BEGIN
    IF NOT EXISTS (
        SELECT 1 FROM pg_constraint
        WHERE conname = 'compute_analysis_runs_input_sha256_check'
          AND conrelid = 'compute_analysis_runs'::regclass
    ) THEN
        ALTER TABLE compute_analysis_runs
            ADD CONSTRAINT compute_analysis_runs_input_sha256_check
            CHECK (input_sha256 IS NULL OR input_sha256 ~ '^[0-9a-f]{64}$');
    END IF;
END $$;

CREATE INDEX IF NOT EXISTS compute_analysis_runs_tenant_submitted_idx
    ON compute_analysis_runs (tenant_id, submitted_at DESC, id);

ALTER TABLE compute_analysis_runs ENABLE ROW LEVEL SECURITY;
ALTER TABLE compute_analysis_runs FORCE ROW LEVEL SECURITY;
DO $$ BEGIN
    IF NOT EXISTS (SELECT 1 FROM pg_policies WHERE tablename = 'compute_analysis_runs' AND policyname = 'compute_analysis_runs_tenant_isolation') THEN
        CREATE POLICY compute_analysis_runs_tenant_isolation ON compute_analysis_runs
            USING (tenant_id = NULLIF(current_setting('app.current_tenant', true), '')::uuid)
            WITH CHECK (tenant_id = NULLIF(current_setting('app.current_tenant', true), '')::uuid);
    END IF;
END $$;

CREATE TABLE IF NOT EXISTS compute_analysis_run_events (
    id UUID NOT NULL,
    tenant_id UUID NOT NULL,
    run_id UUID NOT NULL,
    actor_subject TEXT NOT NULL,
    event_type TEXT NOT NULL CHECK (event_type IN ('submitted', 'succeeded', 'failed')),
    details JSONB NOT NULL,
    created_at BIGINT NOT NULL,
    PRIMARY KEY (tenant_id, id),
    FOREIGN KEY (tenant_id, run_id) REFERENCES compute_analysis_runs (tenant_id, id)
);

CREATE INDEX IF NOT EXISTS compute_analysis_run_events_run_idx
    ON compute_analysis_run_events (tenant_id, run_id, created_at, id);

ALTER TABLE compute_analysis_run_events ENABLE ROW LEVEL SECURITY;
ALTER TABLE compute_analysis_run_events FORCE ROW LEVEL SECURITY;
DO $$ BEGIN
    IF NOT EXISTS (SELECT 1 FROM pg_policies WHERE tablename = 'compute_analysis_run_events' AND policyname = 'compute_analysis_run_events_tenant_isolation') THEN
        CREATE POLICY compute_analysis_run_events_tenant_isolation ON compute_analysis_run_events
            USING (tenant_id = NULLIF(current_setting('app.current_tenant', true), '')::uuid)
            WITH CHECK (tenant_id = NULLIF(current_setting('app.current_tenant', true), '')::uuid);
    END IF;
END $$;
