-- Historical lots retain their identities. An absent receipt means unknown provenance.
CREATE TABLE IF NOT EXISTS seed_lot_registrations (
    tenant_id uuid NOT NULL,
    request_id uuid NOT NULL,
    lot_id uuid NOT NULL,
    accession_id uuid NOT NULL,
    lot_number text NOT NULL CHECK (char_length(btrim(lot_number)) BETWEEN 1 AND 128),
    reason text NOT NULL CHECK (char_length(btrim(reason)) BETWEEN 1 AND 240),
    actor_issuer text NOT NULL CHECK (btrim(actor_issuer) <> ''),
    actor_subject text NOT NULL CHECK (btrim(actor_subject) <> ''),
    recorded_at timestamptz NOT NULL DEFAULT clock_timestamp(),
    PRIMARY KEY (tenant_id, request_id),
    UNIQUE (tenant_id, lot_id),
    UNIQUE (tenant_id, accession_id, lot_number),
    FOREIGN KEY (tenant_id, lot_id) REFERENCES seed_lots (tenant_id, id),
    FOREIGN KEY (tenant_id, accession_id) REFERENCES accessions (tenant_id, id)
);
ALTER TABLE seed_lot_registrations ENABLE ROW LEVEL SECURITY;
ALTER TABLE seed_lot_registrations FORCE ROW LEVEL SECURITY;
DO $$ BEGIN
    IF NOT EXISTS (SELECT FROM pg_policy WHERE polrelid='seed_lot_registrations'::regclass
                   AND polname='registration_tenant') THEN
        CREATE POLICY registration_tenant ON seed_lot_registrations USING (
            tenant_id = nullif(current_setting('app.current_tenant',true),'')::uuid
        );
    END IF;
END $$;
