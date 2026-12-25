-- Run via psql --csv with tenant_id set to the organization tenant UUID.
-- Each row is evidence for a steward, never an opening balance.
BEGIN READ ONLY;
SET LOCAL app.current_tenant TO :'tenant_id';

WITH lots AS MATERIALIZED (
    SELECT id, accession_id, quantity, lot_number
    FROM public.seed_lots
    WHERE tenant_id = :'tenant_id'::uuid
),
lot_candidates AS (
    SELECT accession_id,
           COUNT(*) AS lot_candidates,
           CASE WHEN COUNT(*) = 1 THEN MIN(id::text)::uuid END AS single_candidate,
           CASE WHEN COUNT(*) = 1 THEN MIN(lot_number) END AS single_candidate_number
    FROM lots
    WHERE accession_id IS NOT NULL
    GROUP BY accession_id
), review AS (
    SELECT 'germplasm_lot' AS source, id AS source_id, accession_id,
           NULL::uuid AS vault_id, quantity AS recorded_quantity,
           NULL::bigint AS same_accession_lot_count, NULL::uuid AS candidate_lot_id,
           'unverified' AS balance_status, lot_number, NULL::text AS candidate_lot_number
    FROM lots
    UNION ALL
    SELECT 'seedbank_inventory', inventory.id, inventory.accession_id,
           inventory.vault_id, inventory.quantity,
           COALESCE(lot_candidates.lot_candidates, 0), lot_candidates.single_candidate,
           'unverified', NULL::text, lot_candidates.single_candidate_number
    FROM public.seedbank_inventory inventory
    LEFT JOIN lot_candidates ON lot_candidates.accession_id = inventory.accession_id
    WHERE inventory.tenant_id = :'tenant_id'::uuid
)
SELECT review.source, review.source_id, review.accession_id, review.vault_id,
       review.recorded_quantity, review.same_accession_lot_count, review.candidate_lot_id,
       review.balance_status,
       'text:' || accession.number AS accession_number,
       'text:' || review.lot_number AS lot_number,
       'text:' || review.candidate_lot_number AS candidate_lot_number,
       'text:' || vault.name AS vault_name,
       'text:' || vault.location AS vault_location
FROM review
LEFT JOIN public.accessions accession
  ON accession.tenant_id = :'tenant_id'::uuid AND accession.id = review.accession_id
LEFT JOIN public.seedbank_vaults vault
  ON vault.tenant_id = :'tenant_id'::uuid AND vault.id = review.vault_id
ORDER BY review.source, review.source_id;

ROLLBACK;
