ALTER TABLE seedbank_lot_movements
    ADD COLUMN IF NOT EXISTS brapi_batch_id uuid,
    ADD COLUMN IF NOT EXISTS brapi_batch_index integer;

DO $migration$
BEGIN
    IF NOT EXISTS (SELECT FROM pg_constraint WHERE conrelid = 'seedbank_lot_movements'::regclass
                   AND conname = 'seedbank_lot_movement_batch_shape') THEN
        ALTER TABLE seedbank_lot_movements ADD CONSTRAINT seedbank_lot_movement_batch_shape CHECK (
            (brapi_batch_id IS NULL AND brapi_batch_index IS NULL)
            OR (brapi_batch_id IS NOT NULL AND brapi_batch_index IS NOT NULL
                AND kind = 'lot_transfer' AND brapi_batch_index BETWEEN 0 AND 24)
        );
    END IF;
END
$migration$;

CREATE UNIQUE INDEX IF NOT EXISTS seedbank_lot_movement_batch_order
    ON seedbank_lot_movements (tenant_id, brapi_batch_id, brapi_batch_index)
    WHERE brapi_batch_id IS NOT NULL;
