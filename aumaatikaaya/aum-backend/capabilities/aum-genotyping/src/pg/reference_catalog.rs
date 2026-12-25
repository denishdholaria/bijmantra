use aum_contracts::{ContractError, Result};
use serde_json::Value;
use sqlx::{PgPool, Postgres, Transaction, types::Json};
use uuid::Uuid;

#[derive(Default)]
pub(crate) struct ReferenceFilter {
    pub(crate) id: Option<Uuid>,
    pub(crate) set_id: Option<Uuid>,
    pub(crate) min_length: Option<i64>,
    pub(crate) max_length: Option<i64>,
}

/// Operations on the shared PostgreSQL reference catalog and mapped coordinates.
pub struct PgReferenceCatalog {
    pub(super) pool: PgPool,
}

impl PgReferenceCatalog {
    /// Use the same catalog and visibility policies as the native stores.
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }

    pub(crate) async fn sets(
        &self,
        tenant: Uuid,
        id: Option<Uuid>,
        assembly_pui: Option<&str>,
        limit: i64,
        offset: i64,
    ) -> Result<(usize, Vec<Value>)> {
        let mut tx = catalog_tx(&self.pool, Some(tenant)).await?;
        let (count, Json(rows)): (i64, Json<Vec<Value>>) = sqlx::query_as(concat!(
            "WITH matching AS NOT MATERIALIZED (
                SELECT rs.id, rs.name, rs.assembly_pui, rs.source_uri, rs.source_sha256,
                    CASE WHEN rs.ownership_scope='platform' THEN 'platform'
                         WHEN rs.owner_tenant_id=$1 THEN 'organization' ELSE 'shared' END AS access_scope
                FROM reference_sets rs WHERE ",
            visible_reference_set!(),
            " AND ($2::uuid IS NULL OR rs.id=$2) AND ($3::text IS NULL OR rs.assembly_pui=$3)
             ), page AS (
                SELECT * FROM matching ORDER BY id LIMIT $4 OFFSET $5
             ) SELECT (SELECT count(*) FROM matching), coalesce(jsonb_agg(jsonb_strip_nulls(jsonb_build_object(
                'referenceSetDbId',id,'referenceSetName',name,'assemblyPUI',assembly_pui,
                'additionalInfo',jsonb_build_object('accessScope',access_scope,'sourceReportURI',source_uri,
                    'sourceReportSHA256',source_sha256))) ORDER BY id),'[]'::jsonb)
             FROM page",
        ))
        .bind(tenant)
        .bind(id)
        .bind(assembly_pui)
        .bind(limit)
        .bind(offset)
        .fetch_one(&mut *tx)
        .await
        .map_err(db_error)?;
        tx.commit().await.map_err(db_error)?;
        Ok((count as usize, rows))
    }

    pub(crate) async fn references(
        &self,
        tenant: Uuid,
        filter: ReferenceFilter,
        limit: i64,
        offset: i64,
    ) -> Result<(usize, Vec<Value>)> {
        let mut tx = catalog_tx(&self.pool, Some(tenant)).await?;
        let (count, Json(rows)): (i64, Json<Vec<Value>>) = sqlx::query_as(concat!(
            "WITH matching AS NOT MATERIALIZED (
                SELECT r.id, r.name, r.length, r.reference_set_id, rs.name AS set_name
                FROM \"references\" r LEFT JOIN reference_sets rs ON rs.id=r.reference_set_id
                WHERE ((r.reference_set_id IS NULL AND (r.ownership_scope='platform' OR r.owner_tenant_id=$1))
                        OR (rs.id IS NOT NULL AND ", visible_reference_set!(), "))
                  AND ($2::uuid IS NULL OR r.id=$2) AND ($3::uuid IS NULL OR r.reference_set_id=$3)
                  AND ($4::bigint IS NULL OR r.length >= $4) AND ($5::bigint IS NULL OR r.length <= $5)
             ), page AS (
                SELECT * FROM matching ORDER BY id LIMIT $6 OFFSET $7
             ) SELECT (SELECT count(*) FROM matching), coalesce(jsonb_agg(jsonb_strip_nulls(jsonb_build_object(
                'referenceDbId',id,'referenceName',name,'length',length,
                'referenceSetDbId',reference_set_id,'referenceSetName',set_name)) ORDER BY id),'[]'::jsonb)
             FROM page",
        ))
        .bind(tenant)
        .bind(filter.id)
        .bind(filter.set_id)
        .bind(filter.min_length)
        .bind(filter.max_length)
        .bind(limit)
        .bind(offset)
        .fetch_one(&mut *tx)
        .await
        .map_err(db_error)?;
        tx.commit().await.map_err(db_error)?;
        Ok((count as usize, rows))
    }
}

pub(super) async fn catalog_tx(
    pool: &PgPool,
    tenant: Option<Uuid>,
) -> Result<Transaction<'_, Postgres>> {
    let mut tx = pool.begin().await.map_err(db_error)?;
    sqlx::query("SELECT set_config('app.current_tenant', $1, true)")
        .bind(tenant.map(|id| id.to_string()).unwrap_or_default())
        .execute(&mut *tx)
        .await
        .map_err(db_error)?;
    Ok(tx)
}

pub(super) fn db_error(error: sqlx::Error) -> ContractError {
    ContractError::Internal(error.to_string())
}
