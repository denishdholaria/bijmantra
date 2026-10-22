-- 0002_breeding_v2_progeny.sql
-- Progeny (offspring-to-cross) association. Owned by
-- cell_type.breeding_record; no other cell writes here. sqlx migrations
-- are checksum-frozen once applied, so this rides a new migration
-- instead of editing 0001.
--
-- One row states one domain fact: the individual identified by
-- individual_ref (a public id owned by another cell, typically a
-- germplasm accession, stored opaque and never resolved here) was
-- produced by the actual cross named by cross_ref. Only actual crosses
-- (breeding_cross) can be named: planned crosses live in
-- breeding_planned_cross and cannot satisfy the reference, so a planned
-- mating is never parentage evidence by construction.
--
-- Guarantees mirror the other kinds: (tenant_id, idempotency_key) makes
-- replay exact, (tenant_id, code) makes curator codes collision-proof,
-- and (tenant_id, individual_ref) makes one offspring name exactly one
-- producing cross — a second claim on the same offspring is an identity
-- collision, never a silent overwrite. RLS keyed on app.tenant_id with
-- FORCE, same defense-in-depth shape as 0001.

create table breeding_progeny (
    public_id        uuid primary key,
    tenant_id        text not null check (length(tenant_id) between 1 and 128),
    code             text not null check (code ~ '^[A-Za-z0-9._:-]{1,128}$'),
    name             text not null check (length(name) between 1 and 256),
    cross_ref        uuid not null,
    individual_ref   uuid not null,
    idempotency_key  text not null check (length(idempotency_key) between 8 and 128),
    actor_id         text not null check (length(actor_id) between 1 and 128),
    schema_version   text not null check (length(schema_version) between 1 and 100),
    created_at       timestamptz not null default now(),
    constraint breeding_progeny_key_unique  unique (tenant_id, idempotency_key),
    constraint breeding_progeny_code_unique unique (tenant_id, code),
    constraint breeding_progeny_individual_unique unique (tenant_id, individual_ref)
);

alter table breeding_progeny enable row level security;
alter table breeding_progeny force row level security;

create policy breeding_progeny_tenant_isolation on breeding_progeny
    using (tenant_id = current_setting('app.tenant_id', true));
create policy breeding_progeny_tenant_write on breeding_progeny
    with check (tenant_id = current_setting('app.tenant_id', true));
