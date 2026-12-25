CREATE TABLE IF NOT EXISTS seedbank_lot_movements (
    tenant_id uuid NOT NULL,
    id uuid NOT NULL,
    lot_id uuid NOT NULL,
    kind text NOT NULL,
    unit text NOT NULL CHECK (unit IN ('seed', 'g')),
    quantity_scaled bigint NOT NULL CHECK (quantity_scaled > 0 OR (quantity_scaled = 0 AND kind = 'opening')),
    from_vault_id uuid,
    to_vault_id uuid,
    reason text NOT NULL CHECK (char_length(btrim(reason)) BETWEEN 1 AND 240),
    stocktake_reference text,
    stocktake_date date,
    actor_issuer text NOT NULL CHECK (btrim(actor_issuer) <> ''),
    actor_subject text NOT NULL CHECK (btrim(actor_subject) <> ''),
    recorded_at timestamptz NOT NULL DEFAULT clock_timestamp(),
    PRIMARY KEY (tenant_id, id),
    FOREIGN KEY (tenant_id, lot_id) REFERENCES seed_lots (tenant_id, id) ON DELETE RESTRICT,
    FOREIGN KEY (tenant_id, from_vault_id) REFERENCES seedbank_vaults (tenant_id, id) ON DELETE RESTRICT,
    FOREIGN KEY (tenant_id, to_vault_id) REFERENCES seedbank_vaults (tenant_id, id) ON DELETE RESTRICT,
    CHECK (CASE kind
        WHEN 'opening' THEN from_vault_id IS NULL AND to_vault_id IS NOT NULL
        WHEN 'receipt' THEN from_vault_id IS NULL AND to_vault_id IS NOT NULL
        WHEN 'issue' THEN from_vault_id IS NOT NULL AND to_vault_id IS NULL
        WHEN 'transfer' THEN from_vault_id IS NOT NULL AND to_vault_id IS NOT NULL AND from_vault_id <> to_vault_id
        WHEN 'correction' THEN (from_vault_id IS NULL) <> (to_vault_id IS NULL)
        ELSE false
    END),
    CHECK (CASE WHEN kind = 'opening' THEN
        stocktake_reference IS NOT NULL AND char_length(btrim(stocktake_reference)) BETWEEN 1 AND 240
        AND stocktake_date IS NOT NULL
    ELSE stocktake_reference IS NULL AND stocktake_date IS NULL END)
);

CREATE UNIQUE INDEX IF NOT EXISTS seedbank_lot_opening
    ON seedbank_lot_movements (tenant_id, lot_id) WHERE kind = 'opening';
CREATE INDEX IF NOT EXISTS seedbank_lot_movement_history
    ON seedbank_lot_movements (tenant_id, lot_id, recorded_at DESC, id DESC);
ALTER TABLE seedbank_lot_movements ENABLE ROW LEVEL SECURITY;
ALTER TABLE seedbank_lot_movements FORCE ROW LEVEL SECURITY;
DO $migration$
BEGIN
    IF NOT EXISTS (SELECT FROM pg_policies WHERE schemaname = current_schema()
                   AND tablename = 'seedbank_lot_movements' AND policyname = 'tenant_isolation') THEN
        CREATE POLICY tenant_isolation ON seedbank_lot_movements
            USING (tenant_id = NULLIF(current_setting('app.current_tenant', true), '')::uuid)
            WITH CHECK (tenant_id = NULLIF(current_setting('app.current_tenant', true), '')::uuid);
    END IF;
END
$migration$;
