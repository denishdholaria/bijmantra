CREATE TABLE IF NOT EXISTS plate_submission_manifests (
    tenant_id uuid NOT NULL,
    plate_id uuid NOT NULL,
    plate_format text NOT NULL DEFAULT 'PLATE_96' CHECK (plate_format = 'PLATE_96'),
    id uuid NOT NULL,
    sha256 text NOT NULL CHECK (sha256 ~ '^[0-9a-f]{64}$'),
    snapshot jsonb NOT NULL CHECK (
        snapshot->'version' IS NOT DISTINCT FROM '1'::jsonb
        AND snapshot->>'plate_id' IS NOT DISTINCT FROM plate_id::text
        AND CASE WHEN jsonb_typeof(snapshot->'rows') = 'array'
            THEN jsonb_array_length(snapshot->'rows') BETWEEN 1 AND 96 ELSE false END
    ),
    actor jsonb NOT NULL,
    recorded_at timestamptz NOT NULL DEFAULT clock_timestamp(),
    PRIMARY KEY (tenant_id, plate_id, id),
    FOREIGN KEY (tenant_id, plate_id, plate_format)
        REFERENCES plates (tenant_id, id, plate_format) ON DELETE RESTRICT
);

CREATE INDEX IF NOT EXISTS plate_submission_manifests_recent
    ON plate_submission_manifests (tenant_id, plate_id, recorded_at DESC, id DESC);

ALTER TABLE plate_submission_manifests ENABLE ROW LEVEL SECURITY;
ALTER TABLE plate_submission_manifests FORCE ROW LEVEL SECURITY;

DO $migration$
BEGIN
    IF NOT EXISTS (
        SELECT FROM pg_policy WHERE polrelid = 'plate_submission_manifests'::regclass
          AND polname = 'submission_manifest_read'
    ) THEN
        CREATE POLICY submission_manifest_read ON plate_submission_manifests FOR SELECT
            USING (tenant_id = NULLIF(current_setting('app.current_tenant', true), '')::uuid);
        CREATE POLICY submission_manifest_append ON plate_submission_manifests FOR INSERT
            WITH CHECK (tenant_id = NULLIF(current_setting('app.current_tenant', true), '')::uuid);
    END IF;
END
$migration$;
