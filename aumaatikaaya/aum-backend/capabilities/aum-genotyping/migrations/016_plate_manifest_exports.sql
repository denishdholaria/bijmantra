CREATE TABLE IF NOT EXISTS plate_manifest_exports (
    tenant_id uuid NOT NULL,
    plate_id uuid NOT NULL,
    manifest_id uuid NOT NULL,
    id uuid NOT NULL,
    sha256 text NOT NULL CHECK (sha256 ~ '^[0-9a-f]{64}$'),
    actor_issuer text NOT NULL CHECK (btrim(actor_issuer) <> ''),
    actor_subject text NOT NULL CHECK (btrim(actor_subject) <> ''),
    recorded_at timestamptz NOT NULL DEFAULT clock_timestamp(),
    PRIMARY KEY (tenant_id, id),
    FOREIGN KEY (tenant_id, plate_id, manifest_id)
        REFERENCES plate_submission_manifests (tenant_id, plate_id, id) ON DELETE RESTRICT
);

ALTER TABLE plate_manifest_exports ENABLE ROW LEVEL SECURITY;
ALTER TABLE plate_manifest_exports FORCE ROW LEVEL SECURITY;

DO $migration$
BEGIN
    IF NOT EXISTS (
        SELECT FROM pg_policy WHERE polrelid = 'plate_manifest_exports'::regclass
          AND polname = 'plate_manifest_export_read'
    ) THEN
        CREATE POLICY plate_manifest_export_read ON plate_manifest_exports FOR SELECT
            USING (tenant_id = NULLIF(current_setting('app.current_tenant', true), '')::uuid);
        CREATE POLICY plate_manifest_export_append ON plate_manifest_exports FOR INSERT
            WITH CHECK (tenant_id = NULLIF(current_setting('app.current_tenant', true), '')::uuid);
    END IF;
END
$migration$;
