-- The legacy rows have no verified link to a tenant or a plot.
REVOKE ALL ON TABLE images FROM PUBLIC;
ALTER TABLE images ENABLE ROW LEVEL SECURITY;
ALTER TABLE images FORCE ROW LEVEL SECURITY;
DROP POLICY IF EXISTS quarantine_unowned_images ON images;
CREATE POLICY quarantine_unowned_images ON images AS RESTRICTIVE
    USING (false) WITH CHECK (false);
