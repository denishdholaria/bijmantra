-- 0001_polyglot_v1.sql
-- Cell-owned polyglot job registry. Owned by cell_type.polyglot_worker
-- (Phase 10). No other cell writes here. Workers never touch this database:
-- only the Rust cell holds a connection.
--
-- One logical commit holds one job row and one local-first audit row.
-- Two independent database guarantees: (tenant_id, idempotency_key) makes
-- replay exact, and (tenant_id, code) makes the curator-assigned code
-- collision-proof. Source refs are public ids stored opaque. No outbox table
-- in this slice: the cell publishes no events yet, explicitly deferred.

create table polyglot_job (
    public_id        uuid primary key,
    tenant_id        text not null check (length(tenant_id) between 1 and 128),
    code             text not null check (code ~ '^[A-Za-z0-9._:-]{1,128}$'),
    method           text not null check (method in ('gdd-delegated', 'gdd-delegated-corn')),
    worker_contract  text not null check (worker_contract = 'python-worker-gdd-1'),
    base_temp_milli  bigint not null check (base_temp_milli between -50000 and 50000),
    upper_cap_milli  bigint check (upper_cap_milli is null or (upper_cap_milli between -100000 and 100000)),
    daily            jsonb not null,
    source_refs      text[] not null default '{}',
    assumptions      text not null check (length(assumptions) between 1 and 1000),
    total_gdd_milli  bigint not null check (total_gdd_milli >= 0),
    days_total       bigint not null check (days_total between 1 and 366),
    days_positive    bigint not null check (days_positive >= 0 and days_positive <= days_total),
    uncertainty_milli bigint,
    inputs_digest    text not null check (inputs_digest ~ '^[0-9a-f]{64}$'),
    worker_digest    text not null check (worker_digest ~ '^[0-9a-f]{64}$'),
    attempts         integer not null check (attempts between 1 and 2),
    duration_ms      bigint not null check (duration_ms >= 0),
    idempotency_key  text not null check (length(idempotency_key) between 8 and 128),
    actor_id         text not null check (length(actor_id) between 1 and 128),
    schema_version   text not null check (length(schema_version) between 1 and 100),
    created_at       timestamptz not null default now(),
    constraint polyglot_job_key_unique  unique (tenant_id, idempotency_key),
    constraint polyglot_job_code_unique unique (tenant_id, code)
);

-- One local-first audit table. The kind rides in the action string;
-- public_id is intentionally not a foreign key because audit is a
-- local-first record, not a join.
create table polyglot_audit (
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
alter table polyglot_job enable row level security;
alter table polyglot_job force row level security;
alter table polyglot_audit enable row level security;
alter table polyglot_audit force row level security;

create policy polyglot_job_tenant_isolation on polyglot_job
    using (tenant_id = current_setting('app.tenant_id', true));
create policy polyglot_job_tenant_write on polyglot_job
    with check (tenant_id = current_setting('app.tenant_id', true));

create policy polyglot_audit_tenant_isolation on polyglot_audit
    using (tenant_id = current_setting('app.tenant_id', true));
create policy polyglot_audit_tenant_write on polyglot_audit
    with check (tenant_id = current_setting('app.tenant_id', true));
