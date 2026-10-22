-- 0001_phenotype_v1.sql
-- Cell-owned observation registry. Owned by cell_type.phenotype_observation
-- (Phase 12d). No other cell writes here.
--
-- One logical commit holds one record row and one local-first audit row.
-- Two independent database guarantees per kind: (tenant_id, idempotency_key)
-- makes replay exact, and (tenant_id, code) makes the curator-assigned code
-- collision-proof. Variable, germplasm, and study refs are public ids stored
-- opaque; only the observation's unit ref is existence-gated by the cell at
-- registration, and the registry is append-only (no update/delete in this
-- slice), so the check cannot go stale by deletion. The recorded value and
-- timestamp are stored byte-identical after boundary validation; the cell
-- never parses values. No outbox table in this slice: the cell publishes no
-- events yet, explicitly deferred.

create table phenotype_unit (
    public_id        uuid primary key,
    tenant_id        text not null check (length(tenant_id) between 1 and 128),
    code             text not null check (code ~ '^[A-Za-z0-9._:-]{1,128}$'),
    name             text not null check (length(name) between 1 and 256),
    level            text check (level is null or length(level) between 1 and 64),
    germplasm_ref    uuid,
    study_ref        uuid,
    idempotency_key  text not null check (length(idempotency_key) between 8 and 128),
    actor_id         text not null check (length(actor_id) between 1 and 128),
    schema_version   text not null check (length(schema_version) between 1 and 100),
    created_at       timestamptz not null default now(),
    constraint phenotype_unit_key_unique  unique (tenant_id, idempotency_key),
    constraint phenotype_unit_code_unique unique (tenant_id, code)
);

create table phenotype_observation (
    public_id        uuid primary key,
    tenant_id        text not null check (length(tenant_id) between 1 and 128),
    code             text not null check (code ~ '^[A-Za-z0-9._:-]{1,128}$'),
    variable_ref     uuid not null,
    unit_ref         uuid not null,
    value            text not null check (length(value) between 1 and 1000),
    observed_at      text check (observed_at is null or length(observed_at) between 1 and 64),
    idempotency_key  text not null check (length(idempotency_key) between 8 and 128),
    actor_id         text not null check (length(actor_id) between 1 and 128),
    schema_version   text not null check (length(schema_version) between 1 and 100),
    created_at       timestamptz not null default now(),
    constraint phenotype_observation_key_unique  unique (tenant_id, idempotency_key),
    constraint phenotype_observation_code_unique unique (tenant_id, code)
);

-- One local-first audit table across both kinds. The kind rides in the
-- action string (`phenotype.<kind>.registered`); public_id is intentionally
-- not a foreign key because one column cannot reference two tables, and
-- audit is a local-first record, not a join.
create table phenotype_audit (
    id           bigint generated always as identity primary key,
    tenant_id    text not null check (length(tenant_id) between 1 and 128),
    actor_id     text not null check (length(actor_id) between 1 and 128),
    action       text not null check (length(action) between 1 and 100),
    public_id    uuid not null,
    local_append boolean not null,
    created_at   timestamptz not null default now()
);

-- Defense in depth only: RLS keyed on the per-transaction session setting
-- app.tenant_id, which the store sets inside each transaction. Runtime
-- admission in the cell remains mandatory. FORCE keeps even the table owner
-- subject to the policy. An unset or wrong setting yields no rows and denies
-- writes, so the fence fails closed.
alter table phenotype_unit enable row level security;
alter table phenotype_unit force row level security;
alter table phenotype_observation enable row level security;
alter table phenotype_observation force row level security;
alter table phenotype_audit enable row level security;
alter table phenotype_audit force row level security;

create policy phenotype_unit_tenant_isolation on phenotype_unit
    using (tenant_id = current_setting('app.tenant_id', true));
create policy phenotype_unit_tenant_write on phenotype_unit
    with check (tenant_id = current_setting('app.tenant_id', true));

create policy phenotype_observation_tenant_isolation on phenotype_observation
    using (tenant_id = current_setting('app.tenant_id', true));
create policy phenotype_observation_tenant_write on phenotype_observation
    with check (tenant_id = current_setting('app.tenant_id', true));

create policy phenotype_audit_tenant_isolation on phenotype_audit
    using (tenant_id = current_setting('app.tenant_id', true));
create policy phenotype_audit_tenant_write on phenotype_audit
    with check (tenant_id = current_setting('app.tenant_id', true));
