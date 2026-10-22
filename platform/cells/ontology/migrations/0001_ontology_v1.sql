-- 0001_ontology_v1.sql
-- Cell-owned vocabulary registry. Owned by cell_type.ontology_vocabulary
-- (Phase 12b). No other cell writes here.
--
-- One logical commit holds one definition row and one local-first audit row.
-- Two independent database guarantees per kind: (tenant_id, idempotency_key)
-- makes replay exact, and (tenant_id, code) makes the curator-assigned code
-- collision-proof. Variable component refs are public ids stored opaque;
-- existence is checked by the cell at registration, and the registry is
-- append-only (no update/delete in this slice), so the check cannot go stale
-- by deletion. No outbox table in this slice: the cell publishes no events
-- yet, explicitly deferred.

create table ontology_trait (
    public_id        uuid primary key,
    tenant_id        text not null check (length(tenant_id) between 1 and 128),
    code             text not null check (code ~ '^[A-Za-z0-9._:-]{1,128}$'),
    name             text not null check (length(name) between 1 and 256),
    trait_class      text not null check (length(trait_class) between 1 and 128),
    description      text check (description is null or length(description) between 1 and 1000),
    ontology_refs    text[] not null default '{}',
    idempotency_key  text not null check (length(idempotency_key) between 8 and 128),
    actor_id         text not null check (length(actor_id) between 1 and 128),
    schema_version   text not null check (length(schema_version) between 1 and 100),
    created_at       timestamptz not null default now(),
    constraint ontology_trait_key_unique  unique (tenant_id, idempotency_key),
    constraint ontology_trait_code_unique unique (tenant_id, code)
);

create table ontology_scale (
    public_id        uuid primary key,
    tenant_id        text not null check (length(tenant_id) between 1 and 128),
    code             text not null check (code ~ '^[A-Za-z0-9._:-]{1,128}$'),
    name             text not null check (length(name) between 1 and 256),
    datatype         text not null check (datatype in (
        'numeric', 'nominal', 'ordinal', 'text', 'date', 'duration', 'code'
    )),
    decimal_places   smallint check (decimal_places is null or (decimal_places between 0 and 6)),
    valid_values     text[] not null default '{}',
    unit             text check (unit is null or length(unit) between 1 and 32),
    idempotency_key  text not null check (length(idempotency_key) between 8 and 128),
    actor_id         text not null check (length(actor_id) between 1 and 128),
    schema_version   text not null check (length(schema_version) between 1 and 100),
    created_at       timestamptz not null default now(),
    constraint ontology_scale_key_unique  unique (tenant_id, idempotency_key),
    constraint ontology_scale_code_unique unique (tenant_id, code)
);

create table ontology_method (
    public_id        uuid primary key,
    tenant_id        text not null check (length(tenant_id) between 1 and 128),
    code             text not null check (code ~ '^[A-Za-z0-9._:-]{1,128}$'),
    name             text not null check (length(name) between 1 and 256),
    method_class     text not null check (length(method_class) between 1 and 128),
    description      text check (description is null or length(description) between 1 and 1000),
    formula          text check (formula is null or length(formula) between 1 and 1000),
    idempotency_key  text not null check (length(idempotency_key) between 8 and 128),
    actor_id         text not null check (length(actor_id) between 1 and 128),
    schema_version   text not null check (length(schema_version) between 1 and 100),
    created_at       timestamptz not null default now(),
    constraint ontology_method_key_unique  unique (tenant_id, idempotency_key),
    constraint ontology_method_code_unique unique (tenant_id, code)
);

create table ontology_variable (
    public_id        uuid primary key,
    tenant_id        text not null check (length(tenant_id) between 1 and 128),
    code             text not null check (code ~ '^[A-Za-z0-9._:-]{1,128}$'),
    name             text not null check (length(name) between 1 and 256),
    trait_id         uuid not null,
    method_id        uuid not null,
    scale_id         uuid not null,
    growth_stage     text check (growth_stage is null or length(growth_stage) between 1 and 128),
    status           text not null check (status in ('draft', 'active', 'deprecated')),
    idempotency_key  text not null check (length(idempotency_key) between 8 and 128),
    actor_id         text not null check (length(actor_id) between 1 and 128),
    schema_version   text not null check (length(schema_version) between 1 and 100),
    created_at       timestamptz not null default now(),
    constraint ontology_variable_key_unique  unique (tenant_id, idempotency_key),
    constraint ontology_variable_code_unique unique (tenant_id, code)
);

-- One local-first audit table across all four kinds. The kind rides in the
-- action string (`ontology.<kind>.registered`); public_id is intentionally
-- not a foreign key because one column cannot reference four tables, and
-- audit is a local-first record, not a join.
create table ontology_audit (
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
alter table ontology_trait enable row level security;
alter table ontology_trait force row level security;
alter table ontology_scale enable row level security;
alter table ontology_scale force row level security;
alter table ontology_method enable row level security;
alter table ontology_method force row level security;
alter table ontology_variable enable row level security;
alter table ontology_variable force row level security;
alter table ontology_audit enable row level security;
alter table ontology_audit force row level security;

create policy ontology_trait_tenant_isolation on ontology_trait
    using (tenant_id = current_setting('app.tenant_id', true));
create policy ontology_trait_tenant_write on ontology_trait
    with check (tenant_id = current_setting('app.tenant_id', true));

create policy ontology_scale_tenant_isolation on ontology_scale
    using (tenant_id = current_setting('app.tenant_id', true));
create policy ontology_scale_tenant_write on ontology_scale
    with check (tenant_id = current_setting('app.tenant_id', true));

create policy ontology_method_tenant_isolation on ontology_method
    using (tenant_id = current_setting('app.tenant_id', true));
create policy ontology_method_tenant_write on ontology_method
    with check (tenant_id = current_setting('app.tenant_id', true));

create policy ontology_variable_tenant_isolation on ontology_variable
    using (tenant_id = current_setting('app.tenant_id', true));
create policy ontology_variable_tenant_write on ontology_variable
    with check (tenant_id = current_setting('app.tenant_id', true));

create policy ontology_audit_tenant_isolation on ontology_audit
    using (tenant_id = current_setting('app.tenant_id', true));
create policy ontology_audit_tenant_write on ontology_audit
    with check (tenant_id = current_setting('app.tenant_id', true));
