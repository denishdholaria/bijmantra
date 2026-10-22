-- 0001_research_v1.sql
-- Cell-owned research registry. Owned by cell_type.research_asset
-- (Phase 12f). No other cell writes here.
--
-- One logical commit holds one record row and one local-first audit row.
-- Two independent database guarantees per kind: (tenant_id, idempotency_key)
-- makes replay exact, and (tenant_id, code) makes the curator-assigned code
-- collision-proof. Source refs are public ids stored opaque; the promotion's
-- asset ref is checked by the cell at registration, and the registry is
-- append-only (no update/delete in this slice), so the check cannot go stale
-- by deletion. No outbox table in this slice: the cell publishes no events
-- yet, explicitly deferred.

create table research_asset (
    public_id        uuid primary key,
    tenant_id        text not null check (length(tenant_id) between 1 and 128),
    code             text not null check (code ~ '^[A-Za-z0-9._:-]{1,128}$'),
    title            text not null check (length(title) between 1 and 256),
    description      text check (description is null or length(description) between 1 and 1000),
    asset_kind       text not null check (asset_kind in (
        'dataset', 'api', 'ai_model', 'pipeline',
        'visualization', 'notebook', 'object_storage_artifact', 'ontology'
    )),
    license          text check (license is null or length(license) between 1 and 64),
    access           text not null check (access in ('public', 'restricted')),
    creators         text[] not null default '{}',
    keywords         text[] not null default '{}',
    version          text check (version is null or length(version) between 1 and 32),
    data_standard    text check (data_standard is null or length(data_standard) between 1 and 64),
    source_refs      text[] not null default '{}',
    idempotency_key  text not null check (length(idempotency_key) between 8 and 128),
    actor_id         text not null check (length(actor_id) between 1 and 128),
    schema_version   text not null check (length(schema_version) between 1 and 100),
    created_at       timestamptz not null default now(),
    constraint research_asset_key_unique  unique (tenant_id, idempotency_key),
    constraint research_asset_code_unique unique (tenant_id, code)
);

create table research_promotion (
    public_id        uuid primary key,
    tenant_id        text not null check (length(tenant_id) between 1 and 128),
    code             text not null check (code ~ '^[A-Za-z0-9._:-]{1,128}$'),
    name             text not null check (length(name) between 1 and 256),
    asset_ref        uuid not null,
    decision         text not null check (decision in ('approve', 'reject')),
    notes            text check (notes is null or length(notes) between 1 and 1000),
    idempotency_key  text not null check (length(idempotency_key) between 8 and 128),
    actor_id         text not null check (length(actor_id) between 1 and 128),
    schema_version   text not null check (length(schema_version) between 1 and 100),
    created_at       timestamptz not null default now(),
    constraint research_promotion_key_unique  unique (tenant_id, idempotency_key),
    constraint research_promotion_code_unique unique (tenant_id, code)
);

-- One local-first audit table across both kinds. The kind rides in the
-- action string (`research.<kind>.registered` / `research.promotion.recorded`);
-- public_id is intentionally not a foreign key because one column cannot
-- reference two tables, and audit is a local-first record, not a join.
create table research_audit (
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
alter table research_asset enable row level security;
alter table research_asset force row level security;
alter table research_promotion enable row level security;
alter table research_promotion force row level security;
alter table research_audit enable row level security;
alter table research_audit force row level security;

create policy research_asset_tenant_isolation on research_asset
    using (tenant_id = current_setting('app.tenant_id', true));
create policy research_asset_tenant_write on research_asset
    with check (tenant_id = current_setting('app.tenant_id', true));

create policy research_promotion_tenant_isolation on research_promotion
    using (tenant_id = current_setting('app.tenant_id', true));
create policy research_promotion_tenant_write on research_promotion
    with check (tenant_id = current_setting('app.tenant_id', true));

create policy research_audit_tenant_isolation on research_audit
    using (tenant_id = current_setting('app.tenant_id', true));
create policy research_audit_tenant_write on research_audit
    with check (tenant_id = current_setting('app.tenant_id', true));
