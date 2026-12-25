ALTER TABLE genome_maps
    ADD COLUMN IF NOT EXISTS map_type text,
    ADD COLUMN IF NOT EXISTS coordinate_unit text,
    ADD COLUMN IF NOT EXISTS common_crop_name text,
    ADD COLUMN IF NOT EXISTS map_pui text,
    ADD COLUMN IF NOT EXISTS registered_by jsonb,
    ADD COLUMN IF NOT EXISTS registered_at timestamptz;

DO $migration$
BEGIN
    IF NOT EXISTS (SELECT FROM pg_constraint WHERE conrelid='genome_maps'::regclass AND conname='genome_map_coordinates_check') THEN
        ALTER TABLE genome_maps ADD CONSTRAINT genome_map_coordinates_check CHECK (
            (map_type IS NULL AND coordinate_unit IS NULL AND common_crop_name IS NULL AND map_pui IS NULL
                AND registered_by IS NULL AND registered_at IS NULL)
            OR (map_type IS NOT NULL AND coordinate_unit IS NOT NULL
                AND ((map_type='Physical' AND coordinate_unit='bp' AND reference_set_id IS NOT NULL)
                    OR (map_type='Genetic' AND coordinate_unit='cM'))
                AND nullif(btrim(common_crop_name),'') IS NOT NULL
                AND length(map_pui) BETWEEN 1 AND 256 AND map_pui IS NOT NULL
                AND registered_by IS NOT NULL AND registered_at IS NOT NULL));
    END IF;
END
$migration$;

CREATE UNIQUE INDEX IF NOT EXISTS genome_maps_owner_pui_key
    ON genome_maps (owner_tenant_id,map_pui) WHERE owner_tenant_id IS NOT NULL AND map_pui IS NOT NULL;

CREATE TABLE IF NOT EXISTS map_linkage_groups (
    map_id uuid NOT NULL REFERENCES genome_maps(id) ON DELETE RESTRICT,
    name text NOT NULL CHECK (length(name) BETWEEN 1 AND 120 AND btrim(name)=name),
    reference_id uuid REFERENCES "references"(id) ON DELETE RESTRICT,
    max_coordinate double precision NOT NULL CHECK (max_coordinate BETWEEN 0 AND 9007199254740991),
    PRIMARY KEY (map_id,name)
);

ALTER TABLE map_linkage_groups ENABLE ROW LEVEL SECURITY;
ALTER TABLE map_linkage_groups FORCE ROW LEVEL SECURITY;
DO $migration$
BEGIN
    IF NOT EXISTS (SELECT FROM pg_policy WHERE polrelid='map_linkage_groups'::regclass AND polname='map_linkage_group_scope') THEN
        CREATE POLICY map_linkage_group_scope ON map_linkage_groups
            USING (EXISTS (SELECT 1 FROM genome_maps m WHERE m.id=map_id))
            WITH CHECK (EXISTS (SELECT 1 FROM genome_maps m WHERE m.id=map_id
                AND m.owner_tenant_id=NULLIF(current_setting('app.current_tenant',true),'')::uuid));
    END IF;
END
$migration$;

CREATE OR REPLACE FUNCTION validate_linkage_coordinates() RETURNS trigger LANGUAGE plpgsql AS $coordinates$
DECLARE map_build uuid; kind text; ref_length bigint;
BEGIN
    SELECT m.reference_set_id,m.map_type INTO map_build,kind FROM genome_maps m WHERE m.id=NEW.map_id;
    IF kind IS NULL THEN
        RAISE EXCEPTION USING ERRCODE='23514', MESSAGE='Linkage group requires a managed map';
    END IF;
    IF NEW.reference_id IS NOT NULL THEN
        SELECT r.length INTO ref_length FROM "references" r WHERE r.id=NEW.reference_id AND r.reference_set_id=map_build;
        IF NOT FOUND THEN
            RAISE EXCEPTION USING ERRCODE='23514', MESSAGE='Sequence must belong to the map assembly';
        END IF;
    END IF;
    IF kind='Physical' AND (ref_length IS NULL OR ref_length<1 OR ref_length>9007199254740991 OR NEW.max_coordinate<>ref_length::double precision) THEN
        RAISE EXCEPTION USING ERRCODE='23514', MESSAGE='Physical linkage bounds must match the registered sequence length';
    END IF;
    RETURN NEW;
END;
$coordinates$;
DROP TRIGGER IF EXISTS map_linkage_group_coordinates ON map_linkage_groups;
CREATE TRIGGER map_linkage_group_coordinates BEFORE INSERT OR UPDATE ON map_linkage_groups
    FOR EACH ROW EXECUTE FUNCTION validate_linkage_coordinates();

ALTER TABLE marker_positions
    ADD COLUMN IF NOT EXISTS coordinate_verified boolean NOT NULL DEFAULT false,
    ADD COLUMN IF NOT EXISTS coordinate_actor jsonb,
    ADD COLUMN IF NOT EXISTS coordinate_recorded_at timestamptz,
    ADD COLUMN IF NOT EXISTS verified_map_id uuid GENERATED ALWAYS AS
        (CASE WHEN coordinate_verified THEN map_id END) STORED;

DO $migration$
BEGIN
    IF NOT EXISTS (SELECT FROM pg_constraint WHERE conrelid='marker_positions'::regclass AND conname='verified_marker_group_fk') THEN
        ALTER TABLE marker_positions ADD CONSTRAINT verified_marker_group_fk
            FOREIGN KEY (verified_map_id,linkage_group_name) REFERENCES map_linkage_groups(map_id,name) ON DELETE RESTRICT;
    END IF;
END
$migration$;

CREATE OR REPLACE FUNCTION validate_mapped_marker() RETURNS trigger LANGUAGE plpgsql AS $coordinates$
DECLARE kind text; map_build uuid; span double precision; variant_build uuid;
BEGIN
    IF NOT NEW.coordinate_verified THEN
        IF NEW.map_id IS NOT NULL THEN
            SELECT m.map_type INTO kind FROM genome_maps m WHERE m.id=NEW.map_id;
            IF NOT FOUND OR kind IS NOT NULL THEN
                RAISE EXCEPTION USING ERRCODE='23514', MESSAGE='Legacy marker mapping requires a visible legacy map';
            END IF;
        END IF;
        RETURN NEW;
    END IF;
    SELECT m.map_type,m.reference_set_id,g.max_coordinate INTO kind,map_build,span
        FROM genome_maps m JOIN map_linkage_groups g ON g.map_id=m.id AND g.name=NEW.linkage_group_name
        WHERE m.id=NEW.map_id AND m.owner_tenant_id=NEW.tenant_id;
    IF kind IS NULL OR NEW.coordinate_actor IS NULL OR NEW.coordinate_recorded_at IS NULL
        OR NEW.position IS NULL OR NOT (NEW.position BETWEEN 0 AND span) THEN
        RAISE EXCEPTION USING ERRCODE='23514', MESSAGE='Marker requires an owned map, linkage group, position within its bounds and provenance';
    END IF;
    SELECT vs.reference_set_id INTO variant_build FROM variants v
        LEFT JOIN variant_sets vs ON vs.id=v.variant_set_id AND vs.tenant_id=v.tenant_id
        WHERE v.id=NEW.variant_id AND v.tenant_id=NEW.tenant_id;
    IF NOT FOUND OR (map_build IS NOT NULL AND variant_build IS DISTINCT FROM map_build) THEN
        RAISE EXCEPTION USING ERRCODE='23514', MESSAGE='Marker variant must belong to the map assembly';
    END IF;
    IF kind='Physical' AND (NEW.position<1 OR NEW.position<>trunc(NEW.position)) THEN
        RAISE EXCEPTION USING ERRCODE='23514', MESSAGE='Physical coordinates use whole base pairs starting at one';
    END IF;
    RETURN NEW;
END;
$coordinates$;
DROP TRIGGER IF EXISTS verified_marker_coordinates ON marker_positions;
CREATE TRIGGER verified_marker_coordinates BEFORE INSERT OR UPDATE ON marker_positions
    FOR EACH ROW EXECUTE FUNCTION validate_mapped_marker();

CREATE INDEX IF NOT EXISTS scoped_verified_markers_by_map ON marker_positions
    (tenant_id,map_id,linkage_group_name,position,id) WHERE coordinate_verified;
