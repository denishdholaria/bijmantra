CREATE UNIQUE INDEX IF NOT EXISTS plate_lab_handoffs_scoped_id
    ON plate_lab_handoffs (tenant_id, plate_id, manifest_id, id);

ALTER TABLE plate_return_receipts ADD COLUMN IF NOT EXISTS lab_handoff_id uuid;

DO $migration$
BEGIN
    IF NOT EXISTS (
        SELECT FROM pg_constraint WHERE conrelid = 'plate_return_receipts'::regclass
          AND conname = 'plate_return_lab_handoff'
    ) THEN
        ALTER TABLE plate_return_receipts ADD CONSTRAINT plate_return_lab_handoff
            FOREIGN KEY (tenant_id, plate_id, manifest_id, lab_handoff_id)
            REFERENCES plate_lab_handoffs (tenant_id, plate_id, manifest_id, id) ON DELETE RESTRICT;
    END IF;
END
$migration$;

CREATE INDEX IF NOT EXISTS plate_lab_returns_recent
    ON plate_return_receipts (tenant_id, plate_id, manifest_id, lab_handoff_id, recorded_at DESC, source_sha256 DESC)
    WHERE lab_handoff_id IS NOT NULL;
