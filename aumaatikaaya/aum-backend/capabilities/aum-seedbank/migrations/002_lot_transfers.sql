ALTER TABLE seedbank_lot_movements ADD COLUMN IF NOT EXISTS to_lot_id uuid;

DO $migration$
BEGIN
    IF NOT EXISTS (SELECT FROM pg_constraint WHERE conrelid = 'seedbank_lot_movements'::regclass
                   AND conname = 'seedbank_lot_movement_positions') THEN
        -- Replace the table-level position constraint from migration 001.
        ALTER TABLE seedbank_lot_movements
            DROP CONSTRAINT seedbank_lot_movements_check1,
            ADD CONSTRAINT seedbank_lot_destination
                FOREIGN KEY (tenant_id, to_lot_id) REFERENCES seed_lots (tenant_id, id) ON DELETE RESTRICT,
            ADD CONSTRAINT seedbank_lot_movement_positions CHECK (
                CASE WHEN kind = 'lot_transfer' THEN
                    to_lot_id IS NOT NULL AND to_lot_id <> lot_id
                    AND from_vault_id IS NOT NULL AND to_vault_id IS NOT NULL
                ELSE to_lot_id IS NULL AND CASE kind
                    WHEN 'opening' THEN from_vault_id IS NULL AND to_vault_id IS NOT NULL
                    WHEN 'receipt' THEN from_vault_id IS NULL AND to_vault_id IS NOT NULL
                    WHEN 'issue' THEN from_vault_id IS NOT NULL AND to_vault_id IS NULL
                    WHEN 'transfer' THEN from_vault_id IS NOT NULL AND to_vault_id IS NOT NULL AND from_vault_id <> to_vault_id
                    WHEN 'correction' THEN (from_vault_id IS NULL) <> (to_vault_id IS NULL)
                    ELSE false
                END END
            );
    END IF;
END
$migration$;

CREATE INDEX IF NOT EXISTS seedbank_lot_transfer_destination
    ON seedbank_lot_movements (tenant_id, to_lot_id, recorded_at DESC, id DESC)
    WHERE to_lot_id IS NOT NULL;
