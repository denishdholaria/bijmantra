-- Historical vaults may have no creation evidence. Never invent it during upgrade.
CREATE TABLE IF NOT EXISTS seedbank_vault_registrations (
    tenant_id uuid NOT NULL,
    request_id uuid NOT NULL,
    vault_id uuid NOT NULL,
    name text NOT NULL CHECK (char_length(btrim(name)) BETWEEN 1 AND 128),
    location text CHECK (char_length(btrim(location)) BETWEEN 1 AND 240),
    capacity integer CHECK (capacity > 0),
    reason text CHECK (char_length(btrim(reason)) BETWEEN 1 AND 240),
    actor_issuer text NOT NULL CHECK (btrim(actor_issuer) <> ''),
    actor_subject text NOT NULL CHECK (btrim(actor_subject) <> ''),
    recorded_at timestamptz NOT NULL DEFAULT clock_timestamp(),
    PRIMARY KEY (tenant_id, request_id),
    UNIQUE (tenant_id, vault_id),
    FOREIGN KEY (tenant_id, vault_id) REFERENCES seedbank_vaults (tenant_id, id)
);
CREATE UNIQUE INDEX IF NOT EXISTS seedbank_vault_registration_label
    ON seedbank_vault_registrations (tenant_id, lower(name), lower(coalesce(location,'')));
ALTER TABLE seedbank_vault_registrations ENABLE ROW LEVEL SECURITY;
ALTER TABLE seedbank_vault_registrations FORCE ROW LEVEL SECURITY;
DO $$ BEGIN
    IF NOT EXISTS (SELECT FROM pg_policy WHERE polrelid='seedbank_vault_registrations'::regclass
                   AND polname='vault_registration_tenant') THEN
        CREATE POLICY vault_registration_tenant ON seedbank_vault_registrations USING (
            tenant_id = nullif(current_setting('app.current_tenant',true),'')::uuid
        );
    END IF;
END $$;
