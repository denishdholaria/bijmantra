use aum_contracts::{ContractError, ObservationEditor, Result};
use serde_json::{Value, json};
use sqlx::types::Json;
use uuid::Uuid;

use super::reference_catalog::{PgReferenceCatalog, catalog_tx, db_error};
use crate::mapped_coordinates::{MapFilter, MapRegistration, MarkerFilter, MarkerRegistration};

macro_rules! managed_map_visibility {
    () => {
        concat!(
            "m.map_type IS NOT NULL AND (
        (m.reference_set_id IS NULL AND (m.ownership_scope='platform' OR m.owner_tenant_id=$1))
        OR (rs.id IS NOT NULL AND ",
            visible_reference_set!(),
            "))"
        )
    };
}

impl PgReferenceCatalog {
    pub(crate) async fn legacy_maps(&self, tenant: Uuid) -> Result<Vec<(Uuid, String)>> {
        let mut tx = catalog_tx(&self.pool, Some(tenant)).await?;
        let rows = sqlx::query_as(concat!(
            "SELECT m.id,m.name FROM genome_maps m LEFT JOIN reference_sets rs ON rs.id=m.reference_set_id
              WHERE m.map_type IS NULL AND (m.ownership_scope='platform' OR m.owner_tenant_id=$1
                 OR (rs.id IS NOT NULL AND ", visible_reference_set!(), ")) ORDER BY m.id LIMIT 1000",
        )).bind(tenant).fetch_all(&mut *tx).await.map_err(db_error)?;
        tx.commit().await.map_err(db_error)?;
        Ok(rows)
    }

    pub(crate) async fn register_mapped_catalog(
        &self,
        tenant: Uuid,
        input: MapRegistration,
        actor: ObservationEditor,
    ) -> Result<Value> {
        let mut tx = catalog_tx(&self.pool, Some(tenant)).await?;
        let map = Uuid::now_v7();
        let (kind, unit) = input.map_type.names();
        let saved: Option<Uuid> = sqlx::query_scalar(
            "INSERT INTO genome_maps (id,name,species,ownership_scope,owner_tenant_id,reference_set_id,
                                        map_type,coordinate_unit,common_crop_name,map_pui,registered_by,registered_at,
                                        source_uri,source_sha256)
             SELECT $1,$3,$4,'tenant',$2,$5,$6,$7,$8,$9,$10,clock_timestamp(),$11,$12
             WHERE $5::uuid IS NULL OR EXISTS (SELECT 1 FROM reference_sets rs
                WHERE rs.id=$5 AND rs.owner_tenant_id=$2 AND rs.assembly_pui IS NOT NULL)
             RETURNING id",
        ).bind(map).bind(tenant).bind(&input.name).bind(&input.species).bind(input.reference_set_id)
          .bind(kind).bind(unit).bind(&input.common_crop_name).bind(&input.map_pui).bind(Json(&actor))
          .bind(&input.source_uri).bind(&input.source_sha256)
          .fetch_optional(&mut *tx).await.map_err(coordinate_error)?;
        if saved.is_none() {
            return Err(ContractError::Invalid(
                "Choose a versioned assembly owned by your organization".into(),
            ));
        }
        for group in &input.groups {
            let result = sqlx::query(
                "INSERT INTO map_linkage_groups (map_id,name,reference_id,max_coordinate)
                 SELECT $1,$2,$3,coalesce($4::double precision,r.length::double precision)
                 FROM (VALUES (1)) AS selected(value)
                 LEFT JOIN \"references\" r ON r.id=$3 AND r.reference_set_id=$5
                 WHERE ($3::uuid IS NULL OR r.id IS NOT NULL)
                   AND ($4::double precision IS NOT NULL OR r.length BETWEEN 1 AND 9007199254740991)",
            ).bind(map).bind(&group.name).bind(group.reference_id).bind(group.max_position).bind(input.reference_set_id)
             .execute(&mut *tx).await.map_err(coordinate_error)?;
            if result.rows_affected() != 1 {
                return Err(ContractError::Invalid(
                    "The group sequence and length must match the selected assembly".into(),
                ));
            }
        }
        tx.commit().await.map_err(db_error)?;
        Ok(
            json!({"id":map,"name":input.name,"map_pui":input.map_pui,"map_type":kind,"unit":unit,
            "reference_set_id":input.reference_set_id,"registered_by":actor,
            "source_uri":input.source_uri,"source_sha256":input.source_sha256}),
        )
    }

    pub(crate) async fn register_mapped_marker(
        &self,
        tenant: Uuid,
        map: Uuid,
        input: MarkerRegistration,
        actor: ObservationEditor,
    ) -> Result<Value> {
        let mut tx = catalog_tx(&self.pool, Some(tenant)).await?;
        let unit: Option<String> = sqlx::query_scalar(
            "SELECT coordinate_unit FROM genome_maps WHERE id=$1 AND owner_tenant_id=$2 AND map_type IS NOT NULL",
        ).bind(map).bind(tenant).fetch_optional(&mut *tx).await.map_err(db_error)?;
        let unit = unit.ok_or(ContractError::NotFound)?;
        if input.unit != unit {
            return Err(ContractError::Invalid(
                "The marker unit must match the map".into(),
            ));
        }
        let id = Uuid::now_v7();
        let value: Json<Value> = sqlx::query_scalar(
            "WITH saved AS (
                INSERT INTO marker_positions (id,tenant_id,variant_id,map_id,linkage_group_name,position,
                                              coordinate_verified,coordinate_actor,coordinate_recorded_at)
                VALUES ($1,$2,$3,$4,$5,$6,true,$7,clock_timestamp())
                RETURNING id,variant_id,map_id,linkage_group_name,position,coordinate_actor AS actor,
                          floor(extract(epoch FROM coordinate_recorded_at)*1000)::bigint AS recorded_at_ms
             ) SELECT to_jsonb(saved) || jsonb_build_object('unit',$8::text) FROM saved",
        ).bind(id).bind(tenant).bind(input.variant_id).bind(map).bind(&input.linkage_group).bind(input.position)
         .bind(Json(&actor)).bind(unit).fetch_one(&mut *tx).await.map_err(coordinate_error)?;
        tx.commit().await.map_err(db_error)?;
        Ok(value.0)
    }

    pub(crate) async fn mapped_catalog_page(
        &self,
        tenant: Uuid,
        filter: MapFilter,
        size: i64,
        offset: i64,
    ) -> Result<(usize, Vec<Value>)> {
        let mut tx = catalog_tx(&self.pool, Some(tenant)).await?;
        let (total, Json(rows)): (i64, Json<Vec<Value>>) = sqlx::query_as(concat!(
            "WITH matching AS NOT MATERIALIZED (
                SELECT m.id,m.name,m.species,m.map_type,m.coordinate_unit,m.common_crop_name,m.map_pui,m.owner_tenant_id,
                    m.ownership_scope,m.source_uri,m.source_sha256,rs.id AS set_id,rs.name AS set_name,rs.assembly_pui
                FROM genome_maps m LEFT JOIN reference_sets rs ON rs.id=m.reference_set_id
                WHERE ", managed_map_visibility!(), "
                  AND ($2::uuid IS NULL OR m.id=$2) AND ($3::text IS NULL OR m.map_pui=$3)
                  AND ($4::text IS NULL OR m.map_type=$4) AND ($5::text IS NULL OR lower(m.common_crop_name)=lower($5))
                  AND ($6::text IS NULL OR lower(m.species)=lower($6))
             ), page AS (
                SELECT * FROM matching ORDER BY id LIMIT $7 OFFSET $8
             ) SELECT (SELECT count(*) FROM matching),coalesce(jsonb_agg(jsonb_strip_nulls(jsonb_build_object(
                'mapDbId',p.id,'mapName',p.name,'mapPUI',p.map_pui,'type',p.map_type,'unit',p.coordinate_unit,
                'commonCropName',p.common_crop_name,'scientificName',p.species,
                'linkageGroupCount',(SELECT count(*) FROM map_linkage_groups g WHERE g.map_id=p.id),
                'markerCount',CASE WHEN p.owner_tenant_id=$1 THEN (SELECT count(*) FROM marker_positions mp
                    WHERE mp.tenant_id=$1 AND mp.map_id=p.id AND mp.coordinate_verified) END,
                'additionalInfo',jsonb_build_object('referenceSetDbId',p.set_id,'referenceSetName',p.set_name,
                    'assemblyPUI',p.assembly_pui,'coordinateOrigin',CASE WHEN p.map_type='Physical' THEN 1 ELSE 0 END,
                    'sourceReportURI',p.source_uri,'sourceReportSHA256',p.source_sha256,
                    'accessScope',CASE WHEN p.ownership_scope='platform' THEN 'platform'
                                       WHEN p.owner_tenant_id=$1 THEN 'organization' ELSE 'shared' END))) ORDER BY p.id),'[]'::jsonb)
             FROM page p",
        )).bind(tenant).bind(filter.id).bind(filter.pui).bind(filter.kind.map(|kind| kind.names().0))
          .bind(filter.crop).bind(filter.species).bind(size).bind(offset).fetch_one(&mut *tx).await.map_err(db_error)?;
        tx.commit().await.map_err(db_error)?;
        Ok((total as usize, rows))
    }

    pub(crate) async fn mapped_linkage_groups(
        &self,
        tenant: Uuid,
        map: Uuid,
        size: i64,
        offset: i64,
    ) -> Result<(usize, Vec<Value>)> {
        let mut tx = catalog_tx(&self.pool, Some(tenant)).await?;
        let (visible, total, Json(rows)): (bool, i64, Json<Vec<Value>>) = sqlx::query_as(concat!(
            "WITH visible AS (
                SELECT m.id,m.coordinate_unit,m.owner_tenant_id FROM genome_maps m
                LEFT JOIN reference_sets rs ON rs.id=m.reference_set_id WHERE m.id=$2 AND ", managed_map_visibility!(), "
             ), matching AS NOT MATERIALIZED (
                SELECT g.*,m.coordinate_unit,m.owner_tenant_id FROM map_linkage_groups g JOIN visible m ON m.id=g.map_id
             ), page AS (
                SELECT * FROM matching ORDER BY name LIMIT $3 OFFSET $4
             ) SELECT EXISTS(SELECT 1 FROM visible), (SELECT count(*) FROM matching),
                coalesce(jsonb_agg(jsonb_strip_nulls(jsonb_build_object('linkageGroupName',p.name,
                    'markerCount',CASE WHEN p.owner_tenant_id=$1 THEN coordinates.marker_count END,
                    'maxPosition',CASE WHEN coordinates.max_position=trunc(coordinates.max_position)
                        AND coordinates.max_position<=2147483647 THEN coordinates.max_position::integer END,
                    'additionalInfo',jsonb_build_object('referenceDbId',p.reference_id,'coordinateLimit',p.max_coordinate,
                        'unit',p.coordinate_unit))) ORDER BY p.name),'[]'::jsonb)
             FROM page p LEFT JOIN LATERAL (SELECT count(*) AS marker_count,max(mp.position) AS max_position
                FROM marker_positions mp WHERE mp.tenant_id=$1 AND mp.map_id=p.map_id
                    AND mp.linkage_group_name=p.name AND mp.coordinate_verified) coordinates ON true",
        )).bind(tenant).bind(map).bind(size).bind(offset).fetch_one(&mut *tx).await.map_err(db_error)?;
        tx.commit().await.map_err(db_error)?;
        if !visible {
            return Err(ContractError::NotFound);
        }
        Ok((total as usize, rows))
    }

    pub(crate) async fn mapped_markers(
        &self,
        tenant: Uuid,
        filter: MarkerFilter,
        size: i64,
        offset: i64,
    ) -> Result<(usize, Vec<Value>)> {
        let mut tx = catalog_tx(&self.pool, Some(tenant)).await?;
        let (total, Json(rows)): (i64, Json<Vec<Value>>) = sqlx::query_as(
            "WITH matching AS NOT MATERIALIZED (
                SELECT mp.id,mp.map_id,mp.linkage_group_name,mp.position,mp.variant_id,m.name AS map_name,
                    m.coordinate_unit,v.name AS variant_name,g.reference_id
                FROM marker_positions mp JOIN genome_maps m ON m.id=mp.map_id AND m.owner_tenant_id=mp.tenant_id
                JOIN map_linkage_groups g ON g.map_id=mp.map_id AND g.name=mp.linkage_group_name
                JOIN variants v ON v.id=mp.variant_id AND v.tenant_id=mp.tenant_id
                WHERE mp.tenant_id=$1 AND mp.coordinate_verified
                  AND ($2::uuid IS NULL OR mp.map_id=$2) AND ($3::uuid IS NULL OR mp.variant_id=$3)
                  AND ($4::text IS NULL OR mp.linkage_group_name=$4)
                  AND ($5::integer IS NULL OR mp.position >= $5) AND ($6::integer IS NULL OR mp.position <= $6)
             ), page AS (
                SELECT * FROM matching ORDER BY id LIMIT $7 OFFSET $8
             ) SELECT (SELECT count(*) FROM matching), coalesce(jsonb_agg(jsonb_strip_nulls(jsonb_build_object(
                 'mapDbId',map_id,'mapName',map_name,'linkageGroupName',linkage_group_name,
                 'variantDbId',variant_id,'variantName',variant_name,'position',CASE WHEN position=trunc(position)
                      AND position<=2147483647 THEN position::integer END,
                 'additionalInfo',jsonb_build_object('markerPositionDbId',id,'coordinate',position,
                      'unit',coordinate_unit,'referenceDbId',reference_id))) ORDER BY id),'[]'::jsonb) FROM page",
        ).bind(tenant).bind(filter.map).bind(filter.variant).bind(filter.group).bind(filter.min).bind(filter.max)
          .bind(size).bind(offset).fetch_one(&mut *tx).await.map_err(db_error)?;
        tx.commit().await.map_err(db_error)?;
        Ok((total as usize, rows))
    }
}

pub(super) fn coordinate_error(error: sqlx::Error) -> ContractError {
    if let Some(error) = error.as_database_error() {
        match error.constraint() {
            Some("genome_maps_owner_pui_key") => {
                return ContractError::Conflict("Map PUI already exists in this catalog".into());
            }
            Some("mapped_marker_reference_match") => {
                return ContractError::Invalid(
                    "Choose a linkage group on the variant’s registered reference sequence".into(),
                );
            }
            _ => {}
        }
        if error
            .code()
            .is_some_and(|code| code == "23514" || code == "23503")
        {
            return ContractError::Invalid(
                "The map coordinates or reference are incompatible".into(),
            );
        }
    }
    db_error(error)
}
