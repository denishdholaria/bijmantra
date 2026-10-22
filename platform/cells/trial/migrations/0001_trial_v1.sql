-- 0001_trial_v1.sql
-- Cell-owned trial registry. Owned by cell_type.trial_study (Phase 12c).
-- No other cell writes here.
--
-- One logical commit holds one record row and one local-first audit row.
-- Two independent database guarantees per kind: (tenant_id, idempotency_key)
-- makes replay exact, and (tenant_id, code) makes the curator-assigned code
-- collision-proof. Trial/program/location/season refs on studies (and the
-- program ref on trials) are public ids stored opaque; existence is checked
-- by the cell at registration, and the registry is append-only (no
-- update/delete in this slice), so the checks cannot go stale by deletion.
-- Coordinates, dates, and layout positions are deferred; the study carries
-- only opaque layout refs. No outbox table in this slice: the cell publishes
-- no events yet, explicitly deferred.

create table trial_program (
    public_id        uuid primary key,
    tenant_id        text not null check (length(tenant_id) between 1 and 128),
    code             text not null check (code ~ '^[A-Za-z0-9._:-]{1,128}$'),
    name             text not null check (length(name) between 1 and 256),
    objective        text check (objective is null or length(objective) between 1 and 1000),
    lead_person      text check (lead_person is null or length(lead_person) between 1 and 128),
    idempotency_key  text not null check (length(idempotency_key) between 8 and 128),
    actor_id         text not null check (length(actor_id) between 1 and 128),
    schema_version   text not null check (length(schema_version) between 1 and 100),
    created_at       timestamptz not null default now(),
    constraint trial_program_key_unique  unique (tenant_id, idempotency_key),
    constraint trial_program_code_unique unique (tenant_id, code)
);

create table trial_location (
    public_id        uuid primary key,
    tenant_id        text not null check (length(tenant_id) between 1 and 128),
    code             text not null check (code ~ '^[A-Za-z0-9._:-]{1,128}$'),
    name             text not null check (length(name) between 1 and 256),
    location_type    text check (location_type is null or length(location_type) between 1 and 64),
    country_code     text check (country_code is null or country_code ~ '^[A-Z]{3}$'),
    idempotency_key  text not null check (length(idempotency_key) between 8 and 128),
    actor_id         text not null check (length(actor_id) between 1 and 128),
    schema_version   text not null check (length(schema_version) between 1 and 100),
    created_at       timestamptz not null default now(),
    constraint trial_location_key_unique  unique (tenant_id, idempotency_key),
    constraint trial_location_code_unique unique (tenant_id, code)
);

create table trial_season (
    public_id        uuid primary key,
    tenant_id        text not null check (length(tenant_id) between 1 and 128),
    code             text not null check (code ~ '^[A-Za-z0-9._:-]{1,128}$'),
    name             text not null check (length(name) between 1 and 256),
    year             integer check (year is null or (year between 1900 and 2100)),
    idempotency_key  text not null check (length(idempotency_key) between 8 and 128),
    actor_id         text not null check (length(actor_id) between 1 and 128),
    schema_version   text not null check (length(schema_version) between 1 and 100),
    created_at       timestamptz not null default now(),
    constraint trial_season_key_unique  unique (tenant_id, idempotency_key),
    constraint trial_season_code_unique unique (tenant_id, code)
);

create table trial_trial (
    public_id        uuid primary key,
    tenant_id        text not null check (length(tenant_id) between 1 and 128),
    code             text not null check (code ~ '^[A-Za-z0-9._:-]{1,128}$'),
    name             text not null check (length(name) between 1 and 256),
    program_id       uuid not null,
    description      text check (description is null or length(description) between 1 and 1000),
    idempotency_key  text not null check (length(idempotency_key) between 8 and 128),
    actor_id         text not null check (length(actor_id) between 1 and 128),
    schema_version   text not null check (length(schema_version) between 1 and 100),
    created_at       timestamptz not null default now(),
    constraint trial_trial_key_unique  unique (tenant_id, idempotency_key),
    constraint trial_trial_code_unique unique (tenant_id, code)
);

create table trial_study (
    public_id        uuid primary key,
    tenant_id        text not null check (length(tenant_id) between 1 and 128),
    code             text not null check (code ~ '^[A-Za-z0-9._:-]{1,128}$'),
    name             text not null check (length(name) between 1 and 256),
    trial_id         uuid not null,
    location_id      uuid not null,
    season_id        uuid not null,
    study_type       text check (study_type is null or length(study_type) between 1 and 64),
    description      text check (description is null or length(description) between 1 and 1000),
    layout_refs      text[] not null default '{}',
    idempotency_key  text not null check (length(idempotency_key) between 8 and 128),
    actor_id         text not null check (length(actor_id) between 1 and 128),
    schema_version   text not null check (length(schema_version) between 1 and 100),
    created_at       timestamptz not null default now(),
    constraint trial_study_key_unique  unique (tenant_id, idempotency_key),
    constraint trial_study_code_unique unique (tenant_id, code)
);

-- One local-first audit table across all five kinds. The kind rides in the
-- action string (`trial.<kind>.registered`); public_id is intentionally not
-- a foreign key because one column cannot reference five tables, and audit
-- is a local-first record, not a join.
create table trial_audit (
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
alter table trial_program enable row level security;
alter table trial_program force row level security;
alter table trial_location enable row level security;
alter table trial_location force row level security;
alter table trial_season enable row level security;
alter table trial_season force row level security;
alter table trial_trial enable row level security;
alter table trial_trial force row level security;
alter table trial_study enable row level security;
alter table trial_study force row level security;
alter table trial_audit enable row level security;
alter table trial_audit force row level security;

create policy trial_program_tenant_isolation on trial_program
    using (tenant_id = current_setting('app.tenant_id', true));
create policy trial_program_tenant_write on trial_program
    with check (tenant_id = current_setting('app.tenant_id', true));

create policy trial_location_tenant_isolation on trial_location
    using (tenant_id = current_setting('app.tenant_id', true));
create policy trial_location_tenant_write on trial_location
    with check (tenant_id = current_setting('app.tenant_id', true));

create policy trial_season_tenant_isolation on trial_season
    using (tenant_id = current_setting('app.tenant_id', true));
create policy trial_season_tenant_write on trial_season
    with check (tenant_id = current_setting('app.tenant_id', true));

create policy trial_trial_tenant_isolation on trial_trial
    using (tenant_id = current_setting('app.tenant_id', true));
create policy trial_trial_tenant_write on trial_trial
    with check (tenant_id = current_setting('app.tenant_id', true));

create policy trial_study_tenant_isolation on trial_study
    using (tenant_id = current_setting('app.tenant_id', true));
create policy trial_study_tenant_write on trial_study
    with check (tenant_id = current_setting('app.tenant_id', true));

create policy trial_audit_tenant_isolation on trial_audit
    using (tenant_id = current_setting('app.tenant_id', true));
create policy trial_audit_tenant_write on trial_audit
    with check (tenant_id = current_setting('app.tenant_id', true));
