-- 0001_breeding_v1.sql
-- Cell-owned breeding registry. Owned by cell_type.breeding_record
-- (Phase 12e). No other cell writes here.
--
-- One logical commit holds one record row and one local-first audit row.
-- Two independent database guarantees per kind: (tenant_id, idempotency_key)
-- makes replay exact, and (tenant_id, code) makes the curator-assigned code
-- collision-proof. Project refs and planned-cross execution links are public
-- ids stored opaque; existence is checked by the cell at registration, and
-- the registry is append-only (no update/delete in this slice), so the
-- checks cannot go stale by deletion. Parent and subject refs live in other
-- cells and are never joined. No outbox table in this slice: the cell
-- publishes no events yet, explicitly deferred.

create table breeding_project (
    public_id        uuid primary key,
    tenant_id        text not null check (length(tenant_id) between 1 and 128),
    code             text not null check (code ~ '^[A-Za-z0-9._:-]{1,128}$'),
    name             text not null check (length(name) between 1 and 256),
    description      text check (description is null or length(description) between 1 and 1000),
    crossing_year    integer check (crossing_year is null or (crossing_year between 1900 and 2100)),
    idempotency_key  text not null check (length(idempotency_key) between 8 and 128),
    actor_id         text not null check (length(actor_id) between 1 and 128),
    schema_version   text not null check (length(schema_version) between 1 and 100),
    created_at       timestamptz not null default now(),
    constraint breeding_project_key_unique  unique (tenant_id, idempotency_key),
    constraint breeding_project_code_unique unique (tenant_id, code)
);

create table breeding_planned_cross (
    public_id        uuid primary key,
    tenant_id        text not null check (length(tenant_id) between 1 and 128),
    code             text not null check (code ~ '^[A-Za-z0-9._:-]{1,128}$'),
    name             text not null check (length(name) between 1 and 256),
    project_ref      uuid not null,
    female_parent    uuid not null,
    male_parent      uuid not null,
    crossing_method  text check (crossing_method is null or length(crossing_method) between 1 and 64),
    idempotency_key  text not null check (length(idempotency_key) between 8 and 128),
    actor_id         text not null check (length(actor_id) between 1 and 128),
    schema_version   text not null check (length(schema_version) between 1 and 100),
    created_at       timestamptz not null default now(),
    constraint breeding_planned_cross_key_unique  unique (tenant_id, idempotency_key),
    constraint breeding_planned_cross_code_unique unique (tenant_id, code)
);

create table breeding_cross (
    public_id          uuid primary key,
    tenant_id          text not null check (length(tenant_id) between 1 and 128),
    code               text not null check (code ~ '^[A-Za-z0-9._:-]{1,128}$'),
    name               text not null check (length(name) between 1 and 256),
    project_ref        uuid not null,
    planned_cross_ref  uuid,
    female_parent      uuid not null,
    male_parent        uuid not null,
    cross_type         text check (cross_type is null or length(cross_type) between 1 and 64),
    generation         text check (generation is null or length(generation) between 1 and 32),
    idempotency_key    text not null check (length(idempotency_key) between 8 and 128),
    actor_id           text not null check (length(actor_id) between 1 and 128),
    schema_version     text not null check (length(schema_version) between 1 and 100),
    created_at         timestamptz not null default now(),
    constraint breeding_cross_key_unique  unique (tenant_id, idempotency_key),
    constraint breeding_cross_code_unique unique (tenant_id, code)
);

create table breeding_selection (
    public_id        uuid primary key,
    tenant_id        text not null check (length(tenant_id) between 1 and 128),
    code             text not null check (code ~ '^[A-Za-z0-9._:-]{1,128}$'),
    name             text not null check (length(name) between 1 and 256),
    subject_ref      uuid not null,
    decision         text not null check (decision in ('advance', 'reject', 'hold', 'release')),
    trial_ref        uuid,
    notes            text check (notes is null or length(notes) between 1 and 1000),
    idempotency_key  text not null check (length(idempotency_key) between 8 and 128),
    actor_id         text not null check (length(actor_id) between 1 and 128),
    schema_version   text not null check (length(schema_version) between 1 and 100),
    created_at       timestamptz not null default now(),
    constraint breeding_selection_key_unique  unique (tenant_id, idempotency_key),
    constraint breeding_selection_code_unique unique (tenant_id, code)
);

-- One local-first audit table across all four kinds. The kind rides in the
-- action string (`breeding.<kind>.registered`); public_id is intentionally
-- not a foreign key because one column cannot reference four tables, and
-- audit is a local-first record, not a join.
create table breeding_audit (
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
alter table breeding_project enable row level security;
alter table breeding_project force row level security;
alter table breeding_planned_cross enable row level security;
alter table breeding_planned_cross force row level security;
alter table breeding_cross enable row level security;
alter table breeding_cross force row level security;
alter table breeding_selection enable row level security;
alter table breeding_selection force row level security;
alter table breeding_audit enable row level security;
alter table breeding_audit force row level security;

create policy breeding_project_tenant_isolation on breeding_project
    using (tenant_id = current_setting('app.tenant_id', true));
create policy breeding_project_tenant_write on breeding_project
    with check (tenant_id = current_setting('app.tenant_id', true));

create policy breeding_planned_cross_tenant_isolation on breeding_planned_cross
    using (tenant_id = current_setting('app.tenant_id', true));
create policy breeding_planned_cross_tenant_write on breeding_planned_cross
    with check (tenant_id = current_setting('app.tenant_id', true));

create policy breeding_cross_tenant_isolation on breeding_cross
    using (tenant_id = current_setting('app.tenant_id', true));
create policy breeding_cross_tenant_write on breeding_cross
    with check (tenant_id = current_setting('app.tenant_id', true));

create policy breeding_selection_tenant_isolation on breeding_selection
    using (tenant_id = current_setting('app.tenant_id', true));
create policy breeding_selection_tenant_write on breeding_selection
    with check (tenant_id = current_setting('app.tenant_id', true));

create policy breeding_audit_tenant_isolation on breeding_audit
    using (tenant_id = current_setting('app.tenant_id', true));
create policy breeding_audit_tenant_write on breeding_audit
    with check (tenant_id = current_setting('app.tenant_id', true));
