-- 0002_polyglot_v2_outbox.sql
-- Durable outbox for the polyglot delegation-completed events:
--   * polyglot_outbox holds the serialized event payload committed with the
--     job write; one row per Applied commit, none on replay or failure,
--   * polyglot_tenant_sequence hands out the per-tenant source-local position
--     in one atomic statement so concurrent writers cannot share one,
--   * quarantined / quarantine_reason record drain-time rejections
--     (unsupported kind/schema, empty payload, poison payloads),
--   * a dedicated polyglot_drainer role is granted ONLY the outbox surface so
--     the instance's drainer can process the cell's own events across tenants
--     without ever reading the job registry or audit tables.
--
-- polyglot_drainer is created by deploy provisioning (the BYPASSRLS role
-- attribute cannot be set from a migration); scripts/test-seedlot-postgres.sh
-- creates it as a local fixture. The role is NOT a superuser: it bypasses row
-- level security (outbox rows are the cell's own produced events, not
-- tenant-facing data) but holds no privileges on any other cell table.

create table polyglot_outbox (
    id             bigint generated always as identity primary key,
    tenant_id      text not null check (length(tenant_id) between 1 and 128),
    public_id      uuid not null references polyglot_job (public_id),
    kind           text not null check (length(kind) between 1 and 100),
    schema_version text not null check (length(schema_version) between 1 and 100),
    position       bigint not null check (position >= 0),
    drained        boolean not null default false,
    payload        jsonb not null default '{}'::jsonb,
    quarantined    boolean not null default false,
    quarantine_reason text,
    created_at     timestamptz not null default now(),
    constraint polyglot_outbox_position_unique unique (tenant_id, position)
);

-- Source-local position per tenant. The increment is one atomic statement so
-- concurrent writers cannot observe or hand out the same position twice.
create table polyglot_tenant_sequence (
    tenant_id text primary key,
    position  bigint not null check (position >= 0)
);

create index polyglot_outbox_undrained_idx
    on polyglot_outbox (id)
    where not drained and not quarantined;

alter table polyglot_outbox enable row level security;
alter table polyglot_outbox force row level security;

create policy polyglot_outbox_tenant_isolation on polyglot_outbox
    using (tenant_id = current_setting('app.tenant_id', true));
create policy polyglot_outbox_tenant_write on polyglot_outbox
    with check (tenant_id = current_setting('app.tenant_id', true));

-- Drainer surface only. Column-level grants keep the role from reading or
-- rewriting anything else in the cell database.
grant usage on schema public to polyglot_drainer;
grant select (id, tenant_id, public_id, kind, schema_version, position,
    payload, quarantined, quarantine_reason, drained)
    on polyglot_outbox to polyglot_drainer;
grant update (drained, quarantined, quarantine_reason)
    on polyglot_outbox to polyglot_drainer;
