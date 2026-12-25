ALTER TABLE plates
    ADD COLUMN IF NOT EXISTS plate_barcode text,
    ADD COLUMN IF NOT EXISTS sample_type text,
    ADD COLUMN IF NOT EXISTS request_id uuid,
    ADD COLUMN IF NOT EXISTS registered_by jsonb,
    ADD COLUMN IF NOT EXISTS registered_at timestamptz;

CREATE UNIQUE INDEX IF NOT EXISTS plates_tenant_barcode_key
    ON plates (tenant_id, plate_barcode) WHERE plate_barcode IS NOT NULL;
CREATE UNIQUE INDEX IF NOT EXISTS plates_tenant_request_key
    ON plates (tenant_id, request_id) WHERE request_id IS NOT NULL;
