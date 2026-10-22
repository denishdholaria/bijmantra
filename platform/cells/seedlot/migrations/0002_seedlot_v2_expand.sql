-- 0002_seedlot_v2_expand.sql
-- Non-destructive expand-only change. Proof target for the v1 -> v2 migration
-- compatibility gate: acknowledged reads and replay must survive the move.

alter table seedlot_adjustment_ledger
    add column note text not null default '';

create index seedlot_ledger_lot_lookup
    on seedlot_adjustment_ledger (tenant_id, lot_id, sequence);
