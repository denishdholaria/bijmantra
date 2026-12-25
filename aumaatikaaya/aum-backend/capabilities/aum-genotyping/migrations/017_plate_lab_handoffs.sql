CREATE TABLE IF NOT EXISTS plate_lab_handoffs (
    tenant_id uuid NOT NULL,
    plate_id uuid NOT NULL,
    manifest_id uuid NOT NULL,
    id uuid NOT NULL,
    manifest_version integer NOT NULL CHECK (manifest_version > 0),
    manifest_sha256 text NOT NULL CHECK (manifest_sha256 ~ '^[0-9a-f]{64}$'),
    export_receipt_id uuid NOT NULL,
    lab_namespace text NOT NULL CHECK (lab_namespace ~ '^[a-z0-9][a-z0-9-]{0,62}$'),
    order_reference text NOT NULL CHECK (char_length(btrim(order_reference)) BETWEEN 1 AND 128),
    assay text NOT NULL CHECK (char_length(btrim(assay)) BETWEEN 1 AND 120),
    actor jsonb NOT NULL,
    recorded_at timestamptz NOT NULL DEFAULT clock_timestamp(),
    PRIMARY KEY (tenant_id, plate_id, manifest_id),
    UNIQUE (tenant_id, id),
    UNIQUE (tenant_id, lab_namespace, order_reference),
    FOREIGN KEY (tenant_id, plate_id, manifest_id)
        REFERENCES plate_submission_manifests (tenant_id, plate_id, id) ON DELETE RESTRICT,
    FOREIGN KEY (tenant_id, export_receipt_id)
        REFERENCES plate_manifest_exports (tenant_id, id) ON DELETE RESTRICT
);

ALTER TABLE plate_lab_handoffs ENABLE ROW LEVEL SECURITY;
ALTER TABLE plate_lab_handoffs FORCE ROW LEVEL SECURITY;

DO $migration$
BEGIN
    IF NOT EXISTS (
        SELECT FROM pg_policy WHERE polrelid = 'plate_lab_handoffs'::regclass
          AND polname = 'plate_lab_handoff_read'
    ) THEN
        CREATE POLICY plate_lab_handoff_read ON plate_lab_handoffs FOR SELECT
            USING (tenant_id = NULLIF(current_setting('app.current_tenant', true), '')::uuid);
        CREATE POLICY plate_lab_handoff_append ON plate_lab_handoffs FOR INSERT
            WITH CHECK (tenant_id = NULLIF(current_setting('app.current_tenant', true), '')::uuid);
    END IF;
END
$migration$;
