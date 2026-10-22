-- 0001_germplasm_v1.sql
-- Cell-owned accession registry. Owned by cell_type.germplasm_passport
-- (Phase 12a). No other cell writes here.
--
-- One logical commit holds one accession row and one local-first audit row.
-- Two independent database guarantees: (tenant_id, idempotency_key) makes
-- replay exact, and (tenant_id, accession_number) makes the curator-assigned
-- identity collision-proof. No outbox table in this slice: the cell
-- publishes no events yet, explicitly deferred.

create table germplasm_accession (
    public_id         uuid primary key,
    tenant_id         text not null check (length(tenant_id) between 1 and 128),
    accession_number  text not null check (accession_number ~ '^[A-Za-z0-9._:-]{1,128}$'),
    accession_name    text check (accession_name is null or length(accession_name) between 1 and 256),
    genus             text not null check (length(genus) between 1 and 128),
    species           text not null check (length(species) between 1 and 128),
    subtaxa           text check (subtaxa is null or length(subtaxa) between 1 and 128),
    institute_code    text check (institute_code is null or length(institute_code) between 1 and 32),
    origin_country    text check (origin_country is null or origin_country ~ '^[A-Z]{3}$'),
    acquisition_date  text check (acquisition_date is null or acquisition_date ~ '^[0-9]{8}$'),
    biological_status text check (biological_status is null or biological_status in (
        '100','110','200','300','400','410','411','412','413','414','415',
        '420','421','422','423','424','500','600','999'
    )),
    storage_type      text check (storage_type is null or storage_type in (
        '10','11','12','13','14','15','20','30','40','50','60','80','90','99'
    )),
    pedigree_refs     text[] not null default '{}',
    idempotency_key   text not null check (length(idempotency_key) between 8 and 128),
    actor_id          text not null check (length(actor_id) between 1 and 128),
    schema_version    text not null check (length(schema_version) between 1 and 100),
    created_at        timestamptz not null default now(),
    constraint accession_key_unique    unique (tenant_id, idempotency_key),
    constraint accession_number_unique unique (tenant_id, accession_number)
);

create table germplasm_audit (
    id           bigint generated always as identity primary key,
    tenant_id    text not null check (length(tenant_id) between 1 and 128),
    actor_id     text not null check (length(actor_id) between 1 and 128),
    action       text not null check (length(action) between 1 and 100),
    public_id    uuid not null references germplasm_accession (public_id),
    local_append boolean not null,
    created_at   timestamptz not null default now()
);

-- Defense in depth only: RLS keyed on the per-transaction session setting
-- app.tenant_id, which the store sets inside each transaction. Runtime
-- admission in the cell remains mandatory. FORCE keeps even the table owner
-- subject to the policy. An unset or wrong setting yields no rows and denies
-- writes, so the fence fails closed.
alter table germplasm_accession enable row level security;
alter table germplasm_accession force row level security;
alter table germplasm_audit enable row level security;
alter table germplasm_audit force row level security;

create policy germplasm_accession_tenant_isolation on germplasm_accession
    using (tenant_id = current_setting('app.tenant_id', true));
create policy germplasm_accession_tenant_write on germplasm_accession
    with check (tenant_id = current_setting('app.tenant_id', true));

create policy germplasm_audit_tenant_isolation on germplasm_audit
    using (tenant_id = current_setting('app.tenant_id', true));
create policy germplasm_audit_tenant_write on germplasm_audit
    with check (tenant_id = current_setting('app.tenant_id', true));
