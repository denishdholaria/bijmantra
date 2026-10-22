-- 0003_seedlot_v3_outbox_payload.sql
-- Expand the durable outbox for the Phase 4 drainer:
--   * payload holds the serialized event payload committed with the write,
--   * quarantined / quarantine_reason record drain-time rejections
--     (unsupported kind/schema, empty payload, poison payloads),
--   * a dedicated seedlot_drainer role is granted ONLY the outbox surface so
--     the instance's drainer can process the cell's own events across tenants
--     without ever reading the ledger or audit tables.
--
-- seedlot_drainer is created by deploy provisioning (the BYPASSRLS role
-- attribute cannot be set from a migration); scripts/test-seedlot-postgres.sh
-- and scripts/test-seedlot-nats.sh create it as a local fixture. The role is
-- NOT a superuser: it bypasses row level security (outbox rows are the cell's
-- own produced events, not tenant-facing data) but holds no privileges on any
-- other cell table.

alter table seedlot_outbox
    add column payload jsonb not null default '{}'::jsonb,
    add column quarantined boolean not null default false,
    add column quarantine_reason text;

create index seedlot_outbox_undrained_idx
    on seedlot_outbox (id)
    where not drained and not quarantined;

-- Drainer surface only. Column-level grants keep the role from reading or
-- rewriting anything else in the cell database.
grant usage on schema public to seedlot_drainer;
grant select (id, tenant_id, public_id, kind, schema_version, position,
    payload, quarantined, quarantine_reason, drained)
    on seedlot_outbox to seedlot_drainer;
grant update (drained, quarantined, quarantine_reason)
    on seedlot_outbox to seedlot_drainer;
