CREATE OR REPLACE FUNCTION require_physical_marker_reference() RETURNS trigger
LANGUAGE plpgsql AS $marker_reference$
BEGIN
    IF EXISTS (
        SELECT 1
        FROM genome_maps m
        JOIN map_linkage_groups g ON g.map_id = m.id AND g.name = NEW.linkage_group_name
        JOIN variants v ON v.id = NEW.variant_id AND v.tenant_id = NEW.tenant_id
        WHERE m.id = NEW.map_id AND m.owner_tenant_id = NEW.tenant_id
          AND m.map_type = 'Physical'
          AND v.reference_id IS NOT NULL AND v.reference_id IS DISTINCT FROM g.reference_id
    ) THEN
        RAISE EXCEPTION USING ERRCODE = '23514', CONSTRAINT = 'mapped_marker_reference_match',
            MESSAGE = 'Physical marker variant must belong to the linkage group reference sequence';
    END IF;
    RETURN NEW;
END
$marker_reference$;

DROP TRIGGER IF EXISTS verified_marker_reference ON marker_positions;
CREATE TRIGGER verified_marker_reference BEFORE INSERT OR UPDATE ON marker_positions
    FOR EACH ROW WHEN (NEW.coordinate_verified) EXECUTE FUNCTION require_physical_marker_reference();
