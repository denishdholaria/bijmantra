-- 0001_tenant_registry_v1.sql
-- Control-plane tenant registry. Owned by bij-control (placement-adjacent
-- capability, not a domain cell). Records which organization owns which
-- IdP-issued tenant, the binding lifecycle, append-only history, and
-- succession. Answers "which organization owns this tenant?" for
-- provisioning and population flows only; never consulted per request.
--
-- Charter rules enforced here, not just in the service:
-- - one row per tenant_id (primary key);
-- - at most one ACTIVE binding per organization (partial unique index);
-- - retired is terminal and strings are never reused (service + PK);
-- - history is append-only (BEFORE UPDATE OR DELETE trigger raises for
--   every role including the table owner: revokes do not bind owners,
--   triggers do).

create table tenant_binding (
    tenant_id            text not null primary key
        check (length(tenant_id) between 1 and 128),
    organization_id      bigint not null check (organization_id > 0),
    status               text not null
        check (status in ('provisioned', 'active', 'suspended', 'retired')),
    issuer               text not null check (length(issuer) between 1 and 512),
    realm                text not null check (length(realm) between 1 and 128),
    source_attribute     text not null check (length(source_attribute) between 1 and 128),
    provisioning_version text not null check (length(provisioning_version) between 1 and 64),
    first_seen_secs      bigint not null check (first_seen_secs >= 0),
    created_at_secs      bigint not null check (created_at_secs >= 0),
    updated_at_secs      bigint not null check (updated_at_secs >= 0),
    successor_tenant_id  text null references tenant_binding (tenant_id)
);

-- 1:1 rule, both directions, on active bindings only. Historical
-- (non-active) rows may repeat either side freely.
create unique index tenant_binding_active_org_once
    on tenant_binding (organization_id) where status = 'active';

create table tenant_binding_history (
    id            bigint generated always as identity primary key,
    tenant_id     text not null references tenant_binding (tenant_id),
    transition    text not null
        check (transition in (
            'provision', 'activate', 'suspend', 'reactivate',
            'retire', 'replace', 'correct'
        )),
    prev_status   text null
        check (prev_status is null or prev_status in (
            'provisioned', 'active', 'suspended', 'retired'
        )),
    new_status    text not null
        check (new_status in (
            'provisioned', 'active', 'suspended', 'retired'
        )),
    actor         text not null check (length(actor) between 1 and 128),
    at_secs       bigint not null check (at_secs >= 0),
    reason        text not null check (length(reason) between 1 and 2000),
    successor_tenant_id text null references tenant_binding (tenant_id)
);

create index tenant_binding_history_tenant_idx
    on tenant_binding_history (tenant_id, id);

-- Append-only enforcement that binds every role including the table owner.
-- Corrections and repairs are new rows (supersede, never edit).
create or replace function tenant_binding_history_no_rewrite()
returns trigger language plpgsql as $$
begin
    raise exception 'tenant_binding_history is append-only (trigger tenant_binding_history_no_rewrite)';
    return null;
end;
$$;

create trigger tenant_binding_history_no_rewrite
    before update or delete on tenant_binding_history
    for each row execute function tenant_binding_history_no_rewrite();
