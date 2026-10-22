-- 0001_seedlot_v1.sql
-- Cell-owned append-only seedlot store. Owned by
-- cell_type.seedlot_transactional (ADR-003). No other cell writes here.
--
-- One logical commit holds one ledger entry, one local-first audit row, and
-- one outbox item. The (tenant_id, idempotency_key) uniqueness makes replay a
-- database-level guarantee, not a caller habit.

create table seedlot_adjustment_ledger (
    public_id       uuid primary key,
    tenant_id       text not null check (length(tenant_id) between 1 and 128),
    lot_id          text not null check (length(lot_id) between 1 and 256),
    quantity_scaled bigint not null check (quantity_scaled <> 0),
    unit            text not null check (unit in ('g', 'kg', 'seed')),
    adjustment_type text not null check (adjustment_type in (
        'increase', 'decrease', 'correction', 'reservation', 'release'
    )),
    idempotency_key text not null check (length(idempotency_key) between 8 and 128),
    actor_id        text not null check (length(actor_id) between 1 and 128),
    reason          text not null check (length(reason) between 1 and 1000),
    sequence        bigint not null check (sequence > 0),
    schema_version  text not null check (length(schema_version) between 1 and 100),
    created_at      timestamptz not null default now(),
    constraint ledger_key_unique      unique (tenant_id, idempotency_key),
    constraint ledger_sequence_unique unique (tenant_id, sequence)
);

create table seedlot_audit (
    id           bigint generated always as identity primary key,
    tenant_id    text not null check (length(tenant_id) between 1 and 128),
    actor_id     text not null check (length(actor_id) between 1 and 128),
    action       text not null check (length(action) between 1 and 100),
    public_id    uuid not null references seedlot_adjustment_ledger (public_id),
    local_append boolean not null,
    created_at   timestamptz not null default now()
);

create table seedlot_outbox (
    id             bigint generated always as identity primary key,
    tenant_id      text not null check (length(tenant_id) between 1 and 128),
    public_id      uuid not null references seedlot_adjustment_ledger (public_id),
    kind           text not null check (length(kind) between 1 and 100),
    schema_version text not null check (length(schema_version) between 1 and 100),
    position       bigint not null check (position >= 0),
    drained        boolean not null default false,
    created_at     timestamptz not null default now(),
    constraint outbox_position_unique unique (tenant_id, position)
);

-- Source-local sequence per tenant. The increment is one atomic statement so
-- concurrent writers cannot observe or hand out the same sequence twice.
create table seedlot_tenant_sequence (
    tenant_id text primary key,
    sequence  bigint not null check (sequence >= 0)
);

-- Defense in depth only: RLS keyed on the per-transaction session setting
-- app.tenant_id, which the store sets inside each transaction. Runtime
-- admission in the cell remains mandatory. FORCE keeps even the table owner
-- subject to the policy. An unset or wrong setting yields no rows and denies
-- writes, so the fence fails closed.
alter table seedlot_adjustment_ledger enable row level security;
alter table seedlot_adjustment_ledger force row level security;
alter table seedlot_audit enable row level security;
alter table seedlot_audit force row level security;
alter table seedlot_outbox enable row level security;
alter table seedlot_outbox force row level security;

create policy seedlot_ledger_tenant_isolation on seedlot_adjustment_ledger
    using (tenant_id = current_setting('app.tenant_id', true));
create policy seedlot_ledger_tenant_write on seedlot_adjustment_ledger
    with check (tenant_id = current_setting('app.tenant_id', true));

create policy seedlot_audit_tenant_isolation on seedlot_audit
    using (tenant_id = current_setting('app.tenant_id', true));
create policy seedlot_audit_tenant_write on seedlot_audit
    with check (tenant_id = current_setting('app.tenant_id', true));

create policy seedlot_outbox_tenant_isolation on seedlot_outbox
    using (tenant_id = current_setting('app.tenant_id', true));
create policy seedlot_outbox_tenant_write on seedlot_outbox
    with check (tenant_id = current_setting('app.tenant_id', true));
