CREATE UNIQUE INDEX IF NOT EXISTS seed_lots_tenant_id_id_key
    ON seed_lots (tenant_id, id);
