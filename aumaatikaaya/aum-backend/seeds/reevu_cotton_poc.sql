-- Seed cotton PoC data for the dev tenant.
-- Dev tenant id used by the gateway fallback: 00000000-0000-0000-0000-000000000001
\set tenant '00000000-0000-0000-0000-000000000001'

INSERT INTO accessions (id, tenant_id, number, name)
VALUES
  (gen_random_uuid(), :'tenant'::uuid, 'COT-001', 'cotton'),
  (gen_random_uuid(), :'tenant'::uuid, 'COT-002', 'cotton')
ON CONFLICT (tenant_id, number) DO NOTHING;

-- Link observations to accessions and tenant. Fibre length observations.
INSERT INTO observations (id, observation_unit_id, accession_id, tenant_id, variable_id, value)
SELECT gen_random_uuid(), NULL, a.id, :'tenant'::uuid, NULL, v.value
FROM accessions a
JOIN (VALUES ('COT-001','32.5'), ('COT-002','28.0')) AS v(num, value) ON a.number = v.num
ON CONFLICT DO NOTHING;
