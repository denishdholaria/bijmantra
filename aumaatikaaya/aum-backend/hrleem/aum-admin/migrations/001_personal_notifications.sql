-- Legacy notifications lack recipient identity. Preserve them in place without guessing ownership.
CREATE TABLE IF NOT EXISTS personal_notifications (
    id uuid PRIMARY KEY,
    tenant_id uuid NOT NULL,
    organization_id uuid NOT NULL,
    user_id uuid NOT NULL REFERENCES users(id),
    title text NOT NULL CHECK (char_length(title) BETWEEN 1 AND 200),
    message text NOT NULL CHECK (char_length(message) <= 4000),
    level text NOT NULL CHECK (level IN ('info','warning','error','success')),
    created_at timestamptz NOT NULL DEFAULT now(),
    read_at timestamptz,
    dismissed_at timestamptz
);
CREATE INDEX IF NOT EXISTS personal_notifications_recipient ON personal_notifications
    (tenant_id, organization_id, user_id, created_at DESC, id DESC) WHERE dismissed_at IS NULL;
ALTER TABLE personal_notifications ENABLE ROW LEVEL SECURITY;
ALTER TABLE personal_notifications FORCE ROW LEVEL SECURITY;
DO $$ BEGIN
    IF NOT EXISTS (SELECT FROM pg_policy WHERE polrelid='personal_notifications'::regclass
                   AND polname='personal_recipient') THEN
        CREATE POLICY personal_recipient ON personal_notifications USING (
            tenant_id = nullif(current_setting('app.current_tenant',true),'')::uuid AND
            organization_id = nullif(current_setting('app.current_organization',true),'')::uuid AND
            user_id = nullif(current_setting('app.current_user_id',true),'')::uuid
        );
    END IF;
END $$;
