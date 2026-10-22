-- 0002_compute_v2_scientific.sql
-- Second job family: versioned scientific methods over float kernels.
-- Owned by cell_type.scientific_compute. No other cell writes here.
--
-- Same commit shape as compute_job: one row plus one compute_audit row in a
-- single transaction; (tenant_id, idempotency_key) replays exactly and
-- (tenant_id, code) stays collision-proof. Inputs and results are canonical
-- JSONB so any consumer recomputes the result from exactly what was
-- validated; results verify within the family's tolerance band, not
-- bit-for-bit (see the tolerance column and the cell docs).

create table scientific_job (
    public_id        uuid primary key,
    tenant_id        text not null check (length(tenant_id) between 1 and 128),
    code             text not null check (code ~ '^[A-Za-z0-9._:-]{1,128}$'),
    method           text not null check (method in (
                         'grm-vanraden1', 'gblup', 'diversity', 'fst', 'pca',
                         'selection-rank', 'ld-pair', 'align-global',
                         'align-local', 'motif-scan')),
    kernel_version   text not null check (length(kernel_version) between 1 and 64),
    inputs_digest    text not null check (inputs_digest ~ '^[0-9a-f]{64}$'),
    inputs           jsonb not null,
    result           jsonb not null,
    source_refs      text[] not null default '{}',
    assumptions      text not null check (length(assumptions) between 1 and 1000),
    tolerance        text not null check (length(tolerance) between 1 and 100),
    idempotency_key  text not null check (length(idempotency_key) between 8 and 128),
    actor_id         text not null check (length(actor_id) between 1 and 128),
    schema_version   text not null check (length(schema_version) between 1 and 100),
    created_at       timestamptz not null default now(),
    constraint scientific_job_key_unique  unique (tenant_id, idempotency_key),
    constraint scientific_job_code_unique unique (tenant_id, code)
);

-- Defense in depth only: RLS keyed on the per-transaction session setting
-- app.tenant_id, mirroring compute_job. Runtime admission in the cell
-- remains mandatory.
alter table scientific_job enable row level security;
alter table scientific_job force row level security;

create policy scientific_job_tenant_isolation on scientific_job
    using (tenant_id = current_setting('app.tenant_id', true));
create policy scientific_job_tenant_write on scientific_job
    with check (tenant_id = current_setting('app.tenant_id', true));
